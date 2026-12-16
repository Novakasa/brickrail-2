//! The planner: searches for a way to bring every train to its destination
//! together and commits the legs that way begins with. Owns the lock table
//! through the events it emits. See `docs/design/planner.md`, and "Locking"
//! and "Plans" in `docs/design/train-simulation.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use super::event::StateEvent;
use super::state::Plan;
use super::{Output, Simulation, TrainState};
use crate::driver::{DriverInstruction, DriverLeg};
use crate::layout::destination::Destination;
use crate::leg_graph::LegIndex;
use crate::leg_progress::Milestone;
use crate::primitives::{
    BlockID, DestinationID, LogicalBlockID, SwitchID, TrackConnectionID, TrackID, TrainID,
};
use crate::route::RouteLeg;
use crate::time::Time;

/// The milestone of its front leg at which a train gets its next leg
/// committed: late enough that the footprint ahead is held only for the tail
/// of the current leg, early enough that the driver has the next leg before
/// it would slow for a stop at the Entering marker.
pub const COMMIT_AT: Milestone = Milestone::Approaching;

/// The penalty of a reversal leg: what a train would rather drive, in
/// tracks, than turn around. Charged on top of the leg's travel cost.
pub const REVERSAL_PENALTY: u32 = 9;

/// A leg's travel cost: how long a train takes to drive it. The same for
/// every train while a train's definition says nothing of its speed.
fn travel_cost(leg: &RouteLeg) -> u32 {
    leg.cost
}

/// A leg's penalty: the charge for what a train would rather not do.
fn penalty(leg: &RouteLeg) -> u32 {
    if leg.is_reversal() {
        REVERSAL_PENALTY
    } else {
        0
    }
}

/// A move as the search sees it.
struct Move {
    legs: Vec<LegIndex>,
    /// The logical block the move ends in.
    end: LogicalBlockID,
    /// Each leg's footprint, with the travel cost of the move up to that
    /// leg's end.
    footprints: Vec<(BTreeSet<TrackID>, u32)>,
    travel: u32,
    penalty: u32,
    /// The tracks another train must not hold for the move to be driven:
    /// those of its footprints, and those fouled by a track it acquires.
    /// The section the move starts from is held already and acquires
    /// nothing.
    clear: BTreeSet<TrackID>,
    /// The blocks whose section has a track of `clear`.
    blocks: BTreeSet<BlockID>,
}

/// A search state, with the move that led to it. Trains are numbered in id
/// order.
struct Node {
    positions: Vec<LogicalBlockID>,
    running: Vec<u32>,
    /// The latest release cost of a leg driven over each track. An entry at
    /// or below `floor` is left out: it can hold no move up.
    release: BTreeMap<TrackID, u32>,
    /// The least running cost of a train that may still move.
    floor: u32,
    penalties: u32,
    /// How many moving trains have arrived.
    arrived: usize,
    /// The state this one was reached from, the train that moved and which
    /// of the moves out of its block it took.
    via: Option<(usize, usize, usize)>,
    /// Another state with the same positions is no costlier.
    dropped: bool,
}

impl Node {
    fn cost(&self) -> u32 {
        self.running.iter().sum::<u32>() + self.penalties
    }

