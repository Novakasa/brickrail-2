//! Interaction state through its boundary: recognised gestures and pressed
//! controls go in, and it is judged by the effects it gives and by what it
//! shows.

use brickrail_core::editing::{self, LayoutCommand};
use brickrail_core::geometry::{Compass, SlotID, track_centre};
use brickrail_core::hardware::{
    DownloadProgress, HardwareMirror, HardwareStateChange, HubCommand, HubFailure,
    HubFailureReason, HubState, HubStatus, HubStatusChange,
};
use brickrail_core::interaction::actions::{
    Action, ActionLabel, ActionOffer, ActionUnavailableReason, ActionWording, CountedActionLabel,
};
use brickrail_core::interaction::descriptions::{
    HintLabel, HintWording, Mark, RequestPrompt, StatusLabel, StatusPart, StatusSlot, StatusWord,
    SubjectTitle, TrainPromptLabel, hint_wording, request_prompt, subject_name,
};
use brickrail_core::interaction::fields::{
    BlockField, BlockWaiting, ChoiceOption, FieldAddress, FieldAnswer, FieldChoice, FieldContent,
    FieldView, HeadingLabel, Label, NumberedLabel, PulseMotorField, RowAction, RowView, SpeedPart,
    StrategyField, StrategyKind, TrackTravel, TrainField, TrainMotorField,
};
use brickrail_core::interaction::request::{Pick, Request};
use brickrail_core::interaction::state::{HighlightRole, Hint, Pointer};
use brickrail_core::interaction::step::{
    InteractionStep, LayoutStoreRequest, SelectionAfterCommand,
};
use brickrail_core::interaction::world::{EditorHistoryStatus, LayoutCommandRefusal, NameWording};
use brickrail_core::interaction::{
    ClientWorld, Handle, Interaction, InteractionEffect, InteractionEnvironment, InteractionInput,
    InteractionView, Selection, Subject, SubjectKind, created_subjects,
};
use brickrail_core::layout::Layout;
use brickrail_core::layout::destination::Destination;
use brickrail_core::layout::hub::{Binding, HubData};
use brickrail_core::layout::strategy::StrategyPolicy;
use brickrail_core::persistent::PersistentState;
use brickrail_core::primitives::*;
use brickrail_core::session::{RunKind, SessionMode};
use brickrail_core::simulation::{ControlCommand, SimulationState};
use brickrail_core::testing::*;
use glam::Vec2;

const VIRTUAL_RUN: SessionMode = SessionMode::Control {
    run: RunKind::Virtual,
    ends_once_trains_stand: false,
};

/// Names as a test reads them.
struct Plain;

impl NameWording for Plain {
    fn new_name(&self, kind: SubjectKind, n: usize) -> String {
        format!("{kind:?} {n}")
    }
    fn destination_name_for_block(&self, block: &str, toward: Option<Compass>) -> String {
        match toward {
            Some(toward) => format!("{block} {toward:?} destination"),
            None => format!("{block} destination"),
        }
    }
    fn pulse_motor_name_for_switch(&self, switch: &str, n: usize) -> String {
        format!("{switch} motor {n}")
    }
    fn repeated_name(&self, name: &str, n: usize) -> String {
        format!("{name} ({n})")
    }
}

/// A client: a layout, the control state shown for it and an interaction,
/// with the effects the interaction gives carried out as a host would.
struct Client {
    layout: Layout,
    state: SimulationState,
    mode: SessionMode,
    hardware_state: HardwareMirror,
    has_transport: bool,
    layout_is_virtual_only: bool,
    history: EditorHistoryStatus,
    ui: Interaction,
}

fn at(point: Vec2) -> Pointer {
    Pointer {
        point: point.into(),
        tolerance: 0.02,
        layer: 0,
    }
}

fn cell(x: i32, y: i32) -> CellID {
    CellID::new(x, y, 0)
}

fn selected(subject: Subject) -> Option<Selection> {
    Some(Selection::Subject(subject))
}

impl Client {
    fn new(layout: Layout) -> Self {
        let state = layout.resting_state(&PersistentState::default());
        Client {
            layout,
            state,
            mode: SessionMode::Edit,
            hardware_state: HardwareMirror::default(),
            has_transport: true,
            layout_is_virtual_only: false,
            history: EditorHistoryStatus::default(),
            ui: Interaction::new(),
        }
    }

    fn world(&self) -> ClientWorld<'_> {
        ClientWorld {
            layout: &self.layout,
            control_state: &self.state,
            mode: self.mode,
            hardware_state: &self.hardware_state,
            has_transport: self.has_transport,
            layout_is_virtual_only: self.layout_is_virtual_only,
        }
    }

    fn environment(&self) -> InteractionEnvironment<'_> {
        InteractionEnvironment {
            world: self.world(),
            history: self.history,
            name_wording: &Plain,
        }
    }

    /// Hands the interaction an input, and answers what it gives.
    fn input(&mut self, input: InteractionInput) -> Vec<InteractionEffect> {
        let environment = InteractionEnvironment {
            world: ClientWorld {
                layout: &self.layout,
                control_state: &self.state,
                mode: self.mode,
                hardware_state: &self.hardware_state,
                has_transport: self.has_transport,
                layout_is_virtual_only: self.layout_is_virtual_only,
            },
            history: self.history,
            name_wording: &Plain,
        };
        self.ui.handle_input(&environment, input)
    }

    /// The layout changes by a command, as a host's update would bring it,
    /// and the interaction is told. Answers what the command created.
    fn apply(&mut self, command: &LayoutCommand) -> Vec<Subject> {
        let changes =
            editing::resolve_command(&self.layout, command).expect("the command resolves");
        self.layout.apply_changes(&changes).unwrap();
        self.state = self.layout.resting_state(&PersistentState::default());
        self.input(InteractionInput::Changed);
        created_subjects(&changes)
    }

    /// Hands the interaction an input and carries out the layout commands
    /// it gives. Answers the effects.
    fn act(&mut self, input: InteractionInput) -> Vec<InteractionEffect> {
        let effects = self.input(input);
        for effect in &effects {
            let InteractionEffect::SendLayoutCommand {
                command,
                select_after,
            } = effect
            else {
                continue;
            };
            let created = self.apply(command);
            if let Some(select_after) = select_after.clone() {
                self.input(InteractionInput::LayoutCommandApplied {
                    created_subjects: created,
                    select_after,
                });
            }
        }
        effects
    }

    fn tap(&mut self, point: Vec2) -> Vec<InteractionEffect> {
        self.act(InteractionInput::Tap(at(point)))
    }

    /// A drag from one point to another, let go there.
    fn drag(&mut self, from: Vec2, to: Vec2) -> Vec<InteractionEffect> {
        self.input(InteractionInput::DragBegin(at(from)));
        self.input(InteractionInput::DragMove(at(to)));
        self.act(InteractionInput::DragEnd)
    }

    fn shown(&self) -> InteractionView {
        self.ui.interaction_view(&self.world())
    }

    fn selection(&self) -> Option<Selection> {
        self.shown().selection
    }

    fn offer(&self, action: Action) -> Option<ActionOffer> {
        let offers = self.ui.offers(&self.environment());
        offers.into_iter().find(|offer| offer.action == action)
    }

    fn roles(&self, role: HighlightRole) -> Vec<Subject> {
        let highlights = self.shown().highlights.into_iter();
        highlights
            .filter(|one| one.role == role)
            .map(|one| one.subject)
            .collect()
    }
}

#[test]
fn a_tap_on_nothing_clears_the_selection() {
    let mut layout = Layout::default();
    add_chain(&mut layout, &[ew(0, 0)]);
    let mut client = Client::new(layout);
    client.tap(track_centre(ew(0, 0)));
    assert_eq!(client.selection(), selected(Subject::Track(ew(0, 0))));
    client.tap(Vec2::new(2.1, 0.9));
    assert_eq!(client.selection(), None, "no cell is selected");
    assert!(client.shown().handles.is_empty());
}

#[test]
fn a_tap_on_a_free_slot_selects_it_until_track_touches_it() {
    let mut client = Client::new(Layout::default());
    let slot = SlotID::new(cell(2, 1), Cardinal::E);
    client.tap(slot.position());
    assert_eq!(client.selection(), selected(Subject::Slot(slot)));
    assert_eq!(client.roles(HighlightRole::Selected), [Subject::Slot(slot)]);
    // Its handle shows wherever the pointer is, and once though the
    // pointer is on it.
    let shown = |client: &Client| -> Vec<Handle> {
        let handles = client.shown().handles;
        handles.iter().map(|one| one.handle).collect()
    };
    // With it shows its grip, which a drag lays track from.
    let both = [Handle::SlotGrip(slot), Handle::Slot(slot)];
    assert_eq!(shown(&client), both);
    client.input(InteractionInput::Hover(Some(at(Vec2::new(0.0, 0.0)))));
    assert_eq!(shown(&client), both);
    // Pointed at, the grip is what a press would act on, and says nothing
    // more of the slot than that it is selected.
    client.input(InteractionInput::Hover(Some(at(slot.position()))));
    assert_eq!(
        client.shown().hint,
        Some(Hint::Handle(Handle::SlotGrip(slot)))
    );
    assert_eq!(client.roles(HighlightRole::Hovered), []);
    // Track laid from it touches it: it is no subject any more.
    client.drag(slot.position(), Vec2::new(4.6, 1.0));
    assert_eq!(client.selection(), selected(Subject::Track(ew(4, 1))));
    assert!(!client.layout.has_subject(Subject::Slot(slot)));
}

#[test]
fn a_free_slot_has_a_handle_that_shows_while_pointed_at() {
    let mut layout = Layout::default();
    add_chain(&mut layout, &[ew(0, 0)]);
    let mut client = Client::new(layout);
    let low = Vec2::splat(-0.6);
    let slot_handles = |client: &Client| {
        let world = client.world();
        client.ui.slot_handles(&world, low, -low, 0)
    };
    let north = SlotID::new(cell(0, 0), Cardinal::N);
    let south = SlotID::new(cell(0, 0), Cardinal::S);
    // Of the four slots of the cell, the track touches two.
    // Both lie across a side that runs east and west.
    let free = [south, north].map(|slot| {
        let at = slot.position();
        [at.x, at.y, 0.0, 1.0]
    });
    assert_eq!(slot_handles(&client), free);
    assert!(client.shown().handles.is_empty());

    client.input(InteractionInput::Hover(Some(at(north.position()))));
    let shown = client.shown();
    assert_eq!(shown.handles.len(), 1);
    assert_eq!(shown.handles[0].handle, Handle::Slot(north));
    assert_eq!(shown.handles[0].along, [0.0, 1.0]);
    assert_eq!(client.roles(HighlightRole::Hovered), [Subject::Slot(north)]);
    // On a slot a track touches there is none to point at.
    client.input(InteractionInput::Hover(Some(at(Vec2::new(0.5, 0.0)))));
    assert!(client.shown().handles.is_empty());

    // No track is laid in control: no slot has a handle there.
    client.mode = VIRTUAL_RUN;
    assert!(slot_handles(&client).is_empty());
    client.input(InteractionInput::Hover(Some(at(north.position()))));
    assert!(client.shown().handles.is_empty());
}

#[test]
fn a_tap_on_nothing_clears_the_selection_while_control_runs() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.mode = VIRTUAL_RUN;
    client.tap(track_centre(ew(5, 0)));
    assert_eq!(client.selection(), selected(Subject::Track(ew(5, 0))));
    assert!(
        client.shown().handles.is_empty(),
        "no track is laid in control"
    );
    client.tap(Vec2::new(5.0, 3.0));
    assert_eq!(client.selection(), None);
}

