//! Reusable numeric constraints. Runtime checks and editor schemas read the same bounds.

// std imports
use std::{borrow::Cow, fmt::Display, marker::PhantomData};

// third-party imports
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, de::Error as _};

// local imports
use super::Number;

pub trait Bounds {
    const MIN: i32;
    const EXCLUSIVE: bool = false;
    const MAX: Option<i32> = None;
    fn name(inner: &str) -> String;
}

#[derive(Debug, Clone, Copy)]
pub struct Zero<const STRICT: bool>;

impl<const STRICT: bool> Bounds for Zero<STRICT> {
    const MIN: i32 = 0;
    const EXCLUSIVE: bool = STRICT;

    fn name(inner: &str) -> String {
        let prefix = if STRICT { "Positive" } else { "NonNegative" };
        format!("{prefix}{inner}")
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Interval<const MIN: i32, const MAX: i32>;

impl<const MIN: i32, const MAX: i32> Bounds for Interval<MIN, MAX> {
    const MIN: i32 = MIN;
    const MAX: Option<i32> = Some(MAX);

    fn name(inner: &str) -> String {
        format!("Bounded_{inner}_{MIN}_{MAX}")
    }
}

pub type Positive<T> = Constrained<T, Zero<true>>;
pub type NonNegative<T> = Constrained<T, Zero<false>>;
pub type Bounded<T, const MIN: i32, const MAX: i32> = Constrained<T, Interval<MIN, MAX>>;

/// A checked numeric value. Only expose immutable access to its contents.
#[derive(Debug, Clone, Copy, derive_more::Deref)]
pub struct Constrained<T, B>(#[deref] T, PhantomData<B>);

// Compare using the same representation as validation. In particular,
// Number::Int(1) and Number::Float(1.0) denote the same point.
impl<T: Copy + Into<f64>, B> PartialEq for Constrained<T, B> {
    fn eq(&self, other: &Self) -> bool {
        self.0.into() == other.0.into()
    }
}

impl<T: Copy + Into<f64>, B> PartialOrd for Constrained<T, B> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.0.into().partial_cmp(&other.0.into())
    }
}

impl<T: Display, B> Display for Constrained<T, B> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: Copy + Into<f64> + Display, B: Bounds> Constrained<T, B> {
    pub fn new(value: T) -> Result<Self, String> {
        let number = value.into();
        let min = f64::from(B::MIN);
        if !number.is_finite() || number < min || (B::EXCLUSIVE && number == min) {
            let rule = match (B::MIN, B::EXCLUSIVE) {
                (0, true) => "positive".to_owned(),
                (0, false) => "non-negative".to_owned(),
                (n, true) => format!("greater than {n}"),
                (n, false) => format!("at least {n}"),
            };
            return Err(format!("must be {rule}, got {value}"));
        }
        if let Some(max) = B::MAX
            && number > f64::from(max)
        {
            return Err(format!("must be at most {max}, got {value}"));
        }
        Ok(Self(value, PhantomData))
    }
}

impl<B: Bounds> TryFrom<Number> for Constrained<Number, B> {
    type Error = String;

    fn try_from(value: Number) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl Default for NonNegative<Number> {
    fn default() -> Self {
        Self(Number::default(), PhantomData)
    }
}

impl<'de, T, B> Deserialize<'de> for Constrained<T, B>
where
    T: Deserialize<'de> + Copy + Into<f64> + Display,
    B: Bounds,
{
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = T::deserialize(d)?;
        Self::new(value).map_err(D::Error::custom)
    }
}

impl<T: JsonSchema, B: Bounds> JsonSchema for Constrained<T, B> {
    fn schema_name() -> Cow<'static, str> {
        B::name(&T::schema_name()).into()
    }

    fn schema_id() -> Cow<'static, str> {
        format!("{}<{}>", std::any::type_name::<B>(), T::schema_id()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = T::json_schema(generator);
        let lower = if B::EXCLUSIVE {
            "exclusiveMinimum"
        } else {
            "minimum"
        };
        // Intersect with the storage type's bounds (e.g. unsigned integers).
        if schema
            .get(lower)
            .and_then(|v| v.as_f64())
            .is_none_or(|n| n < f64::from(B::MIN))
        {
            schema.insert(lower.into(), B::MIN.into());
        }
        if let Some(max) = B::MAX
            && schema
                .get("maximum")
                .and_then(|v| v.as_f64())
                .is_none_or(|n| n > f64::from(max))
        {
            schema.insert("maximum".into(), max.into());
        }
        schema
    }
}
