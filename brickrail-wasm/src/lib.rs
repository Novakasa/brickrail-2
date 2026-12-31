//! The WebAssembly wrapper: the core's session, mirrors and geometry queries
//! as the web UI calls them. Values cross the boundary as JSON, the
//! same encoding the socket to a native host uses. No logic lives here.
//!
//! A malformed argument is an `Err` and reaches JavaScript as an exception. A
//! rejected command is an answer, not an error: it comes back as data.

use brickrail_core::editing::LayoutCommand;
use brickrail_core::geometry::Compass;
use brickrail_core::hardware::{HardwareMirror, HardwareStateChange};
use brickrail_core::interaction::descriptions::{hint_wording, request_prompt, subject_title};
use brickrail_core::interaction::request::Request;
use brickrail_core::interaction::world::{self, ClientWorld, InteractionEnvironment};
use brickrail_core::interaction::{SubjectKind, state};
use brickrail_core::layout::switch::PulseMotorStates;
use brickrail_core::layout::{Layout, LayoutChange};
use brickrail_core::persistent::PersistentState;
use brickrail_core::primitives::{HubID, SwitchID};
use brickrail_core::session::{self, SessionInput, SessionMode};
use brickrail_core::simulation::{SimulationState, StateEvent};
use brickrail_core::stored;
use brickrail_core::time::Time;
use glam::Vec2;
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

fn parse<T: DeserializeOwned>(json: &str) -> Result<T, String> {
    serde_json::from_str(json).map_err(|error| error.to_string())
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("core values serialize to JSON")
}

/// The session: what the browser embeds when it is the host that owns the
/// layout.
#[wasm_bindgen]
pub struct Session {
    inner: session::Session,
}

#[wasm_bindgen]
impl Session {
    /// Opens a layout from the documents of the host's layout store, in
    /// edit mode: the layout in its stored form and, where the store has
    /// it, the persistent state. `unsaved` says the layout is a working
    /// copy that differs from its saved copy. Persistent state that cannot
    /// be read is left out, as the cache it is; a layout that cannot be
    /// read is an error that says why.
    #[wasm_bindgen(constructor)]
    pub fn new(layout: &str, state: Option<String>, unsaved: bool) -> Result<Session, String> {
        let layout = stored::decode_layout(layout).map_err(|error| error.to_string())?;
        let state = state
            .and_then(|state| stored::decode_state(&state).ok())
            .unwrap_or_default();
        let inner = if unsaved {
            session::Session::new_with_unsaved_layout(layout, state)
        } else {
            session::Session::new(layout, state)
        };
        Ok(Session { inner })
    }

    /// The `SessionSnapshot` a client starts from: the layout, whether it has
    /// unsaved changes and, in control mode, the control state.
    pub fn snapshot(&self) -> String {
        json(&self.inner.snapshot())
    }

    /// Handles an `SessionInput` at `now`, in milliseconds on the host's clock.
    /// Answers the `SessionOutcome`.
    pub fn handle(&mut self, now: f64, input: &str) -> Result<String, String> {
        let input: SessionInput = parse(input)?;
        let now = Time::from_millis(now.max(0.0) as u64);
        Ok(json(&self.inner.handle_input(now, input)))
    }

    /// The layout in its stored form, for the host's layout store.
    pub fn layout(&self) -> String {
        stored::encode_layout(self.inner.layout())
    }

    /// Persistent state in its stored form, for the host's layout store.
    pub fn state(&self) -> String {
        stored::encode_state(&self.inner.persistent_state())
    }

    /// Whether control runs.
    #[wasm_bindgen(js_name = inControl)]
    pub fn in_control(&self) -> bool {
        self.inner.is_in_control_mode()
    }

    /// Whether the layout differs from what was last saved.
    pub fn has_unsaved_changes(&self) -> bool {
        self.inner.has_unsaved_changes()
    }

    /// Records that the layout as it stands has been saved.
    #[wasm_bindgen(js_name = markSaved)]
    pub fn mark_saved(&mut self) {
        self.inner.mark_layout_saved();
    }
}

/// The stored form of an empty layout: what a new layout starts as.
#[wasm_bindgen(js_name = emptyLayout)]
pub fn empty_layout() -> String {
    stored::encode_layout(&Layout::default())
}

