use std::{hint::black_box, time::Instant};
#[cfg(not(feature = "garde"))]
use termframe::config::winstyle::WindowButton;

const INPUT: &str = r#"offset = 0
[overlay]
light = []
dark = [
    { ellipse = { rx = 2, ry = 1 }, color = "red" },
    { ellipse = { rx = 0, ry = 1 }, color = "red" },
]
"#;

#[cfg(feature = "garde")]
mod model {
    use garde::Validate;
    use serde::Deserialize;
    #[derive(Deserialize, Validate)]
    struct Button {
        #[garde(dive)]
        overlay: Option<Mode<Layers>>,
        #[garde(dive)]
        fill: Option<Mode<StringValue>>,
    }
    #[derive(Deserialize, Validate)]
    #[serde(untagged)]
    enum Mode<T: Validate<Context = ()>> {
        Pair {
            #[garde(dive)]
            light: T,
            #[garde(dive)]
            dark: T,
        },
        One(#[garde(dive)] T),
    }
    #[derive(Deserialize, Validate)]
    struct StringValue(#[garde(length(min = 1))] String);
    #[derive(Deserialize, Validate)]
    #[serde(untagged)]
    enum Layers {
        Many(#[garde(dive)] Vec<Layer>),
        One(#[garde(dive)] Layer),
    }
    #[derive(Deserialize, Validate)]
    struct Layer {
        #[garde(dive)]
        ellipse: Ellipse,
    }
    #[derive(Deserialize, Validate)]
    struct Ellipse {
        #[garde(range(min=f64::MIN_POSITIVE))]
        rx: f64,
    }
    pub fn check(s: &str) -> String {
        match serde_path_to_error::deserialize::<_, Button>(toml::Deserializer::parse(s).unwrap()) {
            Ok(b) => b
                .validate()
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default(),
            Err(e) => e.to_string(),
        }
    }
}

#[cfg(feature = "jsonschema")]
mod schema {
    use jsonschema::{ValidationError, error::ValidationErrorKind};
    use std::sync::LazyLock;
    use toml::de::DeTable;
    static CHECK: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
        let mut root: serde_json::Value = serde_json::from_str(include_str!(
            "../../../schema/json/window-style.schema.json"
        ))
        .unwrap();
        let defs = root["definitions"].take();
        jsonschema::validator_for(
            &serde_json::json!({"definitions":defs,"$ref":"#/definitions/WindowButton"}),
        )
        .unwrap()
    });
    fn leaves(e: &ValidationError, paths: &mut Vec<String>) {
        if let ValidationErrorKind::AnyOf { context } = e.kind() {
            // Prefer branches that entered an actual child of this
            // object/array over ones that rejected the container itself.
            // Keep all competing child paths so ambiguity can fall back.
            let branches: Vec<_> = context
                .iter()
                .map(|branch| {
                    let mut candidates = vec![];
                    for child in branch {
                        leaves(child, &mut candidates);
                    }
                    candidates
                })
                .collect();
            let here = e.instance_path().to_string();
            let descends = |branch: &Vec<String>| branch.iter().any(|path| path != &here);
            let nested = branches.iter().any(descends);
            for branch in branches {
                if !nested || descends(&branch) {
                    paths.extend(branch);
                }
            }
        } else {
            paths.push(e.instance_path().to_string())
        }
    }
    pub fn check(s: &str, native: String) -> String {
        let value: serde_json::Value = toml::from_str(s).unwrap();
        let mut paths = vec![];
        for e in CHECK.iter_errors(&value) {
            leaves(&e, &mut paths)
        }
        let Some(p) = paths.first() else {
            return native;
        };
        if paths.iter().any(|q| q != p) {
            return native;
        }
        let doc = DeTable::parse(s).unwrap();
        let mut keys = p.split('/').skip(1);
        let Some(mut v) = keys.next().and_then(|k| doc.get_ref().get(k)) else {
            return native;
        };
        for k in keys {
            let Some(next) = v
                .get_ref()
                .as_table()
                .and_then(|t| t.get(k))
                .or_else(|| v.get_ref().as_array()?.get(k.parse::<usize>().ok()?))
            else {
                return native;
            };
            v = next;
        }
        format!(
            "{p} {:?} ({} leaves here)",
            v.span(),
            paths.iter().filter(|q| *q == p).count()
        )
    }
}

fn load(s: &str) -> String {
    #[cfg(feature = "garde")]
    {
        return model::check(s);
    }
    #[cfg(not(feature = "garde"))]
    match toml::from_str::<WindowButton>(s) {
        Ok(_) => String::new(),
        Err(e) => {
            #[cfg(feature = "jsonschema")]
            return schema::check(s, e.to_string());
            #[cfg(not(feature = "jsonschema"))]
            e.to_string()
        }
    }
}
fn main() {
    for s in [
        INPUT.to_owned(),
        INPUT.replace("rx = 0", "rx = 'oops'"),
        INPUT.replace("rx = 0", "rx = 1"),
        "offset=0\nfill={light='red',dark=42}".into(),
    ] {
        let start = Instant::now();
        let result = load(&s);
        println!("first {:?} {result}", start.elapsed());
        let start = Instant::now();
        for _ in 0..1000 {
            black_box(load(black_box(&s)));
        }
        println!("mean {:?}", start.elapsed() / 1000);
    }
}
