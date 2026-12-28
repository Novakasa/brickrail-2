//! Interaction state: the selection, hover, the gesture under way and the
//! request that stands, as one value. It changes only by the inputs it is
//! handed, and gives back what the UI is to carry out. What the canvas
//! shows of it, the highlights, the handles, the overlay and the preview of an
//! edit, is derived from it. See `docs/design/interaction.md`.

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::editing::{self, LayoutCommand};
use crate::geometry::{
    self, GestureEnd, LayoutView, Point, SlotID, StrokeGuides, slots_crossed, stroke_guides,
};
use crate::interaction::actions::{Action, Context, Offer};
use crate::interaction::link::{Heading, Link, link_of, sets_out};
use crate::interaction::request::{Pick, Place, Request, TrainHandle, go_home, train_drag};
use crate::interaction::step::{Effect, Step, Then};
use crate::interaction::world::{Given, Refusal, World};
use crate::interaction::{
    Handle, HandleDifference, HandleShape, OrientedHandle, Selection, SelectionContext,
    StrokeStart, Subject,
};
use crate::layout::Layout;
use crate::primitives::{TrackID, TrainID};

/// How far the rim of a candidate reaches beyond its shape: a press on the
/// rim chooses the candidate as one on its shape does, whatever the
/// pointer's own reach.
pub const CANDIDATE_RIM: f32 = 0.03;

/// Where the pointer is, in layout coordinates, and how far off a handle it
/// still reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Pointer {
    pub point: Point,
    pub tolerance: f32,
    #[serde(default)]
    pub layer: i32,
}

impl Pointer {
    fn at(&self) -> Vec2 {
        Vec2::from(self.point)
    }
}

/// Something that reaches the interaction from outside. The pointer comes
/// as gestures the UI has recognised: it tells a tap from a drag.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "InteractionInput"))]
pub enum Input {
    /// The pointer moves with no press going on, or has left the canvas for
    /// `None`.
    Hover(Option<Pointer>),
    /// A press let go where it went down.
    Tap(Pointer),
    /// A press has moved off where it went down, which is where this is.
    DragBegin(Pointer),
    DragMove(Pointer),
    DragEnd,
    /// The press going on is taken back.
    Cancel,
    /// The nearest thing is taken back: the gesture under way, else the
    /// request that stands, else the selection.
    Back,
    /// A control for an action is pressed.
    Run(Action),
    /// A control for an action is pointed at, or no longer for `None`.
    PointAtAction(Option<Action>),
    /// A panel handle is pointed at: the subjects it stands for.
    PointAt(Vec<Subject>),
    /// A panel control that stands for a layout command is pointed at, or
    /// no longer for `None`.
    Preview(Option<LayoutCommand>),
    Select(Option<Selection>),
    /// A field asks for a choice on the canvas.
    Ask(Pick),
    /// The request that stands is ended; the selection is as it was.
    EndRequest,
    /// A layout command the interaction gave was applied and created these
    /// subjects.
    Applied {
        created: Vec<Subject>,
        then: Then,
    },
    /// The layout or control state changed.
    Changed,
    /// Another layout was opened: everything that names a part of the old
    /// one is forgotten.
    Reset,
}

/// The role a subject is drawn in: every handle of it shows the role.
/// Engaged is what the gesture under way works with, and added what the
/// preview of an edit adds to the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Role {
    Selected,
    Hovered,
    Candidate,
    Engaged,
    Added,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Highlight {
    pub subject: Subject,
    pub role: Role,
}

fn marked(subject: Subject, role: Role) -> Highlight {
    Highlight { subject, role }
}

/// Feedback of a gesture or a request that stands for no subject.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Overlay {
    /// The ways on from where a stroke is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guides: Option<StrokeGuides>,
    /// The box of a box selection.
    #[serde(default, rename = "box", skip_serializing_if = "Option::is_none")]
    pub span: Option<[Point; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
}

/// What the pointer is doing or is at, for the UI to say in words: the one
/// thing nearest to hand, as `Back` takes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Hint {
    /// A request stands, to be answered by a press.
    Request(Request),
    /// A drag carries a train, and answers the request as it is let go.
    Carry(Pick),
    /// A drag lays track.
    Stroke,
    /// A drag selects tracks.
    Select,
    /// A control for the action is pointed at.
    Action(Action),
    /// A panel handle is pointed at: the subjects it stands for.
    Subjects(Vec<Subject>),
    /// The canvas handle a press would act on.
    Handle(Handle),
}

/// What the UI shows of the interaction, derived from its state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Shown {
    /// The selection, or `None` once the layout has nothing of what it
    /// names.
    pub selection: Option<Selection>,
    pub context: Option<SelectionContext>,
    /// Every subject to mark on the canvas, with the role to mark it in.
    pub highlights: Vec<Highlight>,
    /// What the preview of an edit removes, to mark where it was.
    pub removed: Vec<HandleShape>,
    pub overlay: Overlay,
    /// The canvas handles that are not among the view's and carry a role:
    /// the grip of the selected track, and the slots selected and pointed
    /// at. Every other slot is among [`Interaction::slot_handles`].
    pub handles: Vec<OrientedHandle>,
    /// The request that stands.
    pub request: Option<Request>,
    /// Why the edit pointed at cannot be previewed.
    pub refusal: Option<Refusal>,
    pub hint: Option<Hint>,
}

