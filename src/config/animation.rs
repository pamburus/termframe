//! Animation settings and the values they accept.

// std imports
use std::{fmt, str::FromStr, time::Duration};

// third-party imports
use derive_more::Deref;
use garde::Validate;
use schemars::JsonSchema;
use serde::Deserialize;

/// Animation settings structure.
#[derive(Debug, Deserialize, Clone, Copy, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = super::schema::allow_partial)]
pub struct Animation {
    /// Screen samples per second.
    pub fps: Fps,
    /// Crossfade between screens, as a fraction of a frame.
    pub crossfade: Crossfade,
    /// Longest time a screen is held.
    pub max_idle: MaxIdle,
}

/// Screen samples per second.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, PartialOrd, JsonSchema)]
#[serde(try_from = "Float")]
#[schemars(try_from = "FpsRate")]
pub struct Fps(f64);

impl Fps {
    /// Highest supported sampling rate.
    pub const MAX: f64 = 120.0;

    /// Returns the number of samples per second.
    pub fn get(self) -> f64 {
        self.0
    }
}

#[derive(Validate, JsonSchema)]
struct FpsRate(
    #[garde(range(max = Fps::MAX))]
    #[schemars(extend("exclusiveMinimum" = 0))]
    f64,
);

impl TryFrom<f64> for Fps {
    type Error = Error;

    fn try_from(fps: f64) -> Result<Self, Error> {
        if fps > 0.0
            && FpsRate(fps).validate().is_ok()
            && Duration::try_from_secs_f64(fps.recip()).is_ok()
        {
            Ok(Self(fps))
        } else {
            Err(Error::FpsOutOfRange)
        }
    }
}

/// Crossfade between screens, as a fraction of a frame, from 0 (cut) to 1.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, PartialOrd, JsonSchema)]
#[serde(try_from = "Float")]
#[schemars(try_from = "CrossfadeFraction")]
pub struct Crossfade(f64);

impl Crossfade {
    /// Returns the crossfade duration, in seconds, at the given sampling rate.
    pub fn seconds(self, fps: Fps) -> f64 {
        self.0 / fps.get()
    }
}

#[derive(Validate, JsonSchema)]
struct CrossfadeFraction(#[garde(range(min = 0.0, max = 1.0))] f64);

impl TryFrom<f64> for Crossfade {
    type Error = Error;

    fn try_from(fraction: f64) -> Result<Self, Error> {
        if fraction.is_finite() && CrossfadeFraction(fraction).validate().is_ok() {
            Ok(Self(fraction))
        } else {
            Err(Error::CrossfadeOutOfRange)
        }
    }
}

/// Longest time a screen is held, including the final one, in seconds.
///
/// Positive values that round to zero nanoseconds are held for one nanosecond.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, PartialOrd, JsonSchema, Deref)]
#[serde(try_from = "Float")]
#[schemars(try_from = "f64", extend("exclusiveMinimum" = 0, "maximum" = MaxIdle::MAX.as_secs_f64()))]
pub struct MaxIdle(Duration);

impl MaxIdle {
    /// Maximum supported hold.
    pub const MAX: Duration = Duration::from_hours(1);

    /// Returns the longest hold.
    pub fn get(self) -> Duration {
        self.0
    }
}

impl TryFrom<f64> for MaxIdle {
    type Error = Error;

    fn try_from(seconds: f64) -> Result<Self, Error> {
        let duration = Duration::try_from_secs_f64(seconds).map_err(|_| Error::InvalidSeconds)?;
        if duration > Self::MAX {
            return Err(Error::MaxIdleTooLong);
        }
        if seconds == 0.0 {
            return Err(Error::ZeroMaxIdle);
        }
        Ok(Self(duration.max(Duration::from_nanos(1))))
    }
}

/// Displays each value as it is written in the settings.
macro_rules! impl_value {
    ($($name:ident => $display:expr),* $(,)?) => {$(
        impl FromStr for $name {
            type Err = Error;

            fn from_str(value: &str) -> Result<Self, Error> {
                value.parse::<f64>().map_err(|_| Error::NotANumber)?.try_into()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let display: fn(&Self) -> f64 = $display;
                write!(f, "{}", display(self))
            }
        }

        impl TryFrom<Float> for $name {
            type Error = Error;

            fn try_from(value: Float) -> Result<Self, Error> {
                f64::from(value).try_into()
            }
        }
    )*};
}

impl_value! {
    Fps => |fps| fps.0,
    Crossfade => |fraction| fraction.0,
    MaxIdle => |idle| idle.as_secs_f64(),
}

/// A number written either as an integer or as a float.
#[derive(Debug, Deserialize, Clone, Copy)]
#[serde(untagged)]
enum Float {
    Int(i64),
    Float(f64),
}

impl From<Float> for f64 {
    fn from(value: Float) -> Self {
        match value {
            Float::Int(value) => value as f64,
            Float::Float(value) => value,
        }
    }
}

/// Why an animation setting value is not accepted.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("must be a number")]
    NotANumber,
    #[error("must be positive and at most {}", Fps::MAX)]
    FpsOutOfRange,
    #[error("must be between 0 and 1")]
    CrossfadeOutOfRange,
    #[error("must be a non-negative number of seconds")]
    InvalidSeconds,
    #[error("must be greater than zero")]
    ZeroMaxIdle,
    #[error("must be at most {} seconds", MaxIdle::MAX.as_secs())]
    MaxIdleTooLong,
}

#[cfg(test)]
mod tests;