/// Checks that `text` is a layout in its stored form, as an import must be.
/// The error says why it is not.
#[wasm_bindgen(js_name = checkLayout)]
pub fn check_layout(text: &str) -> Result<(), String> {
    stored::decode_layout(text)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Control state that changes only by applying state events.
#[wasm_bindgen]
pub struct StateMirror {
    state: SimulationState,
}

#[wasm_bindgen]
impl StateMirror {
    /// Starts from the control state control began with, or a snapshot's.
    #[wasm_bindgen(constructor)]
    pub fn new(state: &str) -> Result<StateMirror, String> {
        Ok(StateMirror {
            state: parse(state)?,
        })
    }

    /// Applies a list of `StateEvent`s in order.
    pub fn apply(&mut self, events: &str) -> Result<(), String> {
        let events: Vec<StateEvent> = parse(events)?;
        for event in &events {
            self.state
                .apply_state_event(event)
                .map_err(|error| format!("the mirror is out of step: {error:?}"))?;
        }
        Ok(())
    }
}

/// A layout that changes only by applying layout changes, with the queries
/// the UI runs against it.
#[wasm_bindgen]
pub struct LayoutMirror {
    layout: Layout,
}

#[wasm_bindgen]
impl LayoutMirror {
    /// Starts from a layout snapshot.
    #[wasm_bindgen(constructor)]
    pub fn new(layout: &str) -> Result<LayoutMirror, String> {
        Ok(LayoutMirror {
            layout: parse(layout)?,
        })
    }

    /// The control state control would begin with on this layout, given a
    /// `PersistentState`: what edit mode shows of where the trains stand and
    /// how the switches are set.
    pub fn resting(&self, persistent: &str) -> Result<StateMirror, String> {
        let persistent: PersistentState = parse(persistent)?;
        Ok(StateMirror {
            state: self.layout.resting_state(&persistent),
        })
    }

    /// Applies a list of `LayoutChange`s in order.
    pub fn apply(&mut self, changes: &str) -> Result<(), String> {
        let changes: Vec<LayoutChange> = parse(changes)?;
        self.layout
            .apply_changes(&changes)
            .map_err(|error| format!("the mirror is out of step: {error:?}"))
    }

    /// Why a `LayoutCommand` is not to be had as the layout stands and in
    /// the mode the session is in: an `Option<Refusal>`.
    pub fn refusal(&self, command: &str, status: &SessionStatus) -> Result<String, String> {
        let command: LayoutCommand = parse(command)?;
        let resolved = world::resolve(&self.layout, status.mode, &command);
        Ok(json(&resolved.err()))
    }

    /// What a `Request` asks: a `RequestPrompt`.
    pub fn prompt(&self, request: &str) -> Result<String, String> {
        let request: Request = parse(request)?;
        Ok(json(&request_prompt(&self.layout, &request)))
    }

    /// A `Hint` as the status bar says it: an `Option<HintWording>`.
    #[wasm_bindgen(js_name = hintWording)]
    pub fn hint_wording(&self, hint: &str) -> Result<String, String> {
        let hint: state::Hint = parse(hint)?;
        Ok(json(&hint_wording(&self.layout, &hint)))
    }

    /// What a `Subject` is called: a `SubjectTitle`.
    pub fn title(&self, subject: &str) -> Result<String, String> {
        Ok(json(&subject_title(&self.layout, parse(subject)?)))
    }

    /// The layout as a renderer draws it: a `LayoutView`, with every switch
    /// at its default branch.
    pub fn view(&self) -> String {
        json(&self.layout.layout_view(&PulseMotorStates::new()))
    }

    /// The layout as a renderer draws it given control state, that of
    /// control mode or the resting one of edit mode: a `LayoutView` with its
    /// switches as that state has them set and each train's shape reaching
    /// to where the train is.
    #[wasm_bindgen(js_name = viewIn)]
    pub fn view_in(&self, state: &StateMirror) -> String {
        json(&self.layout.layout_view_in_state(&state.state))
    }

    /// Control state as a renderer draws it: a `ControlView`.
    #[wasm_bindgen(js_name = controlView)]
    pub fn control_view(&self, state: &StateMirror) -> String {
        json(&self.layout.control_view(&state.state))
    }

    /// What the layout defines beside the track, for the panels to show and
    /// edit: its blocks, markers, trains, destinations, strategies, hubs,
    /// pulse motors and switch entries, each a map from id to data, and its
    /// default strategy. With them the branches of each switch in their
    /// order, each with the `Turn` it is named by.
    pub fn definitions(&self) -> String {
        let Layout {
            blocks,
            markers,
            trains,
            destinations,
            strategies,
            default_strategy,
            hubs,
            pulse_motors,
            switches,
            ..
        } = &self.layout;
        let branches_of = |switch: &SwitchID| {
            let branches = self.layout.branches(*switch).into_iter();
            let named = branches.filter_map(|branch| {
                let turn = branch.turn_from(switch.0.track)?;
                Some(serde_json::json!({ "branch": branch, "turn": turn }))
            });
            (switch.to_string(), named.collect::<Vec<_>>())
        };
        let switch_branches: serde_json::Map<_, _> = switches
            .keys()
            .map(branches_of)
            .map(|(switch, branches)| (switch, branches.into()))
            .collect();
        json(&serde_json::json!({
            "blocks": blocks,
            "markers": markers,
            "trains": trains,
            "destinations": destinations,
            "strategies": strategies,
            "default_strategy": default_strategy,
            "hubs": hubs,
            "pulse_motors": pulse_motors,
            "switches": switches,
            "switch_branches": switch_branches,
        }))
    }
}

/// What a client holds of its host's session beside the layout and control
/// state: the mode, whether the host has a transport, whether runs are
/// virtual only, and hardware state, which changes only by applying its
/// changes.
#[wasm_bindgen]
pub struct SessionStatus {
    mode: SessionMode,
    hardware_state: HardwareMirror,
    has_transport: bool,
    layout_is_virtual_only: bool,
}

#[wasm_bindgen]
impl SessionStatus {
    /// Starts from a snapshot's `SessionMode` and `HardwareMirror`, from
    /// whether the host has a transport and from whether its persistent
    /// state has the layout virtual only.
    #[wasm_bindgen(constructor)]
    pub fn new(
        mode: &str,
        hardware_state: &str,
        has_transport: bool,
        layout_is_virtual_only: bool,
    ) -> Result<SessionStatus, String> {
        Ok(SessionStatus {
            mode: parse(mode)?,
            hardware_state: parse(hardware_state)?,
            has_transport,
            layout_is_virtual_only,
        })
    }

    /// Persistent state now has the layout virtual only, or no longer.
    #[wasm_bindgen(js_name = setLayoutVirtualOnly)]
    pub fn set_layout_virtual_only(&mut self, layout_is_virtual_only: bool) {
        self.layout_is_virtual_only = layout_is_virtual_only;
    }

    /// The session is in another `SessionMode`.
    #[wasm_bindgen(js_name = setMode)]
    pub fn set_mode(&mut self, mode: &str) -> Result<(), String> {
        self.mode = parse(mode)?;
        Ok(())
    }

    /// Applies a `HardwareStateChange`.
    #[wasm_bindgen(js_name = applyHardwareStateChange)]
    pub fn apply_hardware_state_change(&mut self, change: &str) -> Result<(), String> {
        let change: HardwareStateChange = parse(change)?;
        self.hardware_state.apply_change(&change);
        Ok(())
    }

    /// The latest `HubDiscovery`.
    #[wasm_bindgen(js_name = hubDiscovery)]
    pub fn hub_discovery(&self) -> String {
        json(&self.hardware_state.discovery)
    }

    /// The `HubStatus` of a hub.
    #[wasm_bindgen(js_name = hubStatus)]
    pub fn hub_status(&self, hub: u32) -> String {
        json(&self.hardware_state.hub_status(HubID(hub)))
    }
}

#[wasm_bindgen]
extern "C" {
    /// The words that become the user's data, which the UI has as it has
    /// every text: an object with `newName(kind, n)`, `destinationForBlock(block,
    /// toward)`, `pulseMotorForSwitch(switch, n)` and `again(name, n)`, each
    /// answering a string.
    pub type NameWording;

    #[wasm_bindgen(method, js_name = newName)]
    fn new_name(this: &NameWording, kind: &str, n: u32) -> String;

    #[wasm_bindgen(method, js_name = destinationForBlock)]
    fn destination_for_block(this: &NameWording, block: &str, toward: Option<String>) -> String;

    #[wasm_bindgen(method, js_name = pulseMotorForSwitch)]
    fn pulse_motor_for_switch(this: &NameWording, switch: &str, n: u32) -> String;

    #[wasm_bindgen(method)]
    fn again(this: &NameWording, name: &str, n: u32) -> String;
}

impl world::NameWording for NameWording {
    fn new_name(&self, kind: SubjectKind, n: usize) -> String {
        NameWording::new_name(self, &format!("{kind:?}"), n as u32)
    }

    fn destination_name_for_block(&self, block: &str, toward: Option<Compass>) -> String {
        let toward = toward.map(|toward| format!("{toward:?}"));
        NameWording::destination_for_block(self, block, toward)
    }

    fn pulse_motor_name_for_switch(&self, switch: &str, n: usize) -> String {
        NameWording::pulse_motor_for_switch(self, switch, n as u32)
    }

    fn repeated_name(&self, name: &str, n: usize) -> String {
        NameWording::again(self, name, n as u32)
    }
}

/// The mirrors and the session's status as the core reads them.
fn world_of<'a>(
    layout: &'a LayoutMirror,
    state: &'a StateMirror,
    status: &'a SessionStatus,
) -> ClientWorld<'a> {
    ClientWorld {
        layout: &layout.layout,
        control_state: &state.state,
        mode: status.mode,
        hardware_state: &status.hardware_state,
        has_transport: status.has_transport,
        layout_is_virtual_only: status.layout_is_virtual_only,
    }
}

