// std imports
use std::num::NonZeroU64;

// third-party imports
use parse_size::Config;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, de};

/// A positive byte count. Unit prefixes are binary, including short forms like 256m.
#[derive(Debug, Clone, Copy, JsonSchema)]
#[schemars(transparent)]
pub struct ByteSize(#[schemars(with = "String", length(min = 1))] NonZeroU64);

impl ByteSize {
    pub fn bytes(self) -> u64 {
        self.0.get()
    }
}

impl<'de> Deserialize<'de> for ByteSize {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Preserve the input type. Config otherwise coerces bare numbers to strings.
        #[derive(Deserialize)]
        #[serde(untagged, expecting = "a size string such as \"256m\"")]
        enum Input {
            Text(String),
        }
        let Input::Text(value) = Input::deserialize(deserializer)?;
        let bytes = Config::new()
            .with_binary()
            .parse_size(value.trim())
            .map_err(de::Error::custom)?;
        NonZeroU64::new(bytes)
            .map(Self)
            .ok_or_else(|| de::Error::custom("size must be at least one byte"))
    }
}
