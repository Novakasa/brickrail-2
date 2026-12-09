//! The planner: picks the next leg from a plan, acquires its footprint and
//! commits it to the leg queue. Owns the lock table through the events it
//! emits. See "Locking" and "Plans" in `docs/design/train-simulation.md`.

use std::collections::BTreeSet;

use super::event::StateEvent;
use super::state::Plan;
use super::{Output, Simulation, TrainState};
use crate::driver::{DriverInstruction, DriverLeg};
use crate::layout::destination::Destination;
use crate::leg_graph::LegIndex;
use crate::leg_progress::Milestone;
use crate::primitives::{
    DestinationID, LogicalBlockID, SwitchID, TrackConnectionID, TrackID, TrainID,
};
use crate::route::RouteLeg;
use crate::time::Time;

/// The milestone of its front leg at which a train gets its next leg
/// committed: late enough that the footprint ahead is held only for the tail
/// of the current leg, early enough that the driver has the next leg before
/// it would slow for a stop at the Entering marker.
pub const COMMIT_AT: Milestone = Milestone::Approaching;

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
            .distances_to(|b| destination.matches(b))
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

    /// Runs the planner for every train, in train order, until no train can
    /// commit another leg. A release by one train may unblock another, so
    /// the pass repeats until it is quiet.
    pub(super) fn advance_all(&mut self, now: Time, out: &mut Output) {
        let trains: Vec<TrainID> = self.state.trains.keys().copied().collect();
        loop {
            let mut committed = false;
            for &train in &trains {
                committed |= self.advance_train(train, now, out);
            }
            if !committed {
                break;
            }
        }
    }

    /// Commits legs for one train while it is ready for the next leg, its
    /// plan has one, and that leg's footprint can be acquired. Returns
    /// whether anything was committed.
    ///
    /// The plan's subgraph is the leg graph with each logical block's
    /// remaining cost to the destination; the planner commits any leg that
    /// strictly reduces the remaining cost, cheapest first, so alternatives
    /// around a held leg are taken without discarding the plan. The leg graph
    /// is fixed while control runs, so the subgraph is recomputed from the
    /// destination here rather than held.
    fn advance_train(&mut self, train: TrainID, now: Time, out: &mut Output) -> bool {
        let mut committed = false;
        while let Some(state) = self.state.train(train) {
            if !state.ready_for_next_leg(COMMIT_AT) {
                break;
            }
            let root = state.plan_root();
            let Some(plan) = self.state.plans.get(&train) else {
                break;
            };
            if plan.destination.matches(root) {
                break;
            }
            let remaining_cost = self.leg_graph.distances_to(|b| plan.destination.matches(b));
            let Some(&root_cost) = remaining_cost.get(&root) else {
                break;
            };

            let mut candidates: Vec<(u32, LegIndex)> = self
                .leg_graph
                .outgoing(root)
                .iter()
                .filter_map(|&index| {
                    let leg = self.leg_graph.leg(index);
                    let target_cost = *remaining_cost.get(&leg.target_logical_block_id())?;
                    (target_cost < root_cost).then_some((target_cost + leg.cost, index))
                })
                .collect();
            candidates.sort();

            let Some(index) = candidates
                .into_iter()
                .map(|(_, index)| index)
                .find(|&index| {
                    self.footprint_is_free(train, &self.leg_graph.leg(index).footprint())
                })
            else {
                break;
            };

            let leg = self.leg_graph.leg(index).clone();
            self.acquire(train, &leg.footprint(), out);
            self.set_switches_along(&leg, out);
            self.emit(
                out,
                StateEvent::AppendLegs {
                    train,
                    legs: vec![leg.clone()],
                },
            );
            out.instructions.push(DriverInstruction::AppendLeg {
                train,
                leg: DriverLeg::from_route_leg(&leg),
            });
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

    /// Whether every track of `footprint` is free or already held by `train`.
    pub(super) fn footprint_is_free(&self, train: TrainID, footprint: &BTreeSet<TrackID>) -> bool {
        footprint
            .iter()
            .all(|track| self.state.locks.get(track).is_none_or(|&h| h == train))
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
