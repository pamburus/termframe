//! Generate the JSON schemas used by editors for termframe configuration.

use std::{fs, path::Path};

use anyhow::{Context, Result};
use schemars::{JsonSchema, Schema, generate::SchemaSettings};
use termframe::config::{Settings, theme::ThemeConfig, winstyle::WindowStyleConfig};

fn schema<T: JsonSchema>() -> Schema {
    SchemaSettings::draft07()
        .for_deserialize()
        .into_generator()
        .into_root_schema_for::<T>()
}

fn main() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/json");
    run(&dir, std::env::args().nth(1).as_deref())
}

fn run(dir: &Path, arg: Option<&str>) -> Result<()> {
    let check = match arg {
        None => false,
        Some("--check") => true,
        Some(arg) => anyhow::bail!("unknown argument: {arg}"),
    };
    let schemas = [
        ("config.schema.json", schema::<Settings>()),
        ("theme.schema.json", schema::<ThemeConfig>()),
        ("window-style.schema.json", schema::<WindowStyleConfig>()),
    ];
    if check {
        check_schemas(dir, &schemas)
    } else {
        write_schemas(dir, &schemas)
    }
}

fn check_schemas(dir: &Path, schemas: &[(&str, Schema)]) -> Result<()> {
    for (name, schema) in schemas {
        let path = dir.join(name);
        let json = serde_json::to_string_pretty(schema)? + "\n";
        let published =
            fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        anyhow::ensure!(
            published.replace("\r\n", "\n") == json,
            "{} is out of date. Run cargo run --locked -p generate-schemas",
            path.display()
        );
    }
    Ok(())
}

fn write_schemas(dir: &Path, schemas: &[(&str, Schema)]) -> Result<()> {
    let staging = tempfile::tempdir_in(dir)
        .with_context(|| format!("create schema staging directory in {}", dir.display()))?;

    for (name, schema) in schemas {
        let path = staging.path().join(name);
        let json = serde_json::to_string_pretty(schema)? + "\n";
        fs::write(&path, json).with_context(|| format!("stage {}", dir.join(name).display()))?;
    }

    for (name, _) in schemas {
        let path = dir.join(name);
        fs::rename(staging.path().join(name), &path)
            .with_context(|| format!("replace {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
