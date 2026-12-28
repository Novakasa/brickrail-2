//! The Pybricks profile: the commands a host writes to a hub, the events a
//! hub notifies, the capabilities a hub declares and the writes that download
//! a program. Bytes only; nothing here knows a transport.
//!
//! Checked against firmware 4.1.3, profile 1.7.0; see
//! `docs/hubs-findings.md`.

/// The Pybricks service, as a 128-bit UUID.
pub const SERVICE_UUID: u128 = 0xc5f50001_8280_46da_89f4_6d8051e4aeef;
/// The characteristic commands are written to and events are notified on.
pub const COMMAND_EVENT_UUID: u128 = 0xc5f50002_8280_46da_89f4_6d8051e4aeef;
/// The characteristic the hub capabilities are read from.
pub const CAPABILITIES_UUID: u128 = 0xc5f50003_8280_46da_89f4_6d8051e4aeef;
/// The firmware revision string of the device information service.
pub const FIRMWARE_REVISION_UUID: u128 = 0x00002a26_0000_1000_8000_00805f9b34fb;
/// The software revision string of the device information service, which
/// holds the profile version.
pub const SOFTWARE_REVISION_UUID: u128 = 0x00002a28_0000_1000_8000_00805f9b34fb;

const CMD_STOP_USER_PROGRAM: u8 = 0;
const CMD_START_USER_PROGRAM: u8 = 1;
const CMD_WRITE_USER_PROGRAM_META: u8 = 3;
const CMD_WRITE_USER_RAM: u8 = 4;
const CMD_WRITE_APP_DATA: u8 = 7;

const EVT_STATUS_REPORT: u8 = 0;
const EVT_WRITE_STDOUT: u8 = 1;
const EVT_WRITE_APP_DATA: u8 = 2;

/// Bytes a command spends before its payload.
const WRITE_USER_RAM_HEADER: usize = 5;
const WRITE_APP_DATA_HEADER: usize = 3;

/// A command, as the bytes of one write.
pub mod command {
    use super::*;

    pub fn stop_user_program() -> Vec<u8> {
        vec![CMD_STOP_USER_PROGRAM]
    }

    /// Starts the program the hub holds.
    pub fn start_user_program() -> Vec<u8> {
        vec![CMD_START_USER_PROGRAM]
    }

    /// Declares the size of the program the hub holds. A size of zero
    /// invalidates it, which is how a download begins.
    pub fn write_user_program_meta(size: u32) -> Vec<u8> {
        let mut bytes = vec![CMD_WRITE_USER_PROGRAM_META];
        bytes.extend_from_slice(&size.to_le_bytes());
        bytes
    }

    pub fn write_user_ram(offset: u32, data: &[u8]) -> Vec<u8> {
        let mut bytes = vec![CMD_WRITE_USER_RAM];
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(data);
        bytes
    }

    /// Overwrites the program's AppData buffer from `offset` on.
    pub fn write_app_data(offset: u16, data: &[u8]) -> Vec<u8> {
        let mut bytes = vec![CMD_WRITE_APP_DATA];
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(data);
        bytes
    }
}

/// The flags of a status report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusFlags(pub u32);

impl StatusFlags {
    pub const BATTERY_LOW_VOLTAGE_WARNING: u32 = 1 << 0;
    pub const BATTERY_LOW_VOLTAGE_SHUTDOWN: u32 = 1 << 1;
    pub const BATTERY_HIGH_CURRENT: u32 = 1 << 2;
    pub const BLE_ADVERTISING: u32 = 1 << 3;
    pub const BLE_LOW_SIGNAL: u32 = 1 << 4;
    pub const POWER_BUTTON_PRESSED: u32 = 1 << 5;
    pub const USER_PROGRAM_RUNNING: u32 = 1 << 6;
    pub const SHUTDOWN: u32 = 1 << 7;
    pub const SHUTDOWN_REQUESTED: u32 = 1 << 8;

    pub fn has(self, flag: u32) -> bool {
        self.0 & flag != 0
    }

    pub fn program_running(self) -> bool {
        self.has(Self::USER_PROGRAM_RUNNING)
    }
}

/// An event, decoded from one notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PybricksEvent {
    /// The firmware's own status, sent on change and repeatedly.
    Status { flags: StatusFlags },
    /// What the program printed, in pieces that follow no line boundary.
    Stdout(Vec<u8>),
    /// One `write_bytes` of the program.
    AppData(Vec<u8>),
    /// An event this code has no use for, such as telemetry.
    Other { kind: u8 },
}

/// A notification that is no event: empty, or shorter than its kind
/// requires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MalformedEvent;

