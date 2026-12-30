//! Borrow the parser tree so each number can be checked before dispatch.
//! yaml-peg's deserialize_any unwraps numeric conversions. Its typed
//! methods can also narrow integers or coerce them to strings.
use serde::de::{
    Deserializer, IntoDeserializer, Visitor,
    value::{MapDeserializer, SeqDeserializer},
};
use yaml_peg::{NodeRc, Yaml, serde::SerdeError};

struct Input<'a>(&'a NodeRc);

pub(super) fn input(node: &NodeRc) -> impl Deserializer<'_, Error = SerdeError> {
    Input(node)
}

impl<'de> IntoDeserializer<'de, SerdeError> for Input<'de> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for Input<'de> {
    type Error = SerdeError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        let node = self.0;
        let overflow = |pos| SerdeError {
            msg: "YAML number out of range".into(),
            pos,
        };
        match node.yaml() {
            Yaml::Int(_) => visitor.visit_i64(node.as_int().map_err(overflow)?),
            Yaml::Float(_) => visitor.visit_f64(node.as_float().map_err(overflow)?),
            Yaml::Seq(items) => visitor.visit_seq(SeqDeserializer::new(items.iter().map(Input))),
            Yaml::Map(items) => visitor.visit_map(MapDeserializer::new(
                items.iter().map(|(k, v)| (Input(k), Input(v))),
            )),
            _ => node.clone().deserialize_any(visitor),
        }
        .map_err(|mut error| {
            if error.pos == 0 {
                error.pos = node.pos();
            }
            error
        })
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple tuple_struct
        map struct enum identifier ignored_any
    }
}
