use anyhow::Result;
use serde_json::Value;

use super::{Format, dimension};

pub(super) struct V2;

impl Format for V2 {
    fn dimensions(&self, header: &Value) -> Result<(u16, u16)> {
        Ok((dimension(header, "width")?, dimension(header, "height")?))
    }

    fn elapsed(&mut self, time: &str) -> Option<f64> {
        time.parse().ok()
    }
}
