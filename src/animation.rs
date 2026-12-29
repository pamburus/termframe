//! Turns a recording into the sequence of screens an animation shows.
//!
//! A recording is replayed into a [`Terminal`] and its screen is sampled at a
//! regular rate. Consecutive identical samples share a frame, and each frame is
//! shown for as long as the recording held it, with long pauses shortened.

// std imports
use std::{collections::HashMap, time::Duration};

// third-party imports
use itertools::Itertools;
use termwiz::{color::SrgbaTuple, surface::Surface};

// local imports
use crate::{
    cast::{self, Recording},
    term::{self, ScreenRef, Terminal},
};

mod budget;
mod playback;
mod values;

use budget::Budget;

pub use playback::{CapturedPlayback, Playback};

pub use values::{Crossfade, Fps, MaxIdle, ValueError};

/// Aggregate budget for retained terminal grids, in cells.
const MAX_CAPTURED_CELLS: usize = 8_000_000;

/// Roundoff allowed at a sampling boundary, in units of the timestamp's precision.
///
/// Converting a timestamp to sample ticks takes a subtraction and a product, so an
/// event exactly on a boundary can land a few units in the last place past it.
const SAMPLE_TICK_ROUNDOFF: f64 = 8.0 * f64::EPSILON;

/// One captured frame.
pub struct Frame {
    /// Timestamp of the frame, in seconds.
    pub time: f64,
    /// Screen contents at the frame.
    pub screen: Surface,
    /// Terminal foreground color at the frame.
    pub foreground: SrgbaTuple,
    /// Terminal background color at the frame.
    pub background: SrgbaTuple,
}

impl Frame {
    /// Borrows the retained grid and colors.
    pub fn screen(&self) -> ScreenRef<'_> {
        ScreenRef {
            surface: &self.screen,
            foreground: self.foreground,
            background: self.background,
        }
    }
}

/// Frames captured from a recording.
pub struct Capture {
    /// Captured frames in recording order.
    pub frames: Vec<Frame>,
}

impl Capture {
    /// Returns the characters shown by all captured frames.
    pub fn chars(&self) -> String {
        self.frames
            .iter()
            .map(|frame| frame.screen.screen_chars_to_string())
            .collect()
    }

    /// Resolves the captured screens’ holds and transitions.
    pub fn playback(
        &self,
        max_idle: MaxIdle,
        fade: Crossfade,
        fps: Fps,
    ) -> anyhow::Result<CapturedPlayback<'_>> {
        CapturedPlayback::new(
            &self.frames,
            &self.durations(max_idle.get()),
            fade.seconds(fps),
        )
    }

    /// Returns how long each frame stays on screen, in seconds.
    pub fn durations(&self, max_idle: Duration) -> Vec<f64> {
        let times: Vec<f64> = self.frames.iter().map(|frame| frame.time).collect();
        frame_durations(&times, max_idle)
    }
}

/// Options for replaying a recording.
pub struct CaptureOptions<'a> {
    /// Initial terminal background color.
    pub background: SrgbaTuple,
    /// Initial terminal foreground color.
    pub foreground: SrgbaTuple,
    /// Environment passed to the terminal.
    pub env: &'a HashMap<String, String>,
    /// Screen samples per second.
    pub fps: Fps,
    /// Recording timestamp where playback starts, in seconds.
    pub start_at: f64,
    /// Maximum estimated bytes retained across captured frames.
    pub max_capture_bytes: u64,
}

/// Why a recording could not be captured.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The distinct screens of the recording do not fit in the capture budget.
    #[error("recording exceeds the capture memory budget")]
    TooManyFrames,
}

/// Replays a recording into a terminal and captures its frames.
pub fn capture(recording: &Recording, options: &CaptureOptions<'_>) -> anyhow::Result<Capture> {
    cast::validate_grid(recording.width, recording.height)?;
    let mut terminal = Terminal::new(term::Options {
        cols: Some(recording.width),
        rows: Some(recording.height),
        background: Some(options.background),
        foreground: Some(options.foreground),
        env: options.env.clone(),
    });
    sample(
        &mut terminal,
        recording,
        options.fps.get(),
        options.start_at,
        Budget {
            cells: MAX_CAPTURED_CELLS,
            bytes: options.max_capture_bytes,
        },
    )
}

/// Replays every event and samples the resulting screen at regular intervals.
///
/// Only the last event before each sample can change its screen. Consecutive
/// identical samples share a frame, and the final screen is always retained.
fn sample(
    terminal: &mut Terminal,
    recording: &Recording,
    fps: f64,
    start: f64,
    mut budget: Budget,
) -> anyhow::Result<Capture> {
    let sample_time = |time: f64| {
        if time <= start {
            return start;
        }
        let ticks = (time - start) * fps;
        let nearest = ticks.round();
        let tick = if (ticks - nearest).abs() <= time * fps * SAMPLE_TICK_ROUNDOFF {
            nearest
        } else {
            ticks.ceil()
        }
        .max(1.0);
        let sample = start + tick / fps;
        if sample.is_finite() { sample } else { time }
    };
    let mut snapshot =
        |frames: &mut Vec<Frame>, screen: ScreenRef<'_>, time| -> Result<(), Error> {
            budget.reserve(frames, screen.surface)?;
            frames.push(Frame {
                time,
                screen: screen.surface.clone(),
                foreground: screen.foreground,
                background: screen.background,
            });
            Ok(())
        };
    let mut frames: Vec<Frame> = Vec::new();
    if recording
        .events
        .first()
        .is_none_or(|event| event.time > start)
    {
        snapshot(&mut frames, terminal.screen(), start)?;
    }
    let mut time = start;
    terminal.replay(
        recording.events.iter().map(|event| event.data.as_str()),
        |index| {
            // Preserve replay order even if timestamps in the recording go backward.
            time = time.max(sample_time(recording.events[index].time));
            if recording
                .events
                .get(index + 1)
                .is_some_and(|next| sample_time(next.time) <= time)
            {
                return None;
            }
            Some(time)
        },
        |time, screen, foreground, background| {
            if frames.last().is_some_and(|last| {
                last.foreground == foreground
                    && last.background == background
                    && same_screen(&last.screen, screen)
            }) {
                return Ok(());
            }
            snapshot(
                &mut frames,
                ScreenRef {
                    surface: screen,
                    foreground,
                    background,
                },
                time,
            )?;
            Ok(())
        },
    )?;

    Ok(Capture { frames })
}

/// Computes how long each captured frame stays on screen.
///
/// Frames are paced by their recorded timestamps. Pauses longer than
/// `max_idle` are shortened, and the final frame is held for `max_idle`
/// before the animation loops.
fn frame_durations(times: &[f64], max_idle: Duration) -> Vec<f64> {
    let max_idle = max_idle.as_secs_f64();
    times
        .iter()
        .enumerate()
        .map(|(index, time)| {
            times
                .get(index + 1)
                .map_or(max_idle, |next| (next - time).min(max_idle))
        })
        .collect()
}

/// Compares visible cells independently of the surface change sequence.
fn same_screen(left: &Surface, right: &Surface) -> bool {
    left.dimensions() == right.dimensions()
        && left
            .screen_lines()
            .iter()
            .zip(right.screen_lines())
            .all(|(a, b)| {
                a.visible_cells()
                    .zip_longest(b.visible_cells())
                    .all(|pair| {
                        pair.both().is_some_and(|(x, y)| {
                            x.cell_index() == y.cell_index() && x.same_contents(&y)
                        })
                    })
            })
}

#[cfg(test)]
mod tests;
