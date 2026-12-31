//! The planner: searches for a way to bring every train to its destination
//! together and commits the legs that way begins with. Owns the lock table
//! through the events it emits. See `docs/design/planner.md`, and "Locking"
//! and "Plans" in `docs/design/train-simulation.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use super::event::StateEvent;
use super::state::Plan;
use super::{Simulation, SimulationOutput, TrainState};
use crate::driver::{DriverInstruction, DriverLeg};
use crate::layout::destination::Destination;
use crate::leg_graph::LegIndex;
use crate::leg_progress::Milestone;
use crate::primitives::{
    BlockID, DestinationID, LogicalBlockID, PulseMotorID, PulseState, TrackID, TrainID,
};
use crate::route::RouteLeg;
use crate::time::Time;

/// The milestone of its front leg at which a train gets its next leg
/// committed: late enough that the footprint ahead is held only for the tail
/// of the current leg, early enough that the driver has the next leg before
/// it would slow for a stop at the Entering marker.
pub const COMMIT_MILESTONE: Milestone = Milestone::Approaching;

/// The penalty of a reversal leg: what a train would rather drive, in
/// tracks, than turn around. Charged on top of the leg's travel cost.
pub const REVERSAL_PENALTY: u32 = 9;

/// A leg's travel cost: how long a train takes to drive it. The same for
/// every train while a train's definition says nothing of its speed.
fn travel_cost(leg: &RouteLeg) -> u32 {
    leg.travel_cost
}

/// A leg's penalty: the charge for what a train would rather not do.
fn penalty(leg: &RouteLeg) -> u32 {
    if leg.is_reversal() {
        REVERSAL_PENALTY
    } else {
        0
    }
}

/// What a leg has to itself while it is driven, so that a leg which needs
/// it otherwise begins only once that leg is driven: a track, or a pulse
/// motor in the state the leg needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum HeldByLeg {
    Track(TrackID),
    PulseMotor(PulseMotorID, PulseState),
}

/// A move as the search sees it.
struct Move {
    legs: Vec<LegIndex>,
    /// The logical block the move ends in.
    end_block: LogicalBlockID,
    /// Each leg's footprint, with the travel cost of the move up to that
    /// leg's end.
    footprints: Vec<(BTreeSet<TrackID>, u32)>,
    /// The pulse motor states each leg needs, with the travel cost of the
    /// move up to that leg's end.
    pulse_motor_states: Vec<(Vec<(PulseMotorID, PulseState)>, u32)>,
    travel_cost: u32,
    penalty: u32,
    /// The tracks another train must not hold for the move to be driven:
    /// those of its footprints, and those fouled by a track it acquires.
    /// The section the move starts from is held already and acquires
    /// nothing.
    tracks_needed_clear: BTreeSet<TrackID>,
    /// The blocks whose section has a track of `tracks_needed_clear`.
    blocks_needed_clear: BTreeSet<BlockID>,
}

/// A search state, with the move that led to it. Trains are numbered in id
/// order.
struct SearchState {
    positions: Vec<LogicalBlockID>,
    running_costs: Vec<u32>,
    /// The latest release cost of a leg driven over each track, and of one
    /// that needed each pulse motor in each state. An entry at or below
    /// `least_running_cost` is left out: it can hold no move up.
    release_costs: BTreeMap<HeldByLeg, u32>,
    /// The least running cost of a train that may still move.
    least_running_cost: u32,
    penalties: u32,
    /// How many moving trains have arrived.
    arrived_count: usize,
    /// The state this one was reached from, the train that moved and which
    /// of the moves out of its block it took.
    reached_by: Option<(usize, usize, usize)>,
    /// Another state with the same positions is no costlier.
    superseded: bool,
}

impl SearchState {
    fn cost(&self) -> u32 {
        self.running_costs.iter().sum::<u32>() + self.penalties
    }

