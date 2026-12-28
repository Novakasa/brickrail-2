//! The hub programs the core carries, in compiled form. See "Hub programs"
//! in `docs/design/hubs.md`. They are compiled by `just hub-programs` from
//! `brickrail-core/hub-programs`.

/// A hub program in compiled form.
#[derive(Debug, PartialEq, Eq)]
pub struct HubProgram {
    pub name: &'static str,
    /// What is downloaded to a hub.
    pub blob: &'static [u8],
    /// The digest that tells this compiled form from any other. The program
    /// reports it in its status.
    pub build_digest: u32,
}

mod generated;
pub use generated::*;

/// The 32-bit FNV-1a digest, which the hub programs' build tool computes too.
pub const fn fnv1a32(data: &[u8]) -> u32 {
    let mut value: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < data.len() {
        value = (value ^ data[i] as u32).wrapping_mul(0x0100_0193);
        i += 1;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv1a64(data: &[u8]) -> u64 {
        data.iter().fold(0xcbf2_9ce4_8422_2325, |value, &byte| {
            (value ^ byte as u64).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// The compiled programs are checked in. They are current when the
    /// sources are the ones they were compiled from.
    #[test]
    fn the_compiled_programs_are_those_of_the_sources() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/hub-programs");
        let mut sources: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "py"))
            .filter(|path| {
                let name = path.file_name().unwrap();
                name != "build.py" && name != "_build.py"
            })
            .collect();
        sources.sort();
        let mut data = vec![];
        for path in sources {
            data.extend_from_slice(path.file_name().unwrap().as_encoded_bytes());
            data.push(0);
            data.extend_from_slice(&std::fs::read(&path).unwrap());
            data.push(0);
        }
        assert_eq!(
            fnv1a64(&data),
            SOURCES_DIGEST,
            "the hub programs changed: run `just hub-programs`"
        );
    }

    #[test]
    fn fnv1a32_matches_its_reference_values() {
        assert_eq!(fnv1a32(b""), 0x811c_9dc5);
        assert_eq!(fnv1a32(b"a"), 0xe40c_292c);
        assert_eq!(fnv1a32(b"foobar"), 0xbf9c_f968);
    }
}
