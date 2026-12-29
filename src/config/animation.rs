//! Animation settings and the values they accept.

// std imports
use std::{fmt, str::FromStr, time::Duration};

// third-party imports
use derive_more::{Deref, DerefMut};
use schemars::JsonSchema;
use serde::Deserialize;

// local imports
use super::types::ByteSize;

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
    /// Maximum estimated size of retained animation frames, for example "256m" for 256 MiB.
    pub max_capture_size: ByteSize,
}

/// Screen samples per second.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, PartialOrd, JsonSchema, Deref, DerefMut)]
#[serde(try_from = "Float")]
#[schemars(try_from = "f64", extend("maximum" = Fps::MAX, "exclusiveMinimum" = 0))]
pub struct Fps(#[schemars(with = "f64")] crate::animation::Fps);

impl Fps {
    /// Highest supported sampling rate.
    pub const MAX: f64 = crate::animation::Fps::MAX;

    /// Returns the number of samples per second.
    pub fn get(self) -> f64 {
        self.0.get()
    }
}

impl TryFrom<f64> for Fps {
    type Error = Error;

    fn try_from(fps: f64) -> Result<Self, Error> {
        crate::animation::Fps::try_from(fps).map(Self)
    }
}

impl From<Fps> for crate::animation::Fps {
    fn from(value: Fps) -> Self {
        value.0
    }
}

/// Crossfade between screens, as a fraction of a frame, from 0 (cut) to 1.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, PartialOrd, JsonSchema, Deref, DerefMut)]
#[serde(try_from = "Float")]
#[schemars(try_from = "f64", extend("minimum" = crate::animation::Crossfade::MIN, "maximum" = crate::animation::Crossfade::MAX))]
pub struct Crossfade(#[schemars(with = "f64")] crate::animation::Crossfade);

impl Crossfade {
    /// Returns the crossfade duration, in seconds, at the given sampling rate.
    pub fn seconds(self, fps: Fps) -> f64 {
        self.0.seconds(fps.into())
    }
}

impl From<Crossfade> for crate::animation::Crossfade {
    fn from(value: Crossfade) -> Self {
        value.0
    }
}

impl TryFrom<f64> for Crossfade {
    type Error = Error;

    fn try_from(fraction: f64) -> Result<Self, Error> {
        crate::animation::Crossfade::try_from(fraction).map(Self)
    }
}

/// Longest time a screen is held, including the final one, in seconds.
///
/// Positive values that round to zero nanoseconds are held for one nanosecond.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, PartialOrd, JsonSchema, Deref, DerefMut)]
#[serde(try_from = "Float")]
#[schemars(try_from = "f64", extend("exclusiveMinimum" = 0, "maximum" = MaxIdle::MAX.as_secs_f64()))]
pub struct MaxIdle(#[schemars(with = "f64")] crate::animation::MaxIdle);

impl MaxIdle {
    /// Maximum supported hold.
    pub const MAX: Duration = crate::animation::MaxIdle::MAX;

    /// Returns the longest hold.
    pub fn get(self) -> Duration {
        self.0.get()
    }
}

impl From<MaxIdle> for crate::animation::MaxIdle {
    fn from(value: MaxIdle) -> Self {
        value.0
    }
}

impl TryFrom<f64> for MaxIdle {
    type Error = Error;

    fn try_from(seconds: f64) -> Result<Self, Error> {
        crate::animation::MaxIdle::try_from(seconds).map(Self)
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
    Fps => |fps| fps.get(),
    Crossfade => |fraction| fraction.0.get(),
    MaxIdle => |idle| idle.get().as_secs_f64(),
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

pub use crate::animation::ValueError as Error;

#[cfg(test)]
mod tests;
