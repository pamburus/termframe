//! Timing for overlapping terminal frames in SVG paint order.

use itertools::Itertools;

/// Style of a frame while it is shown.
pub(super) const VISIBLE: &str = "opacity: 1; visibility: visible; pointer-events: auto";
/// Style of a frame while it is hidden.
pub(super) const HIDDEN: &str = "opacity: 0; visibility: hidden; pointer-events: none";

pub(super) struct Timeline {
    starts: Vec<f64>,
    ends: Vec<f64>,
    loop_start: f64,
}

impl Timeline {
    pub(super) fn new(bounds: &[f64], total: f64, seconds: f64) -> Option<Self> {
        if bounds.len() < 2 || seconds <= 0.0 {
            return None;
        }

        let overlap = seconds.min(total) / total * 100.0;
        let starts: Vec<_> = std::iter::once(0.0)
            .chain(bounds.iter().copied().take(bounds.len() - 1))
            .collect();
        let mut ends: Vec<_> = starts
            .iter()
            .zip(bounds)
            .map(|(start, end)| (start + overlap).min(*end))
            .collect();
        // Leave time for both transitions when the recording has a short final hold.
        let last = starts.len() - 1;
        let final_overlap = overlap.min((100.0 - starts[last]) / 2.0);
        ends[last] = starts[last] + final_overlap;
        let loop_start = 100.0 - final_overlap;
        Some(Self {
            starts,
            ends,
            loop_start,
        })
    }

    pub(super) fn keyframes(&self, index: usize) -> String {
        let start = self.starts[index];
        let end = self.ends[index];
        let loop_start = self.loop_start;

        // Fade both frames over the same interval. The isolated plus-lighter
        // group adds their premultiplied colors and alpha in proportion.
        match (index, self.ends.get(index + 1)) {
            (0, Some(next_end)) => format!(
                "{} {} {} {} {}",
                hold(0.0, true),
                fade(self.starts[1], true),
                hold(*next_end, false),
                fade(loop_start, false),
                hold(100.0, true)
            ),
            (_, Some(next_end)) => format!(
                "{} {} {} {} {}",
                hold(0.0, false),
                fade(start, false),
                hold(end, true),
                fade(self.starts[index + 1], true),
                hold(*next_end, false)
            ),
            (_, None) => format!(
                "{} {} {} {} {}",
                hold(0.0, false),
                fade(start, false),
                hold(end, true),
                fade(loop_start, true),
                hold(100.0, false)
            ),
        }
    }
}

fn hold(time: f64, visible: bool) -> String {
    stop(time, visible, "; animation-timing-function: steps(1,end)")
}

fn fade(time: f64, visible: bool) -> String {
    stop(time, visible, "; animation-timing-function: linear")
}

fn stop(time: f64, visible: bool, timing: &str) -> String {
    let style = if visible { VISIBLE } else { HIDDEN };
    format!("{time}% {{ {style}{timing} }}")
}

#[cfg(test)]
mod tests;

/// Backgrounds for a crossfade. A constant color is painted once.
pub(super) struct Background {
    colors: Vec<csscolorparser::Color>,
    opacity: Option<f32>,
}

impl Background {
    pub(super) fn new(
        colors: impl IntoIterator<Item = csscolorparser::Color>,
        opacity: Option<f32>,
    ) -> Self {
        let mut colors: Vec<_> = colors.into_iter().collect();
        if colors.iter().all_equal() {
            colors.truncate(1);
        }
        Self { colors, opacity }
    }

    pub(super) fn shared(&self, top: f32) -> Option<svg::node::element::Rectangle> {
        (self.colors.len() == 1).then(|| self.rectangle(&self.colors[0], top))
    }

    pub(super) fn frame(&self, index: usize, top: f32) -> Option<svg::node::element::Rectangle> {
        // Composite a changing background with its own text before blending
        // the two frames, so a pixel common to both frames retains its color.
        (self.colors.len() > 1).then(|| self.rectangle(&self.colors[index], top))
    }

    fn rectangle(&self, color: &csscolorparser::Color, top: f32) -> svg::node::element::Rectangle {
        let mut background = svg::node::element::Rectangle::new()
            .set("class", "cast-background")
            .set("y", top)
            .set("width", "100%")
            .set("height", "100%")
            .set("fill", color.to_css_hex().to_string());
        if let Some(opacity) = self.opacity {
            background = background.set("fill-opacity", opacity);
        }
        background
    }
}
