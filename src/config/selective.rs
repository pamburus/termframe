use std::marker::PhantomData;

use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, value::MapAccessDeserializer},
};

use super::{
    mode::Mode,
    shape::{self, Shape},
};

/// A scalar or array shared by both modes, or an object with both values.
/// T must never deserialize from an object.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(untagged)]
pub enum Selective<T> {
    Uniform(T),
    #[schemars(extend("additionalProperties" = false, "required" = ["light", "dark"]))]
    Adaptive {
        light: T,
        dark: T,
    },
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Selective<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        shape::deserialize(d)
    }
}

impl<'de, T: Deserialize<'de>> Shape<'de> for PhantomData<Selective<T>> {
    type Value = Selective<T>;

    fn decode<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        T::deserialize(d).map(Selective::Uniform)
    }

    fn map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Modes<T> {
            light: T,
            dark: T,
        }

        // Require both keys even if T accepts null.
        #[derive(Deserialize)]
        struct Required<T>(T);
        let Modes {
            light: Required(light),
            dark: Required(dark),
        } = Modes::deserialize(MapAccessDeserializer::new(map))?;
        Ok(Selective::Adaptive { light, dark })
    }
}

impl<T> Selective<T> {
    /// Resolves the value based on the mode.
    pub fn resolve(&self, mode: Mode) -> &T {
        match self {
            Self::Uniform(value) => value,
            Self::Adaptive { light, dark } => match mode {
                Mode::Light => light,
                Mode::Dark => dark,
            },
        }
    }
}
