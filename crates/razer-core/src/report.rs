//! The 90-byte Razer control report.
//!
//! Layout (offsets into the 90 bytes):
//! ```text
//!  0      status              0x00 for a new command; device answers 0x01..0x05
//!  1      transaction id
//!  2..4   remaining packets   big endian, always 0 here
//!  4      protocol type       always 0
//!  5      data size           number of meaningful argument bytes
//!  6      command class
//!  7      command id          bit 7 set = "get" (device -> host)
//!  8..88  arguments           80 bytes
//!  88     crc                 XOR of bytes 2..88
//!  89     reserved
//! ```
//! Protocol facts as documented by the OpenRazer project.

use crate::error::{Error, Result};

pub const REPORT_LEN: usize = 90;
pub const ARGS_LEN: usize = 80;
const ARGS_OFFSET: usize = 8;
const CRC_OFFSET: usize = 88;

/// Transaction ids used by these devices.
pub mod tid {
    /// Used for "standard" and "misc" commands (game mode, DPI, battery...).
    pub const STANDARD: u8 = 0xFF;
    /// Used for "extended matrix" lighting commands.
    pub const EXTENDED: u8 = 0x3F;
}

/// Variable-storage flag sent in many lighting/DPI commands.
pub mod store {
    pub const NOSTORE: u8 = 0x00;
    pub const VARSTORE: u8 = 0x01;
}

/// Status byte returned by the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    New,
    Busy,
    Successful,
    Failure,
    Timeout,
    NotSupported,
    Unknown(u8),
}

impl From<u8> for Status {
    fn from(b: u8) -> Self {
        match b {
            0x00 => Status::New,
            0x01 => Status::Busy,
            0x02 => Status::Successful,
            0x03 => Status::Failure,
            0x04 => Status::Timeout,
            0x05 => Status::NotSupported,
            other => Status::Unknown(other),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Report {
    bytes: [u8; REPORT_LEN],
}

impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = (self.data_size() as usize).min(ARGS_LEN);
        write!(
            f,
            "Report {{ status: {:?}, tid: {:#04x}, class: {:#04x}, id: {:#04x}, size: {}, args: {:02x?} }}",
            self.status(),
            self.transaction_id(),
            self.command_class(),
            self.command_id(),
            self.data_size(),
            &self.args()[..n]
        )
    }
}

impl Report {
    /// Build a new command. Arguments start zeroed.
    pub fn new(command_class: u8, command_id: u8, data_size: u8) -> Self {
        let mut bytes = [0u8; REPORT_LEN];
        bytes[5] = data_size;
        bytes[6] = command_class;
        bytes[7] = command_id;
        Report { bytes }
    }

    /// Parse a report received from the device.
    pub fn from_bytes(raw: &[u8]) -> Result<Self> {
        let bytes: [u8; REPORT_LEN] = raw
            .get(..REPORT_LEN)
            .and_then(|s| s.try_into().ok())
            .ok_or(Error::BadResponse("response shorter than 90 bytes"))?;
        Ok(Report { bytes })
    }

    pub fn with_tid(mut self, tid: u8) -> Self {
        self.bytes[1] = tid;
        self
    }

    pub fn arg(mut self, index: usize, value: u8) -> Self {
        self.bytes[ARGS_OFFSET + index] = value;
        self
    }

    pub fn args_from(mut self, start: usize, values: &[u8]) -> Self {
        let s = ARGS_OFFSET + start;
        self.bytes[s..s + values.len()].copy_from_slice(values);
        self
    }

    pub fn status(&self) -> Status {
        Status::from(self.bytes[0])
    }
    pub fn transaction_id(&self) -> u8 {
        self.bytes[1]
    }
    pub fn remaining_packets(&self) -> u16 {
        u16::from_be_bytes([self.bytes[2], self.bytes[3]])
    }
    pub fn data_size(&self) -> u8 {
        self.bytes[5]
    }
    pub fn command_class(&self) -> u8 {
        self.bytes[6]
    }
    pub fn command_id(&self) -> u8 {
        self.bytes[7]
    }
    pub fn args(&self) -> &[u8] {
        &self.bytes[ARGS_OFFSET..ARGS_OFFSET + ARGS_LEN]
    }
    pub fn crc(&self) -> u8 {
        self.bytes[CRC_OFFSET]
    }

    pub fn compute_crc(&self) -> u8 {
        self.bytes[2..CRC_OFFSET].iter().fold(0, |acc, b| acc ^ b)
    }

    /// Final bytes to put on the wire, with the checksum filled in.
    pub fn to_wire(&self) -> [u8; REPORT_LEN] {
        let mut out = self.bytes;
        out[CRC_OFFSET] = self.compute_crc();
        out
    }

    /// Does `response` answer this request?
    pub fn matches(&self, response: &Report) -> bool {
        response.command_class() == self.command_class()
            && response.command_id() == self.command_id()
            && response.remaining_packets() == self.remaining_packets()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_is_xor_of_bytes_2_to_87() {
        // Get firmware version: class 0x00, id 0x81, size 0x02, tid 0xFF.
        let r = Report::new(0x00, 0x81, 0x02).with_tid(0xFF);
        let wire = r.to_wire();
        assert_eq!(wire[1], 0xFF);
        // tid (byte 1) is NOT part of the checksum.
        assert_eq!(wire[88], 0x02 ^ 0x81);
    }

    #[test]
    fn layout_offsets() {
        let r = Report::new(0x0F, 0x02, 0x09)
            .with_tid(0x3F)
            .arg(0, 1)
            .arg(1, 5)
            .arg(2, 1);
        let w = r.to_wire();
        assert_eq!(&w[..11], &[0, 0x3F, 0, 0, 0, 0x09, 0x0F, 0x02, 1, 5, 1]);
    }

    #[test]
    fn roundtrip_and_match() {
        let req = Report::new(0x07, 0x80, 0x02).with_tid(0xFF);
        let mut raw = req.to_wire();
        raw[0] = 0x02;
        raw[9] = 200;
        let resp = Report::from_bytes(&raw).unwrap();
        assert!(req.matches(&resp));
        assert_eq!(resp.status(), Status::Successful);
        assert_eq!(resp.args()[1], 200);
    }
}
