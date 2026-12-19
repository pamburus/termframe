use std::fmt::Write;

use anyhow::{Context, Result};
use serde_json::Value;

use super::{Format, dimension};

const TICK_DIGITS: u32 = 15;
const TICKS_PER_SECOND: u128 = 10u128.pow(TICK_DIGITS);

#[derive(Default)]
pub(super) struct V3 {
    elapsed: u128,
    decimal: String,
}

impl Format for V3 {
    fn dimensions(&self, header: &Value) -> Result<(u16, u16)> {
        let term = header.get("term").context("cast v3 header missing term")?;
        Ok((dimension(term, "cols")?, dimension(term, "rows")?))
    }

    fn elapsed(&mut self, time: &str) -> Option<f64> {
        // Accumulate the source decimal intervals before conversion to binary64.
        let elapsed = self.elapsed.checked_add(decimal_ticks(time)?)?;
        if elapsed / TICKS_PER_SECOND > u128::from(u64::MAX) {
            return None;
        }
        self.elapsed = elapsed;
        let seconds = elapsed / TICKS_PER_SECOND;
        let fraction = elapsed % TICKS_PER_SECOND;
        self.decimal.clear();
        write!(self.decimal, "{seconds}.{fraction:015}").ok()?;
        self.decimal.parse().ok()
    }
}

/// Convert a validated JSON number to fixed-point ticks, including exponent form.
fn decimal_ticks(time: &str) -> Option<u128> {
    let (mantissa, exponent) = match time.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i64>().ok()?),
        None => (time, 0),
    };
    let mantissa = mantissa.trim_start_matches('-');
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let keep = i64::try_from(whole.len())
        .ok()?
        .saturating_add(exponent)
        .saturating_add(i64::from(TICK_DIGITS));
    if keep < 0 {
        return Some(0);
    }
    let keep = usize::try_from(keep).ok()?;
    let length = whole.len() + fraction.len();
    let mut digits = whole
        .bytes()
        .chain(fraction.bytes())
        .map(|digit| digit - b'0');
    let ticks = digits.by_ref().take(keep).try_fold(0u128, |ticks, digit| {
        ticks.checked_mul(10)?.checked_add(u128::from(digit))
    })?;
    if digits.next().is_some_and(|digit| digit >= 5) {
        ticks.checked_add(1)
    } else if keep > length && ticks != 0 {
        ticks.checked_mul(10u128.checked_pow(u32::try_from(keep - length).ok()?)?)
    } else {
        Some(ticks)
    }
}