/// The layout as an edit pointed at or under way would leave it.
#[derive(Clone, Debug)]
struct Preview {
    command: LayoutCommand,
    /// The track end the edit may still go on from: it shows no dead end.
    open: Option<(TrackID, SlotID)>,
    /// The layout after the command, with what it adds and removes; `None`
    /// for a command that is refused.
    after: Option<(Layout, HandleDifference)>,
    refusal: Option<Refusal>,
}

/// Lays track. The pointer picks every slot whose cell side it crosses, and
/// every two picks in one cell lay a track. Nothing is selected while it
/// lasts, and the last track it laid is selected after it.
#[derive(Clone, Debug)]
struct StrokeDrag {
    start: StrokeStart,
    crossed: Vec<SlotID>,
    end: GestureEnd,
    at: Vec2,
    layer: i32,
    /// The existing track a release here would run into, if any.
    joined: Option<TrackID>,
    /// The last track of the stroke so far, which it goes on from.
    head: Option<TrackID>,
    /// Whether the stroke lays a track that was not there before.
    laid: bool,
    /// The selection as it was.
    before: Option<Selection>,
}

/// Carries a train, and answers the pick request of dragging it as it is
/// let go: on a candidate that candidate is chosen, anywhere else nothing.
#[derive(Clone, Debug)]
struct Carry {
    train: TrainID,
    by: TrainHandle,
    pick: Pick,
    /// Where the train sets out from, as it was when the drag began.
    from: Option<Heading>,
    candidates: Vec<Handle>,
    /// The candidate a release would choose.
    over: Option<Handle>,
    start: Vec2,
    at: Vec2,
}

/// Selects a set of tracks: the section from the track the drag began on to
/// the one under the pointer, or with no track to begin on every track
/// inside the box the drag spans.
#[derive(Clone, Debug)]
struct SelectDrag {
    before: Option<Selection>,
    start: Vec2,
    at: Vec2,
    from: Option<TrackID>,
}

/// A drag under way.
#[derive(Clone, Debug)]
enum Gesture {
    Stroke(StrokeDrag),
    Carry(Carry),
    Select(SelectDrag),
}

/// The request that stands, with how far its answer has come.
#[derive(Clone, Debug)]
enum Standing {
    Pick {
        pick: Pick,
        /// The handles with which its step can be had.
        candidates: Vec<Handle>,
        /// Where the pointer is, while it is over the canvas.
        at: Option<Vec2>,
        /// The candidate a press would choose.
        hovered: Option<Handle>,
        /// What a press going on went down on.
        pressed: Option<Option<Handle>>,
        /// Where the train the request moves sets out from, as it began.
        from: Option<Heading>,
    },
    Place {
        place: Place,
        /// The hold the pointer carries what is moved by: the one nearest
        /// to where it first showed.
        anchor: Option<Vec2>,
        /// How many cells east and north it is carried.
        by: (i32, i32),
        pressed: bool,
        /// Whether the pointer has left the canvas, so that nothing is
        /// previewed.
        away: bool,
    },
}

/// The interaction state of one client.
#[derive(Clone, Debug, Default)]
pub struct Interaction {
    selection: Option<Selection>,
    /// The subjects a panel's control stands for, while it is pointed at.
    pointed_at: Vec<Subject>,
    /// The action a control stands for, while it is pointed at.
    pointed_action: Option<Action>,
    /// The top handle under the pointer, while nothing else goes on.
    hovered: Option<Handle>,
    gesture: Option<Gesture>,
    request: Option<Standing>,
    preview: Option<Preview>,
    /// Counts the changes of the preview: the layout to draw is the same
    /// for as long as this and the layout are.
    revision: u32,
}

/// The command that lays runs of tracks.
fn as_command(runs: &[Vec<TrackID>]) -> Option<LayoutCommand> {
    match runs {
        [] => None,
        [run] => Some(LayoutCommand::AddTracks(run.clone())),
        _ => Some(LayoutCommand::Batch(
            runs.iter().cloned().map(LayoutCommand::AddTracks).collect(),
        )),
    }
}

/// The first track in a pick stack, whatever lies above it.
fn track_in(stack: &[Handle]) -> Option<TrackID> {
    stack.iter().find_map(|handle| match handle {
        Handle::Track(track) => Some(*track),
        _ => None,
    })
}

/// The candidates of a pick: the handles of its kinds with which its step
/// can be had.
fn candidates(given: &Given, pick: Pick) -> Vec<Handle> {
    let world = &given.world;
    let fits = |handle: &Handle| {
        pick.kinds().contains(&handle.kind())
            && pick.next(given, *handle).is_some_and(|step| {
                let command = step.layout_command();
                command.is_none_or(|command| world.refusal(command).is_none())
            })
    };
    let handles = world.layout.control_handles(world.state);
    let handles = handles.into_iter().map(|one| one.handle);
    handles.filter(fits).collect()
}

