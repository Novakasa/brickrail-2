//! The stored form of a layout and of its persistent state: the documents a
//! host keeps in its layout store and that export and import exchange. See
//! "The layout store" in `docs/design/architecture.md`.
//!
//! A document is JSON with the version of its form beside its content. What
//! is read comes from outside the core, a file the user may have edited, so
//! reading rejects what it cannot take and never panics.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use std::collections::{BTreeMap, BTreeSet};

use crate::layout::{InvalidLayout, Layout, Named};
use crate::persistent::PersistentState;

/// The version of the stored form this build writes and reads. Version 0 is
/// the form before the first release: it changes without a migration.
pub const VERSION: u32 = 0;

/// Why a document was not read.
#[derive(Clone, Debug, PartialEq)]
pub enum DecodeError {
    /// Not a document of the stored form at all.
    Malformed(String),
    /// Written in a version of the stored form this build does not read.
    Version(u32),
    /// A layout that breaks an invariant of the layout model.
    Invalid(InvalidLayout),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            DecodeError::Malformed(error) => write!(f, "not a layout document: {error}"),
            DecodeError::Version(version) => write!(
                f,
                "written in version {version} of the layout format; this build reads version {VERSION}"
            ),
            DecodeError::Invalid(invalid) => write!(f, "the layout is not valid: {invalid:?}"),
        }
    }
}

#[derive(Deserialize)]
struct Header {
    version: u32,
}

#[derive(Serialize)]
struct LayoutWritten<'a> {
    version: u32,
    layout: &'a Layout,
}

#[derive(Deserialize)]
struct LayoutRead {
    layout: Layout,
}

/// Brings a layout document written before switch entries had slots to the
/// form with them: an entry that lists its pulse motors gets a slot for
/// each, and a mapping that gives its states by pulse motor gives them by
/// slot, in the same order.
fn settle_switch_slots(document: &mut serde_json::Value) {
    let switches = document
        .pointer_mut("/layout/switches")
        .and_then(|switches| switches.as_object_mut());
    for entry in switches.into_iter().flat_map(|all| all.values_mut()) {
        let Some(entry) = entry.as_object_mut() else {
            continue;
        };
        let Some(serde_json::Value::Array(mut listed)) = entry.remove("pulse_motors") else {
            continue;
        };
        listed.sort_by_key(|pulse_motor| pulse_motor.as_u64());
        let mappings = entry
            .get_mut("branch_mappings")
            .and_then(|mappings| mappings.as_array_mut());
        for mapping in mappings.into_iter().flatten() {
            let Some(mapping) = mapping.as_object_mut() else {
                continue;
            };
            let Some(serde_json::Value::Object(by_pulse_motor)) =
                mapping.remove("pulse_motor_states")
            else {
                continue;
            };
            let state_of = |pulse_motor: &serde_json::Value| {
                let key = pulse_motor.as_u64()?.to_string();
                by_pulse_motor.get(&key).cloned()
            };
            let slot_states: Vec<_> = listed.iter().filter_map(state_of).collect();
            mapping.insert("slot_states".into(), slot_states.into());
        }
        entry.insert("pulse_motor_slots".into(), listed.into());
    }
}

#[derive(Serialize)]
struct StateWritten<'a> {
    version: u32,
    state: &'a PersistentState,
}

#[derive(Deserialize)]
struct StateRead {
    state: PersistentState,
}

fn write<T: Serialize>(document: &T) -> String {
    serde_json::to_string_pretty(document).expect("core values serialize to JSON")
}

fn read<T: DeserializeOwned>(text: &str) -> Result<T, DecodeError> {
    let malformed = |error: serde_json::Error| DecodeError::Malformed(error.to_string());
    let header: Header = serde_json::from_str(text).map_err(malformed)?;
    if header.version != VERSION {
        return Err(DecodeError::Version(header.version));
    }
    serde_json::from_str(text).map_err(malformed)
}

/// The stored form of `layout`.
pub fn encode_layout(layout: &Layout) -> String {
    write(&LayoutWritten {
        version: VERSION,
        layout,
    })
}

/// Reads a layout from its stored form. The layout it answers is valid.
pub fn decode_layout(text: &str) -> Result<Layout, DecodeError> {
    let malformed = |error: serde_json::Error| DecodeError::Malformed(error.to_string());
    let mut document: serde_json::Value = read(text)?;
    settle_switch_slots(&mut document);
    let LayoutRead { mut layout } = serde_json::from_value(document).map_err(malformed)?;
    settle_names(&mut layout.blocks, |id| id.to_string());
    settle_names(&mut layout.trains, |id| id.0.to_string());
    settle_names(&mut layout.destinations, |id| id.0.to_string());
    settle_names(&mut layout.strategies, |id| id.0.to_string());
    for data in layout.switches.values_mut() {
        *data = std::mem::take(data).with_mappings_in_branch_order();
    }
    layout.validate().map_err(DecodeError::Invalid)?;
    Ok(layout)
}

/// Makes the names of one kind fit the rule for names, which documents
/// written before the rule may break: one without a name is named by its
/// id, and one whose name an earlier one has gets a number after it.
fn settle_names<I: Ord + Copy, T: Named>(all: &mut BTreeMap<I, T>, id: impl Fn(&I) -> String) {
    let mut taken = BTreeSet::new();
    for (key, one) in all.iter_mut() {
        let base = match one.name() {
            "" => id(key),
            name => name.to_string(),
        };
        let mut name = base.clone();
        let mut n = 1;
        while !taken.insert(name.clone()) {
            n += 1;
            name = format!("{base} {n}");
        }
        if name != one.name() {
            one.set_name(name);
        }
    }
}

/// The stored form of `state`.
pub fn encode_state(state: &PersistentState) -> String {
    write(&StateWritten {
        version: VERSION,
        state,
    })
}

/// Reads persistent state from its stored form. It is a cache: a host that
/// cannot read it starts from none.
pub fn decode_state(text: &str) -> Result<PersistentState, DecodeError> {
    let StateRead { state } = read(text)?;
    Ok(state)
}
