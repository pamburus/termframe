// std imports
use std::{
    borrow::Cow,
    fmt, io,
    num::{ParseFloatError, ParseIntError, TryFromIntError},
    path::PathBuf,
};

// third-party imports
use config::ConfigError;
use owo_colors::OwoColorize;
use thiserror::Error;
use yaml_peg::serde as yaml;

use crate::{
    animation,
    config::{theme, winstyle},
    xerr::{HighlightQuoted, Suggestions},
};

/// Result is an alias for standard result with bound Error type.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Error is an error which may occur in the application.
#[derive(Error, Debug)]
pub enum Error {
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
        error: Box<Error>,
        /// Where the recording was saved
        saved: PathBuf,
    },
}

impl Error {
    /// Provides tips based on the error type.
    fn tips<'a, A>(&'a self, app: &A) -> Tips<'a>
    where
        A: AppInfoProvider,
    {
        match self {
            Error::Theme(theme::Error::ThemeNotFound { suggestions, .. }) => Tips {
                did_you_mean: did_you_mean(suggestions),
                usage: usage(app, UsageRequest::ListThemes)
                    .map(|usage| format!("use {usage} to list available themes"))
                    .into_iter()
                    .collect(),
            },
            Error::WindowStyle(winstyle::Error::WindowStyleNotFound { suggestions, .. }) => Tips {
                did_you_mean: did_you_mean(suggestions),
                usage: usage(app, UsageRequest::ListWindowStyles)
                    .map(|usage| format!("use {usage} to list available window styles"))
                    .into_iter()
                    .collect(),
            },
            Error::RecordingNotRendered { error, saved } => {
                let mut tips = error.tips(app);
                tips.usage.extend(
                    usage(app, UsageRequest::RenderCast(saved.clone())).map(|usage| {
                        format!(
                            "the recording was saved to {}; use {usage} to render it again",
                            saved.display()
                        )
                    }),
                );
                tips
            }
            Error::Other(error) => match error.downcast_ref() {
                Some(animation::Error::TooManyFrames) => Tips {
                    did_you_mean: None,
                    usage: usage(app, UsageRequest::SampleRate)
                        .zip(usage(app, UsageRequest::StartAt))
                        .map(|(fps, start_at)| {
                            format!(
                                "lower the rate with {fps}, start later with {start_at}, or use a smaller terminal"
                            )
                        })
                        .into_iter()
                        .collect(),
                },
                None => Default::default(),
            },
            _ => Default::default(),
        }
    }

    /// Logs the error to stderr.
    pub fn log<A>(&self, app: &A)
    where
        A: AppInfoProvider,
    {
        self.log_to(&mut io::stderr(), app).ok();
    }

    /// Logs the error to a specified target.
    pub fn log_to<A, W>(&self, target: &mut W, app: &A) -> io::Result<()>
    where
        A: AppInfoProvider,
        W: std::io::Write,
    {
        writeln!(target, "{} {:#}", ERR_PREFIX.bright_red().bold(), self)?;
        write!(target, "{}", self.tips(app))?;
        Ok(())
    }
}

/// Tips struct containing suggestions and usage information.
#[derive(Debug, Default)]
struct Tips<'a> {
    did_you_mean: Option<DidYouMean<'a>>,
    usage: Vec<String>,
}

impl std::fmt::Display for Tips<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let prefix = TIP_PREFIX.green();
        let prefix = prefix.bold();

        if let Some(did_you_mean) = &self.did_you_mean {
            writeln!(f, "{prefix} {did_you_mean}")?;
        }

        for usage in &self.usage {
            writeln!(f, "{prefix} {usage}")?;
        }

        Ok(())
    }
}

/// Trait for providing application information.
pub trait AppInfoProvider {
    /// Provides usage suggestions based on the request.
    fn usage_suggestion(&self, _request: UsageRequest) -> Option<UsageResponse> {
        None
    }
}

/// What a usage suggestion should let the user do.
pub enum UsageRequest {
    /// List the available themes.
    ListThemes,
    /// List the available window styles.
    ListWindowStyles,
    /// Render the recording saved at the path.
    RenderCast(PathBuf),
    /// Change the rate at which a recording is sampled.
    SampleRate,
    /// Start playback later in a recording.
    StartAt,
}

/// Type alias for usage response.
pub type UsageResponse = (Cow<'static, str>, Cow<'static, str>);

/// Generates usage information based on the request.
///
/// The suggestion names only the option, not the program path: the user may paste it into any shell, and no quoting of a path works in all of them.
fn usage<A: AppInfoProvider>(app: &A, request: UsageRequest) -> Option<String> {
    let (command, args) = app.usage_suggestion(request)?;
    let result = command.bold();
    if args.is_empty() {
        Some(result.to_string())
    } else {
        Some(format!("{result} {args}"))
    }
}

/// Struct representing "Did You Mean" suggestions.
#[derive(Debug)]
pub struct DidYouMean<'a> {
    suggestions: &'a Suggestions,
}

impl fmt::Display for DidYouMean<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "did you mean ")?;
        for (i, suggestion) in self.suggestions.iter().enumerate() {
            if i > 0 {
                write!(f, " or ")?;
            }
            write!(f, "{}", suggestion.hlq())?;
        }
        write!(f, "?")
    }
}

/// Generates "Did You Mean" suggestions.
fn did_you_mean(suggestions: &Suggestions) -> Option<DidYouMean<'_>> {
    if suggestions.is_empty() {
        return None;
    }

    Some(DidYouMean { suggestions })
}

const ERR_PREFIX: &str = "error:";
const TIP_PREFIX: &str = "  tip:";

#[cfg(test)]
mod tests;