    /// Whether this state is no costlier than `other`, which has the same
    /// positions, in any running cost, any release cost or the penalties.
    fn no_costlier_than(&self, other: &Node) -> bool {
        self.penalties <= other.penalties
            && self.running.iter().zip(&other.running).all(|(a, b)| a <= b)
            && self.release.iter().all(|(track, &at)| {
                at <= other
                    .release
                    .get(track)
                    .copied()
                    .unwrap_or(0)
                    .max(other.floor)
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
    block_of: BTreeMap<TrackID, BlockID>,
    moves: BTreeMap<LogicalBlockID, Vec<Move>>,
}

impl<'a> Search<'a> {
    fn arrived(&self, train: usize, block: LogicalBlockID) -> bool {
        self.destinations[train]
            .is_some_and(|destination| self.simulation.layout.satisfies(destination, block))
    }

    /// Looks up the moves out of `from`, so that `self.moves` has them.
    fn find_moves(&mut self, from: LogicalBlockID) {
        if self.moves.contains_key(&from) {
            return;
        }
        let graph = &self.simulation.leg_graph;
        let moves = graph
            .moves(from)
            .into_iter()
            .map(|legs| {
                let mut travel = 0;
                let mut charged = 0;
                let mut footprints = Vec::new();
                for &index in &legs {
                    let leg = graph.leg(index);
                    travel += travel_cost(leg);
                    charged += penalty(leg);
                    footprints.push((leg.footprint(), travel));
                }
                let held: BTreeSet<TrackID> = graph
                    .leg(legs[0])
                    .start_block
                    .section
                    .iter()
                    .map(|d| d.track)
                    .collect();
                let mut clear: BTreeSet<TrackID> = footprints
                    .iter()
                    .flat_map(|(footprint, _)| footprint)
                    .copied()
                    .collect();
                let fouled = self.simulation.fouling.of_all(clear.difference(&held));
                clear.extend(fouled);
                let blocks = clear
                    .iter()
                    .filter_map(|t| self.block_of.get(t))
                    .copied()
                    .collect();
                Move {
                    end: graph.leg(legs[legs.len() - 1]).target_logical_block_id(),
                    legs,
                    footprints,
                    travel,
                    penalty: charged,
                    clear,
                    blocks,
                }
            })
            .collect();
        self.moves.insert(from, moves);
    }

    /// Whether `train` can reach its destination from `root` by moves that
    /// touch no block in `held`.
    fn reaches(&mut self, train: usize, root: LogicalBlockID, held: &BTreeSet<BlockID>) -> bool {
        let mut seen = BTreeSet::from([root]);
        let mut open = vec![root];
        while let Some(at) = open.pop() {
            if self.arrived(train, at) {
                return true;
            }
            self.find_moves(at);
            for mv in &self.moves[&at] {
                if mv.blocks.is_disjoint(held) && seen.insert(mv.end) {
                    open.push(mv.end);
                }
            }
        }
        false
    }

    /// The states one move away from `node`, which is state `index`.
    fn expand(&mut self, index: usize, node: &Node) -> Vec<Node> {
        let holders: BTreeMap<BlockID, usize> = node
            .positions
            .iter()
            .enumerate()
            .map(|(train, at)| (at.block, train))
            .collect();
        let mut next = Vec::new();
        for train in 0..node.positions.len() {
            let from = node.positions[train];
            if self.destinations[train].is_none() || self.arrived(train, from) {
                continue;
            }
            self.find_moves(from);
            for (which, mv) in self.moves[&from].iter().enumerate() {
                let free = mv
                    .blocks
                    .iter()
                    .all(|block| holders.get(block).is_none_or(|&holder| holder == train));
                if !free {
                    continue;
                }
                let begin = mv
                    .clear
                    .iter()
                    .filter_map(|track| node.release.get(track))
                    .fold(node.running[train], |begin, &at| begin.max(at));
                let mut positions = node.positions.clone();
                positions[train] = mv.end;
                let mut running = node.running.clone();
                running[train] = begin + mv.travel;
                let mut release = node.release.clone();
                for (footprint, at) in &mv.footprints {
                    for &track in footprint {
                        let released = release.entry(track).or_insert(0);
                        *released = (*released).max(begin + at);
                    }
                }
                let floor = (0..positions.len())
                    .filter(|&t| self.destinations[t].is_some() && !self.arrived(t, positions[t]))
                    .map(|t| running[t])
                    .min()
                    .unwrap_or(u32::MAX);
                release.retain(|_, at| *at > floor);
                next.push(Node {
                    arrived: node.arrived + usize::from(self.arrived(train, mv.end)),
                    positions,
                    running,
                    release,
                    floor,
                    penalties: node.penalties + mv.penalty,
                    via: Some((index, train, which)),
                    dropped: false,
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
        source: Option<DestinationID>,
    ) -> Option<Plan> {
        self.leg_graph
            .distances_to(|b| self.layout.satisfies(&destination, b))
            .contains_key(&root)
            .then_some(Plan {
                destination,
                source,
            })
    }

    /// Sets or clears a train's plan, emitting the change if it is one.
    pub(super) fn set_plan(&mut self, train: TrainID, plan: Option<Plan>, out: &mut Output) {
        if self.state.plans.get(&train) != plan.as_ref() {
            self.emit(out, StateEvent::SetPlan { train, plan });
        }
    }

    /// Runs passes until one commits nothing. A commit changes what the next
    /// pass starts from: a train on a short leg is ready for its next leg as
    /// soon as it has this one.
    pub(super) fn advance_all(&mut self, now: Time, out: &mut Output) {
        while self.can_commit() {
            let solution = self.solve();
            if !self.commit(&solution, now, out) {
                break;
            }
        }
    }

    /// Whether a pass could commit anything: some train with somewhere to
    /// go is ready for its next leg.
    fn can_commit(&self) -> bool {
        self.state.plans.iter().any(|(train, plan)| {
            self.state.train(*train).is_some_and(|state| {
                state.ready_for_next_leg(COMMIT_AT)
                    && !self.layout.satisfies(&plan.destination, state.plan_root())
            })
        })
    }

    /// The search of one pass: the solution, each move as its train and its
    /// legs, in order. Empty when the pass serves no train.
    fn solve(&self) -> Vec<(TrainID, Vec<LegIndex>)> {
        let trains: Vec<TrainID> = self.state.trains.keys().copied().collect();
        let mut search = Search {
            simulation: self,
            destinations: vec![None; trains.len()],
            block_of: self
                .layout
                .blocks
                .iter()
                .flat_map(|(&block, data)| data.section.iter().map(move |d| (d.track, block)))
                .collect(),
            moves: BTreeMap::new(),
        };

        // The first state: every train at its plan root, its queue driven.
        let mut first = Node {
            positions: Vec::new(),
            running: Vec::new(),
            release: BTreeMap::new(),
            floor: 0,
            penalties: 0,
            arrived: 0,
            via: None,
            dropped: false,
        };
        for state in self.state.trains.values() {
            let mut running = 0;
            for leg in state.legs() {
                running += travel_cost(leg);
                for track in leg.footprint() {
                    first.release.insert(track, running);
                }
            }
            first.positions.push(state.plan_root());
            first.running.push(running);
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
                .filter(|destination| !self.layout.satisfies(destination, first.positions[index]));
        }
        loop {
            let mut stood = false;
            for index in 0..trains.len() {
                if search.destinations[index].is_none() {
                    continue;
                }
                let held: BTreeSet<BlockID> = (0..trains.len())
                    .filter(|&other| search.destinations[other].is_none())
                    .map(|other| first.positions[other].block)
                    .collect();
                if !search.reaches(index, first.positions[index], &held) {
                    search.destinations[index] = None;
                    stood = true;
                }
            }
            if !stood {
                break;
            }
        }
        let moving = search.destinations.iter().flatten().count();
        if moving == 0 {
            return Vec::new();
        }
        first.floor = (0..trains.len())
            .filter(|&t| search.destinations[t].is_some())
            .map(|t| first.running[t])
            .min()
            .unwrap_or(u32::MAX);
        first.release.retain(|_, at| *at > first.floor);

        // Cheapest first, so the first state taken in which every moving
        // train has arrived is the cheapest there is. Failing that, the
        // state in which the most have, the cheapest of those.
        let mut nodes = vec![first];
        let mut fronts: BTreeMap<Vec<LogicalBlockID>, Vec<usize>> = BTreeMap::new();
        fronts.insert(nodes[0].positions.clone(), vec![0]);
        let mut queue = BinaryHeap::from([Reverse((nodes[0].cost(), 0))]);
        let mut best = 0;
        while let Some(Reverse((_, index))) = queue.pop() {
            if nodes[index].dropped {
                continue;
            }
            if nodes[index].arrived == moving {
                best = index;
                break;
            }
            let expanded = search.expand(index, &nodes[index]);
            for node in expanded {
                let front = fronts.entry(node.positions.clone()).or_default();
                if front
                    .iter()
                    .any(|&kept| nodes[kept].no_costlier_than(&node))
                {
                    continue;
                }
                front.retain(|&kept| {
                    let beaten = node.no_costlier_than(&nodes[kept]);
                    nodes[kept].dropped |= beaten;
                    !beaten
                });
                let added = nodes.len();
                front.push(added);
                let better = (Reverse(node.arrived), node.cost())
                    < (Reverse(nodes[best].arrived), nodes[best].cost());
                if better {
                    best = added;
                }
                queue.push(Reverse((node.cost(), added)));
                nodes.push(node);
            }
        }

        let mut solution = Vec::new();
        let mut at = best;
        while let Some((parent, train, which)) = nodes[at].via {
            let from = nodes[parent].positions[train];
            solution.push((trains[train], search.moves[&from][which].legs.clone()));
            at = parent;
        }
        solution.reverse();
        solution
    }

    /// Commits from a solution: each train's first move, when the train is
    /// ready for its next leg and no earlier move that conflicts with it is
    /// still to be driven. The legs of a move are committed together, so a
    /// queue never ends where the train must not wait. Returns whether
    /// anything was committed.
    fn commit(
        &mut self,
        solution: &[(TrainID, Vec<LegIndex>)],
        now: Time,
        out: &mut Output,
    ) -> bool {
        let mut committed = false;
        // The tracks of the moves gone through and left for a later pass,
        // with those they foul.
        let mut waiting: BTreeSet<TrackID> = BTreeSet::new();
        let mut moved: BTreeSet<TrainID> = BTreeSet::new();
        for (train, indices) in solution {
            let train = *train;
            let legs: Vec<RouteLeg> = indices
                .iter()
                .map(|&index| self.leg_graph.leg(index).clone())
                .collect();
            let footprint: BTreeSet<TrackID> = legs.iter().flat_map(RouteLeg::footprint).collect();
            let ready = moved.insert(train)
                && self
                    .state
                    .train(train)
                    .is_some_and(|state| state.ready_for_next_leg(COMMIT_AT))
                && footprint.is_disjoint(&waiting)
                && self.footprint_is_free(train, &footprint);
            if !ready {
                waiting.extend(self.fouling.of_all(&footprint));
                waiting.extend(footprint);
                continue;
            }
            self.acquire(train, &footprint, out);
            for leg in &legs {
                self.set_switches_along(leg, out);
                out.instructions.push(DriverInstruction::AppendLeg {
                    train,
                    leg: DriverLeg::from_route_leg(leg),
                });
            }
            self.emit(out, StateEvent::AppendLegs { train, legs });
            committed = true;
            self.settle(train, now, out);
        }
        committed
    }

    /// Sets every switch a leg comes to from its branching side to the
    /// branch the leg takes. One it comes to by a branch is left as it is:
    /// a switch is sprung, and a train passes it that way however it is
    /// set. The leg's footprint is held, so the switches stay as set.
    fn set_switches_along(&mut self, leg: &RouteLeg, out: &mut Output) {
        for pair in leg.path().windows(2) {
            // The track end the train leaves by is the one that branches.
            let switch = SwitchID(pair[0]);
            let position = TrackConnectionID::new(pair[0], pair[1].opposite());
            if self.layout.switches.contains_key(&switch)
                && self.switch_position(switch) != Some(position)
            {
                self.emit(out, StateEvent::SetSwitch { switch, position });
            }
        }
    }

    /// Whether `train` can hold all of `footprint`: every track of it is
    /// held by `train` already, or is free with no other train holding a
    /// track that fouls it.
    pub(super) fn footprint_is_free(&self, train: TrainID, footprint: &BTreeSet<TrackID>) -> bool {
        let other = |track: &TrackID| self.state.locks.get(track).is_some_and(|&h| h != train);
        footprint.iter().all(|&track| {
            self.state.locks.get(&track) == Some(&train)
                || !(other(&track) || self.fouling.of(track).any(|fouled| other(&fouled)))
        })
    }

    /// Acquires every track of `footprint` that `train` does not hold yet.
    pub(super) fn acquire(
        &mut self,
        train: TrainID,
        footprint: &BTreeSet<TrackID>,
        out: &mut Output,
    ) {
        for &track in footprint {
            if self.state.locks.get(&track) != Some(&train) {
                self.emit(out, StateEvent::LockAcquired { track, train });
            }
        }
    }

    /// Releases every track `train` holds that is neither in its position
    /// block's section nor in the footprint of a leg still in its queue.
    pub(super) fn release_unneeded(&mut self, train: TrainID, out: &mut Output) {
        let Some(state) = self.state.train(train) else {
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
        for leg in state.legs() {
            needed.extend(leg.footprint());
        }
        let release: Vec<TrackID> = self
            .state
            .holdings(train)
            .difference(&needed)
            .copied()
            .collect();
        for track in release {
            self.emit(out, StateEvent::LockReleased { track });
        }
    }
}
