//! The planner: searches for a way to bring every train to its destination
//! together and commits the legs that way begins with. Owns the lock table
//! through the events it emits. See `docs/design/planner.md`, and "Locking"
//! and "Plans" in `docs/design/train-simulation.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashSet};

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

/// PROTOTYPE (docs/planner-search-handoff.md): how one search runs.
#[derive(Clone, Copy, Debug)]
pub struct SearchOptions {
    /// A positions-only search first finds how many trains can arrive
    /// together; the cost search stops at the first state with that many.
    pub goal_from_positions: bool,
    /// States are taken by cost plus remaining distance, not cost alone.
    pub ordered_by_remaining_distance: bool,
    /// The positions-only search stops at as many arrivals as a matching of
    /// trains to destination blocks allows, and looks for them nearest
    /// first.
    pub matching_bound: bool,
    /// The weight of the estimate in the queue order, in percent. Above 100
    /// the first state taken at the goal costs at most that much of the
    /// cheapest.
    pub estimate_weight_percent: u32,
    /// A search that hits `cost_state_cap` is run again with the next
    /// heavier weight of `ESCALATION`.
    pub escalate: bool,
    pub cost_state_cap: usize,
    pub position_state_cap: usize,
}

impl SearchOptions {
    pub const OLD: SearchOptions = SearchOptions {
        goal_from_positions: false,
        ordered_by_remaining_distance: false,
        matching_bound: false,
        estimate_weight_percent: 100,
        escalate: false,
        cost_state_cap: usize::MAX,
        position_state_cap: usize::MAX,
    };
    /// What the prototype came to: both fixes, the matching bound, and a
    /// budget that escalates the weight.
    pub const PROPOSED: SearchOptions = SearchOptions {
        goal_from_positions: true,
        ordered_by_remaining_distance: true,
        matching_bound: true,
        estimate_weight_percent: 100,
        escalate: true,
        cost_state_cap: 2_000,
        position_state_cap: 50_000,
    };
    /// What a pass runs outside a comparison.
    pub const IN_USE: SearchOptions = SearchOptions::PROPOSED;
}

/// PROTOTYPE: the weights an escalating search goes through.
pub const ESCALATION: [u32; 5] = [100, 150, 200, 300, 500];

/// PROTOTYPE: what one search did.
#[derive(Clone, Debug, Default)]
pub struct SearchStats {
    pub moving: usize,
    /// The arrivals the cost search aimed for.
    pub goal: usize,
    /// The weight of the search whose solution was taken, in percent.
    pub weight: u32,
    /// The most arrivals a matching of trains to destination blocks allows.
    pub matching: usize,
    pub arrived: usize,
    pub cost: u32,
    pub moves: usize,
    pub position_states: usize,
    pub position_capped: bool,
    pub cost_states: usize,
    /// The distinct positions among the cost search's states, and the most
    /// states kept for one of them.
    pub distinct_positions: usize,
    pub widest_front: usize,
    /// The first state's cost and its cost plus estimate.
    pub first_cost: u32,
    pub first_estimate: u32,
    pub expanded: usize,
    pub cost_capped: bool,
    /// The cost search ran out of states before it reached its goal.
    pub exhausted: bool,
    pub micros: u128,
}

/// PROTOTYPE: switches and records for comparing the variants from a test.
pub mod prototype {
    use super::{SearchOptions, SearchStats};
    use std::sync::Mutex;

