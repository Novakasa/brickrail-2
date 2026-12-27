//! Written by hub-programs/build.py (`just hub-programs`). Do not edit.

use super::Program;

pub const SOURCES_DIGEST: u64 = 0x614ed5bb4e3f9196;

pub const PUPPET: Program = Program {
    name: "puppet",
    blob: include_bytes!("../../../hub-programs/build/puppet.mpy"),
    build: 0x96cc7a7a,
};
