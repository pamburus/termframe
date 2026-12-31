// std imports
use std::{
    io,
    num::{ParseFloatError, ParseIntError, TryFromIntError},
    path::PathBuf,
};

// third-party imports
use config::ConfigError;
use thiserror::Error;
use yaml_peg::serde as yaml;

use crate::config::{theme, winstyle};

/// Result is an alias for standard result with bound Error type.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Error is an error which may occur in the application.
#[derive(Error, Debug)]
pub enum Error {
    /// Terminal capture failed.
    #[error(transparent)]
    Terminal(#[from] crate::term::Error),

    /// I/O error
    #[error(transparent)]
    Io(#[from] io::Error),

    /// Configuration loading error
    #[error("failed to load configuration: {0}")]
    Config(#[from] ConfigError),

    /// Infallible error
    #[error(transparent)]
    Infallible(#[from] std::convert::Infallible),

    /// Theme error
    #[error(transparent)]
    Theme(#[from] theme::Error),

    /// Window style error
    #[error(transparent)]
    WindowStyle(#[from] winstyle::Error),

    /// UTF-8 parsing error
    #[error("failed to parse utf-8 string: {0}")]
    Utf8(#[from] std::str::Utf8Error),

    /// UTF-8 construction error from bytes
    #[error("failed to construct utf-8 string from bytes: {0}")]
    FromUtf8(#[from] std::string::FromUtf8Error),

    /// YAML parsing error
    #[error("failed to parse yaml: {0}")]
    Yaml(#[from] yaml::SerdeError),

    /// TOML parsing error
    #[error("failed to parse toml: {0}")]
    Toml(#[from] toml::de::Error),

    /// JSON parsing error
    #[error("failed to parse json: {0}")]
    JsonParse(#[from] serde_json::Error),

    /// Integer conversion error
    #[error(transparent)]
    TryFromInt(#[from] TryFromIntError),

    /// Float parsing error
    #[error(transparent)]
    ParseFloat(#[from] ParseFloatError),

    /// Integer parsing error
    #[error(transparent)]
    ParseInt(#[from] ParseIntError),

    /// Other errors
    #[error(transparent)]
    Other(#[from] anyhow::Error),

    /// A live recording that could not be rendered; it was saved so that it can be rendered again
    #[error("recording could not be rendered: {error:#}")]
    RecordingNotRendered {
        /// Why the recording could not be rendered
        #[source]
        error: Box<Error>,
        /// Where the recording was saved
        saved: PathBuf,
    },
}