/// The candidate a pointer is on, of `candidates` in handle order from the
/// bottom. A candidate is reached on its rim as well as on its shape, and
/// where several are reached the topmost kind is taken: a marker's rim lies
/// on the block the marker is in, and a press on it chooses the marker. Of
/// one kind it is the first in the pick stack.
fn candidate_over(world: &World, candidates: &[Handle], pointer: Pointer) -> Option<Handle> {
    let place = |handle: &Handle| candidates.iter().position(|other| other == handle);
    let reach = pointer.tolerance.max(CANDIDATE_RIM);
    let stack = world
        .layout
        .pick_in(world.state, &[], pointer.at(), pointer.layer, reach);
    let reached: Vec<Handle> = stack
        .into_iter()
        .filter(|handle| place(handle).is_some())
        .collect();
    let top = reached.iter().max_by_key(|handle| place(handle))?.kind();
    reached.into_iter().find(|handle| handle.kind() == top)
}

impl StrokeDrag {
    /// Where the stroke is and what it can do next.
    fn guides(&self) -> StrokeGuides {
        stroke_guides(self.at, self.layer, self.crossed.last().copied())
    }

    /// Works out the stroke so far: notes the track a release would run
    /// into, the track it goes on from and whether it lays any, and answers
    /// its command, as a release now would make it for `released`.
    fn work_out(&mut self, layout: &Layout, released: bool) -> Option<LayoutCommand> {
        let from = self.start.track();
        let whole = geometry::stroke(from, &self.crossed, &self.end);
        let nowhere = GestureEnd {
            track: None,
            ..self.end
        };
        let bare = geometry::stroke(from, &self.crossed, &nowhere);
        // The track under the pointer is one to run into only if a release
        // would change something: not when there is nothing to connect it
        // to, and not when it is connected already.
        let resolved = |runs: &[Vec<TrackID>]| {
            as_command(runs).map(|command| editing::resolve_command(layout, &command))
        };
        let joins = resolved(&whole.runs) != resolved(&bare.runs);
        self.joined = whole.joined.filter(|_| joins);
        self.head = bare.runs.last().and_then(|run| run.last()).copied();
        let stroke = if released { whole } else { bare };
        let new = |track: &TrackID| Some(*track) != stroke.continued;
        self.laid = stroke.runs.iter().flatten().any(new);
        as_command(&stroke.runs)
    }
}

impl Interaction {
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts the changes of the preview.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// The selection, or `None` once the layout has nothing of what it
    /// names.
    pub fn selection(&self, world: &World) -> Option<&Selection> {
        self.context(world).and(self.selection.as_ref())
    }

    /// What the selection means in the layout, or `None` with none.
    pub fn context(&self, world: &World) -> Option<SelectionContext> {
        let context = world.layout.selection_context(self.selection.as_ref()?);
        (!context.covered.is_empty()).then_some(context)
    }

    /// Whether track can be laid, and so the handles it is laid from are to
    /// be had: in edit mode, while no request stands.
    fn lays_track(&self, world: &World) -> bool {
        self.request.is_none() && !world.control
    }

    /// The grips of the selection.
    fn selection_grips(&self, world: &World) -> Vec<HandleShape> {
        let selection = self.selection(world).filter(|_| self.lays_track(world));
        selection.map_or_else(Vec::new, |selection| world.layout.grips(selection))
    }

    /// The handle of `slot`, while track can be laid.
    fn slot_handle(&self, world: &World, slot: SlotID) -> Option<HandleShape> {
        world
            .layout
            .slot_handle(slot)
            .filter(|_| self.lays_track(world))
    }

    /// The pick stack at the pointer, among it the handles track is laid
    /// from: the grip of the selection, and the slot nearest the pointer.
    /// Both are of the true layout, whatever is previewed: see
    /// [`Interaction::slot_handles`].
    fn pick(&self, world: &World, pointer: Pointer) -> Vec<Handle> {
        let Pointer {
            tolerance, layer, ..
        } = pointer;
        let mut grips = self.selection_grips(world);
        grips.extend(self.slot_handle(world, SlotID::nearest(pointer.at(), layer)));
        world
            .layout
            .pick_in(world.state, &grips, pointer.at(), layer, tolerance)
    }

    /// Where the slots that have a handle lie on `layer` in the box two
    /// corners span, for a renderer to show each, but for the slots a
    /// stroke's guides show in their stead. Each is its place, and the
    /// direction it lies along, across its cell side.
    ///
    /// These are the slots of the layout as it is drawn, with the preview
    /// of an edit, so that none shows on track the preview draws. Picking
    /// goes by the true layout, which is the one a press acts on. The two
    /// differ only while there is a preview, and no slot is picked then.
    pub fn slot_handles(&self, world: &World, a: Vec2, b: Vec2, layer: i32) -> Vec<[f32; 4]> {
        if !self.lays_track(world) {
            return Vec::new();
        }
        let layout = self.previewed().unwrap_or(world.layout);
        let guided: Vec<SlotID> = match &self.gesture {
            Some(Gesture::Stroke(drag)) => {
                let guides = drag.guides();
                let exits = guides.exits.iter().map(|exit| exit.slot);
                exits.chain(guides.entered.map(|by| by.slot)).collect()
            }
            _ => Vec::new(),
        };
        let free = layout.free_slots_in_box(a, b, layer);
        free.into_iter()
            .filter(|slot| !guided.contains(slot))
            .map(|slot| {
                let (at, along) = (slot.position(), slot.across());
                [at.x, at.y, along.x, along.y]
            })
            .collect()
    }