/// What an input is decided from: the world, the UI's words and `history`,
/// what the host says of the editor's `EditorHistoryStatus`.
fn environment<'a>(
    name_wording: &'a dyn world::NameWording,
    world: ClientWorld<'a>,
    history: &str,
) -> Result<InteractionEnvironment<'a>, String> {
    Ok(InteractionEnvironment {
        world,
        history: parse(history)?,
        name_wording,
    })
}

/// The interaction state of this client: the selection, hover, the gesture
/// under way and the request that stands. It is handed the mirrors with
/// every call, and changes only by the inputs it handles.
#[wasm_bindgen]
pub struct Interaction {
    inner: state::Interaction,
    name_wording: Box<dyn world::NameWording>,
}

impl Interaction {
    fn with(name_wording: Box<dyn world::NameWording>) -> Interaction {
        Interaction {
            inner: state::Interaction::new(),
            name_wording,
        }
    }
}

#[wasm_bindgen]
impl Interaction {
    #[wasm_bindgen(constructor)]
    pub fn new(name_wording: NameWording) -> Interaction {
        Interaction::with(Box::new(name_wording))
    }

    /// Takes an interaction `InteractionInput` and answers the `InteractionEffect`s the UI is to
    /// carry out for it. `state` is control state as it is shown, that of
    /// control mode or the resting one, and
    /// `history` what the host says of the editor's `EditorHistoryStatus`.
    pub fn handle(
        &mut self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
        input: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        let input: state::InteractionInput = parse(input)?;
        Ok(json(&self.inner.handle_input(&environment, input)))
    }

