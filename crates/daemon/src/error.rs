//! Errors that are reported to a client.

use remoteanything_protocol::message::ErrorCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub code: ErrorCode,
    pub message: String,
}

impl Failure {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Failure {
        Failure { code, message: message.into() }
    }

    pub fn bad_request(message: impl Into<String>) -> Failure {
        Failure::new(ErrorCode::BadRequest, message)
    }

    /// The device was removed or went away while its request was in progress.
    pub fn disconnected() -> Failure {
        Failure::failed("the connection ended")
    }

    pub fn device() -> Failure {
        Failure::failed("the input device failed")
    }

    pub fn not_found(message: impl Into<String>) -> Failure {
        Failure::new(ErrorCode::NotFound, message)
    }

    pub fn failed(message: impl std::fmt::Display) -> Failure {
        Failure::new(ErrorCode::Failed, message.to_string())
    }

    pub fn unavailable(message: impl std::fmt::Display) -> Failure {
        Failure::new(ErrorCode::Unavailable, message.to_string())
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Failure::failed(e)
    }
}
