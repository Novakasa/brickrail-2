use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::primitives::{SwitchID, TrackConnectionID};

/// A switch's configuration in the layout. A switch is identified by the
/// track end its branches leave from and exists exactly while that end has
/// several connections; which branch it is set to is control state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SwitchData {}

/// The branch each switch is set to. A switch with no entry, or with one
/// that is none of its branches, is at its default branch.
pub type SwitchPositions = BTreeMap<SwitchID, TrackConnectionID>;