    /// The actions offered as things stand, each an `ActionOffer`.
    pub fn offers(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        Ok(json(&self.inner.offers(&environment)))
    }

    /// What a panel says of a `Subject` besides its fields: a
    /// `SubjectDescription`.
    pub fn description(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
        subject: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        Ok(json(&environment.description(parse(subject)?)))
    }

    /// The inventory: its `InventorySection`s in order.
    pub fn inventory(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        Ok(json(&environment.inventory()))
    }

    /// What connecting mode waits for: a `ConnectingView`, or `null` in
    /// another mode.
    pub fn connecting_view(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        Ok(json(&environment.connecting_view()))
    }

    /// What a panel shows of each of these `Subject`s: a `SubjectCard`
    /// each.
    pub fn subject_cards(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
        subjects: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        let subjects: Vec<brickrail_core::interaction::Subject> = parse(subjects)?;
        Ok(json(&environment.subject_cards(&subjects)))
    }

    /// The fields of a `Subject`, each a `FieldView`.
    pub fn fields(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
        subject: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        Ok(json(&environment.fields(parse(subject)?)))
    }

    /// The `HubCommand` a `FieldAnswer` at a `FieldAddress` comes to, or
    /// `null` where the address takes no such answer.
    #[wasm_bindgen(js_name = fieldHubCommand)]
    pub fn field_hub_command(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
        address: &str,
        answer: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        Ok(json(
            &environment.field_hub_command(parse(address)?, parse(answer)?),
        ))
    }

    /// The `LayoutCommand` a `FieldAnswer` at a `FieldAddress` comes to, or
    /// `null` where the address takes no such answer.
    #[wasm_bindgen(js_name = fieldCommand)]
    pub fn field_command(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        history: &str,
        address: &str,
        answer: &str,
    ) -> Result<String, String> {
        let environment = environment(
            &*self.name_wording,
            world_of(layout, state, status),
            history,
        )?;
        Ok(json(
            &environment.field_command(parse(address)?, parse(answer)?),
        ))
    }

