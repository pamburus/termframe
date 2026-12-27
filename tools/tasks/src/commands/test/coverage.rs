use super::TEST_SCOPE;
use crate::{command::CommandExt, lock, tools::llvm};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const TARGET: &str = "target/coverage";

fn executable(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

pub(crate) fn collect() -> Result<()> {
    crate::tools::provision::nextest()?;
    let _lock = lock::acquire(Path::new("target"), "coverage.lock")?;
    llvm::ensure()?;
    let llvm = llvm::bin()?;
    let mut flags = String::from("-C instrument-coverage");
    if cfg!(target_os = "macos") {
        for section in ["__llvm_prf_cnts", "__llvm_prf_bits", "__llvm_prf_data"] {
            flags.push_str(&format!(
                " -C link-arg=-Wl,-sectalign,__DATA,{section},0x4000"
            ));
        }
    } else if cfg!(target_os = "linux") {
        flags.push_str(" -C llvm-args=-runtime-counter-relocation");
    }
    let marker = if cfg!(any(target_os = "macos", target_os = "linux")) {
        "%c"
    } else {
        ""
    };
    let profile_dir = tempfile::tempdir_in(env::current_dir()?.join("target"))?;
    let profile_data = profile_dir.path().join("coverage.profdata");
    let runtime_profiles = profile_dir.path().join("runtime");
    fs::create_dir(&runtime_profiles)?;
    let profile_name = format!("test-%m-%p{marker}.profraw");
    let build_profile = profile_dir.path().join(&profile_name);
    let runtime_profile = runtime_profiles.join(&profile_name);
    let configured = |program: &Path| {
        let mut command = Command::new(program);
        command
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env("RUSTFLAGS", &flags)
            .env("LLVM_PROFILE_FILE", &build_profile)
            .env("KACHE_SEED_INCREMENTAL", "0")
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env("CARGO_TARGET_DIR", TARGET)
            .stdin(Stdio::null());
        command
    };
    let cargo = || configured(Path::new("cargo"));
    let schema = Path::new(TARGET)
        .join("debug")
        .join(executable("generate-schemas"));
    cargo()
        .args(["build", "--locked", "-p", "generate-schemas"])
        .run()?;
    // Use the same instrumented artifacts for reporting and for Nextest's
    // execution phase. Build-script profiles stay outside the runtime directory.
    let binaries = cargo()
        .args([
            "nextest",
            "list",
            "--locked",
            "--list-type",
            "binaries-only",
            "--message-format",
            "json",
        ])
        .args(TEST_SCOPE)
        .read_stdout()?;
    let cargo_metadata = cargo()
        .args([
            "metadata",
            "--locked",
            "--all-features",
            "--format-version",
            "1",
        ])
        .read_stdout()?;
    let binaries_file = profile_dir.path().join("binaries.json");
    let cargo_file = profile_dir.path().join("cargo.json");
    fs::write(&binaries_file, &binaries)?;
    fs::write(&cargo_file, cargo_metadata)?;
    let binaries: serde_json::Value = serde_json::from_str(&binaries)?;
    let binaries = binaries["rust-binaries"]
        .as_object()
        .context("missing Nextest test binaries")?;
    let mut objects = vec![
        Path::new(TARGET)
            .join("debug")
            .join(executable("termframe")),
        schema.clone(),
    ];
    for binary in binaries.values() {
        // The suite builds all targets, while coverage has historically reported
        // the application, unit and integration tests, and the schema check.
        if matches!(binary["kind"].as_str(), Some("example" | "bench")) {
            continue;
        }
        let path = binary["binary-path"]
            .as_str()
            .context("missing Nextest test binary path")?;
        objects.push(path.into());
    }
    cargo()
        .env("LLVM_PROFILE_FILE", &runtime_profile)
        .args(["nextest", "run", "--no-tests", "fail", "--cargo-metadata"])
        .arg(cargo_file)
        .arg("--binaries-metadata")
        .arg(binaries_file)
        .run()?;
    configured(&schema)
        .env("LLVM_PROFILE_FILE", &runtime_profile)
        .arg("--check")
        .run()?;
    let llvm_profdata = llvm.join(executable("llvm-profdata"));
    Command::new(&llvm_profdata)
        .args(["merge", "-o"])
        .arg(&profile_data)
        .arg("-sparse")
        .arg(runtime_profiles)
        .run()?;
    let summary = Command::new(&llvm_profdata)
        .arg("show")
        .arg(&profile_data)
        .read_stdout()?;
    ensure!(
        !summary.lines().any(|line| line == "Total functions: 0"),
        "the profiles hold no counts"
    );
    let cov = |operation: &str| {
        let mut cmd = Command::new(llvm.join(executable("llvm-cov")));
        cmd.arg(operation).args([
            "--ignore-filename-regex=/.cargo/",
            "--ignore-filename-regex=/.rustup/",
            "--ignore-filename-regex=_capnp\\.rs$",
            "--ignore-filename-regex=/tests\\.rs$",
            "--ignore-filename-regex=/tests/",
        ]);
        cmd.arg("--instr-profile").arg(&profile_data);
        for object in &objects {
            cmd.arg("-object").arg(object);
        }
        cmd
    };
    cov("report")
        .args([
            "--show-region-summary=false",
            "--show-branch-summary=false",
            "--summary-only",
        ])
        .run()?;
    let report = cov("export").arg("--format=lcov").read_stdout()?;
    let missing: Vec<_> = report
        .lines()
        .filter_map(|line| line.strip_prefix("SF:"))
        .filter(|path| !path.starts_with("/rustc/") && !Path::new(path).exists())
        .take(5)
        .collect();
    ensure!(
        missing.is_empty(),
        "the coverage report names sources that don't exist:\n{}",
        missing.join("\n")
    );
    let mut staging = tempfile::NamedTempFile::new_in("target")?;
    staging.write_all(report.as_bytes())?;
    staging.persist("target/lcov.info")?;
    Ok(())
}

pub(crate) fn uncovered(base: &str) -> Result<()> {
    Command::new("uv")
        .args([
            "run",
            "--script",
            "scripts/coverage-diff-analysis.py",
            "-q",
            "--ide-links",
            base,
        ])
        .run()
}
