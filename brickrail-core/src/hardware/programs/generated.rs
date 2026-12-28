//! Written by hub-programs/build.py (`just hub-programs`). Do not edit.

use super::HubProgram;

pub const SOURCES_DIGEST: u64 = 0x55813fd9ff660ff9;

pub const PUPPET_HUB: HubProgram = HubProgram {
    name: "puppet_hub",
    blob: include_bytes!("../../../hub-programs/build/puppet_hub.mpy"),
    build_digest: 0x7b13361f,
};

pub const PILOT_HUB: HubProgram = HubProgram {
    name: "pilot_hub",
    blob: include_bytes!("../../../hub-programs/build/pilot_hub.mpy"),
    build_digest: 0x3fef1cf9,
};