    /// Whether this state is no costlier than `other`, which has the same
    /// positions, in any running cost, any release cost or the penalties.
    fn no_costlier_than(&self, other: &SearchState) -> bool {
        self.penalties <= other.penalties
            && self
                .running_costs
                .iter()
                .zip(&other.running_costs)
                .all(|(a, b)| a <= b)
            && self.release_costs.iter().all(|(held, &release_cost)| {
                release_cost
                    <= other
                        .release_costs
                        .get(held)
                        .copied()
                        .unwrap_or(0)
                        .max(other.least_running_cost)
            })
    }
}

/// One pass's search: the placed trains, where each is going, and the moves
/// of the leg graph as far as the search has come to them.
struct Search<'a> {
    simulation: &'a Simulation,
    /// The destination of each train that moves in the search; `None` for a
    /// train that stands as an obstacle.
    destinations: Vec<Option<&'a Destination>>,
    block_of_track: BTreeMap<TrackID, BlockID>,
    moves_from_block: BTreeMap<LogicalBlockID, Vec<Move>>,
}

impl<'a> Search<'a> {
    fn has_arrived(&self, train: usize, block: LogicalBlockID) -> bool {
        self.destinations[train].is_some_and(|destination| {
            self.simulation
                .layout
                .destination_is_satisfied_in(destination, block)
        })
    }

    /// Looks up the moves out of `from`, so that `self.moves_from_block` has
    /// them. A move whose legs need one pulse motor in both its states is
    /// left out: it cannot be driven.
    fn find_moves(&mut self, from: LogicalBlockID) {
        if self.moves_from_block.contains_key(&from) {
            return;
        }
        let graph = &self.simulation.leg_graph;
        let moves = graph
            .moves(from)
            .into_iter()
            .filter_map(|legs| {
                let mut move_travel_cost = 0;
                let mut move_penalty = 0;
                let mut footprints = Vec::new();
                let mut pulse_motor_states = Vec::new();
                let mut state_needed: BTreeMap<PulseMotorID, PulseState> = BTreeMap::new();
                for &index in &legs {
                    let leg = graph.leg(index);
                    move_travel_cost += travel_cost(leg);
                    move_penalty += penalty(leg);
                    footprints.push((leg.footprint(), move_travel_cost));
                    let layout = &self.simulation.layout;
                    let needed = layout.pulse_motor_states_needed_along(&leg.path());
                    for &(pulse_motor, state) in &needed {
                        if *state_needed.entry(pulse_motor).or_insert(state) != state {
                            return None;
                        }
                    }
                    pulse_motor_states.push((needed, move_travel_cost));
                }
                let held: BTreeSet<TrackID> = graph
                    .leg(legs[0])
                    .start_block
                    .section
                    .iter()
                    .map(|d| d.track)
                    .collect();
                let mut tracks_needed_clear: BTreeSet<TrackID> = footprints
                    .iter()
                    .flat_map(|(footprint, _)| footprint)
                    .copied()
                    .collect();
                let fouled = self
                    .simulation
                    .fouling
                    .tracks_fouled_by_any(tracks_needed_clear.difference(&held));
                tracks_needed_clear.extend(fouled);
                let blocks_needed_clear = tracks_needed_clear
                    .iter()
                    .filter_map(|t| self.block_of_track.get(t))
                    .copied()
                    .collect();
                Some(Move {
                    end_block: graph.leg(legs[legs.len() - 1]).target_logical_block_id(),
                    legs,
                    footprints,
                    pulse_motor_states,
                    travel_cost: move_travel_cost,
                    penalty: move_penalty,
                    tracks_needed_clear,
                    blocks_needed_clear,
                })
            })
            .collect();
        self.moves_from_block.insert(from, moves);
    }

