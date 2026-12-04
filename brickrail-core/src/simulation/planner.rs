//! The planner: picks the next leg from a plan, acquires its footprint and
//! commits it to the leg queue. Owns the lock table through the events it
//! emits. See "Locking" and "Plans" in `docs/design/train-simulation.md`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::event::StateEvent;
use super::{Output, Simulation, TrainState};
use crate::driver::{DriverInstruction, DriverLeg};
use crate::leg_graph::LegIndex;
use crate::leg_progress::Milestone;
use crate::primitives::{BlockDirection, BlockID, Facing, LogicalBlockID, TrackID, TrainID};
use crate::time::Time;

/// The milestone of its front leg at which a train gets its next leg
/// committed: late enough that the footprint ahead is held only for the tail
/// of the current leg, early enough that the driver has the next leg before
/// it would slow for a stop at the Entering marker.
pub const COMMIT_AT: Milestone = Milestone::Approaching;

/// A target a train wants to reach: any of a set of blocks, optionally
/// constrained by direction and facing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destination {
    pub blocks: BTreeSet<BlockID>,
    pub direction: Option<BlockDirection>,
    pub facing: Option<Facing>,
}

impl Destination {
    pub fn block(block: BlockID) -> Self {
        Destination {
            blocks: BTreeSet::from([block]),
            direction: None,
            facing: None,
        }
    }

    pub fn logical_block(block: LogicalBlockID) -> Self {
        Destination {
            blocks: BTreeSet::from([block.block]),
            direction: Some(block.direction),
            facing: Some(block.facing),
        }
    }

    pub fn matches(&self, block: LogicalBlockID) -> bool {
        self.blocks.contains(&block.block)
            && self.direction.is_none_or(|d| d == block.direction)
            && self.facing.is_none_or(|f| f == block.facing)
    }
}

/// A plan: the subgraph of the leg graph from which every path leads to the
/// destination, held as each logical block's remaining cost. The planner
/// commits any leg that strictly reduces the remaining cost, cheapest first,
/// so alternatives around a held leg are taken without discarding the plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub destination: Destination,
    pub remaining_cost: BTreeMap<LogicalBlockID, u32>,
}

impl Simulation {
    /// Builds a plan from `root` to `destination`, or `None` when the
    /// destination is unreachable from there.
    pub(super) fn build_plan(
        &self,
        root: LogicalBlockID,
        destination: Destination,
    ) -> Option<Plan> {
        let remaining_cost = self.leg_graph.distances_to(|b| destination.matches(b));
        remaining_cost.contains_key(&root).then_some(Plan {
            destination,
            remaining_cost,
        })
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
    fn advance_train(&mut self, train: TrainID, now: Time, out: &mut Output) -> bool {
        let mut committed = false;
        while let Some(state) = self.state.train(train) {
            let Some(root) = state.plan_root() else { break };
            if !state.ready_for_next_leg(COMMIT_AT) {
                break;
            }
            let Some(plan) = self.plans.get(&train) else {
                break;
            };
            if plan.destination.matches(root) {
                break;
            }
            let Some(&root_cost) = plan.remaining_cost.get(&root) else {
                break;
            };

            let mut candidates: Vec<(u32, LegIndex)> = self
                .leg_graph
                .outgoing(root)
                .iter()
                .filter_map(|&index| {
                    let leg = self.leg_graph.leg(index);
                    let target_cost = *plan.remaining_cost.get(&leg.target_logical_block_id())?;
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
