use std::panic::Location;

use serde::Serialize;

use crate::keys;

pub type CoreResult<T> = Result<T, CoreError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ErrorCode {
    ValidationError,
    ParseError,
    CameraError,
    InternalError,
    NetworkError,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorSeverity {
    Info,
    Warning,
    Error,
    Critical,
}

#[derive(Debug)]
pub struct CoreError {
    key: &'static str,
    code: ErrorCode,
    severity: ErrorSeverity,
    args: Vec<String>,
    location: &'static Location<'static>,
    technical_message: Option<String>,
}

impl CoreError {
    #[track_caller]
    fn new(key: &'static str, code: ErrorCode, severity: ErrorSeverity) -> Self {
        Self {
            key,
            code,
            severity,
            args: Vec::new(),
            location: Location::caller(),
            technical_message: None,
        }
    }

    #[track_caller]
    pub fn validation(key: &'static str) -> Self {
        Self::new(key, ErrorCode::ValidationError, ErrorSeverity::Warning)
    }

    #[track_caller]
    pub fn parse(key: &'static str) -> Self {
        Self::new(key, ErrorCode::ParseError, ErrorSeverity::Warning)
    }

    #[track_caller]
    pub fn camera(key: &'static str) -> Self {
        Self::new(key, ErrorCode::CameraError, ErrorSeverity::Error)
    }

    #[track_caller]
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(
            keys::INTERNAL,
            ErrorCode::InternalError,
            ErrorSeverity::Critical,
        )
        .with_tech(message)
    }

    #[track_caller]
    pub fn internal_warning(message: impl Into<String>) -> Self {
        Self::new(
            keys::INTERNAL,
            ErrorCode::InternalError,
            ErrorSeverity::Warning,
        )
        .with_tech(message)
    }

    pub fn with_args(mut self, args: Vec<String>) -> Self {
        if self.code != ErrorCode::InternalError {
            self.args = args;
        }
        self
    }

    pub fn with_tech(mut self, sanitized_message: impl Into<String>) -> Self {
        self.technical_message = Some(sanitized_message.into());
        self
    }

    pub fn key(&self) -> &'static str {
        self.key
    }
    pub fn code(&self) -> ErrorCode {
        self.code
    }
    pub fn severity(&self) -> ErrorSeverity {
        self.severity
    }
    pub fn args(&self) -> &[String] {
        &self.args
    }
    pub fn location(&self) -> &'static Location<'static> {
        self.location
    }
    pub fn technical_message(&self) -> Option<&str> {
        self.technical_message.as_deref()
    }
}