    /// Whether `train` can reach its destination from `root` by moves that
    /// touch no block in `held`.
    fn can_reach_destination(
        &mut self,
        train: usize,
        root: LogicalBlockID,
        held: &BTreeSet<BlockID>,
    ) -> bool {
        let mut seen_blocks = BTreeSet::from([root]);
        let mut open_blocks = vec![root];
        while let Some(block) = open_blocks.pop() {
            if self.has_arrived(train, block) {
                return true;
            }
            self.find_moves(block);
            for candidate_move in &self.moves_from_block[&block] {
                if candidate_move.blocks_needed_clear.is_disjoint(held)
                    && seen_blocks.insert(candidate_move.end_block)
                {
                    open_blocks.push(candidate_move.end_block);
                }
            }
        }
        false
    }

    /// The states one move away from `search_state`, which is state `index`.
    fn successor_states(&mut self, index: usize, search_state: &SearchState) -> Vec<SearchState> {
        let holders: BTreeMap<BlockID, usize> = search_state
            .positions
            .iter()
            .enumerate()
            .map(|(train, position)| (position.block, train))
            .collect();
        let mut next = Vec::new();
        for train in 0..search_state.positions.len() {
            let from = search_state.positions[train];
            if self.destinations[train].is_none() || self.has_arrived(train, from) {
                continue;
            }
            self.find_moves(from);
            for (move_index, candidate_move) in self.moves_from_block[&from].iter().enumerate() {
                let free = candidate_move
                    .blocks_needed_clear
                    .iter()
                    .all(|block| holders.get(block).is_none_or(|&holder| holder == train));
                if !free {
                    continue;
                }
                // What a leg driven before must have let go of: the tracks,
                // and each pulse motor the move needs, in its other state.
                let tracks = candidate_move.tracks_needed_clear.iter();
                let pulse_motors = candidate_move.pulse_motor_states.iter();
                let begin_cost = tracks
                    .map(|&track| HeldByLeg::Track(track))
                    .chain(pulse_motors.flat_map(|(needed, _)| needed).map(
                        |&(pulse_motor, state)| {
                            HeldByLeg::PulseMotor(pulse_motor, state.opposite())
                        },
                    ))
                    .filter_map(|held| search_state.release_costs.get(&held))
                    .fold(
                        search_state.running_costs[train],
                        |begin_cost, &release_cost| begin_cost.max(release_cost),
                    );
                let mut positions = search_state.positions.clone();
                positions[train] = candidate_move.end_block;
                let mut running_costs = search_state.running_costs.clone();
                running_costs[train] = begin_cost + candidate_move.travel_cost;
                let mut release_costs = search_state.release_costs.clone();
                let tracks = candidate_move
                    .footprints
                    .iter()
                    .flat_map(|(footprint, cost)| {
                        footprint
                            .iter()
                            .map(move |&track| (HeldByLeg::Track(track), cost))
                    });
                let pulse_motors =
                    candidate_move
                        .pulse_motor_states
                        .iter()
                        .flat_map(|(needed, cost)| {
                            let held =
                                |&(pulse_motor, state)| HeldByLeg::PulseMotor(pulse_motor, state);
                            needed.iter().map(move |one| (held(one), cost))
                        });
                for (held, cost_at_leg_end) in tracks.chain(pulse_motors) {
                    let released = release_costs.entry(held).or_insert(0);
                    *released = (*released).max(begin_cost + cost_at_leg_end);
                }
                let least_running_cost = (0..positions.len())
                    .filter(|&t| {
                        self.destinations[t].is_some() && !self.has_arrived(t, positions[t])
                    })
                    .map(|t| running_costs[t])
                    .min()
                    .unwrap_or(u32::MAX);
                release_costs.retain(|_, release_cost| *release_cost > least_running_cost);
                next.push(SearchState {
                    arrived_count: search_state.arrived_count
                        + usize::from(self.has_arrived(train, candidate_move.end_block)),
                    positions,
                    running_costs,
                    release_costs,
                    least_running_cost,
                    penalties: search_state.penalties + candidate_move.penalty,
                    reached_by: Some((index, train, move_index)),
                    superseded: false,
                });
            }
        }
        next
    }
}

