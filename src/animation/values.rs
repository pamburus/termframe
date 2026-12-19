//! Validated playback inputs.

use std::time::Duration;

use derive_more::Deref;

/// Screen samples per second.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Fps(f64);

impl Fps {
    /// Highest supported sampling rate.
    pub const MAX: f64 = 120.0;

    /// Returns the number of samples per second.
    pub fn get(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for Fps {
    type Error = ValueError;

    fn try_from(fps: f64) -> Result<Self, ValueError> {
        if fps > 0.0 && fps <= Self::MAX && Duration::try_from_secs_f64(fps.recip()).is_ok() {
            Ok(Self(fps))
        } else {
            Err(ValueError::FpsOutOfRange)
        }
    }
}

/// Crossfade between screens, as a fraction of a frame, from 0 (cut) to 1.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Crossfade(f64);

impl Crossfade {
    /// Smallest supported fade fraction.
    pub const MIN: f64 = 0.0;
    /// Largest supported fade fraction.
    pub const MAX: f64 = 1.0;

    /// Returns the fraction of one sampling interval.
    pub fn get(self) -> f64 {
        self.0
    }

    /// Returns the crossfade duration, in seconds, at the given sampling rate.
    pub fn seconds(self, fps: Fps) -> f64 {
        self.0 / fps.get()
    }
}

impl TryFrom<f64> for Crossfade {
    type Error = ValueError;

    fn try_from(fraction: f64) -> Result<Self, ValueError> {
        if (Self::MIN..=Self::MAX).contains(&fraction) {
            Ok(Self(fraction))
        } else {
            Err(ValueError::CrossfadeOutOfRange)
        }
    }
}

/// Longest time a screen is held, including the final one, in seconds.
///
/// Positive values that round to zero nanoseconds are held for one nanosecond.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Deref)]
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
    type Error = ValueError;

    fn try_from(seconds: f64) -> Result<Self, ValueError> {
        let duration =
            Duration::try_from_secs_f64(seconds).map_err(|_| ValueError::InvalidSeconds)?;
        if duration > Self::MAX {
            return Err(ValueError::MaxIdleTooLong);
        }
        if seconds == 0.0 {
            return Err(ValueError::ZeroMaxIdle);
        }
        Ok(Self(duration.max(Duration::from_nanos(1))))
    }
}

/// Why an animation setting value is not accepted.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ValueError {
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