#[test]
fn a_drag_from_the_selected_slot_lays_track_and_selects_its_last_track() {
    let mut client = Client::new(Layout::default());
    let grip = SlotID::new(cell(0, 0), Cardinal::E).position();
    client.tap(grip);
    // Before it lays track the stroke marks nothing, and its guides show
    // the slot it started from, leading into the cell the pointer is in:
    // the same to either side of the slot.
    for (x, way) in [(0.3, -1.0), (0.7, 1.0)] {
        client.input(InteractionInput::DragBegin(at(grip)));
        client.input(InteractionInput::DragMove(at(Vec2::new(x, 0.0))));
        assert_eq!(client.roles(HighlightRole::Engaged), []);
        let guides = client.shown().overlay.guides.unwrap();
        let entered = guides.entered.unwrap();
        assert_eq!((entered.position, entered.toward), ([0.5, 0.0], [way, 0.0]));
        assert_eq!(guides.exits.len(), 3);
        // No slot the guides show has its grip shown besides.
        let world = client.world();
        let (low, high) = (Vec2::splat(-3.0), Vec2::splat(3.0));
        let grips = client.ui.slot_handles(&world, low, high, 0);
        let shown = |at: [f32; 2]| grips.iter().any(|grip| grip[..2] == at);
        assert!(!shown(entered.position) && !guides.exits.iter().any(|exit| shown(exit.position)));
        assert!(shown([2.5, 1.0]), "every other free slot has");
        client.input(InteractionInput::Cancel);
    }
    client.input(InteractionInput::DragBegin(at(grip)));
    client.input(InteractionInput::DragMove(at(Vec2::new(2.6, 0.0))));
    assert!(client.shown().handles.is_empty());
    assert_eq!(
        client.roles(HighlightRole::Engaged),
        [],
        "no cell is marked"
    );
    // The slot it crossed last shows for as long as the stroke lasts.
    let entered = client.shown().overlay.guides.unwrap().entered.unwrap();
    assert_eq!((entered.position, entered.toward), ([2.5, 0.0], [1.0, 0.0]));
    // Nothing is selected while the stroke lasts, and the layout shows as
    // the stroke would leave it.
    let shown = client.shown();
    assert_eq!(shown.selection, None);
    assert!(shown.overlay.guides.is_some());
    assert_eq!(client.roles(HighlightRole::Added).len(), 2);
    assert_eq!(client.ui.layout_view(&client.world()).tracks.len(), 2);
    assert!(client.layout.tracks.is_empty(), "nothing is laid yet");

    let effects = client.act(InteractionInput::DragEnd);
    assert_eq!(
        effects,
        [InteractionEffect::SendLayoutCommand {
            command: LayoutCommand::AddTracks(vec![ew(1, 0), ew(2, 0)]),
            select_after: Some(SelectionAfterCommand::Select(Selection::Subject(
                Subject::Track(ew(2, 0))
            ))),
        }]
    );
    assert_eq!(client.selection(), selected(Subject::Track(ew(2, 0))));
    assert!(client.shown().overlay.guides.is_none());
}

#[test]
fn a_drag_from_a_tracks_grip_goes_on_from_the_track() {
    let mut layout = Layout::default();
    add_chain(&mut layout, &[ew(0, 0)]);
    let mut client = Client::new(layout);
    client.tap(track_centre(ew(0, 0)));
    assert_eq!(client.selection(), selected(Subject::Track(ew(0, 0))));
    assert_eq!(client.shown().handles.len(), 1);

    client.input(InteractionInput::DragBegin(at(track_centre(ew(0, 0)))));
    client.input(InteractionInput::DragMove(at(Vec2::new(0.3, 0.0))));
    assert_eq!(
        client.roles(HighlightRole::Engaged),
        [Subject::Track(ew(0, 0))],
        "the track it starts from, and no cell"
    );
    client.input(InteractionInput::DragMove(at(Vec2::new(1.6, 0.0))));
    client.act(InteractionInput::DragEnd);
    assert!(client.layout.tracks.contains(&ew(1, 0)));
    let joined = ew(0, 0).get_connection_to(ew(1, 0)).unwrap();
    assert!(client.layout.connections.contains(&joined));
    assert_eq!(client.selection(), selected(Subject::Track(ew(1, 0))));
}

#[test]
fn a_stroke_taken_back_lays_nothing_and_leaves_the_selection() {
    let mut layout = Layout::default();
    add_chain(&mut layout, &[ew(5, 0)]);
    let mut client = Client::new(layout);
    let slot = SlotID::new(cell(0, 0), Cardinal::E);
    client.tap(slot.position());
    client.input(InteractionInput::DragBegin(at(slot.position())));
    client.input(InteractionInput::DragMove(at(Vec2::new(1.6, 0.0))));
    assert_eq!(client.ui.layout_view(&client.world()).tracks.len(), 2);
    assert_eq!(client.input(InteractionInput::Back), []);
    assert_eq!(client.selection(), selected(Subject::Slot(slot)));
    assert_eq!(client.ui.layout_view(&client.world()).tracks.len(), 1);
    assert_eq!(
        client.input(InteractionInput::DragEnd),
        [],
        "the drag is over"
    );
}

#[test]
fn a_drag_lays_no_track_from_what_is_not_selected() {
    let mut layout = Layout::default();
    add_chain(&mut layout, &[ew(0, 0)]);
    let mut client = Client::new(layout);
    // From a free slot it selects the tracks in its box.
    let slot = SlotID::new(cell(-2, 0), Cardinal::E).position();
    client.input(InteractionInput::DragBegin(at(slot)));
    client.input(InteractionInput::DragMove(at(Vec2::new(0.4, 0.6))));
    assert!(client.shown().overlay.span.is_some());
    assert_eq!(client.act(InteractionInput::DragEnd), []);
    assert_eq!(
        client.selection(),
        Some(Selection::Tracks([ew(0, 0)].into_iter().collect()))
    );
    // From a track that is not selected alone it selects a section.
    assert_eq!(client.drag(track_centre(ew(0, 0)), Vec2::new(1.6, 0.0)), []);
    // An open end is nowhere to lay track from, selected or not.
    let end = toward(ew(0, 0), Cardinal::E);
    client.input(InteractionInput::Select(selected(Subject::OpenEnd(end))));
    assert_eq!(client.drag(Vec2::new(0.5, 0.0), Vec2::new(1.6, 0.0)), []);
    assert_eq!(client.layout.tracks.len(), 1);
}

#[test]
fn a_drag_in_control_mode_lays_no_track() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.mode = VIRTUAL_RUN;
    let effects = client.drag(track_centre(ew(9, 0)), Vec2::new(11.6, 0.0));
    assert_eq!(effects, []);
}

#[test]
fn a_drag_from_nothing_selects_the_tracks_in_its_box() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.tap(track_centre(ew(5, 0)));
    client.input(InteractionInput::DragBegin(at(Vec2::new(2.6, 0.8))));
    client.input(InteractionInput::DragMove(at(Vec2::new(5.4, -1.0))));
    let tracks = [ew(3, 0), ew(4, 0), ew(5, 0)].into_iter().collect();
    assert_eq!(client.selection(), Some(Selection::Tracks(tracks)));
    assert!(client.shown().overlay.span.is_some());
    client.input(InteractionInput::Cancel);
    assert_eq!(client.selection(), selected(Subject::Track(ew(5, 0))));
}

#[test]
fn a_drag_along_track_selects_the_section_between() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.drag(track_centre(ew(3, 0)), track_centre(ew(5, 0)));
    let tracks = [ew(3, 0), ew(4, 0), ew(5, 0)].into_iter().collect();
    assert_eq!(client.selection(), Some(Selection::Tracks(tracks)));
    assert!(client.offer(Action::BlockAdd).is_some(), "a section is one");
}

#[test]
fn an_action_gives_a_command_and_what_is_selected_after() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.drag(track_centre(ew(4, 0)), track_centre(ew(5, 0)));
    let effects = client.act(InteractionInput::Run(Action::BlockAdd));
    let [
        InteractionEffect::SendLayoutCommand {
            command: LayoutCommand::AddBlock(data),
            ..
        },
    ] = &effects[..]
    else {
        panic!("a block is added: {effects:?}");
    };
    assert_eq!(data.name, "Block 1");
    let block = BlockID::new(ew(4, 0), ew(5, 0));
    assert_eq!(client.selection(), selected(Subject::Block(block)));
}

#[test]
fn an_action_that_cannot_be_had_says_why_and_does_nothing() {
    let mut client = Client::new(straight_two_blocks().layout);
    let undo = client.offer(Action::Undo).unwrap();
    assert_eq!(undo.reason, Some(ActionUnavailableReason::NothingToUndo));
    assert_eq!(client.input(InteractionInput::Run(Action::Undo)), []);
    client.history.can_undo = true;
    assert_eq!(client.offer(Action::Undo).unwrap().reason, None);
    let undo = InteractionStep::Do(InteractionEffect::SendLayoutCommand {
        command: LayoutCommand::Undo,
        select_after: None,
    });
    let InteractionStep::Do(effect) = undo else {
        unreachable!()
    };
    assert_eq!(client.input(InteractionInput::Run(Action::Undo)), [effect]);
}

#[test]
fn control_that_ends_once_trains_stand_shows_as_under_way_and_can_go_on() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.mode = VIRTUAL_RUN;
    assert!(!client.offer(Action::ModeEdit).unwrap().under_way);
    assert_eq!(client.input(InteractionInput::Run(Action::ModeControl)), []);

    client.mode = SessionMode::Control {
        run: RunKind::Real,
        ends_once_trains_stand: true,
    };
    assert!(client.offer(Action::ModeEdit).unwrap().under_way);
    assert!(client.offer(Action::ModeControl).unwrap().pressed);
    assert_eq!(
        client.input(InteractionInput::Run(Action::ModeControl)),
        [InteractionEffect::BeginControl]
    );
}

#[test]
fn an_emergency_stop_is_offered_while_control_runs() {
    let mut client = Client::new(straight_two_blocks().layout);
    let stop = client.offer(Action::EmergencyStop).unwrap();
    assert_eq!(stop.reason, Some(ActionUnavailableReason::ControlOnly));

    client.mode = VIRTUAL_RUN;
    assert_eq!(client.offer(Action::EmergencyStop).unwrap().reason, None);
    assert_eq!(
        client.input(InteractionInput::Run(Action::EmergencyStop)),
        [InteractionEffect::EmergencyStop]
    );
}

#[test]
fn an_action_of_the_other_mode_keeps_its_place_only_if_it_stands_in_every_context() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.drag(track_centre(ew(4, 0)), track_centre(ew(5, 0)));
    client.history.has_unsaved_changes = true;
    assert_eq!(client.offer(Action::LayoutRevert).unwrap().reason, None);
    let stop = client.offer(Action::TrainsStop).unwrap();
    assert_eq!(stop.reason, Some(ActionUnavailableReason::ControlOnly));
    client.mode = VIRTUAL_RUN;
    let revert = client.offer(Action::LayoutRevert).unwrap();
    assert_eq!(revert.reason, Some(ActionUnavailableReason::ControlRuns));
    assert_eq!(client.offer(Action::BlockAdd), None);
    assert!(client.offer(Action::ModeControl).unwrap().pressed);
    assert_eq!(
        client.input(InteractionInput::Run(Action::ModeControl)),
        [],
        "it is in it"
    );
    assert_eq!(
        client.input(InteractionInput::Run(Action::ModeEdit)),
        [InteractionEffect::EndControl]
    );
    assert_eq!(
        client.input(InteractionInput::Run(Action::LayoutSave)),
        [InteractionEffect::AskLayoutStore(LayoutStoreRequest::Save)]
    );
}