    /// The variants every pass runs, by name; the last one's solution is
    /// committed. Empty: the pass runs the old search alone.
    pub static VARIANTS: Mutex<Vec<(&'static str, SearchOptions)>> = Mutex::new(Vec::new());
    /// One entry per pass: each variant's stats, in the order of `VARIANTS`.
    pub static RECORDS: Mutex<Vec<Vec<SearchStats>>> = Mutex::new(Vec::new());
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

    /// PROTOTYPE: the most moving trains that stand arrived together in any
    /// positions the moves lead to from `first`, with the number of
    /// positions seen and whether the cap cut the search short.
    fn most_arrivals(
        &mut self,
        first: &[LogicalBlockID],
        moving: usize,
        cap: usize,
        guide: Option<&[Option<BTreeMap<LogicalBlockID, u32>>]>,
    ) -> (usize, usize, bool) {
        // With a guide, the positions nearest to `moving` arrivals first.
        let key = |search: &Search, positions: &[LogicalBlockID]| {
            let Some(remaining) = guide else { return 0 };
            let arrived = (0..positions.len())
                .filter(|&t| search.has_arrived(t, positions[t]))
                .count();
            search
                .remaining_estimate(remaining, positions, moving - arrived)
                .unwrap_or(u32::MAX)
        };
        let mut seen: HashSet<Vec<LogicalBlockID>> = HashSet::from([first.to_vec()]);
        let mut open = BinaryHeap::from([Reverse((key(self, first), 0usize, first.to_vec()))]);
        let mut pushed = 0usize;
        let mut most = 0;
        while let Some(Reverse((_, _, positions))) = open.pop() {
            let arrived = (0..positions.len())
                .filter(|&t| self.has_arrived(t, positions[t]))
                .count();
            most = most.max(arrived);
            if most == moving {
                return (most, seen.len(), false);
            }
            if seen.len() > cap {
                return (most, seen.len(), true);
            }
            let holders: BTreeMap<BlockID, usize> = positions
                .iter()
                .enumerate()
                .map(|(train, position)| (position.block, train))
                .collect();
            for train in 0..positions.len() {
                let from = positions[train];
                if self.destinations[train].is_none() || self.has_arrived(train, from) {
                    continue;
                }
                self.find_moves(from);
                for candidate_move in &self.moves_from_block[&from] {
                    let free = candidate_move
                        .blocks_needed_clear
                        .iter()
                        .all(|block| holders.get(block).is_none_or(|&holder| holder == train));
                    if !free {
                        continue;
                    }
                    let mut next = positions.clone();
                    next[train] = candidate_move.end_block;
                    if seen.insert(next.clone()) {
                        // Without a guide, the newest first.
                        pushed += 1;
                        let order = if guide.is_some() {
                            pushed
                        } else {
                            usize::MAX - pushed
                        };
                        open.push(Reverse((key(self, &next), order, next)));
                    }
                }
            }
        }
        (most, seen.len(), false)
    }

    /// PROTOTYPE: for each moving train, the least travel cost plus penalty
    /// from every logical block to its destination, other trains ignored.
    fn remaining_distances(&self) -> Vec<Option<BTreeMap<LogicalBlockID, u32>>> {
        let graph = &self.simulation.leg_graph;
        self.destinations
            .iter()
            .map(|destination| {
                let destination = (*destination)?;
                let mut distances: BTreeMap<LogicalBlockID, u32> = BTreeMap::new();
                let mut heap = BinaryHeap::new();
                for node in graph.logical_blocks() {
                    if self
                        .simulation
                        .layout
                        .destination_is_satisfied_in(destination, node)
                    {
                        distances.insert(node, 0);
                        heap.push(Reverse((0, node)));
                    }
                }
                while let Some(Reverse((distance, node))) = heap.pop() {
                    if distances.get(&node).is_some_and(|&d| d < distance) {
                        continue;
                    }
                    for &index in graph.legs_into(node) {
                        let leg = graph.leg(index);
                        let source = leg.start_logical_block_id();
                        let candidate = distance + travel_cost(leg) + penalty(leg);
                        if distances.get(&source).is_none_or(|&d| candidate < d) {
                            distances.insert(source, candidate);
                            heap.push(Reverse((candidate, source)));
                        }
                    }
                }
                Some(distances)
            })
            .collect()
    }

    /// PROTOTYPE: the most moving trains a matching seats: each in a block
    /// of its own that satisfies its destination and that no standing train
    /// holds.
    fn matching_bound(
        &self,
        remaining: &[Option<BTreeMap<LogicalBlockID, u32>>],
        first: &[LogicalBlockID],
    ) -> usize {
        let standing: BTreeSet<BlockID> = (0..first.len())
            .filter(|&t| self.destinations[t].is_none())
            .map(|t| first[t].block)
            .collect();
        let seats: Vec<Vec<BlockID>> = remaining
            .iter()
            .map(|distances| {
                let Some(distances) = distances else {
                    return Vec::new();
                };
                let blocks: BTreeSet<BlockID> = distances
                    .iter()
                    .filter(|&(block, &distance)| distance == 0 && !standing.contains(&block.block))
                    .map(|(block, _)| block.block)
                    .collect();
                blocks.into_iter().collect()
            })
            .collect();
        fn seat(
            train: usize,
            seats: &[Vec<BlockID>],
            tried: &mut BTreeSet<BlockID>,
            taken_by: &mut BTreeMap<BlockID, usize>,
        ) -> bool {
            for &block in &seats[train] {
                if !tried.insert(block) {
                    continue;
                }
                let holder = taken_by.get(&block).copied();
                if holder.is_none_or(|holder| seat(holder, seats, tried, taken_by)) {
                    taken_by.insert(block, train);
                    return true;
                }
            }
            false
        }
        let mut taken_by = BTreeMap::new();
        (0..seats.len())
            .filter(|&train| seat(train, &seats, &mut BTreeSet::new(), &mut taken_by))
            .count()
    }

    /// PROTOTYPE: a lower bound on what `missing` more arrivals cost from
    /// `positions`: the `missing` smallest remaining distances of the trains
    /// still to arrive. `None` when fewer than `missing` can arrive at all.
    fn remaining_estimate(
        &self,
        remaining: &[Option<BTreeMap<LogicalBlockID, u32>>],
        positions: &[LogicalBlockID],
        missing: usize,
    ) -> Option<u32> {
        let mut distances: Vec<u32> = (0..positions.len())
            .filter(|&t| !self.has_arrived(t, positions[t]))
            .filter_map(|t| remaining[t].as_ref()?.get(&positions[t]).copied())
            .collect();
        if distances.len() < missing {
            return None;
        }
        distances.sort_unstable();
        Some(distances[..missing].iter().sum())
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
            let variants = prototype::VARIANTS.lock().unwrap().clone();
            let solution = if variants.is_empty() {
                self.search_solution()
            } else {
                let mut record = Vec::new();
                let mut solution = Vec::new();
                for (_, options) in &variants {
                    let started = std::time::Instant::now();
                    let (found, mut stats) = self.search_solution_with(*options);
                    stats.micros = started.elapsed().as_micros();
                    record.push(stats);
                    solution = found;
                }
                prototype::RECORDS.lock().unwrap().push(record);
                solution
            };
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
        self.search_solution_with(SearchOptions::IN_USE).0
    }

    /// PROTOTYPE: the search of one pass as `options` say, with what it did.
    pub fn search_solution_with(
        &self,
        options: SearchOptions,
    ) -> (Vec<(TrainID, Vec<LegIndex>)>, SearchStats) {
        if !options.escalate {
            return self.search_once(options);
        }
        let mut cost_states = 0;
        let mut expanded = 0;
        let mut result = None;
        for weight in ESCALATION {
            let (solution, mut stats) = self.search_once(SearchOptions {
                estimate_weight_percent: weight,
                ..options
            });
            cost_states += stats.cost_states;
            expanded += stats.expanded;
            stats.cost_states = cost_states;
            stats.expanded = expanded;
            let capped = stats.cost_capped;
            result = Some((solution, stats));
            if !capped {
                break;
            }
        }
        result.expect("there is a weight")
    }

    fn search_once(&self, options: SearchOptions) -> (Vec<(TrainID, Vec<LegIndex>)>, SearchStats) {
        let mut stats = SearchStats {
            weight: options.estimate_weight_percent,
            ..SearchStats::default()
        };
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
        stats.moving = moving;
        if moving == 0 {
            return (Vec::new(), stats);
        }
        first_state.least_running_cost = (0..trains.len())
            .filter(|&t| search.destinations[t].is_some())
            .map(|t| first_state.running_costs[t])
            .min()
            .unwrap_or(u32::MAX);
        first_state
            .release_costs
            .retain(|_, release_cost| *release_cost > first_state.least_running_cost);

        // PROTOTYPE: the arrivals to aim for.
        let mut goal = moving;
        let distances = search.remaining_distances();
        stats.matching = search.matching_bound(&distances, &first_state.positions);
        if options.goal_from_positions {
            let (target, guide) = if options.matching_bound {
                (stats.matching, Some(&distances[..]))
            } else {
                (moving, None)
            };
            let (most, seen, capped) = search.most_arrivals(
                &first_state.positions,
                target,
                options.position_state_cap,
                guide,
            );
            stats.position_states = seen;
            stats.position_capped = capped;
            // Cut short, the search aims for what the matching allows.
            goal = if capped { target } else { most };
            if goal == 0 {
                return (Vec::new(), stats);
            }
        }
        stats.goal = goal;
        let remaining = options.ordered_by_remaining_distance.then_some(distances);
        // A state's place in the queue: its cost plus the estimate of what
        // is left, the costlier first among equals. `None`: the goal cannot
        // be reached from it.
        let priority = |search: &Search, state: &SearchState| {
            let estimate = match &remaining {
                None => 0,
                Some(remaining) => search.remaining_estimate(
                    remaining,
                    &state.positions,
                    goal - state.arrived_count,
                )?,
            };
            let weighted = estimate * options.estimate_weight_percent / 100;
            Some((state.cost() + weighted, Reverse(state.cost())))
        };

        // Cheapest first, so the first state taken in which as many trains
        // have arrived as the goal says is the cheapest there is. Failing
        // that, the state in which the most have, the cheapest of those.
        let mut search_states = vec![first_state];
        let mut pareto_fronts: BTreeMap<Vec<LogicalBlockID>, Vec<usize>> = BTreeMap::new();
        pareto_fronts.insert(search_states[0].positions.clone(), vec![0]);
        let mut queue = BinaryHeap::new();
        if let Some(first_priority) = priority(&search, &search_states[0]) {
            stats.first_cost = search_states[0].cost();
            stats.first_estimate = first_priority.0;
            queue.push(Reverse((first_priority, 0)));
        }
        let mut best_index = 0;
        stats.exhausted = true;
        while let Some(Reverse((_, index))) = queue.pop() {
            if search_states[index].superseded {
                continue;
            }
            if search_states[index].arrived_count == goal {
                best_index = index;
                stats.exhausted = false;
                break;
            }
            if search_states.len() > options.cost_state_cap {
                stats.cost_capped = true;
                stats.exhausted = false;
                break;
            }
            stats.expanded += 1;
            let expanded = search.successor_states(index, &search_states[index]);
            for search_state in expanded {
                let Some(state_priority) = priority(&search, &search_state) else {
                    continue;
                };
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
                queue.push(Reverse((state_priority, added)));
                search_states.push(search_state);
            }
        }
        stats.cost_states = search_states.len();
        stats.distinct_positions = pareto_fronts.len();
        stats.widest_front = pareto_fronts.values().map(Vec::len).max().unwrap_or(0);
        stats.arrived = search_states[best_index].arrived_count;
        stats.cost = search_states[best_index].cost();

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
        stats.moves = solution.len();
        (solution, stats)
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