impl PybricksEvent {
    pub fn decode(bytes: &[u8]) -> Result<PybricksEvent, MalformedEvent> {
        let (&kind, body) = bytes.split_first().ok_or(MalformedEvent)?;
        Ok(match kind {
            EVT_STATUS_REPORT => {
                // Later profiles append the running program's id and slot.
                let flags = body.first_chunk::<4>().ok_or(MalformedEvent)?;
                PybricksEvent::Status {
                    flags: StatusFlags(u32::from_le_bytes(*flags)),
                }
            }
            EVT_WRITE_STDOUT => PybricksEvent::Stdout(body.to_vec()),
            EVT_WRITE_APP_DATA => PybricksEvent::AppData(body.to_vec()),
            kind => PybricksEvent::Other { kind },
        })
    }
}

/// What a hub declares in its capabilities characteristic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HubCapabilities {
    /// The most bytes one write may hold, command byte included.
    pub max_write_size: u16,
    pub flags: u32,
    /// The most bytes a program may have.
    pub max_program_size: u32,
}

impl HubCapabilities {
    /// The hub takes programs in the multi-file format of bytecode version 6.
    pub const FLAG_MULTI_MPY_V6: u32 = 1 << 1;

    pub fn decode(bytes: &[u8]) -> Result<HubCapabilities, MalformedEvent> {
        // Later profiles append the number of program slots.
        let bytes = bytes.first_chunk::<10>().ok_or(MalformedEvent)?;
        Ok(HubCapabilities {
            max_write_size: u16::from_le_bytes([bytes[0], bytes[1]]),
            flags: u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]),
            max_program_size: u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]),
        })
    }

    pub fn takes_multi_mpy_v6(&self) -> bool {
        self.flags & Self::FLAG_MULTI_MPY_V6 != 0
    }

    /// The most bytes one AppData write may carry.
    pub fn max_app_data_write(&self) -> usize {
        (self.max_write_size as usize).saturating_sub(WRITE_APP_DATA_HEADER)
    }
}

/// The version of the Pybricks profile a hub speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProfileVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

impl ProfileVersion {
    /// The first profile with AppData.
    pub const APP_DATA: ProfileVersion = ProfileVersion {
        major: 1,
        minor: 4,
        patch: 0,
    };

    /// Decodes a software revision string such as `1.7.0`.
    pub fn decode(bytes: &[u8]) -> Result<ProfileVersion, MalformedEvent> {
        let text = core::str::from_utf8(bytes).map_err(|_| MalformedEvent)?;
        let mut parts = text
            .trim_end_matches('\0')
            .split('.')
            .map(|part| part.parse::<u16>().map_err(|_| MalformedEvent));
        let version = ProfileVersion {
            major: parts.next().ok_or(MalformedEvent)??,
            minor: parts.next().ok_or(MalformedEvent)??,
            patch: parts.next().ok_or(MalformedEvent)??,
        };
        match parts.next() {
            None => Ok(version),
            Some(_) => Err(MalformedEvent),
        }
    }

    pub fn has_app_data(self) -> bool {
        self >= Self::APP_DATA
    }
}

/// Why a program cannot be downloaded to a hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadError {
    /// The program has more bytes than the hub takes.
    TooLarge { size: usize, max: u32 },
    /// The hub's writes are too short to carry any of the program.
    WriteTooSmall,
}

