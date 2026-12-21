//! Discovers installed faces for a requested font family.

use std::cell::OnceCell;

use fontdb::{Database, Family, ID, Query, Style, Weight};
use skrifa::{
    FontRef,
    raw::{TableProvider, tables::head::Flags},
};

const SYSTEM_UI: &[Family<'_>] = &[
    Family::Name(".AppleSystemUIFont"),
    Family::Name("Helvetica Neue"),
    Family::Name("Segoe UI"),
    Family::Name("DejaVu Sans"),
    Family::SansSerif,
];

fn generic_families(name: &str) -> Option<&'static [Family<'static>]> {
    if name.eq_ignore_ascii_case("system-ui") {
        Some(SYSTEM_UI)
    } else if name.eq_ignore_ascii_case("monospace") {
        Some(&[
            Family::Name("Menlo"),
            Family::Name("Consolas"),
            Family::Name("DejaVu Sans Mono"),
            Family::Monospace,
        ])
    } else if name.eq_ignore_ascii_case("sans-serif") {
        Some(&[Family::SansSerif, Family::Name("DejaVu Sans")])
    } else if name.eq_ignore_ascii_case("serif") {
        Some(&[Family::Serif])
    } else {
        None
    }
}

#[derive(Default)]
pub(crate) struct SystemFonts {
    database: OnceCell<Database>,
    fallback_faces: OnceCell<Vec<ID>>,
}

impl SystemFonts {
    pub(crate) fn find_map<T>(
        &self,
        name: &str,
        weight: u16,
        italic: bool,
        mut select: impl FnMut(ID) -> Option<T>,
    ) -> Option<T> {
        let named = [Family::Name(name)];
        let names = match name {
            "-apple-system" | "BlinkMacSystemFont" => SYSTEM_UI,
            _ => generic_families(name).unwrap_or(&named),
        };
        let query = Query {
            weight: Weight(weight),
            style: if italic { Style::Italic } else { Style::Normal },
            ..Query::default()
        };
        let database = self.database();
        names.iter().find_map(|family| {
            let id = database.query(&Query {
                families: std::slice::from_ref(family),
                ..query
            })?;
            select(id).or_else(|| {
                let name = database.family_name(family);
                database
                    .faces()
                    .filter(|face| {
                        face.id != id && face.families.iter().any(|family| family.0 == name)
                    })
                    .find_map(|face| select(face.id))
            })
        })
    }

    /// Try installed color faces, then outlines, only after exhausting a stack with a generic family.
    pub(crate) fn find_fallback<T>(
        &self,
        families: &[String],
        select: impl FnMut(ID) -> Option<T>,
    ) -> Option<T> {
        if !families
            .iter()
            .any(|family| generic_families(family).is_some())
        {
            return None;
        }
        let database = self.database();
        self.fallback_faces
            .get_or_init(|| {
                let mut candidates = database
                    .faces()
                    .filter_map(|face| {
                        let color = database.with_face_data(face.id, |bytes, index| {
                            let font = FontRef::from_index(bytes, index).ok()?;
                            // Last-resort fonts map entire Unicode ranges to placeholders.
                            if font.head().ok()?.flags().contains(Flags::LAST_RESORT_FONT) {
                                return None;
                            }
                            Some(font.sbix().is_ok() || font.cbdt().is_ok() || font.colr().is_ok())
                        })??;
                        Some((
                            (
                                !color,
                                face.style != Style::Normal,
                                face.weight.0.abs_diff(Weight::NORMAL.0),
                            ),
                            face.id,
                        ))
                    })
                    .collect::<Vec<_>>();
                candidates.sort_by_key(|(rank, _)| *rank);
                candidates.into_iter().map(|(_, id)| id).collect()
            })
            .iter()
            .copied()
            .find_map(select)
    }

    pub(crate) fn database(&self) -> &Database {
        self.database.get_or_init(|| {
            let mut database = Database::new();
            database.load_system_fonts();
            database
        })
    }

    #[cfg(test)]
    pub(crate) fn set(&self, database: Database) {
        self.database.set(database).unwrap();
    }
}
