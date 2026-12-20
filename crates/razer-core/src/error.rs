use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("HID error: {0}")]
    Hid(#[from] hidapi::HidError),
    #[error("device rejected the command (status {0:?})")]
    Rejected(crate::report::Status),
    #[error("device says this command is not supported")]
    NotSupported,
    #[error("device did not answer correctly after {0} attempts")]
    NoAnswer(u32),
    #[error("bad response: {0}")]
    BadResponse(&'static str),
    #[error("invalid value: {0}")]
    InvalidValue(String),
    #[error("{0} is not connected")]
    NotConnected(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;