/// A client on the two blocks, with the train at home in block `a`.
fn with_train_at_home() -> (Client, StraightTwoBlocks) {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    client.input(InteractionInput::Select(selected(Subject::Block(
        fixture.a,
    ))));
    let effects = client.act(InteractionInput::Run(Action::TrainPlace));
    assert_eq!(effects.len(), 1);
    assert_eq!(client.selection(), selected(Subject::Train(fixture.train)));
    let home = client.layout.trains[&fixture.train].home;
    assert_eq!(home, Some(aligned(fixture.a)));
    (client, fixture)
}

#[test]
fn a_pick_request_marks_its_candidates_and_a_tap_on_one_answers_it() {
    let (mut client, fixture) = with_train_at_home();
    let train = fixture.train;
    client.mode = VIRTUAL_RUN;
    assert_eq!(client.input(InteractionInput::Run(Action::TrainSend)), []);
    let asked = Some(Request::Pick(Pick::Send { train }));
    assert_eq!(client.shown().request, asked);
    let candidates = client.roles(HighlightRole::Candidate);
    assert!(candidates.contains(&Subject::Block(fixture.b)));
    assert!(candidates.contains(&Subject::Marker(ew(9, 0))));
    assert!(
        !candidates.contains(&Subject::Marker(ew(2, 0))),
        "where it stands already is nowhere to send it"
    );

    client.input(InteractionInput::Hover(Some(at(track_centre(ew(8, 0))))));
    assert!(
        client
            .roles(HighlightRole::Hovered)
            .contains(&Subject::Block(fixture.b))
    );
    assert!(client.shown().overlay.link.is_some());

    let effects = client.tap(track_centre(ew(8, 0)));
    let [
        InteractionEffect::SendControlCommand(ControlCommand::SetDestination {
            train: sent,
            destination,
        }),
    ] = &effects[..]
    else {
        panic!("the train is sent: {effects:?}");
    };
    assert_eq!(*sent, train);
    assert!(destination.names_block(fixture.b));
    assert_eq!(client.shown().request, None);
    assert_eq!(client.selection(), selected(Subject::Train(train)));
}

#[test]
fn a_tap_off_every_candidate_ends_a_pick_request() {
    let (mut client, fixture) = with_train_at_home();
    client.mode = VIRTUAL_RUN;
    client.input(InteractionInput::Run(Action::TrainSend));
    assert_eq!(client.tap(Vec2::new(5.0, 4.0)), []);
    assert_eq!(client.shown().request, None);
    assert_eq!(client.selection(), selected(Subject::Train(fixture.train)));
}

#[test]
fn dragging_a_train_answers_the_request_its_handle_stands_for() {
    let (mut client, fixture) = with_train_at_home();
    let train = fixture.train;
    // In edit mode the symbol asks where the train stands: at a marker.
    let symbol = Vec2::from(client.layout.control_view(&client.state).trains[0].in_panel[0]);
    client.input(InteractionInput::DragBegin(at(symbol)));
    client.input(InteractionInput::DragMove(at(track_centre(ew(9, 0)))));
    assert!(
        client
            .roles(HighlightRole::Candidate)
            .contains(&Subject::Marker(ew(9, 0)))
    );
    let effects = client.act(InteractionInput::DragEnd);
    assert_eq!(
        effects,
        [InteractionEffect::RelocateTrain {
            train,
            block: aligned_forward(fixture.b),
        }]
    );
}

#[test]
fn a_place_request_carries_what_it_moves_by_whole_cells() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.drag(track_centre(ew(4, 0)), track_centre(ew(5, 0)));
    assert_eq!(client.input(InteractionInput::Run(Action::TrackMove)), []);
    assert!(matches!(client.shown().request, Some(Request::Place(_))));

    // The pointer takes it by the nearest track.
    client.input(InteractionInput::Hover(Some(at(Vec2::new(5.2, 0.1)))));
    assert!(client.ui.layout_view(&client.world()).tracks.len() == 10);
    client.input(InteractionInput::Hover(Some(at(Vec2::new(5.2, 2.1)))));
    let moved = client.ui.layout_view(&client.world());
    assert!(moved.tracks.iter().any(|track| track.id == ew(5, 2)));

    let effects = client.tap(Vec2::new(5.2, 2.1));
    assert_eq!(effects.len(), 1);
    assert_eq!(client.shown().request, None);
    let tracks = [ew(4, 2), ew(5, 2)].into_iter().collect();
    assert_eq!(client.selection(), Some(Selection::Tracks(tracks)));
    assert!(!client.layout.tracks.contains(&ew(4, 0)));
}

#[test]
fn back_takes_back_the_nearest_thing() {
    let (mut client, fixture) = with_train_at_home();
    client.input(InteractionInput::Run(Action::TrainRelocate));
    assert!(client.shown().request.is_some());
    client.input(InteractionInput::Back);
    assert_eq!(client.shown().request, None);
    assert_eq!(client.selection(), selected(Subject::Train(fixture.train)));
    client.input(InteractionInput::Back);
    assert_eq!(client.selection(), None);
}

#[test]
fn pointing_at_a_control_shows_what_it_would_do() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.tap(track_centre(ew(5, 0)));
    client.input(InteractionInput::PointAtAction(Some(Action::DeleteTracks)));
    assert_eq!(client.ui.layout_view(&client.world()).tracks.len(), 9);
    assert!(!client.shown().removed.is_empty());
    client.input(InteractionInput::PointAtAction(None));
    assert_eq!(client.ui.layout_view(&client.world()).tracks.len(), 10);

    let block = Subject::Block(BlockID::new(ew(0, 0), ew(2, 0)));
    client.input(InteractionInput::PointAt(vec![block]));
    assert!(client.roles(HighlightRole::Hovered).contains(&block));
}

#[test]
fn the_hint_is_the_nearest_thing_the_pointer_does_or_is_at() {
    let (mut client, fixture) = with_train_at_home();
    assert_eq!(client.shown().hint, None);

    // What lies under the pointer, then the control pointed at.
    client.input(InteractionInput::Hover(Some(at(track_centre(ew(5, 0))))));
    assert_eq!(
        client.shown().hint,
        Some(Hint::Handle(Handle::Track(ew(5, 0))))
    );
    client.input(InteractionInput::Hover(None));
    client.input(InteractionInput::PointAtAction(Some(Action::Undo)));
    assert_eq!(client.shown().hint, Some(Hint::Action(Action::Undo)));
    // A control that went away never said it is pointed at no more.
    client.input(InteractionInput::Hover(Some(at(Vec2::new(5.0, 3.0)))));
    assert_eq!(client.shown().hint, None);

    // A gesture under way.
    client.input(InteractionInput::DragBegin(at(Vec2::new(4.0, 3.0))));
    client.input(InteractionInput::DragMove(at(Vec2::new(6.0, 2.0))));
    assert_eq!(client.shown().hint, Some(Hint::Select));
    client.input(InteractionInput::Cancel);

    // A drag of a train answers a request as it is let go.
    let train = fixture.train;
    let symbol = Vec2::from(client.layout.control_view(&client.state).trains[0].in_panel[0]);
    client.input(InteractionInput::DragBegin(at(symbol)));
    assert_eq!(
        client.shown().hint,
        Some(Hint::Carry(Pick::Relocate { train }))
    );
    client.input(InteractionInput::Cancel);

    // A request that stands, whatever else is pointed at.
    client.mode = VIRTUAL_RUN;
    client.input(InteractionInput::Select(selected(Subject::Train(train))));
    client.input(InteractionInput::Run(Action::TrainSend));
    client.input(InteractionInput::PointAtAction(Some(Action::Undo)));
    assert_eq!(
        client.shown().hint,
        Some(Hint::Request(Request::Pick(Pick::Send { train })))
    );
}

#[test]
fn a_selection_the_layout_has_nothing_of_is_none() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.tap(track_centre(ew(5, 0)));
    client.act(InteractionInput::Run(Action::DeleteTracks));
    assert_eq!(client.selection(), None);
    assert_eq!(client.shown().context, None);
}

#[test]
fn the_candidates_of_a_request_follow_the_layout() {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    // A new destination asks for a block to name.
    client.act(InteractionInput::Run(Action::DestinationAdd));
    let destination = *client.layout.destinations.keys().next().unwrap();
    client.input(InteractionInput::Ask(Pick::DestinationBlock {
        destination,
    }));
    client.input(InteractionInput::Hover(Some(at(track_centre(ew(8, 0))))));
    let block = Subject::Block(fixture.b);
    assert!(client.roles(HighlightRole::Candidate).contains(&block));
    assert!(client.roles(HighlightRole::Hovered).contains(&block));

    client.apply(&LayoutCommand::RemoveBlock(fixture.b));
    assert!(!client.roles(HighlightRole::Candidate).contains(&block));
    assert!(!client.roles(HighlightRole::Hovered).contains(&block));
    assert!(
        client
            .roles(HighlightRole::Candidate)
            .contains(&Subject::Block(fixture.a))
    );
}

#[test]
fn a_new_destination_names_no_block_and_is_selected() {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    client.act(InteractionInput::Run(Action::DestinationAdd));
    assert_eq!(client.shown().request, None);
    let (&made, data) = client.layout.destinations.iter().next().unwrap();
    assert_eq!(
        *data,
        Destination {
            name: "Destination 1".into(),
            ..Destination::default()
        }
    );
    assert_eq!(client.selection(), selected(Subject::Destination(made)));
}

#[test]
fn a_new_hub_and_a_new_pulse_motor_are_named_and_selected() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.act(InteractionInput::Run(Action::HubAdd));
    let (&hub, data) = client.layout.hubs.iter().next().unwrap();
    assert_eq!(data.name, "Hub 1");
    assert_eq!(client.selection(), selected(Subject::Hub(hub)));

    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    let (&pulse_motor, data) = client.layout.pulse_motors.iter().next().unwrap();
    assert_eq!(data.name, "PulseMotor 1");
    assert_eq!(data.binding, None);
    assert_eq!(
        client.selection(),
        selected(Subject::PulseMotor(pulse_motor))
    );

    client.act(InteractionInput::Run(Action::DeletePulseMotor));
    assert!(client.layout.pulse_motors.is_empty());
    client.act(InteractionInput::Select(selected(Subject::Hub(hub))));
    client.act(InteractionInput::Run(Action::DeleteHub));
    assert!(client.layout.hubs.is_empty());
    assert_eq!(client.selection(), None);
}

#[test]
fn a_hub_is_related_to_what_is_bound_to_it() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.act(InteractionInput::Run(Action::HubAdd));
    let hub = *client.layout.hubs.keys().next().unwrap();
    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    let (&pulse_motor, data) = client.layout.pulse_motors.iter().next().unwrap();
    let binding = Some(brickrail_core::layout::hub::Binding { hub, port: Port::A });
    let bound = brickrail_core::layout::hub::PulseMotorData {
        binding,
        ..data.clone()
    };
    client.apply(&LayoutCommand::SetPulseMotor {
        pulse_motor,
        data: Some(bound),
    });

    let related = |client: &Client| {
        let context = client.shown().context.expect("a selection");
        let subjects = context.related.into_iter().map(|one| one.subject);
        subjects.collect::<Vec<_>>()
    };
    assert_eq!(related(&client), [Subject::Hub(hub)]);
    client.act(InteractionInput::Select(selected(Subject::Hub(hub))));
    assert_eq!(related(&client), [Subject::PulseMotor(pulse_motor)]);
}

/// Has a client's hardware mirror take a status of a hub.
fn set_hub_status(client: &mut Client, hub: HubID, status: HubStatus) {
    let change = HardwareStateChange::HubStatusChanged(HubStatusChange { hub, status });
    client.hardware_state.apply_change(&change);
}

