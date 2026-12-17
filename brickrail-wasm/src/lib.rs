//! The WebAssembly wrapper: the core's session, mirrors and geometry queries
//! as the web UI calls them. Values cross the boundary as JSON, the
//! same encoding the socket to a native host uses. No logic lives here.
//!
//! A malformed argument is an `Err` and reaches JavaScript as an exception. A
//! rejected command is an answer, not an error: it comes back as data.

use brickrail_core::editing::{self, LayoutCommand};
use brickrail_core::geometry::{self, GestureEnd, SlotID};
use brickrail_core::interaction::{Handle, Selection};
use brickrail_core::layout::switch::SwitchPositions;
use brickrail_core::layout::{Layout, LayoutChange};
use brickrail_core::persistent::PersistentState;
use brickrail_core::session::{self, Input};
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
            session::Session::unsaved(layout, state)
        } else {
            session::Session::new(layout, state)
        };
        Ok(Session { inner })
    }

    /// The `Snapshot` a client starts from: the layout, whether it has
    /// unsaved changes and, in control mode, the control state.
    pub fn snapshot(&self) -> String {
        json(&self.inner.snapshot())
    }

    /// Handles an `Input` at `now`, in milliseconds on the host's clock.
    /// Answers the `Outcome`.
    pub fn handle(&mut self, now: f64, input: &str) -> Result<String, String> {
        let input: Input = parse(input)?;
        let now = Time::from_millis(now.max(0.0) as u64);
        Ok(json(&self.inner.handle(now, input)))
    }

    /// The layout in its stored form, for the host's layout store.
    pub fn layout(&self) -> String {
        stored::encode_layout(self.inner.layout())
    }

    /// Persistent state in its stored form, for the host's layout store.
    pub fn state(&self) -> String {
        stored::encode_state(self.inner.persistent())
    }

    /// Whether control runs.
    #[wasm_bindgen(js_name = inControl)]
    pub fn in_control(&self) -> bool {
        self.inner.in_control()
    }

    /// Whether the layout differs from what was last saved.
    pub fn dirty(&self) -> bool {
        self.inner.is_dirty()
    }

    /// Records that the layout as it stands has been saved.
    #[wasm_bindgen(js_name = markSaved)]
    pub fn mark_saved(&mut self) {
        self.inner.mark_saved();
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
                .apply(event)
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
            state: self.layout.resting(&persistent),
        })
    }

    /// Applies a list of `LayoutChange`s in order.
    pub fn apply(&mut self, changes: &str) -> Result<(), String> {
        let changes: Vec<LayoutChange> = parse(changes)?;
        self.layout
            .apply_all(&changes)
            .map_err(|error| format!("the mirror is out of step: {error:?}"))
    }

    /// Resolves a `LayoutCommand` without applying it. Answers a
    /// `Result<Vec<LayoutChange>, Rejection>`.
    pub fn resolve(&self, command: &str) -> Result<String, String> {
        let command: LayoutCommand = parse(command)?;
        Ok(json(&editing::resolve(&self.layout, &command)))
    }

    /// The layout as it would be after a list of `LayoutChange`s.
    pub fn preview(&self, changes: &str) -> Result<LayoutMirror, String> {
        let changes: Vec<LayoutChange> = parse(changes)?;
        let layout = self
            .layout
            .preview(&changes)
            .map_err(|error| format!("the changes do not fit the mirror: {error:?}"))?;
        Ok(LayoutMirror { layout })
    }

    /// The `HandleDifference` from this layout to `after`: the handles
    /// `after` adds and those it removes, the latter with their shapes.
    #[wasm_bindgen(js_name = handleDifference)]
    pub fn handle_difference(&self, after: &LayoutMirror) -> String {
        json(&self.layout.handle_difference(&after.layout))
    }

    /// The layout as a renderer draws it: a `LayoutView`, with every switch
    /// at its default branch.
    pub fn view(&self) -> String {
        json(&self.layout.view(&SwitchPositions::new()))
    }

    /// The layout as a renderer draws it given control state, that of
    /// control mode or the resting one of edit mode: a `LayoutView` with its
    /// switches as that state has them set and each train's shape reaching
    /// to where the train is.
    #[wasm_bindgen(js_name = viewIn)]
    pub fn view_in(&self, state: &StateMirror) -> String {
        json(&self.layout.view_in(&state.state))
    }

    /// The pick stack at a point given control state: a train is picked
    /// where it is as well as by its home.
    #[wasm_bindgen(js_name = pickIn)]
    pub fn pick_in(
        &self,
        state: &StateMirror,
        selection: &str,
        x: f32,
        y: f32,
        layer: i32,
        tolerance: f32,
    ) -> Result<String, String> {
        let selection: Option<Selection> = parse(selection)?;
        Ok(json(&self.layout.pick_in(
            &state.state,
            selection.as_ref(),
            Vec2::new(x, y),
            layer,
            tolerance,
        )))
    }

    /// The grips an `Option<Selection>` gives, each a `HandleShape`.
    pub fn grips(&self, selection: &str) -> Result<String, String> {
        let selection: Option<Selection> = parse(selection)?;
        Ok(json(
            &selection.map_or_else(Vec::new, |one| self.layout.grips(&one)),
        ))
    }

    /// Control state as a renderer draws it: a `ControlView`.
    #[wasm_bindgen(js_name = controlView)]
    pub fn control_view(&self, state: &StateMirror) -> String {
        json(&self.layout.control_view(&state.state))
    }

    /// Whether any of a list of `LayoutChange`s is to the track itself,
    /// which no simulation takes while control runs.
    pub fn structural(&self, changes: &str) -> Result<bool, String> {
        let changes: Vec<LayoutChange> = parse(changes)?;
        Ok(changes.iter().any(LayoutChange::is_structural))
    }

    /// What the layout defines beside the track, for the panels to show and
    /// edit: its blocks, markers, trains, destinations and strategies, each
    /// a map from id to data, and its default strategy.
    pub fn definitions(&self) -> String {
        let Layout {
            blocks,
            markers,
            trains,
            destinations,
            strategies,
            default_strategy,
            ..
        } = &self.layout;
        json(&serde_json::json!({
            "blocks": blocks,
            "markers": markers,
            "trains": trains,
            "destinations": destinations,
            "strategies": strategies,
            "default_strategy": default_strategy,
        }))
    }

    /// The `GestureEnd` at a point: its cell and the track under it, if any.
    #[wasm_bindgen(js_name = gestureEnd)]
    pub fn gesture_end(&self, x: f32, y: f32, layer: i32) -> String {
        json(&self.layout.gesture_end(Vec2::new(x, y), layer))
    }

    /// The section between two `TrackID`s: the shortest chain of connected
    /// directed tracks from one to the other. Answers an
    /// `Option<Vec<DirectedTrackID>>`.
    #[wasm_bindgen(js_name = sectionBetween)]
    pub fn section_between(&self, from: &str, to: &str) -> Result<String, String> {
        Ok(json(&self.layout.section_between(parse(from)?, parse(to)?)))
    }

    /// The pick stack at a point: every `Handle` whose shape lies within
    /// `tolerance` of it, those that hold the point first, each group
    /// topmost in handle order first.
    pub fn pick(&self, x: f32, y: f32, layer: i32, tolerance: f32) -> String {
        json(&self.layout.pick(Vec2::new(x, y), layer, tolerance))
    }

    /// The ids of the tracks whose centre lies in the box two corners span.
    #[wasm_bindgen(js_name = tracksInBox)]
    pub fn tracks_in_box(&self, x0: f32, y0: f32, x1: f32, y1: f32, layer: i32) -> String {
        json(
            &self
                .layout
                .tracks_in_box(Vec2::new(x0, y0), Vec2::new(x1, y1), layer),
        )
    }

    /// The `SelectionContext` of a `Selection`: what it covers, the section
    /// its tracks form, and what is related to it.
    #[wasm_bindgen(js_name = selectionContext)]
    pub fn selection_context(&self, selection: &str) -> Result<String, String> {
        let selection: Selection = parse(selection)?;
        Ok(json(&self.layout.selection_context(&selection)))
    }
}