/// The writes that download `program` to a hub, in order: the program the
/// hub holds is invalidated, the new one is written piece by piece, and its
/// size is declared last, so a download cut short leaves no program.
pub fn download(
    program: &[u8],
    capabilities: &HubCapabilities,
) -> Result<Vec<Vec<u8>>, DownloadError> {
    if program.len() > capabilities.max_program_size as usize {
        return Err(DownloadError::TooLarge {
            size: program.len(),
            max: capabilities.max_program_size,
        });
    }
    let piece = (capabilities.max_write_size as usize).saturating_sub(WRITE_USER_RAM_HEADER);
    if piece == 0 {
        return Err(DownloadError::WriteTooSmall);
    }
    let mut writes = vec![command::write_user_program_meta(0)];
    for (i, data) in program.chunks(piece).enumerate() {
        writes.push(command::write_user_ram((i * piece) as u32, data));
    }
    writes.push(command::write_user_program_meta(program.len() as u32));
    Ok(writes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A City hub on firmware 4.1.3: writes of 155, a program limit of 16232.
    fn city_hub() -> HubCapabilities {
        let mut bytes = vec![];
        bytes.extend_from_slice(&155u16.to_le_bytes());
        bytes.extend_from_slice(&0b10u32.to_le_bytes());
        bytes.extend_from_slice(&16232u32.to_le_bytes());
        bytes.push(1);
        HubCapabilities::decode(&bytes).unwrap()
    }

    #[test]
    fn commands_encode_little_endian() {
        assert_eq!(command::stop_user_program(), [0]);
        assert_eq!(command::start_user_program(), [1]);
        assert_eq!(command::write_user_program_meta(0x0102), [3, 2, 1, 0, 0]);
        assert_eq!(
            command::write_user_ram(0x0102, &[9, 8]),
            [4, 2, 1, 0, 0, 9, 8]
        );
        assert_eq!(command::write_app_data(0x0102, &[9, 8]), [7, 2, 1, 9, 8]);
    }

    #[test]
    fn capabilities_decode_with_and_without_slots() {
        let caps = city_hub();
        assert_eq!(caps.max_write_size, 155);
        assert_eq!(caps.max_program_size, 16232);
        assert!(caps.takes_multi_mpy_v6());
        assert_eq!(caps.max_app_data_write(), 152);

        let old = HubCapabilities::decode(&[164, 1, 244, 26, 0, 0, 15, 1, 0, 0]).unwrap();
        assert_eq!(old.max_write_size, 420);
        assert_eq!(old.flags, 6900);
        assert_eq!(old.max_program_size, 271);

        assert_eq!(HubCapabilities::decode(&[164, 1, 244]), Err(MalformedEvent));
    }

    #[test]
    fn events_decode() {
        // Running, on a profile that appends program id and slot.
        assert_eq!(
            PybricksEvent::decode(&[0, 0x40, 0x02, 0, 0, 0, 0]),
            Ok(PybricksEvent::Status {
                flags: StatusFlags(0x240)
            })
        );
        assert!(StatusFlags(0x240).program_running());
        assert!(!StatusFlags(0x208).program_running());
        assert_eq!(
            PybricksEvent::decode(b"\x01hi"),
            Ok(PybricksEvent::Stdout(b"hi".to_vec()))
        );
        assert_eq!(
            PybricksEvent::decode(&[2, 7, 8]),
            Ok(PybricksEvent::AppData(vec![7, 8]))
        );
        assert_eq!(
            PybricksEvent::decode(&[2]),
            Ok(PybricksEvent::AppData(vec![]))
        );
    }

    #[test]
    fn unknown_and_short_events_do_not_panic() {
        assert_eq!(
            PybricksEvent::decode(&[3, 1, 2, 3]),
            Ok(PybricksEvent::Other { kind: 3 })
        );
        assert_eq!(
            PybricksEvent::decode(&[200]),
            Ok(PybricksEvent::Other { kind: 200 })
        );
        assert_eq!(PybricksEvent::decode(&[]), Err(MalformedEvent));
        assert_eq!(PybricksEvent::decode(&[0, 1, 2]), Err(MalformedEvent));
    }

    #[test]
    fn profile_versions_decode_and_compare() {
        let v = ProfileVersion::decode(b"1.7.0").unwrap();
        assert_eq!((v.major, v.minor, v.patch), (1, 7, 0));
        assert!(v.has_app_data());
        assert!(ProfileVersion::decode(b"1.4.0").unwrap().has_app_data());
        assert!(!ProfileVersion::decode(b"1.3.0").unwrap().has_app_data());
        assert!(ProfileVersion::decode(b"1.10.0").unwrap() > v);
        assert_eq!(ProfileVersion::decode(b"1.7.0\0"), Ok(v));
        assert_eq!(ProfileVersion::decode(b"1.7"), Err(MalformedEvent));
        assert_eq!(ProfileVersion::decode(b"1.7.0.1"), Err(MalformedEvent));
        assert_eq!(ProfileVersion::decode(b"v1.7.0"), Err(MalformedEvent));
        assert_eq!(ProfileVersion::decode(&[0xff]), Err(MalformedEvent));
    }

    #[test]
    fn a_download_invalidates_writes_every_byte_once_and_declares_the_size() {
        let caps = city_hub();
        let program: Vec<u8> = (0..400u32).map(|i| i as u8).collect();
        let writes = download(&program, &caps).unwrap();

        assert_eq!(
            writes.first().unwrap(),
            &command::write_user_program_meta(0)
        );
        assert_eq!(
            writes.last().unwrap(),
            &command::write_user_program_meta(400)
        );

        let mut rebuilt = vec![];
        for write in &writes[1..writes.len() - 1] {
            assert!(write.len() <= caps.max_write_size as usize);
            assert_eq!(write[0], 4);
            let offset = u32::from_le_bytes([write[1], write[2], write[3], write[4]]);
            assert_eq!(offset as usize, rebuilt.len());
            rebuilt.extend_from_slice(&write[5..]);
        }
        assert_eq!(rebuilt, program);
        // 400 bytes in pieces of 150.
        assert_eq!(writes.len(), 2 + 3);
    }

    #[test]
    fn a_download_is_refused_when_it_cannot_fit() {
        let caps = city_hub();
        assert_eq!(
            download(&vec![0; 16233], &caps),
            Err(DownloadError::TooLarge {
                size: 16233,
                max: 16232
            })
        );
        assert!(download(&vec![0; 16232], &caps).is_ok());
        let tiny = HubCapabilities {
            max_write_size: 5,
            ..caps
        };
        assert_eq!(download(&[1], &tiny), Err(DownloadError::WriteTooSmall));
    }
}