    /// The layout an edit pointed at or under way would leave, where it
    /// would leave one.
    fn previewed(&self) -> Option<&Layout> {
        let after = self.preview.as_ref()?.after.as_ref()?;
        Some(&after.0)
    }

    /// Shows the layout as `command` would leave it, or the true layout for
    /// `None` or a command that is refused.
    fn set_preview(
        &mut self,
        world: &World,
        command: Option<LayoutCommand>,
        open: Option<(TrackID, SlotID)>,
    ) {
        if command.is_none() && self.preview.is_none() {
            return;
        }
        self.revision = self.revision.wrapping_add(1);
        self.preview = command.map(|command| {
            let resolved = world.resolve(&command);
            let after = resolved.as_ref().ok().and_then(|changes| {
                let after = world.layout.preview(changes).ok()?;
                let difference = world.layout.handle_difference(&after);
                Some((after, difference))
            });
            Preview {
                command,
                open,
                after,
                refusal: resolved.err(),
            }
        });
    }

    /// Takes back the drag under way, or the press of a request.
    fn cancel(&mut self, world: &World) {
        match self.gesture.take() {
            Some(Gesture::Stroke(drag)) => {
                self.set_preview(world, None, None);
                self.selection = drag.before;
            }
            Some(Gesture::Carry(_)) => self.set_preview(world, None, None),
            Some(Gesture::Select(drag)) => self.selection = drag.before,
            None => {}
        }
        match &mut self.request {
            Some(Standing::Pick { pressed, .. }) => *pressed = None,
            Some(Standing::Place { pressed, .. }) => *pressed = false,
            None => {}
        }
    }

    fn end_request(&mut self, world: &World) {
        self.request = None;
        self.set_preview(world, None, None);
    }

    /// Starts a request: it takes the pointer until it is answered or ended.
    fn start(&mut self, given: &Given, request: Request) {
        let world = &given.world;
        self.cancel(world);
        self.hovered = None;
        self.set_preview(world, None, None);
        self.request = Some(match request {
            Request::Pick(pick) => Standing::Pick {
                pick,
                candidates: candidates(given, pick),
                at: None,
                hovered: None,
                pressed: None,
                from: pick
                    .carries()
                    .and_then(|(train, by)| sets_out(world, train, by)),
            },
            Request::Place(place) => Standing::Place {
                place,
                anchor: None,
                by: (0, 0),
                pressed: false,
                away: false,
            },
        });
    }

    /// Does what an action or an answer gives.
    fn perform(&mut self, given: &Given, step: Step, effects: &mut Vec<Effect>) {
        let world = &given.world;
        self.pointed_at.clear();
        match step {
            // The mode it is in already is no change to ask for.
            Step::Do(Effect::Mode { control }) if control == world.control => {}
            Step::Do(effect) => {
                self.set_preview(world, None, None);
                effects.push(effect);
            }
            Step::Select(selection) => self.selection = selection,
            Step::Ask(request) => self.start(given, request),
        }
    }

    /// A handle is chosen for the pick that stands, or none is.
    fn chosen(&mut self, given: &Given, handle: Option<Handle>, effects: &mut Vec<Effect>) {
        let world = &given.world;
        let Some(Standing::Pick { pick, .. }) = self.request.take() else {
            return;
        };
        self.set_preview(world, None, None);
        if let Some(step) = handle.and_then(|handle| pick.next(given, handle)) {
            self.perform(given, step, effects);
        }
    }

    /// The pointer of a place request carries what is moved to `point`.
    /// Answers whether that is somewhere else than before.
    fn carry(&mut self, point: Vec2) -> bool {
        let Some(Standing::Place {
            place, anchor, by, ..
        }) = &mut self.request
        else {
            return false;
        };
        let anchor = *anchor.get_or_insert_with(|| {
            let nearer = |a: &Vec2, b: &Vec2| a.distance(point).total_cmp(&b.distance(point));
            place.holds().into_iter().min_by(nearer).unwrap_or(point)
        });
        let cells = (point - anchor + 0.5).floor();
        let now = (cells.x as i32, cells.y as i32);
        let moved = now != *by;
        *by = now;
        moved
    }

    /// The step dropping what a place request moves would give, where it is
    /// carried somewhere.
    fn placing(&self) -> Option<Step> {
        match &self.request {
            Some(Standing::Place { place, by, .. }) if *by != (0, 0) => {
                Some(place.next(by.0, by.1))
            }
            _ => None,
        }
    }

    /// Previews what a place request moves where it is carried.
    fn show_placing(&mut self, world: &World) {
        let command = self.placing();
        let command = command.as_ref().and_then(Step::layout_command).cloned();
        self.set_preview(world, command, None);
    }

    /// A press on a place request is let go: what it moves is dropped where
    /// it is previewed. A press that has carried it nowhere ends the
    /// request, and one where the edit would be refused leaves it standing.
    fn place(&mut self, given: &Given, effects: &mut Vec<Effect>) {
        let world = &given.world;
        let Some(Standing::Place { pressed, .. }) = &mut self.request else {
            return;
        };
        if !std::mem::take(pressed) {
            return;
        }
        let Some(step) = self.placing() else {
            return self.end_request(world);
        };
        let refused = step
            .layout_command()
            .is_some_and(|command| world.refusal(command).is_some());
        if !refused {
            self.end_request(world);
            self.perform(given, step, effects);
        }
    }

