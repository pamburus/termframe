//! Resolved appearance for the application workflows.

use std::rc::Rc;

use crate::{
    config::{Settings, mode::Mode, winstyle::Window},
    theme::Theme,
};

/// The resolved appearance shared by still screenshots and animation.
///
/// Both public paths refer to the same type.
///
/// ```
/// fn use_legacy_path(value: termframe::appearance::Appearance) -> termframe::animate::Appearance {
///     value
/// }
/// ```
pub struct Appearance {
    /// Application settings.
    pub settings: Rc<Settings>,
    /// Resolved theme.
    pub theme: Rc<Theme>,
    /// Window style.
    pub window: Window,
    /// Appearance mode.
    pub mode: Mode,
}
