//! The WebAssembly wrapper: the core's editor, layout mirror and geometry
//! queries as the web UI calls them. Values cross the boundary as JSON, the
//! same encoding the socket to a native host uses. No logic lives here.
//!
//! A malformed argument is an `Err` and reaches JavaScript as an exception. A
//! rejected command is an answer, not an error: it comes back as data.

use brickrail_core::editing::{self, LayoutCommand};
use brickrail_core::geometry::{self, GestureEnd, SlotID};
use brickrail_core::interaction::Selection;
use brickrail_core::layout::switch::SwitchPositions;
use brickrail_core::layout::{Layout, LayoutChange};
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

/// The authoritative layout and its history: what the browser embeds when it
/// is the host that owns the layout.
#[wasm_bindgen]
pub struct Editor {
    inner: editing::Editor,
}

#[wasm_bindgen]
impl Editor {
    /// Starts editing an empty layout.
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Editor {
        Editor {
            inner: editing::Editor::new(Layout::default()),
        }
    }

    /// The layout as it stands: the snapshot a mirror starts from.
    pub fn layout(&self) -> String {
        json(self.inner.layout())
    }

    /// Resolves and applies a `LayoutCommand`. Answers a
    /// `Result<EditResponse, Rejection>`.
    pub fn command(&mut self, command: &str) -> Result<String, String> {
        let command: LayoutCommand = parse(command)?;
        Ok(json(&self.inner.command(command)))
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

    /// The `ElementDifference` from this layout to `after`: the elements
    /// `after` adds and those it removes, the latter with their shapes.
    #[wasm_bindgen(js_name = elementDifference)]
    pub fn element_difference(&self, after: &LayoutMirror) -> String {
        json(&self.layout.element_difference(&after.layout))
    }

    /// The layout as a renderer draws it: a `LayoutView`, with every switch
    /// at its default branch.
    pub fn view(&self) -> String {
        json(&self.layout.view(&SwitchPositions::new()))
    }

    /// The train definitions: a map from `TrainID` to `TrainData`.
    pub fn trains(&self) -> String {
        json(&self.layout.trains)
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

    /// The pick stack at a point: every `Element` whose shape lies within
    /// `tolerance` of it, those that hold the point first, each group
    /// topmost in element order first.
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

    /// A drag across two cells becomes one command; the mirror previews it,
    /// the editor applies it, and the mirror follows by the editor's changes.
    #[test]
    fn a_drawn_run_reaches_the_mirror_through_the_editor() {
        let mut editor = Editor::new();
        let mut mirror = LayoutMirror::new(&editor.layout()).unwrap();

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
        let difference = value(&mirror.element_difference(&preview));
        assert_eq!(difference["added"].as_array().unwrap().len(), 2);
        assert_eq!(difference["removed"], json!([]));

        let response = value(&editor.command(&command).unwrap());
        assert_eq!(response["Ok"]["can_undo"], true);
        mirror
            .apply(&response["Ok"]["changes"].to_string())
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
        let mut editor = Editor::new();
        let response = value(&editor.command("\"Undo\"").unwrap());
        assert_eq!(response["Err"], "NothingToUndo");
    }
}