    fn hover(&mut self, given: &Given, pointer: Option<Pointer>) {
        let world = &given.world;
        match &mut self.request {
            None => {
                self.hovered = pointer.and_then(|at| self.pick(world, at).first().copied());
            }
            Some(Standing::Pick {
                pick,
                candidates,
                at,
                hovered,
                ..
            }) => {
                *at = pointer.map(|pointer| pointer.at());
                let over = pointer.and_then(|pointer| candidate_over(world, candidates, pointer));
                if over == *hovered {
                    return;
                }
                *hovered = over;
                // With hover goes the preview of what choosing it gives.
                let step = over.and_then(|over| pick.next(given, over));
                let command = step.as_ref().and_then(Step::layout_command).cloned();
                self.set_preview(world, command, None);
            }
            Some(Standing::Place { away, .. }) => {
                // Off the canvas the layout shows as it is; back on it, as
                // carried.
                let Some(pointer) = pointer else {
                    *away = true;
                    return self.set_preview(world, None, None);
                };
                let back = std::mem::take(away);
                if self.carry(pointer.at()) || back {
                    self.show_placing(world);
                }
            }
        }
    }

    /// A tap on the canvas with no request standing: it goes to the top
    /// handle of the pick stack, which for most kinds selects its subject.
    /// A grip is for dragging: a tap on it is a tap on what lies under
    /// it. A tap on nothing clears the selection.
    fn tap(&mut self, given: &Given, pointer: Pointer, effects: &mut Vec<Effect>) {
        let world = &given.world;
        let stack = self.pick(world, pointer);
        self.hovered = stack.first().copied();
        for handle in stack {
            match handle {
                Handle::TrackGrip(_) | Handle::SlotGrip(_) => continue,
                // A train's home ring is a button: it sends the train home.
                // It selects nothing: the symbol is what selects a train.
                Handle::HomeRing(train) => {
                    if let Some(effect) = go_home(world, train) {
                        self.perform(given, Step::Do(effect), effects);
                    }
                }
                _ => self.selection = Some(Selection::Subject(handle.subject())),
            }
            return;
        }
        self.selection = None;
    }

    /// The gesture a drag begins that went down at `pointer`: what the kind
    /// of the top handle there gives for a drag, or else selecting tracks.
    fn begin(&mut self, given: &Given, pointer: Pointer) -> Gesture {
        let world = &given.world;
        let stack = self.pick(world, pointer);
        let at = pointer.at();
        let before = self.selection(world).cloned();
        let carry = |train: TrainID, by: TrainHandle| {
            let pick = train_drag(world, train, by)?;
            Some(Gesture::Carry(Carry {
                train,
                by,
                pick,
                from: sets_out(world, train, by),
                candidates: candidates(given, pick),
                over: None,
                start: at,
                at,
            }))
        };
        let own = match stack.first() {
            Some(Handle::Symbol(train)) => carry(*train, TrainHandle::Symbol),
            Some(Handle::HomeRing(train)) => carry(*train, TrainHandle::HomeRing),
            // Laying track is for edit mode.
            Some(handle) if !world.control => {
                handle.stroke_start().map(|start| {
                    // From a slot the stroke is in the cell the pointer went
                    // down in, whichever of the slot's two that is.
                    let end = match start {
                        StrokeStart::Track(track) => GestureEnd {
                            cell: track.cell,
                            track: Some(track),
                        },
                        StrokeStart::Slot(_) => world.layout.gesture_end(at, pointer.layer),
                    };
                    Gesture::Stroke(StrokeDrag {
                        crossed: start.crossed(),
                        end,
                        start,
                        at,
                        layer: pointer.layer,
                        joined: None,
                        head: None,
                        laid: false,
                        before: before.clone(),
                    })
                })
            }
            _ => None,
        };
        if let Some(Gesture::Stroke(_)) = own {
            self.selection = None;
        }
        own.unwrap_or_else(|| {
            Gesture::Select(SelectDrag {
                before,
                start: at,
                at,
                from: track_in(&stack),
            })
        })
    }