#[test]
fn a_hub_is_prepared_and_disconnected_as_hardware_state_has_it() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.act(InteractionInput::Run(Action::HubAdd));
    let hub = *client.layout.hubs.keys().next().unwrap();
    let prepare = client.offer(Action::HubPrepare).unwrap();
    assert_eq!(prepare.reason, None);
    assert_eq!(prepare.label, ActionWording::Named(ActionLabel::HubPrepare));
    assert_eq!(client.offer(Action::HubDisconnect), None);
    assert_eq!(
        client.input(InteractionInput::Run(Action::HubPrepare)),
        [InteractionEffect::SendHubCommand(HubCommand::Connect {
            hub
        })]
    );

    let scanning = HubStatus {
        state: HubState::Scanning,
        failure: None,
    };
    set_hub_status(&mut client, hub, scanning);
    assert_eq!(client.offer(Action::HubPrepare), None);
    assert_eq!(
        client.input(InteractionInput::Run(Action::HubDisconnect)),
        [InteractionEffect::SendHubCommand(HubCommand::Disconnect {
            hub
        })]
    );

    // In control mode as well: hardware state belongs to no mode.
    client.mode = VIRTUAL_RUN;
    assert_eq!(client.offer(Action::HubDisconnect).unwrap().reason, None);

    // Preparing a hub that failed is trying again.
    let failed = HubStatus {
        state: HubState::Disconnected,
        failure: Some(HubFailure {
            hub_state_when_failed: HubState::Connecting,
            reason: HubFailureReason::ConnectionEnded,
        }),
    };
    set_hub_status(&mut client, hub, failed);
    let retry = client.offer(Action::HubPrepare).unwrap();
    assert_eq!(retry.label, ActionWording::Named(ActionLabel::HubRetry));
}

#[test]
fn a_subject_has_its_card_whether_or_not_it_is_selected() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.act(InteractionInput::Run(Action::HubAdd));
    let hub = *client.layout.hubs.keys().next().unwrap();
    let selected = client.ui.offers(&client.environment());
    client.act(InteractionInput::Select(None));
    assert_eq!(client.offer(Action::HubPrepare), None);

    let progress = Some(DownloadProgress {
        accepted_write_count: 3,
        write_count: 40,
    });
    let downloading = HubStatus {
        state: HubState::Downloading,
        failure: None,
    };
    client
        .hardware_state
        .apply_change(&HardwareStateChange::HubDownloadProgressed { hub, progress });
    let cards = client.environment().subject_cards(&[Subject::Hub(hub)]);
    assert_eq!(cards[0].offers, selected, "as were it the selection");

    // A download shows how far it is.
    set_hub_status(&mut client, hub, downloading);
    let cards = client.environment().subject_cards(&[Subject::Hub(hub)]);
    let state = StatusSlot {
        label: StatusLabel::HubState,
        needs_attention: false,
        parts: vec![
            StatusPart::HubState(HubState::Downloading),
            StatusPart::Progress { done: 3, total: 40 },
        ],
    };
    assert_eq!(cards[0].status, [state]);
    let offered: Vec<Action> = cards[0].offers.iter().map(|offer| offer.action).collect();
    assert!(offered.contains(&Action::HubDisconnect));
    assert!(!offered.contains(&Action::HubPrepare));
}

#[test]
fn a_host_without_a_transport_offers_no_hub_command_and_shows_the_layout_as_virtual_only() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.has_transport = false;
    client.act(InteractionInput::Run(Action::HubAdd));
    let no_transport = Some(ActionUnavailableReason::NoTransport);
    assert_eq!(
        client.offer(Action::HubPrepare).unwrap().reason,
        no_transport
    );
    let toggle = client.offer(Action::VirtualOnlyToggle).unwrap();
    assert!(toggle.pressed);
    assert_eq!(toggle.reason, no_transport);
    assert_eq!(
        client.input(InteractionInput::Run(Action::VirtualOnlyToggle)),
        []
    );
    assert_eq!(
        client.input(InteractionInput::Run(Action::ModeControl)),
        [InteractionEffect::BeginControl]
    );
}

#[test]
fn whether_layout_is_virtual_only_is_set_the_other_way_and_shown() {
    let mut client = Client::new(straight_two_blocks().layout);
    assert!(!client.offer(Action::VirtualOnlyToggle).unwrap().pressed);
    assert_eq!(
        client.input(InteractionInput::Run(Action::VirtualOnlyToggle)),
        [InteractionEffect::SetLayoutVirtualOnly(true)]
    );
    client.layout_is_virtual_only = true;
    assert!(client.offer(Action::VirtualOnlyToggle).unwrap().pressed);
    assert_eq!(
        client.input(InteractionInput::Run(Action::VirtualOnlyToggle)),
        [InteractionEffect::SetLayoutVirtualOnly(false)]
    );
    assert_eq!(
        client.input(InteractionInput::Run(Action::ModeControl)),
        [InteractionEffect::BeginControl]
    );

    // A run shows its own kind.
    client.mode = SessionMode::Control {
        run: RunKind::Real,
        ends_once_trains_stand: false,
    };
    let toggle = client.offer(Action::VirtualOnlyToggle).unwrap();
    assert!(!toggle.pressed);
    assert_eq!(toggle.reason, Some(ActionUnavailableReason::ControlRuns));
    client.mode = VIRTUAL_RUN;
    assert!(client.offer(Action::VirtualOnlyToggle).unwrap().pressed);
}

#[test]
fn connecting_mode_waits_for_control_and_takes_no_edit() {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    client.history.can_undo = true;
    client.mode = SessionMode::Connecting;
    let connecting = Some(ActionUnavailableReason::Connecting);

    assert!(!client.offer(Action::ModeControl).unwrap().pressed);
    assert!(!client.offer(Action::ModeEdit).unwrap().pressed);
    assert_eq!(
        client.input(InteractionInput::Run(Action::ModeControl)),
        [],
        "it is on its way there"
    );
    assert_eq!(client.offer(Action::Undo).unwrap().reason, connecting);
    assert_eq!(client.offer(Action::TrainAdd).unwrap().reason, connecting);
    assert_eq!(client.offer(Action::HubAdd).unwrap().reason, connecting);
    assert_eq!(
        client.offer(Action::TrainsStop).unwrap().reason,
        Some(ActionUnavailableReason::ControlOnly)
    );
    let toggle = client.offer(Action::VirtualOnlyToggle).unwrap();
    assert!(!toggle.pressed);
    assert_eq!(toggle.reason, connecting);

    // No track is laid, and no train is set elsewhere.
    assert_eq!(
        client.drag(track_centre(ew(20, 0)), track_centre(ew(22, 0))),
        []
    );
    assert_eq!(client.layout, fixture.layout);

    // The command that ends control ends connecting mode too.
    assert_eq!(
        client.input(InteractionInput::Run(Action::ModeEdit)),
        [InteractionEffect::EndControl]
    );
}

#[test]
fn connecting_mode_waits_for_the_hubs_with_a_binding_and_for_the_user_once_none_is_prepared() {
    let fixture = straight_two_blocks();
    let mut layout = fixture.layout.clone();
    let (bound, unbound) = (HubID(1), HubID(2));
    for (hub, name) in [(bound, "train hub"), (unbound, "spare hub")] {
        let name = name.to_string();
        layout.hubs.insert(hub, HubData { name });
    }
    let hardware = &mut layout.trains.get_mut(&fixture.train).unwrap().hardware;
    hardware.sensor_binding = Some(Binding {
        hub: bound,
        port: Port::from_letter('B').unwrap(),
    });
    layout.validate().expect("a valid layout");
    let mut client = Client::new(layout);
    assert_eq!(client.environment().connecting_view(), None);
    client.mode = SessionMode::Connecting;

    // Being prepared: nothing for the user to do.
    let configuring = HubStatus {
        state: HubState::Configuring,
        failure: None,
    };
    set_hub_status(&mut client, bound, configuring);
    let view = client.environment().connecting_view().unwrap();
    assert_eq!(view.hubs_with_binding, [bound], "not the hub without one");
    assert!(view.is_hub_being_prepared);
    assert!(client.offer(Action::ModeControl).unwrap().under_way);

    // Failed: it waits for the user.
    let failed = HubStatus {
        state: HubState::Disconnected,
        failure: Some(HubFailure {
            hub_state_when_failed: HubState::Connecting,
            reason: HubFailureReason::ConnectionEnded,
        }),
    };
    set_hub_status(&mut client, bound, failed);
    let view = client.environment().connecting_view().unwrap();
    assert!(!view.is_hub_being_prepared);
    assert!(!client.offer(Action::ModeControl).unwrap().under_way);
}

#[test]
fn a_set_of_tracks_makes_a_destination_of_the_blocks_it_covers() {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    let tracks = fixture.layout.tracks.iter().copied().collect();
    client.act(InteractionInput::Select(Some(Selection::Tracks(tracks))));
    client.act(InteractionInput::Run(Action::DestinationWrap));

    let (&made, data) = client.layout.destinations.iter().next().unwrap();
    assert_eq!(data.name, "Destination 1");
    let blocks: Vec<BlockID> = data.blocks.keys().copied().collect();
    assert_eq!(blocks, [fixture.a, fixture.b]);
    assert!(data.blocks.values().all(Option::is_none));
    assert_eq!(client.selection(), selected(Subject::Destination(made)));
}

#[test]
fn a_destination_made_of_one_block_is_named_as_that_blocks_destination() {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    let block = fixture.layout.blocks[&fixture.a].name.clone();
    for name in [
        format!("{block} destination"),
        format!("{block} destination (2)"),
    ] {
        client.act(InteractionInput::Select(selected(Subject::Block(
            fixture.a,
        ))));
        client.act(InteractionInput::Run(Action::DestinationWrap));
        assert!(
            client
                .layout
                .destinations
                .values()
                .any(|one| one.name == name)
        );
    }
}

/// The pulse motor states a switch's entry maps each branch to, by the way
/// the branch turns.
fn mapped_states(layout: &Layout, switch: SwitchID) -> Vec<(Turn, Vec<PulseState>)> {
    let mappings = layout.switches[&switch].branch_mappings.iter();
    let mut states: Vec<(Turn, Vec<PulseState>)> = mappings
        .map(|mapping| {
            let turn = mapping.branch.turn_from(switch.0.track).unwrap();
            (turn, mapping.slot_states.clone())
        })
        .collect();
    states.sort_by_key(|(turn, _)| {
        [Turn::Left, Turn::Straight, Turn::Right]
            .iter()
            .position(|one| one == turn)
    });
    states
}

/// The pulse motor slot of a switch with this number.
fn slot(switch: SwitchID, slot_number: usize) -> FieldAddress {
    FieldAddress::SwitchSlot {
        switch,
        slot_number,
    }
}

impl Client {
    /// Carries out the layout command an answer at a field address comes
    /// to.
    fn answer(&mut self, address: FieldAddress, answer: FieldAnswer) {
        let command = self.environment().field_command(address, answer);
        self.apply(&command.expect("the address takes the answer"));
    }

    /// The fields of a subject besides its name, those of a group in the
    /// group's place.
    fn fields(&self, subject: Subject) -> Vec<FieldView> {
        let fields = self.environment().fields(subject).into_iter();
        let name = FieldAddress::Name { subject };
        fields
            .filter(|field| field.address != name)
            .flat_map(|field| match field.content {
                FieldContent::Group { fields } => fields,
                _ => vec![field],
            })
            .collect()
    }

    /// The rows of the list field of a subject with this number.
    fn rows(&self, subject: Subject, field_number: usize) -> Vec<RowView> {
        let field = self.fields(subject).swap_remove(field_number);
        match field.content {
            FieldContent::List { rows, .. } => rows,
            other => panic!("no list: {other:?}"),
        }
    }
}

