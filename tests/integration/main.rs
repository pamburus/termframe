//! Integration tests that run the `termframe` binary, or its library against the operating system.
//!
//! All of them are in one test binary, so it is linked once.
//! Each area of behaviour has a module of its own, and helpers shared by the modules are in `support`.

mod support;

#[path = "api/legacy_svg.rs"]
mod legacy_svg_api;
#[path = "api/migration.rs"]
mod migrated_animation_api;

mod cast;
mod errors;
mod fonts;
mod help;
mod http_cache;
mod render;
mod term;
mod themes;
