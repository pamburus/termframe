//! Dispatch containers before decoding their contents. Forward scalars
//! directly to the inner type without an untagged Serde buffer.
use std::{fmt, marker::PhantomData};

use serde::{
    Deserialize, Deserializer,
    de::{
        DeserializeSeed, Error, IgnoredAny, IntoDeserializer, MapAccess, SeqAccess, Visitor,
        value::{BorrowedStrDeserializer, MapAccessDeserializer, SeqAccessDeserializer},
    },
};

pub(super) trait Shape<'de>: Sized {
    type Value;
    fn decode<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error>;
    fn map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error>;
    fn sequence<S: SeqAccess<'de>>(self, seq: S) -> Result<Self::Value, S::Error> {
        decode_sequence(self, seq)
    }
}

fn decode_sequence<'de, T: Shape<'de>, S: SeqAccess<'de>>(
    shape: T,
    mut seq: S,
) -> Result<T::Value, S::Error> {
    let value = shape.decode(Replay::new(SeqAccessDeserializer::new(&mut seq)))?;
    if seq.next_element::<IgnoredAny>()?.is_some() {
        return Err(S::Error::custom("unexpected trailing sequence element"));
    }
    Ok(value)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>, T>(d: D) -> Result<T, D::Error>
where
    PhantomData<T>: Shape<'de, Value = T>,
{
    d.deserialize_any(Dispatch(PhantomData::<T>))
}

struct Dispatch<T>(T);

impl<'de, T: Shape<'de>> Visitor<'de> for Dispatch<T> {
    type Value = T::Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a configuration value")
    }

    fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<T::Value, M::Error> {
        self.0.map(map)
    }
    fn visit_seq<S: SeqAccess<'de>>(self, seq: S) -> Result<T::Value, S::Error> {
        self.0.sequence(seq)
    }

    fn visit_unit<E: Error>(self) -> Result<T::Value, E> {
        self.0.decode(Replay {
            input: ().into_deserializer(),
            null: true,
        })
    }
    fn visit_bool<E: Error>(self, v: bool) -> Result<T::Value, E> {
        self.0.decode(Replay::new(v.into_deserializer()))
    }
    fn visit_i64<E: Error>(self, v: i64) -> Result<T::Value, E> {
        self.0.decode(Replay::new(v.into_deserializer()))
    }
    fn visit_u64<E: Error>(self, v: u64) -> Result<T::Value, E> {
        self.0.decode(Replay::new(v.into_deserializer()))
    }
    fn visit_i128<E: Error>(self, v: i128) -> Result<T::Value, E> {
        self.0.decode(Replay::new(v.into_deserializer()))
    }
    fn visit_u128<E: Error>(self, v: u128) -> Result<T::Value, E> {
        self.0.decode(Replay::new(v.into_deserializer()))
    }
    fn visit_f64<E: Error>(self, v: f64) -> Result<T::Value, E> {
        self.0.decode(Replay::new(v.into_deserializer()))
    }
    fn visit_str<E: Error>(self, v: &str) -> Result<T::Value, E> {
        self.0.decode(Replay::new(v.into_deserializer()))
    }
    fn visit_borrowed_str<E: Error>(self, v: &'de str) -> Result<T::Value, E> {
        self.0.decode(Replay::new(BorrowedStrDeserializer::new(v)))
    }
}

/// Run the target seed inside the parser's visitor at every level. This
/// preserves scalar types and lets TOML attach the scalar's own span to
/// errors raised by a seed after it has deserialized the value.
pub(super) fn strict<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    Checked(PhantomData::<T>).deserialize(d)
}

struct Checked<T>(T);

// Re-enter dispatch at every container boundary, including inside T.
impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for Checked<S> {
    type Value = S::Value;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_any(Dispatch(self))
    }
}

impl<'de, S: DeserializeSeed<'de>> Shape<'de> for Checked<S> {
    type Value = S::Value;
    fn decode<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        self.0.deserialize(d)
    }
    fn map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
        let value = self.decode(Replay::new(MapAccessDeserializer::new(Checked(&mut map))))?;
        // An externally tagged enum can return after just its variant.
        if map.next_key::<IgnoredAny>()?.is_some() {
            return Err(M::Error::custom("unexpected trailing map entry"));
        }
        Ok(value)
    }
    fn sequence<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        decode_sequence(self, Checked(seq))
    }
}

impl<'de, M: MapAccess<'de>> MapAccess<'de> for Checked<M> {
    type Error = M::Error;
    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, M::Error> {
        self.0.next_key_seed(Checked(seed))
    }
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, M::Error> {
        self.0.next_value_seed(Checked(seed))
    }
}

impl<'de, S: SeqAccess<'de>> SeqAccess<'de> for Checked<S> {
    type Error = S::Error;
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, S::Error> {
        self.0.next_element_seed(Checked(seed))
    }
}

// Serde's value deserializers forward option and newtype requests to
// deserialize_any, skipping the outer visitor. Restore those callbacks
// for both values and map keys, including newtypes around null.
struct Replay<D> {
    input: D,
    null: bool,
}

impl<D> Replay<D> {
    fn new(input: D) -> Self {
        Self { input, null: false }
    }
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for Replay<D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, D::Error> {
        self.input.deserialize_any(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, D::Error> {
        if self.null {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        self.input.deserialize_enum(name, variants, visitor)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}