    fn drag(&mut self, given: &Given, pointer: Pointer) {
        let world = &given.world;
        let point = pointer.at();
        match self.gesture.take() {
            Some(Gesture::Stroke(mut drag)) => {
                drag.crossed
                    .extend(slots_crossed(drag.at, point, drag.layer));
                drag.at = point;
                // Tracks this stroke has laid count as under the pointer
                // too, so a stroke can run into itself.
                let shown = self.previewed().unwrap_or(world.layout);
                drag.end = shown.gesture_end(point, drag.layer);
                // The preview leaves out running into the track under the
                // pointer: that happens on release, and until then the
                // track is only marked.
                let command = drag.work_out(world.layout, false);
                // The stroke goes on from its last track, at the slot it
                // crossed last.
                let open = drag.head.zip(drag.crossed.last().copied());
                let same = match &self.preview {
                    Some(preview) => {
                        Some(&preview.command) == command.as_ref() && preview.open == open
                    }
                    None => command.is_none(),
                };
                if !same {
                    self.set_preview(world, command, open);
                }
                self.gesture = Some(Gesture::Stroke(drag));
            }
            Some(Gesture::Carry(mut carry)) => {
                carry.at = point;
                let over = candidate_over(world, &carry.candidates, pointer);
                if over != carry.over {
                    carry.over = over;
                    let step = over.and_then(|over| carry.pick.next(given, over));
                    let command = step.as_ref().and_then(Step::layout_command).cloned();
                    self.set_preview(world, command, None);
                }
                self.gesture = Some(Gesture::Carry(carry));
            }
            Some(Gesture::Select(mut drag)) => {
                drag.at = point;
                if let Some(from) = drag.from {
                    // Off the track the selection stays as it was.
                    let Pointer {
                        tolerance, layer, ..
                    } = pointer;
                    let stack = world
                        .layout
                        .pick_in(world.state, &[], point, layer, tolerance);
                    let section =
                        track_in(&stack).and_then(|to| world.layout.section_between(from, to));
                    if let Some(section) = section {
                        let tracks = section.into_iter().map(|at| at.track);
                        self.selection = Some(Selection::Tracks(tracks.collect()));
                    }
                } else {
                    let tracks = world.layout.tracks_in_box(drag.start, point, pointer.layer);
                    self.selection = (!tracks.is_empty()).then_some(Selection::Tracks(tracks));
                }
                self.gesture = Some(Gesture::Select(drag));
            }
            None => {}
        }
    }

    fn release(&mut self, given: &Given, effects: &mut Vec<Effect>) {
        let world = &given.world;
        match self.gesture.take() {
            Some(Gesture::Stroke(mut drag)) => {
                let command = drag.work_out(world.layout, true);
                self.set_preview(world, None, None);
                // One that lays nothing leaves the selection as it was.
                let Some(command) = command else {
                    self.selection = drag.before;
                    return;
                };
                let head = drag.head.map(Subject::Track).map(Selection::Subject);
                let step = Step::command(command, head.map(Then::Select));
                self.perform(given, step, effects);
            }
            Some(Gesture::Carry(carry)) => {
                self.set_preview(world, None, None);
                let step = carry.over.and_then(|over| carry.pick.next(given, over));
                if let Some(step) = step {
                    self.perform(given, step, effects);
                }
            }
            Some(Gesture::Select(_)) | None => {}
        }
    }

    /// The layout or control state changed: the candidates of a request or
    /// of a train carried are found again, and the preview is of the layout
    /// as it now is.
    fn changed(&mut self, given: &Given) {
        let world = &given.world;
        // The pick that stands or is carried, with the candidate pointed at
        // before and now.
        let pointed = match (&mut self.request, &mut self.gesture) {
            (
                Some(Standing::Pick {
                    pick,
                    candidates: held,
                    hovered,
                    pressed,
                    ..
                }),
                _,
            ) => {
                let before = *hovered;
                *held = candidates(given, *pick);
                *hovered = before.filter(|handle| held.contains(handle));
                if let Some(down) = pressed {
                    *down = down.filter(|handle| held.contains(handle));
                }
                Some((*pick, before, *hovered))
            }
            (None, Some(Gesture::Carry(carry))) => {
                let before = carry.over;
                carry.candidates = candidates(given, carry.pick);
                carry.over = before.filter(|handle| carry.candidates.contains(handle));
                Some((carry.pick, before, carry.over))
            }
            _ => None,
        };
        match pointed {
            // What choosing the candidate gives may have changed with it.
            Some((pick, _, Some(over))) => {
                let step = pick.next(given, over);
                let command = step.as_ref().and_then(Step::layout_command).cloned();
                self.set_preview(world, command, None);
            }
            // The candidate pointed at is none any more.
            Some((_, Some(_), None)) => self.set_preview(world, None, None),
            _ => {
                if let Some(Preview { command, open, .. }) = self.preview.take() {
                    self.set_preview(world, Some(command), open);
                }
            }
        }
    }

    /// Hands `decide` the selection and its context as the actions are
    /// decided from them.
    fn deciding<T>(&self, given: &Given, decide: impl FnOnce(Context) -> T) -> T {
        let context = self.context(&given.world);
        decide(Context {
            given,
            selection: context.as_ref().and(self.selection.as_ref()),
            context: context.as_ref(),
        })
    }

    /// The action as things stand offer it, with its step.
    fn offer(&self, given: &Given, action: Action) -> Option<(Offer, Step)> {
        self.deciding(given, |context| context.offer(action))
    }

    /// The actions offered as things stand.
    pub fn offers(&self, given: &Given) -> Vec<Offer> {
        self.deciding(given, |context| context.offers())
    }

