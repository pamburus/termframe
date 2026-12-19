//! Schema rules for settings merged with the bundled defaults.

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use super::PaddingOption;

/// These tables may be supplied as partial overrides in user config files.
pub(super) fn allow_partial(schema: &mut Schema) {
    schema.remove("required");
    schema.insert("additionalProperties".into(), false.into());
}

/// The bundled padding table provides the other axis in a one-axis override.
pub(super) fn settings_padding(generator: &mut SchemaGenerator) -> Schema {
    let mut schema = PaddingOption::json_schema(generator);
    let variants = schema
        .get_mut("anyOf")
        .and_then(serde_json::Value::as_array_mut)
        .expect("padding schema should describe its untagged variants");
    let symmetric = variants
        .iter_mut()
        .find(|variant| variant.pointer("/properties/horizontal").is_some())
        .expect("padding schema should contain the symmetric table");
    allow_partial(
        <&mut Schema>::try_from(symmetric).expect("symmetric padding should be a schema"),
    );
    schema
}

/// Project the editor's hexadecimal color syntax for the external CSS color type.
pub(super) struct HexColor<const ALPHA: bool = false>;

impl<const ALPHA: bool> JsonSchema for HexColor<ALPHA> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        if ALPHA {
            "HexColorWithAlpha"
        } else {
            "HexColor"
        }
        .into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let pattern = if ALPHA {
            "^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$"
        } else {
            "^#[0-9a-fA-F]{6}$"
        };
        json_schema!({"type": "string", "pattern": pattern})
    }
}
