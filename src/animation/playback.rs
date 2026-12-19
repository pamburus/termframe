//! Validated frame holds and transition intervals, in seconds.

use anyhow::{Result, bail};

use super::Frame;

/// A borrowed capture and the timing resolved for its frames.
pub struct CapturedPlayback<'a> {
    frames: &'a [Frame],
    timing: Playback,
}

impl<'a> CapturedPlayback<'a> {
    pub(crate) fn new(frames: &'a [Frame], holds: &[f64], overlap: f64) -> Result<Self> {
        let timing = Playback::new(frames.len(), holds, overlap)?;
        Ok(Self { frames, timing })
    }

    /// Returns the frames in playback order.
    pub fn frames(&self) -> &'a [Frame] {
        self.frames
    }

    /// Returns the timing for these frames.
    pub fn timing(&self) -> &Playback {
        &self.timing
    }
}

/// Playback timing for a fixed number of frames.
pub struct Playback {
    bounds: Vec<f64>,
    total: f64,
    overlap: f64,
}

/// Incoming fade ends and the start of the fade back to the first frame.
pub struct Transitions {
    pub ends: Vec<f64>,
    pub loop_start: f64,
}

impl Playback {
    /// Validates the holds against the frame count and resolves crossfade timing.
    pub fn new(count: usize, holds: &[f64], overlap: f64) -> Result<Self> {
        if count != holds.len() {
            bail!("frame and duration counts must match");
        }
        if count == 0 {
            bail!("no frames to assemble");
        }
        if holds.iter().any(|hold| !hold.is_finite() || *hold <= 0.0) {
            bail!("frame durations must be finite and greater than zero");
        }
        if !overlap.is_finite() || overlap < 0.0 {
            bail!("crossfade duration must be finite and non-negative");
        }

        let mut total = 0.0;
        let mut bounds = Vec::with_capacity(count);
        for hold in holds {
            let end: f64 = total + hold;
            if !end.is_finite() {
                bail!("recording has no measurable duration");
            }
            if end <= total {
                bail!("frame timing exceeds animation precision");
            }
            bounds.push(end);
            total = end;
        }
        Ok(Self {
            bounds,
            total,
            overlap,
        })
    }

    pub fn bounds(&self) -> &[f64] {
        &self.bounds
    }

    pub fn total(&self) -> f64 {
        self.total
    }

    pub fn has_transitions(&self) -> bool {
        self.bounds.len() > 1 && self.overlap > 0.0
    }

    /// Resolves transitions in the caller's linear time coordinates.
    ///
    /// Map each operand before applying the interval policy so the output
    /// retains the precision of arithmetic in the destination coordinates.
    pub fn transitions(&self, position: impl Fn(f64) -> f64) -> Option<Transitions> {
        self.has_transitions().then(|| {
            let count = self.bounds.len();
            let total = position(self.total);
            let overlap = position(self.overlap.min(self.total));
            let final_start = position(self.bounds[count - 2]);
            // The final hold must accommodate both the incoming and loop fades.
            let final_overlap = overlap.min((total - final_start) / 2.0);
            let ends = std::iter::once(0.0)
                .chain(self.bounds.iter().copied().map(&position))
                .zip(self.bounds[..count - 1].iter().copied().map(&position))
                .map(|(start, end)| (start + overlap).min(end))
                .chain(std::iter::once(final_start + final_overlap))
                .collect();
            Transitions {
                ends,
                loop_start: total - final_overlap,
            }
        })
    }
}