    /// Takes an input, and answers what the UI is to carry out for it.
    pub fn handle(&mut self, given: &Given, input: Input) -> Vec<Effect> {
        let world = &given.world;
        let mut effects = Vec::new();
        // A pointer on the canvas is on no control: one that went away
        // while pointed at never said so.
        if matches!(
            input,
            Input::Hover(Some(_)) | Input::Tap(_) | Input::DragBegin(_)
        ) {
            self.pointed_action = None;
        }
        match input {
            Input::Hover(pointer) => self.hover(given, pointer),
            Input::Tap(pointer) => match &mut self.request {
                None => self.tap(given, pointer, &mut effects),
                Some(Standing::Pick { candidates, at, .. }) => {
                    *at = Some(pointer.at());
                    let over = candidate_over(world, candidates, pointer);
                    self.chosen(given, over, &mut effects);
                }
                Some(Standing::Place { pressed, .. }) => {
                    *pressed = true;
                    self.carry(pointer.at());
                    self.show_placing(world);
                    self.place(given, &mut effects);
                }
            },
            Input::DragBegin(pointer) => match &mut self.request {
                None => {
                    self.cancel(world);
                    self.gesture = Some(self.begin(given, pointer));
                }
                Some(Standing::Pick {
                    candidates,
                    at,
                    pressed,
                    ..
                }) => {
                    *at = Some(pointer.at());
                    *pressed = Some(candidate_over(world, candidates, pointer));
                }
                Some(Standing::Place { pressed, .. }) => {
                    *pressed = true;
                    self.carry(pointer.at());
                    self.show_placing(world);
                }
            },
            Input::DragMove(pointer) => match &self.request {
                None => self.drag(given, pointer),
                Some(Standing::Pick { .. }) => {}
                Some(Standing::Place { .. }) => {
                    if self.carry(pointer.at()) {
                        self.show_placing(world);
                    }
                }
            },
            Input::DragEnd => match &mut self.request {
                None => self.release(given, &mut effects),
                Some(Standing::Pick { pressed, .. }) => {
                    if let Some(handle) = pressed.take() {
                        self.chosen(given, handle, &mut effects);
                    }
                }
                Some(Standing::Place { .. }) => self.place(given, &mut effects),
            },
            Input::Cancel => self.cancel(world),
            Input::Back => {
                if self.gesture.is_some() {
                    self.cancel(world);
                } else if self.request.is_some() {
                    self.end_request(world);
                } else {
                    self.selection = None;
                }
            }
            Input::Run(action) => {
                if let Some((offer, step)) = self.offer(given, action)
                    && offer.reason.is_none()
                {
                    self.perform(given, step, &mut effects);
                }
            }
            Input::PointAtAction(action) => {
                self.pointed_action = action;
                // Pointing at a control for an action shows what it would
                // do. Undo and redo are the history's: a mirror cannot.
                let offered = action
                    .and_then(|action| self.offer(given, action))
                    .filter(|(offer, _)| offer.reason.is_none());
                let command = offered
                    .as_ref()
                    .and_then(|(_, step)| step.layout_command())
                    .filter(|command| !matches!(command, LayoutCommand::Undo | LayoutCommand::Redo))
                    .cloned();
                self.set_preview(world, command, None);
            }
            Input::PointAt(subjects) => self.pointed_at = subjects,
            Input::Preview(command) => self.set_preview(world, command, None),
            Input::Select(selection) => {
                self.pointed_at.clear();
                self.selection = selection;
            }
            Input::Ask(pick) => {
                self.pointed_at.clear();
                self.start(given, Request::Pick(pick));
            }
            Input::EndRequest => self.end_request(world),
            Input::Applied { created, then } => self.selection = then.selection(&created),
            Input::Changed => self.changed(given),
            Input::Reset => {
                *self = Interaction {
                    revision: self.revision.wrapping_add(1),
                    ..Interaction::default()
                }
            }
        }
        effects
    }

    /// The layout to draw: as the edit pointed at or under way would leave
    /// it, without the dead end at the track end the edit left open.
    pub fn view(&self, world: &World) -> LayoutView {
        let layout = self.previewed().unwrap_or(world.layout);
        let mut view = layout.view_in(world.state);
        if let Some(Preview {
            open: Some((track, slot)),
            after: Some(_),
            ..
        }) = &self.preview
        {
            view.dead_ends
                .retain(|end| end.track != *track || end.slot != *slot);
        }
        view
    }

    fn highlights(&self, world: &World) -> Vec<Highlight> {
        let mut out: Vec<Highlight> = Vec::new();
        let mut mark = |subject: Subject, role: Role| out.push(marked(subject, role));
        // What a handle stands for is marked, but for a grip: its subject
        // is selected, and pointing at the grip says nothing more.
        let grip = |handle: &Handle| handle.stroke_start().is_some();
        let of = |handle: &Handle| (!grip(handle)).then(|| handle.subject());
        if let Some(Preview {
            after: Some((_, difference)),
            ..
        }) = &self.preview
        {
            for handle in &difference.added {
                if let Some(subject) = of(handle) {
                    mark(subject, Role::Added);
                }
            }
        }
        if let Some(Standing::Pick { candidates, .. }) = &self.request {
            for handle in candidates {
                if let Some(subject) = of(handle) {
                    mark(subject, Role::Candidate);
                }
            }
        }
        match self.selection(world) {
            Some(Selection::Subject(subject)) => mark(*subject, Role::Selected),
            Some(Selection::Tracks(tracks)) => {
                for &track in tracks {
                    mark(Subject::Track(track), Role::Selected);
                }
            }
            None => {}
        }
        for &subject in &self.pointed_at {
            mark(subject, Role::Hovered);
        }
        match (&self.request, &self.gesture) {
            // A request that moves a train marks the train.
            (Some(Standing::Pick { pick, hovered, .. }), _) => {
                if let Some((train, _)) = pick.carries() {
                    mark(Subject::Train(train), Role::Hovered);
                }
                if let Some(subject) = hovered.as_ref().and_then(of) {
                    mark(subject, Role::Hovered);
                }
            }
            (Some(Standing::Place { .. }), _) | (None, Some(Gesture::Select(_))) => {}
            // The track a stroke starts from, until it lays its first, and
            // the track a release would run into, while the pointer is on
            // it. The slot it last crossed is among its guides.
            (None, Some(Gesture::Stroke(drag))) => {
                if let Some(track) = drag.start.track().filter(|_| !drag.laid) {
                    mark(Subject::Track(track), Role::Engaged);
                }
                if let Some(joined) = drag.joined {
                    mark(Subject::Track(joined), Role::Engaged);
                }
            }
            (None, Some(Gesture::Carry(carry))) => {
                for handle in &carry.candidates {
                    if let Some(subject) = of(handle) {
                        mark(subject, Role::Candidate);
                    }
                }
                mark(Subject::Train(carry.train), Role::Hovered);
                if let Some(subject) = carry.over.as_ref().and_then(of) {
                    mark(subject, Role::Hovered);
                }
            }
            (None, None) => {
                if let Some(subject) = self.hovered.as_ref().and_then(of) {
                    mark(subject, Role::Hovered);
                }
            }
        }
        out
    }