#[test]
fn a_switch_with_two_branches_takes_one_slot_and_then_a_pulse_motor_named_after_it() {
    let stem = track(0, 0, Orientation::NE);
    let switch = SwitchID(toward(stem, Cardinal::E));
    let mut client = Client::new(oval_with_siding().layout);
    client.act(InteractionInput::Select(selected(Subject::Switch(switch))));
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotsCreate),
    );

    // The slot is empty and the branches are mapped all the same.
    assert!(client.layout.pulse_motors.is_empty());
    assert_eq!(client.layout.switches[&switch].pulse_motor_slots, [None]);
    let states = mapped_states(&client.layout, switch);
    let only_states: Vec<&[PulseState]> = states.iter().map(|(_, states)| &states[..]).collect();
    assert_eq!(only_states, [[PulseState::A], [PulseState::B]]);
    assert_eq!(client.selection(), selected(Subject::Switch(switch)));
    let FieldContent::List { actions, .. } = &client.fields(Subject::Switch(switch))[0].content
    else {
        panic!("the slots are a list");
    };
    assert_eq!(actions, &[RowAction::SwitchPulseMotorSlotAdd]);

    // The row of the empty slot offers to create its pulse motor, and the
    // mappings stay.
    let rows = client.rows(Subject::Switch(switch), 0);
    assert_eq!(rows[0].actions, [RowAction::PulseMotorCreate]);
    let mappings = client.layout.switches[&switch].branch_mappings.clone();
    client.answer(
        slot(switch, 0),
        FieldAnswer::Run(RowAction::PulseMotorCreate),
    );
    let names: Vec<&str> = client
        .layout
        .pulse_motors
        .values()
        .map(|one| &*one.name)
        .collect();
    assert_eq!(names, [format!("{switch} motor 1")]);
    let created = *client.layout.pulse_motors.keys().next().unwrap();
    let entry = &client.layout.switches[&switch];
    assert_eq!(entry.pulse_motor_slots, [Some(created)]);
    assert_eq!(entry.branch_mappings, mappings);
    // A slot that has its pulse motor offers none.
    let rows = client.rows(Subject::Switch(switch), 0);
    assert!(rows[0].actions.is_empty());
    let create = FieldAnswer::Run(RowAction::PulseMotorCreate);
    let command = client.environment().field_command(slot(switch, 0), create);
    assert_eq!(command, None);
}

#[test]
fn a_pulse_motor_created_for_a_slot_is_named_by_the_slot_and_told_from_others() {
    let mut layout = Layout::default();
    add_chain(&mut layout, &[ew(0, 0), ew(1, 0)]);
    add_chain(&mut layout, &[ew(0, 0), track(1, 0, Orientation::NW)]);
    add_chain(&mut layout, &[ew(0, 0), track(1, 0, Orientation::SW)]);
    let switch = SwitchID(toward(ew(0, 0), Cardinal::E));
    let mut client = Client::new(layout);
    client.act(InteractionInput::Select(selected(Subject::Switch(switch))));
    // A pulse motor that has the first slot's name already.
    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    let taken = *client.layout.pulse_motors.keys().next().unwrap();
    let data = brickrail_core::layout::hub::PulseMotorData::unbound(format!("{switch} motor 1"));
    client.apply(&LayoutCommand::SetPulseMotor {
        pulse_motor: taken,
        data: Some(data),
    });
    client.act(InteractionInput::Select(selected(Subject::Switch(switch))));
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotsCreate),
    );
    assert_eq!(client.layout.switches[&switch].pulse_motor_slots, [None; 2]);
    use PulseState::{A, B};
    assert_eq!(
        mapped_states(&client.layout, switch),
        [
            (Turn::Left, vec![A, A]),
            (Turn::Straight, vec![B, A]),
            (Turn::Right, vec![B, B]),
        ]
    );

    // The second slot first: its pulse motor is named by the slot's place,
    // and the first slot stays empty.
    let create = FieldAnswer::Run(RowAction::PulseMotorCreate);
    client.answer(slot(switch, 1), create.clone());
    let entry = &client.layout.switches[&switch];
    let second = entry.pulse_motor_slots[1].unwrap();
    assert_eq!(entry.pulse_motor_slots[0], None);
    assert_eq!(
        client.layout.pulse_motors[&second].name,
        format!("{switch} motor 2")
    );
    client.answer(slot(switch, 0), create);
    let first = client.layout.switches[&switch].pulse_motor_slots[0].unwrap();
    assert_ne!(first, taken);
    assert_eq!(
        client.layout.pulse_motors[&first].name,
        format!("{switch} motor 1 (2)")
    );
}

#[test]
fn a_switch_takes_one_more_slot_that_its_mapped_branches_have_at_a() {
    let stem = track(0, 0, Orientation::NE);
    let switch = SwitchID(toward(stem, Cardinal::E));
    let mut client = Client::new(oval_with_siding().layout);
    client.act(InteractionInput::Select(selected(Subject::Switch(switch))));
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotAdd),
    );
    assert_eq!(client.layout.switches[&switch].pulse_motor_slots, [None]);
    assert!(client.layout.switches[&switch].branch_mappings.is_empty());
    assert!(client.layout.pulse_motors.is_empty());

    let mut client = Client::new(oval_with_siding().layout);
    client.act(InteractionInput::Select(selected(Subject::Switch(switch))));
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotsCreate),
    );
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotAdd),
    );
    assert_eq!(client.layout.switches[&switch].pulse_motor_slots, [None; 2]);
    use PulseState::{A, B};
    let states = mapped_states(&client.layout, switch);
    let states: Vec<&[PulseState]> = states.iter().map(|(_, states)| &states[..]).collect();
    assert_eq!(states, [[A, A], [B, A]]);
}

#[test]
fn a_slot_of_a_switch_is_set_to_a_pulse_motor_no_other_slot_of_it_holds() {
    let stem = track(0, 0, Orientation::NE);
    let switch = SwitchID(toward(stem, Cardinal::E));
    let subject = Subject::Switch(switch);
    let mut client = Client::new(oval_with_siding().layout);
    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    let motors: Vec<PulseMotorID> = client.layout.pulse_motors.keys().copied().collect();
    client.act(InteractionInput::Select(selected(subject)));
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotsCreate),
    );
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotAdd),
    );
    let mappings = client.layout.switches[&switch].branch_mappings.clone();

    // A pulse motor goes into a slot that is mapped already.
    let name = |pulse_motor| FieldAnswer::Name(Some(Subject::PulseMotor(pulse_motor)));
    client.answer(slot(switch, 0), name(motors[0]));
    let entry = &client.layout.switches[&switch];
    assert_eq!(entry.pulse_motor_slots, [Some(motors[0]), None]);
    assert_eq!(entry.branch_mappings, mappings);

    // The other slot can take any pulse motor but the one the first holds.
    let candidates = |client: &Client, slot_number: usize| {
        let row = client.rows(subject, 0).swap_remove(slot_number);
        match &row.fields[0].content {
            FieldContent::Reference { candidates, .. } => candidates.clone(),
            other => panic!("no reference: {other:?}"),
        }
    };
    let offered = candidates(&client, 1);
    assert_eq!(offered[0].subject, Subject::PulseMotor(motors[0]));
    assert!(matches!(
        offered[0].refusal,
        Some(LayoutCommandRefusal::Rejected(
            editing::LayoutCommandRejection::PulseMotorInTwoSlots { .. }
        ))
    ));
    assert_eq!(offered[1].refusal, None);
    // What a slot holds is always to be had.
    assert_eq!(candidates(&client, 0)[0].refusal, None);

    // Naming nothing empties the slot, and so does letting go of the pulse
    // motor from the list.
    client.answer(slot(switch, 1), name(motors[1]));
    client.answer(slot(switch, 0), FieldAnswer::Name(None));
    let slots = FieldAddress::SwitchSlots { switch };
    client.answer(slots, FieldAnswer::LetGoOf(Subject::PulseMotor(motors[1])));
    let entry = &client.layout.switches[&switch];
    assert_eq!(entry.pulse_motor_slots, [None; 2]);
    assert_eq!(entry.branch_mappings, mappings);
}

#[test]
fn a_branch_of_a_switch_is_mapped_one_slot_at_a_time() {
    let stem = track(0, 0, Orientation::NE);
    let switch = SwitchID(toward(stem, Cardinal::E));
    let subject = Subject::Switch(switch);
    let mut client = Client::new(oval_with_siding().layout);
    client.act(InteractionInput::Select(selected(subject)));
    // A switch without slots has no branch to map.
    assert_eq!(client.environment().fields(subject).len(), 1);
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotAdd),
    );
    client.answer(
        FieldAddress::SwitchSlots { switch },
        FieldAnswer::Run(RowAction::SwitchPulseMotorSlotAdd),
    );
    // The mappings of its branches are one group beside its slots.
    assert_eq!(client.environment().fields(subject).len(), 2);
    let fields = client.fields(subject);
    assert_eq!(fields.len(), 3);
    let branch = |field: &FieldView| match field.address {
        FieldAddress::SwitchBranch { branch, .. } => branch,
        other => panic!("no branch: {other:?}"),
    };
    let (first, second) = (branch(&fields[1]), branch(&fields[2]));
    let state_of = |branch, slot_number| FieldAddress::SwitchBranchSlot {
        switch,
        branch,
        slot_number,
    };
    let choose = |state| FieldAnswer::Choose(FieldChoice::PulseState(state));
    use PulseState::{A, B};

    // A new mapping starts the other slot at A.
    client.answer(state_of(first, 1), choose(Some(B)));
    let entry = &client.layout.switches[&switch];
    assert_eq!(entry.branch_mappings.len(), 1);
    assert_eq!(entry.branch_mappings[0].slot_states, [A, B]);

    // The other branch may take any states but those of the first.
    client.answer(state_of(second, 0), choose(Some(B)));
    let rows = client.rows(subject, 2);
    let FieldContent::Choice { chosen, options } = &rows[1].fields[1].content else {
        panic!("no choice");
    };
    assert_eq!(*chosen, Some(FieldChoice::PulseState(Some(A))));
    let refusals: Vec<bool> = options.iter().map(|one| one.refusal.is_some()).collect();
    assert_eq!(refusals, [false, false, false]);
    // With its second slot at B too, its first slot at A would map it as
    // the first branch is.
    client.answer(state_of(second, 1), choose(Some(B)));
    let rows = client.rows(subject, 2);
    let FieldContent::Choice { options, .. } = &rows[0].fields[1].content else {
        panic!("no choice");
    };
    assert!(matches!(
        options[1].refusal,
        Some(LayoutCommandRefusal::Rejected(
            editing::LayoutCommandRejection::BranchesMappedAlike { .. }
        ))
    ));

    // No state takes the mapping away.
    client.answer(state_of(first, 0), choose(None));
    assert_eq!(client.layout.switches[&switch].branch_mappings.len(), 1);

    // Without a slot the mapping that is left gives the other its state.
    client.answer(slot(switch, 0), FieldAnswer::RemoveRow);
    let entry = &client.layout.switches[&switch];
    assert_eq!(entry.pulse_motor_slots, [None]);
    assert_eq!(entry.branch_mappings[0].slot_states, [B]);
}

