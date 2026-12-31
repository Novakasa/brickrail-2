//! Writes the TypeScript declarations of what crosses to the UI: the types
//! named here and every type they are made of. Run by `npm run types`.
#![cfg(feature = "ts")]

use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};

use brickrail_core::control_view::ControlView;
use brickrail_core::editing::LayoutCommand;
use brickrail_core::geometry::LayoutView;
use brickrail_core::interaction::actions::ActionOffer;
use brickrail_core::interaction::world::{EditorHistoryStatus, LayoutCommandRefusal};
use brickrail_core::interaction::{HandleKind, InteractionEffect, InteractionView};
use brickrail_core::layout::block::BlockData;
use brickrail_core::layout::destination::Destination;
use brickrail_core::layout::marker::MarkerData;
use brickrail_core::layout::strategy::Strategy;
use brickrail_core::layout::train::TrainData;
use brickrail_core::session::{SessionInput, SessionOutcome, SessionSnapshot};
use ts_rs::{Config, TS, TypeVisitor};

const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/src/core.ts");

/// The declarations found so far, by the name of their type.
struct Found {
    config: Config,
    seen: HashSet<TypeId>,
    declarations: BTreeMap<String, String>,
}

impl TypeVisitor for Found {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        // A type with a file of its own is one that is declared; any other
        // is written out where it is used.
        if T::output_path().is_some() {
            let name = T::name(&self.config);
            let docs = T::docs().unwrap_or_default();
            let declaration = format!("{docs}export {}\n", T::decl(&self.config));
            let other = self.declarations.insert(name.clone(), declaration);
            assert!(other.is_none(), "two types are declared as {name}");
        }
        T::visit_dependencies(self);
        T::visit_generics(self);
    }
}

#[test]
fn write_the_declarations() {
    let mut found = Found {
        config: Config::new().with_large_int("number"),
        seen: HashSet::new(),
        declarations: BTreeMap::new(),
    };
    // What the session takes and gives.
    found.visit::<SessionInput>();
    found.visit::<SessionOutcome>();
    found.visit::<SessionSnapshot>();
    // What crosses a client's socket.
    found.visit::<brickrail_core::client_protocol::ClientMessage>();
    found.visit::<brickrail_core::client_protocol::HostMessage>();
    // What the mirrors show.
    found.visit::<LayoutView>();
    found.visit::<ControlView>();
    found.visit::<LayoutCommand>();
    found.visit::<LayoutCommandRefusal>();
    found.visit::<BlockData>();
    found.visit::<MarkerData>();
    found.visit::<TrainData>();
    found.visit::<Destination>();
    found.visit::<Strategy>();
    // What the interaction takes and gives.
    found.visit::<brickrail_core::interaction::InteractionInput>();
    found.visit::<InteractionEffect>();
    found.visit::<EditorHistoryStatus>();
    found.visit::<ActionOffer>();
    found.visit::<InteractionView>();
    found.visit::<HandleKind>();
    found.visit::<brickrail_core::interaction::fields::FieldView>();
    found.visit::<brickrail_core::interaction::fields::FieldAnswer>();
    found.visit::<brickrail_core::interaction::descriptions::SubjectDescription>();
    found.visit::<brickrail_core::interaction::descriptions::InventorySection>();
    found.visit::<brickrail_core::interaction::descriptions::ConnectingView>();
    found.visit::<brickrail_core::interaction::descriptions::SubjectCard>();
    found.visit::<brickrail_core::interaction::descriptions::HintWording>();

    let mut text = String::from("// Derived from the core by `npm run types`. Not to be edited.\n");
    for declaration in found.declarations.values() {
        text.push('\n');
        text.push_str(declaration);
    }
    std::fs::write(PATH, text).expect("the declarations are written");
}