impl Simulation {
    /// A plan from `root` to `destination`, or `None` when the destination is
    /// unreachable from there.
    pub(super) fn build_plan(
        &self,
        root: LogicalBlockID,
        destination: Destination,
        layout_destination_id: Option<DestinationID>,
    ) -> Option<Plan> {
        self.leg_graph
            .distances_to(|b| self.layout.destination_is_satisfied_in(&destination, b))
            .contains_key(&root)
            .then_some(Plan {
                destination,
                layout_destination_id,
            })
    }

    /// Sets or clears a train's plan, emitting the change if it is one.
    pub(super) fn set_plan(
        &mut self,
        train: TrainID,
        plan: Option<Plan>,
        output: &mut SimulationOutput,
    ) {
        if self.state.plans.get(&train) != plan.as_ref() {
            self.emit_state_event(output, StateEvent::SetPlan { train, plan });
        }
    }

    /// Runs passes until one commits nothing. A commit changes what the next
    /// pass starts from: a train on a short leg is ready for its next leg as
    /// soon as it has this one.
    pub(super) fn run_planner_passes(&mut self, now: Time, output: &mut SimulationOutput) {
        while self.any_train_can_be_committed() {
            let solution = self.search_solution();
            if !self.commit_first_moves(&solution, now, output) {
                break;
            }
        }
    }

    /// Whether a pass could commit anything: some train with somewhere to
    /// go is ready for its next leg.
    fn any_train_can_be_committed(&self) -> bool {
        self.state.plans.iter().any(|(train, plan)| {
            self.state.train_state(*train).is_some_and(|state| {
                state.ready_for_next_leg(COMMIT_MILESTONE)
                    && !self
                        .layout
                        .destination_is_satisfied_in(&plan.destination, state.plan_root())
            })
        })
    }