#[test]
fn a_pulse_motor_is_plugged_in_at_the_first_free_port_of_its_hub() {
    let mut client = Client::new(Layout::default());
    client.act(InteractionInput::Run(Action::HubAdd));
    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    let hub = *client.layout.hubs.keys().next().unwrap();
    let motors: Vec<PulseMotorID> = client.layout.pulse_motors.keys().copied().collect();
    let at = |pulse_motor, field| FieldAddress::PulseMotor { pulse_motor, field };
    let name_hub = || FieldAnswer::Name(Some(Subject::Hub(hub)));
    let binding = |client: &Client, pulse_motor| client.layout.pulse_motors[&pulse_motor].binding;

    // Plugged in nowhere a pulse motor has no port to choose.
    assert_eq!(client.fields(Subject::PulseMotor(motors[0])).len(), 4);
    client.answer(at(motors[0], PulseMotorField::Hub), name_hub());
    client.answer(at(motors[1], PulseMotorField::Hub), name_hub());
    assert_eq!(binding(&client, motors[0]).unwrap().port, Port::A);
    assert_eq!(binding(&client, motors[1]).unwrap().port, Port::B);

    // The port another part has is refused, and its own is to be had.
    let fields = client.fields(Subject::PulseMotor(motors[1]));
    assert_eq!(fields.len(), 5);
    let FieldContent::Choice { chosen, options } = &fields[1].content else {
        panic!("no choice");
    };
    assert_eq!(*chosen, Some(FieldChoice::Port(Port::B)));
    let refused: Vec<bool> = options.iter().map(|one| one.refusal.is_some()).collect();
    assert_eq!(refused, [true, false, false, false, false, false]);
    assert_eq!(options[2].label, Label::Verbatim("C".into()));
    let port = FieldAnswer::Choose(FieldChoice::Port(Port::F));
    client.answer(at(motors[1], PulseMotorField::Port), port);
    assert_eq!(binding(&client, motors[1]).unwrap().port, Port::F);

    // The hub it has leaves it where it is, and no hub unplugs it.
    client.answer(at(motors[1], PulseMotorField::Hub), name_hub());
    assert_eq!(binding(&client, motors[1]).unwrap().port, Port::F);
    client.answer(at(motors[1], PulseMotorField::Hub), FieldAnswer::Name(None));
    assert_eq!(binding(&client, motors[1]), None);
}

#[test]
fn a_pulse_motors_pulse_is_typed_and_what_cannot_be_read_comes_to_nothing() {
    let mut client = Client::new(Layout::default());
    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    let pulse_motor = *client.layout.pulse_motors.keys().next().unwrap();
    let at = |field| FieldAddress::PulseMotor { pulse_motor, field };
    let typed = |text: &str| FieldAnswer::Text(text.into());

    let fields = client.fields(Subject::PulseMotor(pulse_motor));
    let values: Vec<&FieldContent> = fields.iter().map(|field| &field.content).collect();
    assert_eq!(
        values[1..],
        [
            &FieldContent::Toggle { on: false },
            &FieldContent::Text {
                value: "0.2".into()
            },
            &FieldContent::BoundedNumber {
                value: 80,
                most: 100
            },
        ]
    );

    client.answer(at(PulseMotorField::Inverted), FieldAnswer::Toggle(true));
    client.answer(at(PulseMotorField::PulseLength), typed(" 1.5 "));
    client.answer(at(PulseMotorField::PulseStrength), typed("100"));
    let data = &client.layout.pulse_motors[&pulse_motor];
    assert!(data.inverted);
    assert_eq!(data.pulse_length.as_millis(), 1500);
    assert_eq!(data.pulse_strength, 100);

    let command = |field, text| client.environment().field_command(at(field), typed(text));
    for text in ["", "fast", "-1", "inf"] {
        assert_eq!(command(PulseMotorField::PulseLength, text), None, "{text}");
    }
    for text in ["", "101", "-1", "+5", "1.5"] {
        assert_eq!(
            command(PulseMotorField::PulseStrength, text),
            None,
            "{text}"
        );
    }
}

#[test]
fn a_hub_takes_its_name_from_those_discovery_has_heard() {
    let mut client = Client::new(Layout::default());
    client.act(InteractionInput::Run(Action::HubAdd));
    let hub = *client.layout.hubs.keys().next().unwrap();
    let subject = Subject::Hub(hub);
    // With nothing heard there is nothing to choose from: only the
    // discovery to ask for, at its field.
    let discovery = FieldAddress::HubDiscovery { hub };
    let discover = FieldAnswer::Run(RowAction::HubsDiscover);
    let operation = |is_under_way| FieldContent::Operation {
        action: RowAction::HubsDiscover,
        is_under_way,
    };
    let fields = client.fields(subject);
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].address, discovery);
    assert_eq!(fields[0].content, operation(false));
    assert_eq!(
        client
            .environment()
            .field_hub_command(discovery, discover.clone()),
        Some(HubCommand::DiscoverHubs)
    );
    client
        .hardware_state
        .apply_change(&HardwareStateChange::HubDiscoveryBegan);
    assert_eq!(client.fields(subject)[0].content, operation(true));

    // A host without a transport has no discovery to ask for.
    client.has_transport = false;
    assert!(client.fields(subject).is_empty());
    assert_eq!(
        client.environment().field_hub_command(discovery, discover),
        None
    );
    client.has_transport = true;

    for hub_name in ["Crab", "Whale"] {
        let hub_name = hub_name.to_string();
        client
            .hardware_state
            .apply_change(&HardwareStateChange::HubDiscovered { hub_name });
    }
    // The hub's name is none of them: the choice is still to make.
    let fields = client.fields(subject);
    let FieldContent::Choice { chosen, options } = &fields[1].content else {
        panic!("no choice");
    };
    assert_eq!(*chosen, None);
    let labels: Vec<&Label> = options.iter().map(|one| &one.label).collect();
    let verbatim = |name: &str| Label::Verbatim(name.into());
    assert_eq!(labels, [&verbatim("Crab"), &verbatim("Whale")]);

    let whale = FieldChoice::DiscoveredHubName("Whale".into());
    let address = FieldAddress::HubDiscoveredName { hub };
    client.answer(address, FieldAnswer::Choose(whale.clone()));
    assert_eq!(client.layout.hubs[&hub].name, "Whale");
    let fields = client.fields(subject);
    let FieldContent::Choice { chosen, .. } = &fields[1].content else {
        panic!("no choice");
    };
    assert_eq!(*chosen, Some(whale));
}

/// The choice field a subject has first: what is chosen and its options.
fn first_choice(client: &Client, subject: Subject) -> (FieldChoice, Vec<ChoiceOption>) {
    let field = client.fields(subject).swap_remove(0);
    match field.content {
        FieldContent::Choice { chosen, options } => (chosen.expect("one is chosen"), options),
        other => panic!("no choice: {other:?}"),
    }
}

#[test]
fn a_track_takes_travel_one_way_named_by_the_heading_of_a_train_that_travels_it() {
    let stem = track(0, 0, Orientation::NE);
    let subject = Subject::Track(stem);
    let mut client = Client::new(oval_with_siding().layout);
    let (chosen, options) = first_choice(&client, subject);
    assert_eq!(chosen, FieldChoice::TrackTravel(TrackTravel::Both));
    // Each is the way along the chord of the curve, not toward a side.
    let headings: Vec<Compass> = options
        .iter()
        .filter_map(|option| match option.label {
            Label::Heading(HeadingLabel::TrackTravelOnly, heading) => Some(heading),
            _ => None,
        })
        .collect();
    // The curve joins the north and east sides of its cell.
    assert_eq!(headings, [Compass::NW, Compass::SE]);

    let only_first = FieldChoice::TrackTravel(TrackTravel::Only(TrackDirection::First));
    let address = FieldAddress::TrackTravel { track: stem };
    client.answer(address, FieldAnswer::Choose(only_first.clone()));
    let prohibited: Vec<&DirectedTrackID> = client.layout.prohibited_directions.iter().collect();
    assert_eq!(
        prohibited,
        [&DirectedTrackID::new(stem, TrackDirection::Last)]
    );
    assert_eq!(first_choice(&client, subject).0, only_first);
}

#[test]
fn a_marker_takes_its_colour() {
    let stem = track(0, 0, Orientation::NE);
    let mut client = Client::new(oval_with_siding().layout);
    assert!(client.fields(Subject::Marker(stem)).is_empty());
    client.act(InteractionInput::Select(selected(Subject::Track(stem))));
    client.act(InteractionInput::Run(Action::MarkerAdd));

    let (chosen, options) = first_choice(&client, Subject::Marker(stem));
    assert_eq!(chosen, FieldChoice::MarkerColor(MarkerColor::None));
    assert_eq!(options.len(), 8);
    let address = FieldAddress::MarkerColor { track: stem };
    let blue = FieldChoice::MarkerColor(MarkerColor::Blue);
    client.answer(address, FieldAnswer::Choose(blue.clone()));
    assert_eq!(client.layout.markers[&stem].color, MarkerColor::Blue);
    assert_eq!(first_choice(&client, Subject::Marker(stem)).0, blue);
}

/// The list field of a subject with this number: its rows and what adds one.
fn list(client: &Client, subject: Subject, field_number: usize) -> (Vec<RowView>, FieldView) {
    match client.fields(subject).swap_remove(field_number).content {
        FieldContent::List { rows, add, .. } => (rows, *add.expect("the list takes rows")),
        other => panic!("no list: {other:?}"),
    }
}

#[test]
fn a_destination_takes_blocks_by_a_pick_and_each_the_way_it_is_reached() {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    let destination = DestinationID(1);
    let subject = Subject::Destination(destination);
    let data = Destination {
        name: "Platforms".into(),
        ..Destination::for_blocks([fixture.a, fixture.b])
    };
    let data = Some(data);
    client.apply(&LayoutCommand::SetDestination { destination, data });

    let (rows, add) = list(&client, subject, 0);
    let FieldContent::Reference {
        candidates, pick, ..
    } = add.content
    else {
        panic!("no reference");
    };
    assert!(candidates.is_empty());
    let pick = pick.expect("a block is picked").pick;
    assert_eq!(pick, Pick::DestinationBlock { destination });

    // A block is reached any way round, or with one of its headings.
    assert_eq!(rows.len(), 2);
    let FieldContent::Choice { chosen, options } = &rows[0].fields[1].content else {
        panic!("no choice");
    };
    assert_eq!(*chosen, Some(FieldChoice::DestinationWay(None)));
    let headings: Vec<Compass> = options
        .iter()
        .filter_map(|option| match option.label {
            Label::Heading(HeadingLabel::DestinationWayFacing, heading) => Some(heading),
            _ => None,
        })
        .collect();
    assert_eq!(options.len(), 3);
    assert!(headings == [Compass::E, Compass::W] || headings == [Compass::W, Compass::E]);

    let aligned = FieldChoice::DestinationWay(Some(BlockDirection::Aligned));
    client.answer(rows[0].address, FieldAnswer::Choose(aligned));
    client.answer(rows[1].address, FieldAnswer::RemoveRow);
    let blocks = &client.layout.destinations[&destination].blocks;
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[&fixture.a], Some(BlockDirection::Aligned));

    let blocks_address = FieldAddress::DestinationBlocks { destination };
    let let_go = |block| FieldAnswer::LetGoOf(Subject::Block(block));
    let command = client
        .environment()
        .field_command(blocks_address, let_go(fixture.b));
    assert_eq!(command, None);
    client.answer(blocks_address, let_go(fixture.a));
    assert!(client.layout.destinations[&destination].blocks.is_empty());
}