    /// Where the slots that have a handle lie in the box two corners span, for a
    /// renderer to show each: for one after the other its `x` and `y`,
    /// and `x` and `y` of the direction it lies along, across its cell side.
    #[wasm_bindgen(js_name = slotHandles)]
    pub fn slot_handles(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
        low: &[f32],
        high: &[f32],
        layer: i32,
    ) -> Vec<f32> {
        let corner = |at: &[f32]| Vec2::new(at[0], at[1]);
        let world = world_of(layout, state, status);
        let grips = self
            .inner
            .slot_handles(&world, corner(low), corner(high), layer);
        grips.into_iter().flatten().collect()
    }

    /// What the UI shows of the interaction: a `InteractionView`.
    pub fn shown(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
    ) -> String {
        json(
            &self
                .inner
                .interaction_view(&world_of(layout, state, status)),
        )
    }

    /// The layout to draw, as the edit pointed at or under way would leave
    /// it: a `LayoutView`.
    pub fn view(
        &self,
        layout: &LayoutMirror,
        state: &StateMirror,
        status: &SessionStatus,
    ) -> String {
        json(&self.inner.layout_view(&world_of(layout, state, status)))
    }

    /// Counts the changes of the preview: the layout to draw is the same
    /// for as long as this and the mirrors are.
    pub fn revision(&self) -> u32 {
        self.inner.revision()
    }
}

/// The radius of a slot's shape, for a renderer to draw by it what shows as
/// large as a slot's handle and has no shape of its own.
#[wasm_bindgen(js_name = slotRadius)]
pub fn slot_radius() -> f32 {
    brickrail_core::interaction::SLOT_RADIUS
}