    /// The search of one pass: the solution, each move as its train and its
    /// legs, in order. Empty when the pass serves no train.
    fn search_solution(&self) -> Vec<(TrainID, Vec<LegIndex>)> {
        let trains: Vec<TrainID> = self.state.train_states.keys().copied().collect();
        let mut search = Search {
            simulation: self,
            destinations: vec![None; trains.len()],
            block_of_track: self
                .layout
                .blocks
                .iter()
                .flat_map(|(&block, data)| data.section.iter().map(move |d| (d.track, block)))
                .collect(),
            moves_from_block: BTreeMap::new(),
        };

        // The first state: every train at its plan root, its queue driven.
        let mut first_state = SearchState {
            positions: Vec::new(),
            running_costs: Vec::new(),
            release_costs: BTreeMap::new(),
            least_running_cost: 0,
            penalties: 0,
            arrived_count: 0,
            reached_by: None,
            superseded: false,
        };
        for state in self.state.train_states.values() {
            let mut running = 0;
            for leg in state.committed_legs() {
                running += travel_cost(leg);
                for track in leg.footprint() {
                    let held = HeldByLeg::Track(track);
                    first_state.release_costs.insert(held, running);
                }
                for (pulse_motor, state) in self.layout.pulse_motor_states_needed_along(&leg.path())
                {
                    let held = HeldByLeg::PulseMotor(pulse_motor, state);
                    first_state.release_costs.insert(held, running);
                }
            }
            first_state.positions.push(state.plan_root());
            first_state.running_costs.push(running);
        }

        // A train moves when it has somewhere to go that it can reach past
        // the trains that stand; one that cannot stands itself, which may
        // leave another with no way through.
        for (index, train) in trains.iter().enumerate() {
            search.destinations[index] = self
                .state
                .plans
                .get(train)
                .map(|plan| &plan.destination)
                .filter(|destination| {
                    !self
                        .layout
                        .destination_is_satisfied_in(destination, first_state.positions[index])
                });
        }
        loop {
            let mut any_train_stood = false;
            for index in 0..trains.len() {
                if search.destinations[index].is_none() {
                    continue;
                }
                let held: BTreeSet<BlockID> = (0..trains.len())
                    .filter(|&other| search.destinations[other].is_none())
                    .map(|other| first_state.positions[other].block)
                    .collect();
                if !search.can_reach_destination(index, first_state.positions[index], &held) {
                    search.destinations[index] = None;
                    any_train_stood = true;
                }
            }
            if !any_train_stood {
                break;
            }
        }
        let moving = search.destinations.iter().flatten().count();
        if moving == 0 {
            return Vec::new();
        }
        first_state.least_running_cost = (0..trains.len())
            .filter(|&t| search.destinations[t].is_some())
            .map(|t| first_state.running_costs[t])
            .min()
            .unwrap_or(u32::MAX);
        first_state
            .release_costs
            .retain(|_, release_cost| *release_cost > first_state.least_running_cost);

        // Cheapest first, so the first state taken in which every moving
        // train has arrived is the cheapest there is. Failing that, the
        // state in which the most have, the cheapest of those.
        let mut search_states = vec![first_state];
        let mut pareto_fronts: BTreeMap<Vec<LogicalBlockID>, Vec<usize>> = BTreeMap::new();
        pareto_fronts.insert(search_states[0].positions.clone(), vec![0]);
        let mut queue = BinaryHeap::from([Reverse((search_states[0].cost(), 0))]);
        let mut best_index = 0;
        while let Some(Reverse((_, index))) = queue.pop() {
            if search_states[index].superseded {
                continue;
            }
            if search_states[index].arrived_count == moving {
                best_index = index;
                break;
            }
            let expanded = search.successor_states(index, &search_states[index]);
            for search_state in expanded {
                let pareto_front = pareto_fronts
                    .entry(search_state.positions.clone())
                    .or_default();
                if pareto_front
                    .iter()
                    .any(|&kept| search_states[kept].no_costlier_than(&search_state))
                {
                    continue;
                }
                pareto_front.retain(|&kept| {
                    let beaten = search_state.no_costlier_than(&search_states[kept]);
                    search_states[kept].superseded |= beaten;
                    !beaten
                });
                let added = search_states.len();
                pareto_front.push(added);
                let better = (Reverse(search_state.arrived_count), search_state.cost())
                    < (
                        Reverse(search_states[best_index].arrived_count),
                        search_states[best_index].cost(),
                    );
                if better {
                    best_index = added;
                }
                queue.push(Reverse((search_state.cost(), added)));
                search_states.push(search_state);
            }
        }

        let mut solution = Vec::new();
        let mut current_index = best_index;
        while let Some((parent, train, move_index)) = search_states[current_index].reached_by {
            let from = search_states[parent].positions[train];
            solution.push((
                trains[train],
                search.moves_from_block[&from][move_index].legs.clone(),
            ));
            current_index = parent;
        }
        solution.reverse();
        solution
    }