#[test]
fn a_schedule_stops_at_a_destination_again_and_a_random_policy_names_each_once() {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    let [first, second] = [DestinationID(1), DestinationID(2)];
    for (destination, block) in [(first, fixture.a), (second, fixture.b)] {
        let data = Some(Destination {
            name: destination.0.to_string(),
            ..Destination::for_block(block)
        });
        client.apply(&LayoutCommand::SetDestination { destination, data });
    }
    client.act(InteractionInput::Run(Action::StrategyAdd));
    let strategy = *client.layout.strategies.keys().next().unwrap();
    let subject = Subject::Strategy(strategy);
    let at = |field| FieldAddress::Strategy { strategy, field };
    let kind = |kind| FieldAnswer::Choose(FieldChoice::StrategyKind(kind));
    let add = |destination| FieldAnswer::AddRow(Subject::Destination(destination));
    let stops = |client: &Client| client.layout.strategies[&strategy].destinations().to_vec();
    let candidates = |client: &Client| {
        let field_number = client.fields(subject).len() - 1;
        let (_, add) = list(client, subject, field_number);
        let FieldContent::Reference {
            candidates,
            unavailable,
            pick,
            ..
        } = add.content
        else {
            panic!("no reference");
        };
        let pick = pick.expect("a block is picked").pick;
        assert_eq!(pick, Pick::StrategyStop { strategy });
        (candidates.len(), unavailable.is_some())
    };

    client.answer(at(StrategyField::Kind), kind(StrategyKind::Schedule));
    for destination in [first, second, first] {
        client.answer(at(StrategyField::Stops), add(destination));
    }
    assert_eq!(stops(&client), [first, second, first]);
    assert_eq!(candidates(&client), (2, false));
    // A schedule has no seed, and its stops change places.
    assert_eq!(client.fields(subject).len(), 3);
    let rows = client.rows(subject, 2);
    let movable: Vec<(bool, bool)> = rows
        .iter()
        .map(|row| (row.movable_up, row.movable_down))
        .collect();
    assert_eq!(movable, [(false, true), (true, true), (true, false)]);
    client.answer(rows[2].address, FieldAnswer::MoveRowUp);
    assert_eq!(stops(&client), [first, first, second]);
    client.answer(rows[0].address, FieldAnswer::RemoveRow);
    assert_eq!(stops(&client), [first, second]);

    // A random policy has a seed, keeps no order and names each once.
    client.answer(at(StrategyField::Kind), kind(StrategyKind::Random));
    client.answer(at(StrategyField::Seed), FieldAnswer::Text("7".into()));
    client.answer(at(StrategyField::Dwell), FieldAnswer::Text("2.5".into()));
    let data = &client.layout.strategies[&strategy];
    assert_eq!(data.dwell().as_millis(), 2500);
    assert!(matches!(
        data.policy,
        StrategyPolicy::Random { seed: 7, .. }
    ));
    assert_eq!(client.fields(subject).len(), 4);
    assert!(client.rows(subject, 3).iter().all(|row| !row.movable_up));
    assert_eq!(candidates(&client), (0, true));
    let again = client
        .environment()
        .field_command(at(StrategyField::Stops), add(first));
    assert_eq!(again, None);

    let let_go = FieldAnswer::LetGoOf(Subject::Destination(first));
    client.answer(at(StrategyField::Stops), let_go);
    assert_eq!(stops(&client), [second]);
    assert_eq!(candidates(&client), (1, false));
}

#[test]
fn a_block_takes_the_way_trains_wait_in_it_and_the_speed_they_pass_at() {
    let fixture = straight_two_blocks();
    let block = fixture.a;
    let subject = Subject::Block(block);
    let mut client = Client::new(fixture.layout.clone());
    let fields = client.fields(subject);
    let at = |field| FieldAddress::Block { block, field };
    let addresses: Vec<FieldAddress> = fields.iter().map(|field| field.address).collect();
    let passing = BlockField::PassthroughSpeed;
    assert_eq!(
        addresses,
        [
            at(BlockField::Waiting),
            at(BlockField::Reversing),
            at(passing(BlockDirection::Against)),
            at(passing(BlockDirection::Aligned)),
        ]
    );
    // The speed of each way of travelling is called by the way it leads.
    let headings = client.layout.headings(block).unwrap();
    let label = Label::Heading(HeadingLabel::BlockPassthroughSpeed, headings.against);
    assert_eq!(fields[2].label, Some(label));

    let waiting = |waiting| FieldAnswer::Choose(FieldChoice::BlockWaiting(waiting));
    let only_aligned = BlockWaiting::Only(BlockDirection::Aligned);
    client.answer(at(BlockField::Waiting), waiting(only_aligned));
    let data = &client.layout.blocks[&block];
    let passthrough_only: Vec<&BlockDirection> = data.passthrough_only.iter().collect();
    assert_eq!(passthrough_only, [&BlockDirection::Against]);
    let chosen = FieldChoice::BlockWaiting(only_aligned);
    assert_eq!(first_choice(&client, subject).0, chosen);

    client.answer(at(BlockField::Waiting), waiting(BlockWaiting::Neither));
    assert_eq!(client.layout.blocks[&block].passthrough_only.len(), 2);
    client.answer(at(BlockField::Reversing), FieldAnswer::Toggle(false));
    let slow = FieldAnswer::Choose(FieldChoice::TrainSpeed(TrainSpeed::Slow));
    client.answer(at(passing(BlockDirection::Against)), slow);
    let data = &client.layout.blocks[&block];
    assert!(data.non_reversible);
    assert_eq!(data.against.passthrough_speed, TrainSpeed::Slow);
    assert_ne!(data.aligned.passthrough_speed, TrainSpeed::Slow);
}

#[test]
fn a_train_takes_a_strategy_a_home_by_a_pick_and_its_hardware() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.act(InteractionInput::Run(Action::StrategyAdd));
    let strategy = *client.layout.strategies.keys().next().unwrap();
    client.act(InteractionInput::Run(Action::HubAdd));
    let hub = *client.layout.hubs.keys().next().unwrap();
    client.act(InteractionInput::Run(Action::TrainAdd));
    let train = *client.layout.trains.keys().next().unwrap();
    let subject = Subject::Train(train);
    let at = |field| FieldAddress::Train { train, field };
    let default_strategy = client.layout.default_strategy.map(Subject::Strategy);

    let fields = client.fields(subject);
    let FieldContent::Reference {
        names,
        fallback,
        candidates,
        ..
    } = &fields[0].content
    else {
        panic!("no reference");
    };
    // The default strategy stands in for one of its own.
    assert_eq!((*names, *fallback), (None, default_strategy));
    assert_eq!(candidates.len(), 1);
    let FieldContent::Reference { pick, .. } = &fields[1].content else {
        panic!("no reference");
    };
    let pick = pick.as_ref().expect("a home is picked").pick;
    assert_eq!(pick, Pick::Home { train });

    let named = |subject| FieldAnswer::Name(Some(subject));
    client.answer(at(TrainField::Strategy), named(Subject::Strategy(strategy)));
    assert_eq!(client.layout.trains[&train].strategy, Some(strategy));
    client.answer(at(TrainField::Strategy), FieldAnswer::Name(None));
    assert_eq!(client.layout.trains[&train].strategy, None);

    // The sensor and each new motor take the next free port of the hub.
    let add_motor = FieldAnswer::Run(RowAction::TrainMotorAdd);
    client.answer(at(TrainField::SensorHub), named(Subject::Hub(hub)));
    client.answer(at(TrainField::Motors), add_motor.clone());
    client.answer(at(TrainField::Motors), add_motor);
    let motor = |motor_number, field| FieldAddress::TrainMotor {
        train,
        motor_number,
        field,
    };
    client.answer(motor(0, TrainMotorField::Hub), named(Subject::Hub(hub)));
    client.answer(
        motor(1, TrainMotorField::Inverted),
        FieldAnswer::Toggle(true),
    );
    let hardware = &client.layout.trains[&train].hardware;
    let port = |binding: Option<Binding>| binding.map(|binding| binding.port);
    assert_eq!(port(hardware.sensor_binding), Some(Port::A));
    assert_eq!(port(hardware.motors[0].binding), Some(Port::B));
    assert_eq!(
        (hardware.motors[1].binding, hardware.motors[1].inverted),
        (None, true)
    );
    let rows = client.rows(subject, 4);
    let title = Label::Numbered(NumberedLabel::TrainMotorTitle, 2);
    assert_eq!(rows[1].title, Some(title));

    // A motor outlives its hub: it is unbound, not taken out.
    client.answer(
        at(TrainField::Motors),
        FieldAnswer::LetGoOf(Subject::Hub(hub)),
    );
    assert_eq!(
        client.layout.trains[&train].hardware.motors[0].binding,
        None
    );
    client.answer(motor(0, TrainMotorField::Row), FieldAnswer::RemoveRow);
    assert_eq!(client.layout.trains[&train].hardware.motors.len(), 1);

    let typed = |text: &str| FieldAnswer::Text(text.into());
    let slow = at(TrainField::Speed(SpeedPart::Slow));
    let acceleration = at(TrainField::Speed(SpeedPart::Acceleration));
    client.answer(slow, typed("25"));
    client.answer(acceleration, typed("255"));
    let speeds = client.layout.trains[&train].hardware.speed_configuration;
    assert_eq!((speeds.slow, speeds.acceleration), (25, 255));
    assert_eq!(client.environment().field_command(slow, typed("101")), None);
}

#[test]
fn a_part_plugged_into_no_hub_offers_to_create_the_hub_it_is_plugged_into() {
    let mut client = Client::new(straight_two_blocks().layout);
    client.act(InteractionInput::Run(Action::TrainAdd));
    let train = *client.layout.trains.keys().next_back().unwrap();
    let subject = Subject::Train(train);
    let sensor_hub = FieldAddress::Train {
        train,
        field: TrainField::SensorHub,
    };
    let motor_hub = FieldAddress::TrainMotor {
        train,
        motor_number: 0,
        field: TrainMotorField::Hub,
    };
    let motors = FieldAddress::Train {
        train,
        field: TrainField::Motors,
    };
    client.answer(motors, FieldAnswer::Run(RowAction::TrainMotorAdd));
    let offered = |client: &Client, address: FieldAddress| {
        let of_rows = |field: &FieldView| match &field.content {
            FieldContent::List { rows, .. } => {
                rows.iter().flat_map(|row| row.fields.clone()).collect()
            }
            _ => Vec::new(),
        };
        let fields = client.fields(subject);
        let of_motors: Vec<FieldView> = fields.iter().flat_map(of_rows).collect();
        let mut fields = fields.into_iter().chain(of_motors);
        let field = fields.find(|field| field.address == address);
        match field.expect("the field shows").content {
            FieldContent::Reference { actions, .. } => actions,
            other => panic!("no reference: {other:?}"),
        }
    };
    let create = FieldAnswer::Run(RowAction::HubCreate);
    assert_eq!(offered(&client, sensor_hub), [RowAction::HubCreate]);
    assert_eq!(offered(&client, motor_hub), [RowAction::HubCreate]);

    // Each takes a hub of its own, named as a new hub is, at its first port.
    client.answer(sensor_hub, create.clone());
    client.answer(motor_hub, create.clone());
    let names: Vec<&str> = client.layout.hubs.values().map(|hub| &*hub.name).collect();
    assert_eq!(names, ["Hub 1", "Hub 2"]);
    let hubs: Vec<HubID> = client.layout.hubs.keys().copied().collect();
    let hardware = &client.layout.trains[&train].hardware;
    let bound = |hub| Some(Binding { hub, port: Port::A });
    assert_eq!(hardware.sensor_binding, bound(hubs[0]));
    assert_eq!(hardware.motors[0].binding, bound(hubs[1]));
    assert_eq!(client.selection(), selected(subject));

    // A part that is plugged in offers none.
    assert!(offered(&client, sensor_hub).is_empty());
    let command = client
        .environment()
        .field_command(motor_hub, create.clone());
    assert_eq!(command, None);

    client.act(InteractionInput::Run(Action::PulseMotorAdd));
    let pulse_motor = *client.layout.pulse_motors.keys().next().unwrap();
    let pulse_motor_hub = FieldAddress::PulseMotor {
        pulse_motor,
        field: PulseMotorField::Hub,
    };
    client.answer(pulse_motor_hub, create);
    let binding = client.layout.pulse_motors[&pulse_motor].binding;
    assert_eq!(client.layout.hubs.len(), 3);
    assert_eq!(binding.map(|binding| binding.port), Some(Port::A));
}