/// How laying track starts from a `Handle`: an `Option<StrokeStart>`.
#[wasm_bindgen(js_name = strokeStart)]
pub fn stroke_start(handle: &str) -> Result<String, String> {
    let handle: Handle = parse(handle)?;
    Ok(json(&handle.stroke_start()))
}

/// The `SlotID`s a straight pointer movement crosses, in order.
#[wasm_bindgen(js_name = slotsCrossed)]
pub fn slots_crossed(x0: f32, y0: f32, x1: f32, y1: f32, layer: i32) -> String {
    json(&geometry::slots_crossed(
        Vec2::new(x0, y0),
        Vec2::new(x1, y1),
        layer,
    ))
}

/// The `Stroke` a drawing gesture lays, from the `GestureEnd` where the
/// pointer went down, over the `SlotID`s crossed since, to the `GestureEnd`
/// where it is.
#[wasm_bindgen]
pub fn stroke(start: &str, crossed: &str, end: &str) -> Result<String, String> {
    let (start, end): (GestureEnd, GestureEnd) = (parse(start)?, parse(end)?);
    let crossed: Vec<SlotID> = parse(crossed)?;
    Ok(json(&geometry::stroke(&start, &crossed, &end)))
}

/// The `StrokeGuides` for a drawing gesture whose pointer is at a point,
/// having entered its cell by an `Option<SlotID>`.
#[wasm_bindgen(js_name = strokeGuides)]
pub fn stroke_guides(x: f32, y: f32, layer: i32, entered: &str) -> Result<String, String> {
    let entered: Option<SlotID> = parse(entered)?;
    Ok(json(&geometry::stroke_guides(
        Vec2::new(x, y),
        layer,
        entered,
    )))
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
        let commands = json!({ "Layout": { "Batch": [
            { "SetStrategy": { "strategy": 3, "data": strategy } },
            { "SetDefaultStrategy": 3 },
        ] } });
        let outcome = handle(&mut session, 0.0, commands);
        let changes = &outcome["reply"]["Ok"]["Edit"]["changes"];
        mirror.apply(&changes.to_string()).unwrap();

        let definitions = value(&mirror.definitions());
        assert_eq!(definitions["strategies"]["3"], strategy);
        assert_eq!(definitions["default_strategy"], json!(3));
        assert_eq!(definitions["trains"], json!({}));
    }

    /// A drag across two cells becomes one command; the mirror previews it,
    /// the session applies it, and the mirror follows by the session's
    /// changes.
    #[test]
    fn a_drawn_run_reaches_the_mirror_through_the_session() {
        let mut session = Session::new(&empty_layout(), None, false).unwrap();
        let layout = value(&session.snapshot())["layout"].to_string();
        let mut mirror = LayoutMirror::new(&layout).unwrap();

        let crossed = slots_crossed(-1.0, 0.3, 2.0, 0.3, 0);
        let (start, end) = (
            mirror.gesture_end(-1.0, 0.3, 0),
            mirror.gesture_end(2.0, 0.3, 0),
        );
        let drawn = value(&stroke(&start, &crossed, &end).unwrap());
        let runs = drawn["runs"].as_array().unwrap();
        let tracks = runs[0].as_array().unwrap();
        assert_eq!((runs.len(), tracks.len()), (1, 2));
        let command = json!({ "AddTracks": tracks }).to_string();

        let resolved = value(&mirror.resolve(&command).unwrap());
        let preview = mirror.preview(&resolved["Ok"].to_string()).unwrap();
        assert_eq!(
            value(&preview.view())["tracks"].as_array().unwrap().len(),
            2
        );
        assert_eq!(value(&mirror.view())["tracks"].as_array().unwrap().len(), 0);
        let difference = value(&mirror.handle_difference(&preview));
        assert_eq!(difference["added"].as_array().unwrap().len(), 2);
        assert_eq!(difference["removed"], json!([]));

        let outcome = handle(&mut session, 0.0, json!({ "Layout": value(&command) }));
        assert_eq!(outcome["reply"]["Ok"]["Edit"]["can_undo"], true);
        mirror
            .apply(&outcome["updates"][0]["Changes"].to_string())
            .unwrap();
        assert_eq!(mirror.view(), preview.view());
        assert_eq!(
            value(&mirror.view())["connections"]
                .as_array()
                .unwrap()
                .len(),
            1
        );

        let picked = value(&mirror.pick(0.1, 0.05, 0, 0.0));
        assert_eq!(picked[0]["Track"], tracks[0]);
    }

    #[test]
    fn a_rejection_is_an_answer() {
        let mut session = Session::new(&empty_layout(), None, false).unwrap();
        let outcome = handle(&mut session, 0.0, json!({ "Layout": "Undo" }));
        assert_eq!(outcome["reply"]["Err"]["Layout"], "NothingToUndo");
    }

    /// A train sent to a block in control mode: the state mirror follows by
    /// the session's events and the control view shows where the sensor is.
    #[test]
    fn a_train_driven_in_control_reaches_the_state_mirror() {
        let mut session = Session::new(&empty_layout(), None, false).unwrap();
        let layout = value(&session.snapshot())["layout"].to_string();
        let mut mirror = LayoutMirror::new(&layout).unwrap();
        let edit = |session: &mut Session, mirror: &mut LayoutMirror, command: Value| {
            let outcome = handle(session, 0.0, json!({ "Layout": command }));
            assert!(outcome["reply"]["Ok"].is_object(), "{outcome}");
            mirror
                .apply(&outcome["updates"][0]["Changes"].to_string())
                .unwrap();
        };
        let crossed = slots_crossed(-1.0, 0.0, 10.0, 0.0, 0);
        let (start, end) = (
            mirror.gesture_end(-1.0, 0.0, 0),
            mirror.gesture_end(10.0, 0.0, 0),
        );
        let drawn = value(&stroke(&start, &crossed, &end).unwrap());
        let tracks = drawn["runs"][0].as_array().unwrap().clone();
        assert_eq!(tracks.len(), 10);
        edit(&mut session, &mut mirror, json!({ "AddTracks": tracks }));
        let mut block = |from: usize, to: usize| {
            let section = mirror
                .section_between(&tracks[from].to_string(), &tracks[to].to_string())
                .unwrap();
            let config = json!({ "passthrough_speed": null });
            let data = json!({ "name": format!("block {from}"), "section": value(&section),
                "aligned": config, "against": config });
            edit(&mut session, &mut mirror, json!({ "AddBlock": data }));
        };
        block(0, 2);
        block(7, 9);
        let blocks = value(&mirror.view())["blocks"].clone();
        let (a, b) = (blocks[0]["id"].clone(), blocks[1]["id"].clone());
        let home = json!({ "block": a, "direction": "Aligned" });
        let data = json!({ "name": "red", "strategy": null, "home": home });
        let train = json!({ "SetTrain": { "train": 1, "data": data } });
        edit(&mut session, &mut mirror, train);

        let began = handle(&mut session, 0.0, json!("BeginControl"));
        let mut state = StateMirror::new(&began["updates"][0]["ControlBegan"].to_string()).unwrap();
        let standing = value(&mirror.control_view(&state));
        assert_eq!(standing["trains"][0]["driving"], false);

        let destination = json!({ "name": "", "blocks": { b.as_str().unwrap(): null } });
        let go = json!({ "Control": { "SetDestination":
            { "train": 1, "destination": destination } } });
        let outcome = handle(&mut session, 0.0, go);
        assert_eq!(outcome["reply"]["Ok"], "Done", "{outcome}");
        state
            .apply(&outcome["updates"][0]["Events"].to_string())
            .unwrap();
        let driving = value(&mirror.control_view(&state));
        assert_eq!(driving["trains"][0]["driving"], true);
        // Its stretch is the connections between two markers of its leg.
        assert_eq!(driving["trains"][0]["stretch"].as_array().unwrap().len(), 5);
        assert!(outcome["wake_at"].is_number());

        // A track change is refused while control runs, and the mirror can
        // tell beforehand that it would be.
        let remove = json!({ "RemoveTracks": [tracks[5]] });
        let resolved = value(&mirror.resolve(&remove.to_string()).unwrap());
        assert!(mirror.structural(&resolved["Ok"].to_string()).unwrap());
        let refused = handle(&mut session, 0.0, json!({ "Layout": remove }));
        assert!(refused["reply"]["Err"]["Refused"].is_object(), "{refused}");

        let arrived = handle(&mut session, 60_000.0, json!("Advance"));
        state
            .apply(&arrived["updates"][0]["Events"].to_string())
            .unwrap();
        // The train is picked where it stands now: in the panel of block b.
        let picked = value(&mirror.pick_in(&state, "null", 8.0, 0.27, 0, 0.0).unwrap());
        assert_eq!(picked[0], json!({ "Symbol": 1 }));
        assert_eq!(
            value(&mirror.definitions())["trains"]["1"]["home"]["block"],
            a
        );
        assert_eq!(
            handle(&mut session, 60_000.0, json!("EndControl"))["reply"]["Ok"],
            "Done"
        );
    }

    /// What a session hands its host for the store opens again as it was,
    /// and a working copy opened as unsaved says so until it is saved.
    #[test]
    fn a_session_opens_from_the_documents_another_wrote() {
        let mut first = Session::new(&empty_layout(), None, false).unwrap();
        let command = json!({ "AddTracks": ["0,0,0|EW", "1,0,0|EW"] });
        let outcome = handle(&mut first, 0.0, json!({ "Layout": command }));
        assert_eq!(outcome["reply"]["Ok"]["Edit"]["dirty"], true);

        let mut second = Session::new(&first.layout(), Some(first.state()), true).unwrap();
        let snapshot = value(&second.snapshot());
        assert_eq!(snapshot["layout"], value(&first.snapshot())["layout"]);
        assert_eq!(snapshot["dirty"], true);
        second.mark_saved();
        assert_eq!(value(&second.snapshot())["dirty"], false);

        let saved = Session::new(&first.layout(), Some("no state".into()), false).unwrap();
        assert_eq!(value(&saved.snapshot())["dirty"], false);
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
