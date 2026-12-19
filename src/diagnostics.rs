//! CLI error presentation for callers that supply an output writer and usage information.

use std::{borrow::Cow, fmt, io, path::PathBuf};

use owo_colors::OwoColorize;

use crate::{
    animation,
    config::{theme, winstyle},
    error::Error,
    xerr::{HighlightQuoted, Suggestions},
};

/// Writes the error and its recovery guidance to the supplied writer.
pub fn write_error<A: AppInfoProvider, W: io::Write>(
    target: &mut W,
    error: &Error,
    app: &A,
) -> io::Result<()> {
    writeln!(target, "{} {error:#}", ERR_PREFIX.bright_red().bold())?;
    write!(target, "{}", tips(error, app))
}

/// Provides tips based on the error type.
fn tips<'a, A>(error: &'a Error, app: &A) -> Tips<'a>
where
    A: AppInfoProvider,
{
    match error {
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
            let mut tips = tips(error, app);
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