#[test]
fn a_subject_of_a_named_kind_has_its_name_first_and_takes_another_that_is_not_empty() {
    let fixture = straight_two_blocks();
    let mut client = Client::new(fixture.layout.clone());
    client.act(InteractionInput::Run(Action::HubAdd));
    let hub = Subject::Hub(*client.layout.hubs.keys().next().unwrap());
    let block = Subject::Block(fixture.a);
    for subject in [hub, block] {
        let address = FieldAddress::Name { subject };
        let typed = |text: &str| FieldAnswer::Text(text.into());
        client.answer(address, typed("  Quay "));
        let first = client.environment().fields(subject).swap_remove(0);
        assert_eq!(first.address, address);
        let value = "Quay".to_string();
        assert_eq!(first.content, FieldContent::Text { value });
        assert_eq!(subject_name(&client.layout, subject), Some("Quay"));
        assert_eq!(
            client.environment().field_command(address, typed("  ")),
            None
        );
    }

    // A track has no name.
    let track = Subject::Track(ew(5, 0));
    assert_eq!(subject_name(&client.layout, track), None);
    let name = FieldAddress::Name { subject: track };
    let fields = client.environment().fields(track);
    assert!(fields.iter().all(|field| field.address != name));
}

#[test]
fn a_subject_is_called_by_its_name_or_by_its_kind_and_id() {
    let (mut client, fixture) = with_train_at_home();
    let train = Subject::Train(fixture.train);
    let title = |client: &Client, subject| client.environment().description(subject).title;
    assert_eq!(title(&client, train), SubjectTitle::Named("red".into()));
    let track = ew(5, 0);
    let unnamed = SubjectTitle::Unnamed {
        kind: SubjectKind::Track,
        id: track.to_string(),
    };
    assert_eq!(title(&client, Subject::Track(track)), unnamed);

    // A train without a home is marked, and so is the default strategy.
    let marks = |client: &Client, subject| client.environment().marks(subject);
    assert_eq!(marks(&client, train), []);
    let home = FieldAddress::Train {
        train: fixture.train,
        field: TrainField::Home,
    };
    client.answer(home, FieldAnswer::Name(None));
    assert_eq!(marks(&client, train), [Mark::TrainNotPlaced]);
    client.act(InteractionInput::Run(Action::StrategyAdd));
    let strategy = *client.layout.strategies.keys().next().unwrap();
    let is_default = client.layout.default_strategy == Some(strategy);
    let marked = marks(&client, Subject::Strategy(strategy)) == [Mark::StrategyDefault];
    assert_eq!(marked, is_default);
}

#[test]
fn the_inventory_lists_every_kind_in_a_section_with_what_creates_one() {
    let fixture = straight_two_blocks();
    let client = Client::new(fixture.layout.clone());
    let sections = client.environment().inventory();
    let trains = &sections[0];
    assert_eq!(trains.kind, SubjectKind::Train);
    assert_eq!(trains.create, Some(Action::TrainAdd));
    assert!(trains.starts_unfolded);
    let rows: Vec<(Subject, &SubjectTitle)> = trains
        .rows
        .iter()
        .map(|row| (row.subject, &row.title))
        .collect();
    let red = SubjectTitle::Named("red".into());
    assert_eq!(rows, [(Subject::Train(fixture.train), &red)]);

    // What is made of tracks is created from a selection.
    let of_kind = |kind| {
        sections
            .iter()
            .find(|section| section.kind == kind)
            .unwrap()
    };
    let blocks = of_kind(SubjectKind::Block);
    assert_eq!((blocks.create, blocks.starts_unfolded), (None, true));
    assert_eq!(blocks.rows.len(), 2);
    let tracks = of_kind(SubjectKind::Track);
    assert_eq!((tracks.create, tracks.starts_unfolded), (None, false));
    assert_eq!(tracks.rows.len(), client.layout.tracks.len());
    assert!(sections.iter().all(|one| one.kind != SubjectKind::Slot));
}

#[test]
fn control_state_shows_as_status_while_control_runs_and_a_hubs_always() {
    let (mut client, fixture) = with_train_at_home();
    client.act(InteractionInput::Run(Action::HubAdd));
    let hub = Subject::Hub(*client.layout.hubs.keys().next().unwrap());
    let train = Subject::Train(fixture.train);
    let labels = |client: &Client, subject| -> Vec<StatusLabel> {
        let status = client.environment().status(subject);
        status.iter().map(|slot| slot.label).collect()
    };
    assert_eq!(labels(&client, train), []);
    assert_eq!(labels(&client, Subject::Block(fixture.a)), []);
    let disconnected = StatusSlot {
        label: StatusLabel::HubState,
        needs_attention: false,
        parts: vec![StatusPart::HubState(HubState::Disconnected)],
    };
    assert_eq!(client.environment().status(hub), [disconnected]);

    client.mode = VIRTUAL_RUN;
    assert_eq!(
        labels(&client, train),
        [
            StatusLabel::TrainLeg,
            StatusLabel::TrainPlan,
            StatusLabel::TrainStrategy
        ]
    );
    let status = client.environment().status(train);
    // It stands in a block with a heading, bound for nothing.
    let standing = StatusPart::Word(StatusWord::TrainStanding);
    assert_eq!(status[0].parts[0], standing);
    assert!(matches!(
        status[0].parts[1..],
        [
            StatusPart::Subject(Subject::Block(_)),
            StatusPart::Heading(_)
        ]
    ));
    let unbound = StatusPart::Word(StatusWord::TrainUnbound);
    assert_eq!(status[1].parts, [unbound]);
    // The block it stands in is held by it.
    let held = StatusSlot {
        label: StatusLabel::BlockOccupancy,
        needs_attention: false,
        parts: vec![
            StatusPart::Word(StatusWord::BlockHeld),
            StatusPart::Subject(train),
        ],
    };
    let block = Subject::Block(fixture.a);
    assert_eq!(client.environment().status(block), [held]);
}

#[test]
fn an_action_a_request_and_a_hint_are_named_for_the_ui_to_put_in_words() {
    let (mut client, fixture) = with_train_at_home();
    let train = Subject::Train(fixture.train);
    let red = SubjectTitle::Named("red".into());

    // Every kind of subject is deleted under one name. A train is not moved
    // as tracks are: it is teleported.
    client.act(InteractionInput::Select(selected(train)));
    let label = |client: &Client, action| client.offer(action).unwrap().label;
    let named = ActionWording::Named;
    assert_eq!(
        label(&client, Action::DeleteTrain),
        named(ActionLabel::Delete)
    );
    assert_eq!(
        label(&client, Action::TrainRelocate),
        named(ActionLabel::TrainTeleport)
    );
    // What a set of tracks covers is taken away by kind, so many of each.
    let tracks = [ew(1, 0), ew(2, 0)].into_iter().collect();
    let set = Some(Selection::Tracks(tracks));
    client.act(InteractionInput::Select(set));
    let two_tracks = ActionWording::Counted(CountedActionLabel::TrackDelete, 2);
    assert_eq!(label(&client, Action::DeleteTracks), two_tracks);

    // An action of the other mode alone says so, but for the run's toggle.
    client.mode = VIRTUAL_RUN;
    assert!(client.offer(Action::LayoutRevert).unwrap().other_mode_only);
    assert!(
        !client
            .offer(Action::VirtualOnlyToggle)
            .unwrap()
            .other_mode_only
    );
    assert!(!client.offer(Action::TrainsStop).unwrap().other_mode_only);

    let layout = &client.layout;
    let home = Request::Pick(Pick::Home {
        train: fixture.train,
    });
    let prompt = RequestPrompt::ForTrain(TrainPromptLabel::TrainHome, red.clone());
    assert_eq!(request_prompt(layout, &home), prompt);
    let wording = |hint| hint_wording(layout, &hint);
    assert_eq!(
        wording(Hint::Request(home)),
        Some(HintWording::Prompt(prompt))
    );
    let stroke = HintWording::Named(HintLabel::Stroke);
    assert_eq!(wording(Hint::Stroke), Some(stroke));
    let ring = Hint::Handle(Handle::HomeRing(fixture.train));
    assert_eq!(wording(ring), Some(HintWording::HomeOf(red.clone())));
    let symbol = Hint::Handle(Handle::Symbol(fixture.train));
    assert_eq!(wording(symbol), Some(HintWording::Title(red)));
    // Several subjects have no one name.
    let both = vec![Subject::Block(fixture.a), Subject::Block(fixture.b)];
    assert_eq!(wording(Hint::Subjects(both)), None);
}

#[test]
fn a_switch_is_thrown_among_the_branches_that_can_be_set() {
    let mut layout = oval_with_siding().layout;
    let switch = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let subject = Subject::Switch(switch);
    let throw = InteractionInput::Run(Action::SwitchThrow);
    let position_status = |part| StatusSlot {
        label: StatusLabel::SwitchPosition,
        needs_attention: false,
        parts: vec![part],
    };

    // A switch that nothing moves has no position and is not thrown.
    let mut client = Client::new(layout.clone());
    client.mode = VIRTUAL_RUN;
    client.input(InteractionInput::Select(selected(subject)));
    assert_eq!(client.offer(Action::SwitchThrow), None);
    assert_eq!(client.input(throw.clone()), []);
    let no_position = StatusPart::Word(StatusWord::SwitchNoPosition);
    assert_eq!(
        client.environment().status(subject),
        [position_status(no_position)]
    );

    // One with a pulse motor that is unknown is thrown to its first branch,
    // and from there to the next.
    pulse_motor_for_each_switch(&mut layout);
    let pulse_motor = layout.switches[&switch].pulse_motor_slots[0].unwrap();
    let branches = layout.branches(switch);
    let mut client = Client::new(layout);
    client.mode = VIRTUAL_RUN;
    client.input(InteractionInput::Select(selected(subject)));
    assert_eq!(client.offer(Action::SwitchThrow).unwrap().reason, None);
    assert_eq!(
        client.environment().status(subject),
        [position_status(no_position)]
    );
    let set_to = |position| {
        let command = ControlCommand::SetSwitch { switch, position };
        [InteractionEffect::SendControlCommand(command)]
    };
    assert_eq!(client.input(throw.clone()), set_to(branches[0]));
    // The pulse motor shows the state it is in, and that no leg holds it.
    let motor_status = |client: &Client| -> Vec<(StatusLabel, Vec<StatusPart>)> {
        let status = client
            .environment()
            .status(Subject::PulseMotor(pulse_motor));
        status
            .into_iter()
            .map(|slot| (slot.label, slot.parts))
            .collect()
    };
    let free = StatusPart::Word(StatusWord::PulseMotorFree);
    let shows = |state| {
        [
            (StatusLabel::PulseMotorState, vec![state]),
            (StatusLabel::PulseMotorHold, vec![free]),
        ]
    };
    let unknown = StatusPart::Word(StatusWord::PulseMotorUnknown);
    assert_eq!(motor_status(&client), shows(unknown));
    client
        .state
        .pulse_motor_states
        .insert(pulse_motor, PulseState::A);
    assert_eq!(
        motor_status(&client),
        shows(StatusPart::PulseState(PulseState::A))
    );
    assert_eq!(client.input(throw.clone()), set_to(branches[1]));
    let turn = branches[0].turn_from(switch.0.track).unwrap();
    assert_eq!(
        client.environment().status(subject),
        [position_status(StatusPart::Turn(turn))]
    );
    client
        .state
        .pulse_motor_states
        .insert(pulse_motor, PulseState::B);
    assert_eq!(client.input(throw), set_to(branches[0]));
}