/// How far the rim of a candidate reaches beyond its shape, for a renderer
/// to draw it as far as a press reaches it.
#[wasm_bindgen(js_name = candidateRim)]
pub fn candidate_rim() -> f32 {
    state::CANDIDATE_RIM
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn value(json: &str) -> Value {
        serde_json::from_str(json).unwrap()
    }

    fn handle(session: &mut Session, now: f64, input: Value) -> Value {
        value(&session.handle(now, &input.to_string()).unwrap())
    }

    /// The definitions name what the layout defines beside the track.
    #[test]
    fn definitions_follow_the_mirror() {
        let mut session = Session::new(&empty_layout(), None, false).unwrap();
        let layout = value(&session.snapshot())["layout"].to_string();
        let mut mirror = LayoutMirror::new(&layout).unwrap();
        let strategy = json!({
            "name": "Shuttle",
            "policy": { "Schedule": { "destinations": [], "dwell": { "secs": 5, "nanos": 0 } } },
        });
        let commands = json!({ "LayoutCommand": { "Batch": [
            { "SetStrategy": { "strategy": 3, "data": strategy } },
            { "SetDefaultStrategy": 3 },
        ] } });
        let outcome = handle(&mut session, 0.0, commands);
        let changes = &outcome["reply"]["Ok"]["LayoutEdited"]["changes"];
        mirror.apply(&changes.to_string()).unwrap();

        let definitions = value(&mirror.definitions());
        assert_eq!(definitions["strategies"]["3"], strategy);
        assert_eq!(definitions["default_strategy"], json!(3));
        assert_eq!(definitions["trains"], json!({}));
    }

    /// The definitions hold a switch's entry and name each of its branches.
    #[test]
    fn definitions_name_the_branches_of_a_switch() {
        let mut session = Session::new(&empty_layout(), None, false).unwrap();
        let layout = value(&session.snapshot())["layout"].to_string();
        let mut mirror = LayoutMirror::new(&layout).unwrap();
        let commands = json!({ "LayoutCommand": { "Batch": [
            { "AddTracks": ["0,0,0|EW", "1,0,0|EW"] },
            { "AddTracks": ["0,0,0|EW", "1,0,0|NW"] },
            { "SetHub": { "hub": 2, "data": { "name": "Yard" } } },
        ] } });
        let outcome = handle(&mut session, 0.0, commands);
        let changes = &outcome["reply"]["Ok"]["LayoutEdited"]["changes"];
        mirror.apply(&changes.to_string()).unwrap();

        let definitions = value(&mirror.definitions());
        assert_eq!(definitions["hubs"]["2"]["name"], "Yard");
        let (switch, entry) = definitions["switches"]
            .as_object()
            .unwrap()
            .iter()
            .next()
            .unwrap();
        assert_eq!(entry["pulse_motor_slots"], json!([]));
        let branches = definitions["switch_branches"][switch].as_array().unwrap();
        let turns: Vec<&Value> = branches.iter().map(|branch| &branch["turn"]).collect();
        assert_eq!(turns.len(), 2);
        assert!(turns.contains(&&json!("Straight")), "{turns:?}");
    }

    /// The session's status carries the mode and hardware state to the
    /// core: a hub that connects is offered to be disconnected.
    #[test]
    fn the_status_follows_hub_status_changes() {
        let mut client = Client::new();
        client.act(json!({ "Run": "HubAdd" }));
        assert_eq!(client.shown()["selection"]["Subject"]["Hub"], 0);
        let offered = |client: &Client, action: &str| {
            let (mirror, state, status) = (&client.mirror, &client.state, &client.status);
            let subjects = json!([{ "Hub": 0 }]).to_string();
            let cards = client
                .ui
                .subject_cards(mirror, state, status, NO_HISTORY, &subjects);
            let offers = value(&cards.unwrap())[0]["offers"].clone();
            let mut offers = offers.as_array().unwrap().clone().into_iter();
            offers.any(|offer| offer["action"] == action)
        };
        assert!(offered(&client, "HubPrepare"));
        assert_eq!(value(&client.status.hub_status(0))["state"], "Disconnected");

        let ready = json!({ "hub": 0, "status": { "state": "Ready", "failure": null } });
        let change = json!({ "HubStatusChanged": ready });
        client
            .status
            .apply_hardware_state_change(&change.to_string())
            .unwrap();
        assert_eq!(value(&client.status.hub_status(0))["state"], "Ready");
        assert!(!offered(&client, "HubPrepare"));
        assert!(offered(&client, "HubDisconnect"));
    }

    /// Names as a test reads them.
    struct Plain;

    impl world::NameWording for Plain {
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
            format!("{name} {n}")
        }
    }

    /// The status of a session in a mode, with no hub connected and a
    /// transport.
    fn status(mode: Value) -> SessionStatus {
        let no_hubs = json!({ "hubs": {}, "download_progress": {}, "discovery": { "is_under_way": false, "discovered_hub_names": [] } });
        SessionStatus::new(&mode.to_string(), &no_hubs.to_string(), true, false).unwrap()
    }

    const NO_HISTORY: &str = r#"{"can_undo":false,"can_redo":false,"has_unsaved_changes":false}"#;

    /// A client: the mirrors and the interaction, with the layout commands
    /// the interaction gives sent to the session and its updates applied.
    struct Client {
        session: Session,
        mirror: LayoutMirror,
        state: StateMirror,
        /// Persistent state as the session began with it.
        persistent: String,
        status: SessionStatus,
        ui: Interaction,
    }

    impl Client {
        fn new() -> Client {
            let session = Session::new(&empty_layout(), None, false).unwrap();
            let layout = value(&session.snapshot())["layout"].to_string();
            let mirror = LayoutMirror::new(&layout).unwrap();
            let persistent = value(&session.snapshot())["persistent_state"].to_string();
            Client {
                state: mirror.resting(&persistent).unwrap(),
                persistent,
                session,
                mirror,
                status: status(json!("Edit")),
                ui: Interaction::with(Box::new(Plain)),
            }
        }

        fn input(&mut self, input: Value) -> Value {
            let Client {
                mirror,
                state,
                status,
                ui,
                ..
            } = self;
            let input = input.to_string();
            value(
                &ui.handle(mirror, state, status, NO_HISTORY, &input)
                    .unwrap(),
            )
        }

        /// Sends an input to the session and applies its updates.
        fn send(&mut self, input: Value) -> Value {
            let outcome = handle(&mut self.session, 0.0, input);
            for update in outcome["updates"].as_array().unwrap() {
                if let Some(changes) = update.get("LayoutChanges") {
                    self.mirror.apply(&changes.to_string()).unwrap();
                } else if let Some(events) = update.get("StateEvents") {
                    self.state.apply(&events.to_string()).unwrap();
                } else if let Some(began) = update.get("ControlBegan") {
                    self.state = StateMirror::new(&began["state"].to_string()).unwrap();
                }
            }
            if self.status.mode == SessionMode::Edit {
                self.state = self.mirror.resting(&self.persistent).unwrap();
            }
            self.input(json!("Changed"));
            outcome
        }

        /// Hands the interaction an input and carries out what it gives.
        fn act(&mut self, input: Value) -> Value {
            let effects = self.input(input);
            for effect in effects.as_array().unwrap() {
                if let Some(layout) = effect.get("SendLayoutCommand") {
                    let outcome = self.send(json!({ "LayoutCommand": layout["command"] }));
                    let edit = &outcome["reply"]["Ok"]["LayoutEdited"];
                    assert!(edit.is_object(), "{outcome}");
                    if !layout["select_after"].is_null() {
                        let applied = json!({ "created_subjects": edit["created_subjects"], "select_after": layout["select_after"] });
                        self.input(json!({ "LayoutCommandApplied": applied }));
                    }
                } else if let Some(control) = effect.get("SendControlCommand") {
                    let outcome = self.send(json!({ "ControlCommand": control }));
                    assert_eq!(outcome["reply"]["Ok"], "Done", "{outcome}");
                }
            }
            effects
        }

        fn shown(&self) -> Value {
            value(&self.ui.shown(&self.mirror, &self.state, &self.status))
        }

        fn view(&self) -> Value {
            value(&self.ui.view(&self.mirror, &self.state, &self.status))
        }

        fn slot_handles(&self, low: [f32; 2], high: [f32; 2]) -> Vec<f32> {
            let (layout, state) = (&self.mirror, &self.state);
            self.ui
                .slot_handles(layout, state, &self.status, &low, &high, 0)
        }
    }

    fn pointer(x: f32, y: f32) -> Value {
        json!({ "point": [x, y], "tolerance": 0.02 })
    }

    /// A drag from the selected slot becomes one command: the interaction
    /// previews it, the session applies it, and the mirror follows by the
    /// session's changes.
    #[test]
    fn a_drawn_run_reaches_the_mirror_through_the_session() {
        let mut client = Client::new();
        assert_eq!(client.slot_handles([-0.6, -0.6], [0.6, 0.6]).len(), 16);
        client.input(json!({ "Hover": pointer(0.5, 0.0) }));
        let grips = client.shown()["handles"].clone();
        let slot = json!({ "cell": { "x": 0, "y": 0, "l": 0 }, "side": "E" });
        assert_eq!(grips[0]["handle"]["Slot"], slot);

        client.input(json!({ "Tap": pointer(0.5, 0.0) }));
        client.input(json!({ "DragBegin": pointer(0.5, 0.0) }));
        client.input(json!({ "DragMove": pointer(2.6, 0.0) }));
        assert_eq!(client.view()["tracks"].as_array().unwrap().len(), 2);
        assert_eq!(value(&client.mirror.view())["tracks"], json!([]));
        let shown = client.shown();
        assert_eq!(shown["selection"], Value::Null);
        assert!(shown["overlay"]["guides"]["exits"].is_array());
        let added = shown["highlights"].as_array().unwrap().iter();
        assert_eq!(added.filter(|one| one["role"] == "added").count(), 2);

        let preview = client.view();
        let effects = client.act(json!("DragEnd"));
        let tracks = json!(["1,0,0|EW", "2,0,0|EW"]);
        assert_eq!(
            effects[0]["SendLayoutCommand"]["command"]["AddTracks"],
            tracks
        );
        // The preview left out the dead end the stroke could go on from.
        assert_eq!(client.view()["tracks"], preview["tracks"]);
        assert_eq!(preview["dead_ends"].as_array().unwrap().len(), 1);
        assert_eq!(client.view()["dead_ends"].as_array().unwrap().len(), 2);
        assert_eq!(client.view()["connections"].as_array().unwrap().len(), 1);
        assert_eq!(client.shown()["selection"]["Subject"]["Track"], tracks[1]);
    }

    #[test]
    fn a_rejection_is_an_answer() {
        let mut session = Session::new(&empty_layout(), None, false).unwrap();
        let outcome = handle(&mut session, 0.0, json!({ "LayoutCommand": "Undo" }));
        assert_eq!(
            outcome["reply"]["Err"]["LayoutCommandRejected"],
            "NothingToUndo"
        );
    }

    /// A train sent to a block in control mode, by the interaction's
    /// actions and requests: the state mirror follows by the session's
    /// events and the control view shows that the train drives.
    #[test]
    fn a_train_driven_in_control_reaches_the_state_mirror() {
        let mut client = Client::new();
        let track = |x: i32| json!(format!("{x},0,0|EW"));
        let tracks: Vec<Value> = (0..10).map(track).collect();
        client.send(json!({ "LayoutCommand": { "AddTracks": tracks } }));
        let mut block = |from: usize, to: usize| {
            let selection = json!({ "Tracks": tracks[from..=to] });
            client.input(json!({ "Select": selection }));
            let effects = client.act(json!({ "Run": "BlockAdd" }));
            assert!(effects[0]["SendLayoutCommand"]["command"]["AddBlock"].is_object());
            client.shown()["selection"]["Subject"]["Block"].clone()
        };
        let (a, b) = (block(0, 2), block(7, 9));
        assert!(a.is_string() && b.is_string());
        let offers = value(
            &client
                .ui
                .offers(&client.mirror, &client.state, &client.status, NO_HISTORY)
                .unwrap(),
        );
        let offered = |action: &str| {
            let offers = offers.as_array().unwrap().iter();
            offers
                .clone()
                .find(|offer| offer["action"] == action)
                .cloned()
        };
        assert_eq!(offered("Undo").unwrap()["reason"], "nothing_to_undo");
        assert_eq!(offered("TrainPlace").unwrap()["reason"], Value::Null);

        client.input(json!({ "Select": { "Subject": { "Block": a } } }));
        client.act(json!({ "Run": "TrainPlace" }));
        assert_eq!(client.shown()["selection"]["Subject"]["Train"], 0);
        let definitions = value(&client.mirror.definitions());
        assert_eq!(definitions["trains"]["0"]["name"], "Train 1");
        assert_eq!(definitions["trains"]["0"]["home"]["block"], a);

        client.send(json!("BeginControl"));
        let virtual_run =
            json!({ "Control": { "run": "Virtual", "ends_once_trains_stand": false } });
        client.status.set_mode(&virtual_run.to_string()).unwrap();
        let standing = value(&client.mirror.control_view(&client.state));
        assert_eq!(standing["trains"][0]["driving"], false);

        // A track change is refused while control runs, and the mirror can
        // tell beforehand that it would be.
        let remove = json!({ "RemoveTracks": [tracks[5]] });
        let remove_tracks = remove.to_string();
        let refusal = client
            .mirror
            .refusal(&remove_tracks, &client.status)
            .unwrap();
        assert_eq!(value(&refusal), "ControlRuns");
        let refused = handle(&mut client.session, 0.0, json!({ "LayoutCommand": remove }));
        assert!(
            refused["reply"]["Err"]["LayoutChangeRefused"].is_object(),
            "{refused}"
        );

        assert_eq!(client.act(json!({ "Run": "TrainSend" })), json!([]));
        assert_eq!(client.shown()["request"]["Pick"]["Send"]["train"], 0);
        let effects = client.act(json!({ "Tap": pointer(8.0, 0.0) }));
        let sent = &effects[0]["SendControlCommand"]["SetDestination"];
        assert_eq!(
            sent["destination"]["blocks"][b.as_str().unwrap()],
            Value::Null
        );
        let driving = value(&client.mirror.control_view(&client.state));
        assert_eq!(driving["trains"][0]["driving"], true);
        // Its stretch is the connections between two markers of its leg.
        assert_eq!(driving["trains"][0]["stretch"].as_array().unwrap().len(), 5);

        let arrived = handle(&mut client.session, 60_000.0, json!("AdvanceTime"));
        let events = arrived["updates"][0]["StateEvents"].to_string();
        client.state.apply(&events).unwrap();
        // The train is picked where it stands now: in the panel of block b.
        client.input(json!({ "Tap": pointer(8.0, 0.27) }));
        assert_eq!(client.shown()["selection"]["Subject"]["Train"], 0);
        let ended = handle(&mut client.session, 60_000.0, json!("EndControl"));
        assert_eq!(ended["reply"]["Ok"], "Done");
    }

    /// What a session hands its host for the store opens again as it was,
    /// and a working copy opened as unsaved says so until it is saved.
    #[test]
    fn a_session_opens_from_the_documents_another_wrote() {
        let mut first = Session::new(&empty_layout(), None, false).unwrap();
        let command = json!({ "AddTracks": ["0,0,0|EW", "1,0,0|EW"] });
        let outcome = handle(&mut first, 0.0, json!({ "LayoutCommand": command }));
        assert_eq!(
            outcome["reply"]["Ok"]["LayoutEdited"]["has_unsaved_changes"],
            true
        );

        let mut second = Session::new(&first.layout(), Some(first.state()), true).unwrap();
        let snapshot = value(&second.snapshot());
        assert_eq!(snapshot["layout"], value(&first.snapshot())["layout"]);
        assert_eq!(snapshot["has_unsaved_changes"], true);
        second.mark_saved();
        assert_eq!(value(&second.snapshot())["has_unsaved_changes"], false);

        let saved = Session::new(&first.layout(), Some("no state".into()), false).unwrap();
        assert_eq!(value(&saved.snapshot())["has_unsaved_changes"], false);
    }

    #[test]
    fn a_layout_that_cannot_be_read_is_an_error_that_says_why() {
        let error = Session::new("{\"version\": 9, \"layout\": {}}", None, false)
            .err()
            .unwrap();
        assert!(error.contains("version 9"), "{error}");
        assert!(check_layout("nothing").is_err());
        assert!(check_layout(&empty_layout()).is_ok());
    }
}