    fn overlay(&self, world: &World) -> Overlay {
        let layout = world.layout;
        match (&self.request, &self.gesture) {
            (
                Some(Standing::Pick {
                    pick,
                    at: Some(at),
                    hovered,
                    from: Some(from),
                    ..
                }),
                _,
            ) => Overlay {
                link: pick
                    .carries()
                    .map(|moved| link_of(layout, moved, from.at, Some(from.way), *hovered, *at)),
                ..Overlay::default()
            },
            (Some(_), _) | (None, None) => Overlay::default(),
            // The ways on from the pointer's cell.
            (None, Some(Gesture::Stroke(drag))) => Overlay {
                guides: Some(drag.guides()),
                ..Overlay::default()
            },
            (None, Some(Gesture::Carry(carry))) => {
                let from = carry.from.map_or(carry.start, |from| from.at);
                let out = carry.from.map(|from| from.way);
                let moved = (carry.train, carry.by);
                Overlay {
                    link: Some(link_of(layout, moved, from, out, carry.over, carry.at)),
                    ..Overlay::default()
                }
            }
            (None, Some(Gesture::Select(drag))) => Overlay {
                span: drag
                    .from
                    .is_none()
                    .then_some([drag.start.into(), drag.at.into()]),
                ..Overlay::default()
            },
        }
    }

    /// The canvas handles that are not among the view's and carry a role:
    /// the grip of the selection, the slot selected, and the slot the
    /// pointer is on while no gesture is under way.
    fn shown_handles(&self, world: &World) -> Vec<OrientedHandle> {
        let selected = match self.selection(world) {
            Some(Selection::Subject(Subject::Slot(slot))) => Some(*slot),
            _ => None,
        };
        let hovered = match (&self.gesture, self.hovered) {
            (None, Some(Handle::Slot(slot))) => Some(slot),
            _ => None,
        };
        let slots = selected
            .into_iter()
            .chain(hovered.filter(|_| hovered != selected));
        let mut handles = self.selection_grips(world);
        handles.extend(slots.filter_map(|slot| self.slot_handle(world, slot)));
        handles.into_iter().filter_map(OrientedHandle::of).collect()
    }

    fn hint(&self) -> Option<Hint> {
        match (&self.request, &self.gesture) {
            (Some(Standing::Pick { pick, .. }), _) => Some(Hint::Request(Request::Pick(*pick))),
            (Some(Standing::Place { place, .. }), _) => {
                Some(Hint::Request(Request::Place(place.clone())))
            }
            (None, Some(Gesture::Carry(carry))) => Some(Hint::Carry(carry.pick)),
            (None, Some(Gesture::Stroke(_))) => Some(Hint::Stroke),
            (None, Some(Gesture::Select(_))) => Some(Hint::Select),
            (None, None) => {
                let subjects = || {
                    (!self.pointed_at.is_empty()).then(|| Hint::Subjects(self.pointed_at.clone()))
                };
                let action = self.pointed_action.map(Hint::Action);
                action.or_else(subjects).or(self.hovered.map(Hint::Handle))
            }
        }
    }

    /// What the UI shows of the interaction.
    pub fn shown(&self, world: &World) -> Shown {
        let context = self.context(world);
        let preview = self.preview.as_ref();
        let difference = preview.and_then(|preview| Some(&preview.after.as_ref()?.1));
        Shown {
            selection: context.as_ref().and(self.selection.clone()),
            context,
            highlights: self.highlights(world),
            removed: difference.map_or_else(Vec::new, |difference| difference.removed.clone()),
            overlay: self.overlay(world),
            handles: self.shown_handles(world),
            request: self.request.as_ref().map(|standing| match standing {
                Standing::Pick { pick, .. } => Request::Pick(*pick),
                Standing::Place { place, .. } => Request::Place(place.clone()),
            }),
            refusal: preview.and_then(|preview| preview.refusal.clone()),
            hint: self.hint(),
        }
    }
}
