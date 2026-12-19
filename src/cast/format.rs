use std::io::BufRead;

use anyhow::{Context, Result, bail};
use serde_json::{Value, value::RawValue};

use super::{Event, Recording, validate_grid};

mod v2;
mod v3;

trait Format {
    fn dimensions(&self, header: &Value) -> Result<(u16, u16)>;
    /// Converts an event time, given as the JSON number text, to seconds since the start.
    fn elapsed(&mut self, time: &str) -> Option<f64>;
}

/// Parses an asciicast v2 or v3 recording.
/// Only output events affect the rendered screen.
pub fn parse(reader: impl BufRead) -> Result<Recording> {
    let mut lines = reader.lines();
    let header_line = lines.next().context("empty cast file")??;
    let header: Value = serde_json::from_str(&header_line).context("invalid cast header")?;
    let version = header
        .get("version")
        .and_then(Value::as_u64)
        .context("cast header missing version")?;
    match version {
        2 => read_events(v2::V2, &header, lines),
        3 => read_events(v3::V3::default(), &header, lines),
        _ => bail!("unsupported asciicast version {version}; expected v2 or v3"),
    }
}

fn read_events(
    mut format: impl Format,
    header: &Value,
    lines: impl Iterator<Item = std::io::Result<String>>,
) -> Result<Recording> {
    let (width, height) = format.dimensions(header)?;
    validate_grid(width, height)?;
    let mut events = Vec::new();
    for (index, line) in lines.enumerate() {
        let line = line.with_context(|| format!("error reading cast event #{}", index + 2))?;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Keep the event time as written: v3 intervals are summed as decimals.
        let value: &RawValue = serde_json::from_str(line)
            .with_context(|| format!("invalid cast event on line {}", index + 2))?;
        if !value.get().starts_with('[') {
            bail!("cast event on line {} is not an array", index + 2);
        }
        let fields: Vec<&RawValue> = serde_json::from_str(value.get())?;
        let time = fields
            .first()
            .map(|time| time.get())
            .filter(|time| time.starts_with(|c: char| c == '-' || c.is_ascii_digit()))
            .with_context(|| format!("cast event on line {} has no time", index + 2))?;
        if !time
            .parse::<f64>()
            .is_ok_and(|time| time.is_finite() && time >= 0.0)
        {
            bail!(
                "cast event on line {} has an invalid time: {time}",
                index + 2
            );
        }
        let time = format
            .elapsed(time)
            .with_context(|| format!("cast elapsed time on line {} is out of range", index + 2))?;
        let kind = fields
            .get(1)
            .and_then(|kind| serde_json::from_str::<String>(kind.get()).ok())
            .with_context(|| format!("cast event on line {} has no type", index + 2))?;
        if kind == "o" {
            let data = fields
                .get(2)
                .and_then(|data| serde_json::from_str::<String>(data.get()).ok())
                .with_context(|| {
                    format!("cast output event on line {} has no string data", index + 2)
                })?;
            events.push(Event { time, data });
        }
    }

    Ok(Recording {
        width,
        height,
        events,
    })
}

fn dimension(header: &Value, name: &str) -> Result<u16> {
    let value = header
        .get(name)
        .and_then(Value::as_u64)
        .with_context(|| format!("cast header missing {name}"))?;
    let value = u16::try_from(value)
        .with_context(|| format!("cast header {name} is out of range: {value}"))?;
    if value == 0 {
        bail!("cast header {name} must be greater than zero");
    }
    Ok(value)
}
