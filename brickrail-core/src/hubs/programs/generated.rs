//! Written by hub-programs/build.py (`just hub-programs`). Do not edit.

use super::Program;

pub const SOURCES_DIGEST: u64 = 0xe13069c8f003630c;

pub const PUPPET_HUB: Program = Program {
    name: "puppet_hub",
    blob: include_bytes!("../../../hub-programs/build/puppet_hub.mpy"),
    build: 0x2eebdf1d,
};

pub const PILOT_HUB: Program = Program {
    name: "pilot_hub",
    blob: include_bytes!("../../../hub-programs/build/pilot_hub.mpy"),
    build: 0xd69ca793,
};