    /// Commits from a solution: each train's first move, when the train is
    /// ready for its next leg, no earlier move that conflicts with it is
    /// still to be driven and no pulse motor it needs is held in its other
    /// state. The legs of a move are committed together, so a
    /// queue never ends where the train must not wait. Returns whether
    /// anything was committed.
    fn commit_first_moves(
        &mut self,
        solution: &[(TrainID, Vec<LegIndex>)],
        now: Time,
        output: &mut SimulationOutput,
    ) -> bool {
        let mut committed = false;
        // The tracks of the moves gone through and left for a later pass,
        // with those they foul.
        let mut tracks_of_waiting_moves: BTreeSet<TrackID> = BTreeSet::new();
        // The pulse motor states those moves need.
        let mut pulse_motor_states_of_waiting_moves: BTreeSet<(PulseMotorID, PulseState)> =
            BTreeSet::new();
        let mut trains_already_moved: BTreeSet<TrainID> = BTreeSet::new();
        for (train, indices) in solution {
            let train = *train;
            let legs: Vec<RouteLeg> = indices
                .iter()
                .map(|&index| self.leg_graph.leg(index).clone())
                .collect();
            let footprint: BTreeSet<TrackID> = legs.iter().flat_map(RouteLeg::footprint).collect();
            let pulse_motor_states: Vec<(PulseMotorID, PulseState)> = legs
                .iter()
                .flat_map(|leg| self.layout.pulse_motor_states_needed_along(&leg.path()))
                .collect();
            let a_waiting_move_needs_the_other_state =
                pulse_motor_states.iter().any(|&(pulse_motor, state)| {
                    pulse_motor_states_of_waiting_moves.contains(&(pulse_motor, state.opposite()))
                });
            let ready = trains_already_moved.insert(train)
                && self
                    .state
                    .train_state(train)
                    .is_some_and(|state| state.ready_for_next_leg(COMMIT_MILESTONE))
                && footprint.is_disjoint(&tracks_of_waiting_moves)
                && !a_waiting_move_needs_the_other_state
                && self.footprint_is_free(train, &footprint)
                && self.pulse_motors_are_free_for(&legs);
            if !ready {
                tracks_of_waiting_moves.extend(self.fouling.tracks_fouled_by_any(&footprint));
                tracks_of_waiting_moves.extend(footprint);
                pulse_motor_states_of_waiting_moves.extend(pulse_motor_states);
                continue;
            }
            self.acquire_tracks(train, &footprint, output);
            for leg in &legs {
                self.set_switches_along(leg, output);
                output
                    .driver_instructions
                    .push(DriverInstruction::AppendLeg {
                        train,
                        leg: DriverLeg::from_route_leg(leg),
                    });
            }
            self.emit_state_event(output, StateEvent::AppendLegs { train, legs });
            committed = true;
            self.complete_finished_legs(train, now, output);
        }
        committed
    }

    /// Whether `train` can hold all of `footprint`: every track of it is
    /// held by `train` already, or is free with no other train holding a
    /// track that fouls it.
    pub(super) fn footprint_is_free(&self, train: TrainID, footprint: &BTreeSet<TrackID>) -> bool {
        let other = |track: &TrackID| {
            self.state
                .track_locks
                .get(track)
                .is_some_and(|&h| h != train)
        };
        footprint.iter().all(|&track| {
            self.state.track_locks.get(&track) == Some(&train)
                || !(other(&track)
                    || self
                        .fouling
                        .tracks_fouled_by(track)
                        .any(|fouled| other(&fouled)))
        })
    }

    /// Acquires every track of `footprint` that `train` does not hold yet.
    pub(super) fn acquire_tracks(
        &mut self,
        train: TrainID,
        footprint: &BTreeSet<TrackID>,
        output: &mut SimulationOutput,
    ) {
        for &track in footprint {
            if self.state.track_locks.get(&track) != Some(&train) {
                self.emit_state_event(output, StateEvent::LockAcquired { track, train });
            }
        }
    }

    /// Releases every track `train` holds that is neither in its position
    /// block's section nor in the footprint of a leg still in its queue.
    pub(super) fn release_unneeded_tracks(
        &mut self,
        train: TrainID,
        output: &mut SimulationOutput,
    ) {
        let Some(state) = self.state.train_state(train) else {
            return;
        };
        // A driving train's footprints already contain its position block's
        // section; a standing train needs just that section.
        let mut needed: BTreeSet<TrackID> = BTreeSet::new();
        if let TrainState::Standing(block) = state
            && let Some(data) = self.layout.blocks.get(&block.block)
        {
            needed.extend(data.section.iter().map(|d| d.track));
        }
        for leg in state.committed_legs() {
            needed.extend(leg.footprint());
        }
        let release: Vec<TrackID> = self
            .state
            .tracks_held_by(train)
            .difference(&needed)
            .copied()
            .collect();
        for track in release {
            self.emit_state_event(output, StateEvent::LockReleased { track });
        }
    }
}
