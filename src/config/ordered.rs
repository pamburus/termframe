//! Nondecreasing sequences. Compare at the selected scalar so the parser
//! can still report the exact input path and span of a decrease.

// std imports
use std::{
    fmt::{self, Display},
    marker::PhantomData,
};

// third-party imports
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeSeed, Error as _, IgnoredAny, SeqAccess, Visitor},
};

/// A list of values ordered by the value itself or a component of each pair.
/// Equal keys are allowed. JSON Schema describes the items, Serde checks order.
#[derive(Debug, Clone, derive_more::Deref, schemars::JsonSchema)]
#[schemars(inline, with = "Vec<T>")]
pub struct Ordered<T, By = Ascending>(#[deref(forward)] Vec<T>, PhantomData<By>);

impl<T, By> Default for Ordered<T, By> {
    fn default() -> Self {
        Self(Vec::new(), PhantomData)
    }
}

#[derive(Debug, Clone)]
pub struct Ascending;

/// Sort key of a two-element array. INDEX is zero-based.
#[derive(Debug, Clone)]
pub struct ByIndex<const INDEX: usize, Names = Pair>(PhantomData<Names>);

pub trait Labels {
    const LIST: &'static str;
    const ITEM: &'static str;
    const KEY: &'static str;
}

#[derive(Debug, Clone)]
pub struct Pair;

impl Labels for Pair {
    const LIST: &'static str = "a list of pairs";
    const ITEM: &'static str = "a pair";
    const KEY: &'static str = "key";
}

struct Next<'a, T, By>(Option<&'a T>, PhantomData<By>);

trait Order {
    const LIST: &'static str;
}

impl Order for Ascending {
    const LIST: &'static str = "an ordered list";
}

impl<const I: usize, N: Labels> Order for ByIndex<I, N> {
    const LIST: &'static str = N::LIST;
}

impl<'de, T, By: Order> Deserialize<'de> for Ordered<T, By>
where
    for<'a> Next<'a, T, By>: DeserializeSeed<'de, Value = T>,
{
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(Self::default())
    }
}

impl<'de, T, By: Order> Visitor<'de> for Ordered<T, By>
where
    for<'a> Next<'a, T, By>: DeserializeSeed<'de, Value = T>,
{
    type Value = Self;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(By::LIST)
    }
    fn visit_seq<S: SeqAccess<'de>>(mut self, mut seq: S) -> Result<Self, S::Error> {
        while let Some(value) = seq.next_element_seed(Next(self.0.last(), PhantomData::<By>))? {
            self.0.push(value);
        }
        Ok(self)
    }
}

struct Key<'a, T>(Option<&'a T>, &'static str);

impl<'de, T: Deserialize<'de> + PartialOrd + Display> DeserializeSeed<'de> for Key<'_, T> {
    type Value = T;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<T, D::Error> {
        let value = T::deserialize(d)?;
        let previous = self.0.unwrap_or(&value);
        match value.partial_cmp(previous) {
            Some(std::cmp::Ordering::Less) => {
                return Err(D::Error::custom(format!(
                    "{} decreases from {previous} to {value}",
                    self.1
                )));
            }
            None => return Err(D::Error::custom(format!("{} is not comparable", self.1))),
            _ => {}
        }
        Ok(value)
    }
}

impl<'de, T: Deserialize<'de> + PartialOrd + Display> DeserializeSeed<'de>
    for Next<'_, T, Ascending>
{
    type Value = T;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<T, D::Error> {
        Key(self.0, "value").deserialize(d)
    }
}

impl<'de, T: Deserialize<'de> + PartialOrd + Display, const I: usize, N: Labels>
    DeserializeSeed<'de> for Next<'_, [T; 2], ByIndex<I, N>>
{
    type Value = [T; 2];
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        const {
            assert!(I < 2, "pair index must be 0 or 1");
        }
        d.deserialize_tuple(2, self)
    }
}

impl<'de, T: Deserialize<'de> + PartialOrd + Display, const I: usize, N: Labels> Visitor<'de>
    for Next<'_, [T; 2], ByIndex<I, N>>
{
    type Value = [T; 2];
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(N::ITEM)
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
        let mut element = |index| {
            let value = if index == I {
                seq.next_element_seed(Key(self.0.map(|pair| &pair[I]), N::KEY))?
            } else {
                seq.next_element::<T>()?
            };
            value.ok_or_else(|| S::Error::invalid_length(index, &self))
        };
        let pair = [element(0)?, element(1)?];
        if seq.next_element::<IgnoredAny>()?.is_some() {
            return Err(S::Error::invalid_length(3, &self));
        }
        Ok(pair)
    }
}
