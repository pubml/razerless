//! Sending reports and reading answers.

use crate::error::{Error, Result};
use crate::report::{REPORT_LEN, Report, Status};
use std::time::Duration;

/// Anything that can carry a request and return the device's answer.
pub trait Transport: Send {
    fn exchange(&mut self, request: &Report) -> Result<Report>;
}

/// A HID device opened through hidapi. Feature report id 0 carries the 90 bytes.
pub struct HidTransport {
    dev: hidapi::HidDevice,
    /// Time the device needs between receiving a command and having the answer ready.
    wait: Duration,
    retries: u32,
}

impl HidTransport {
    pub fn new(dev: hidapi::HidDevice, wait: Duration) -> Self {
        HidTransport {
            dev,
            wait,
            retries: 3,
        }
    }

    fn try_once(&mut self, request: &Report) -> Result<Report> {
        let mut out = [0u8; REPORT_LEN + 1];
        out[1..].copy_from_slice(&request.to_wire());
        self.dev.send_feature_report(&out)?;

        std::thread::sleep(self.wait);

        let mut buf = [0u8; REPORT_LEN + 1];
        buf[0] = 0; // report id
        let n = self.dev.get_feature_report(&mut buf)?;
        // Backends differ on whether the report id byte is counted/included.
        let payload = if n == REPORT_LEN {
            &buf[..REPORT_LEN]
        } else {
            &buf[1..]
        };
        Report::from_bytes(payload)
    }
}

impl Transport for HidTransport {
    fn exchange(&mut self, request: &Report) -> Result<Report> {
        let mut last_err = None;
        for attempt in 1..=self.retries {
            match self.try_once(request) {
                Ok(resp) if !request.matches(&resp) => {
                    log::debug!("attempt {attempt}: response does not match request: {resp:?}");
                    last_err = Some(Error::BadResponse("response does not match request"));
                }
                Ok(resp) => match resp.status() {
                    // Some commands answer "busy" but do succeed (OpenRazer treats this as success).
                    Status::Successful | Status::Busy => return Ok(resp),
                    Status::NotSupported => return Err(Error::NotSupported),
                    Status::Failure => return Err(Error::Rejected(Status::Failure)),
                    other => {
                        log::debug!("attempt {attempt}: status {other:?}");
                        last_err = Some(Error::Rejected(other));
                    }
                },
                Err(e) => {
                    log::debug!("attempt {attempt}: {e}");
                    last_err = Some(e);
                }
            }
            std::thread::sleep(Duration::from_millis(20 * attempt as u64));
        }
        Err(last_err.unwrap_or(Error::NoAnswer(self.retries)))
    }
}

/// Test helper: records requests and answers "successful" with canned args.
#[derive(Default)]
pub struct MockTransport {
    pub sent: Vec<Report>,
    pub answers: std::collections::VecDeque<Vec<u8>>,
}

impl Transport for MockTransport {
    fn exchange(&mut self, request: &Report) -> Result<Report> {
        self.sent.push(request.clone());
        let mut raw = request.to_wire();
        raw[0] = 0x02;
        if let Some(args) = self.answers.pop_front() {
            raw[8..8 + args.len()].copy_from_slice(&args);
        }
        Report::from_bytes(&raw)
    }
}
