//! Editor completions for window colors parsed by csscolorparser.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

/// CSS color. The loader validates function arguments, including nested colors.
#[derive(JsonSchema)]
#[schemars(untagged, extend("not" = {"pattern": "\\uFEFF"}))]
#[expect(
    dead_code,
    reason = "Schema only. The loader uses csscolorparser::Color."
)]
pub(in crate::config) enum CssColor {
    Hex(CssHexColor),
    Named(NamedColor),
    NonCanonical(NonCanonicalColorName),
    Rgb(RgbColor),
    Hsl(HslColor),
    Hwb(HwbColor),
    Hsv(HsvColor),
    Lab(LabColor),
    Lch(LchColor),
    Oklab(OklabColor),
    Oklch(OklchColor),
    Color(ColorFunction),
}

// ECMAScript whitespace omits NEXT LINE and includes BOM, excluded above.
const SPACE: &str = r"[\s\u0085]*";

macro_rules! color_format {
    ($name:ident, $pattern:literal, $description:literal, $example:literal) => {
        color_format!($name, function($pattern, $description, $example));
    };
    ($name:ident, $schema:expr) => {
        pub(in crate::config) struct $name;

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                $schema
            }
        }
    };
}

color_format!(
    CssHexColor,
    json_schema!({
        "type": "string",
        "description": "Three, four, six or eight hex digits, optionally prefixed with #.",
        "pattern": format!(r"^{SPACE}#?([0-9a-fA-F]{{3,4}}|[0-9a-fA-F]{{6}}|[0-9a-fA-F]{{8}}){SPACE}$"),
        "examples": ["#abc", "#abcd", "#112233", "#11223344"]
    })
);

color_format!(NamedColor, {
    let names = csscolorparser::NAMED_COLORS
        .keys()
        .map(|name| name.as_str())
        .chain(["transparent"])
        .collect::<Vec<_>>();
    json_schema!({
        "type": "string",
        "description": "CSS named color or transparent.",
        "enum": names
    })
});

// Enums are case-sensitive. Leave noncanonical spellings to the loader, but
// require a letter outside a-f so malformed bare hex cannot match as a name.
color_format!(
    NonCanonicalColorName,
    json_schema!({
        "type": "string",
        "description": "A CSS name with uppercase letters or surrounding whitespace.",
        "pattern": format!(r"^{SPACE}[a-fA-F]*[g-zG-Z][a-zA-Z]*{SPACE}$"),
        "not": {"pattern": "^[a-z]+$"},
        "examples": ["RebeccaPurple"]
    })
);

fn function(name: &str, description: &str, example: &str) -> Schema {
    json_schema!({
        "type": "string",
        "description": description,
        "pattern": format!(r"^{SPACE}{name}{SPACE}\([\s\S]+\){SPACE}$"),
        "examples": [example]
    })
}

color_format!(
    RgbColor,
    "[rR][gG][bB][aA]?",
    "Red, green, blue and optional alpha.",
    "rgb(255 0 0)"
);
color_format!(
    HslColor,
    "[hH][sS][lL][aA]?",
    "Hue, saturation and lightness.",
    "hsl(120 50% 50%)"
);
color_format!(
    HwbColor,
    "[hH][wW][bB][aA]?",
    "Hue, whiteness and blackness.",
    "hwb(120 10% 20%)"
);
color_format!(
    HsvColor,
    "[hH][sS][vV][aA]?",
    "Hue, saturation and value.",
    "hsv(120 50% 50%)"
);
color_format!(LabColor, "[lL][aA][bB]", "CIE Lab color.", "lab(50% 20 30)");
color_format!(
    LchColor,
    "[lL][cC][hH]",
    "CIE LCH color.",
    "lch(50% 30 120)"
);
color_format!(
    OklabColor,
    "[oO][kK][lL][aA][bB]",
    "Oklab color.",
    "oklab(50% 0.1 0.1)"
);
color_format!(
    OklchColor,
    "[oO][kK][lL][cC][hH]",
    "Oklch color.",
    "oklch(50% 0.1 120)"
);
color_format!(
    ColorFunction,
    "[cC][oO][lL][oO][rR]",
    "Components in a named color space.",
    "color(display-p3 1 0 0)"
);
