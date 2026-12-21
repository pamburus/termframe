use indexmap::IndexMap;
use svgkit::{Node, node::element};

use crate::render::artwork::resources::{id as svg_id, resolved_len};

/// Shares repeated paths when their definition and references save space.
pub(in crate::render) fn share_paths(
    documents: &mut [&mut element::SVG],
    definitions: &mut Option<element::Definitions>,
) {
    let mut paths = IndexMap::<String, (usize, Box<dyn Node>)>::new();
    for document in documents.iter_mut() {
        visit_paths(*document, &mut |path| {
            paths
                .entry(path.to_string())
                .or_insert_with(|| (0, path.clone()))
                .0 += 1;
        });
    }

    let mut references = IndexMap::new();
    let mut shared_paths = Vec::new();
    let mut savings = 0;
    for (index, (markup, (count, mut path))) in paths.into_iter().enumerate() {
        let id = svg_id(&format!("p{index:x}"));
        let reference = element::Use::new().set("href", format!("#{id}"));
        path.get_attributes_mut()
            .expect("paths selected by visit_paths expose their attributes")
            .insert("id".into(), id.into());
        let inline_size = count * resolved_len(&markup);
        let shared_size =
            resolved_len(&path.to_string()) + 1 + count * resolved_len(&reference.to_string());
        if shared_size < inline_size {
            savings += inline_size - shared_size;
            shared_paths.push(path);
            references.insert(markup, reference);
        }
    }

    // The first definition also adds a container and its output line break.
    if definitions.is_none() && savings <= "<defs>\n</defs>\n".len() {
        return;
    }

    let definitions = definitions.get_or_insert_with(element::Definitions::new);
    for path in shared_paths {
        definitions.append(path);
    }

    if !references.is_empty() {
        for document in documents {
            visit_paths(*document, &mut |path| {
                if let Some(reference) = references.get(&path.to_string()) {
                    *path = reference.clone().into();
                }
            });
        }
    }
}

fn visit_paths(node: &mut dyn Node, visit: &mut impl FnMut(&mut Box<dyn Node>)) {
    if let Some(children) = node.get_children_mut() {
        for child in children {
            // The terminal paths carry paint attributes but have no IDs of their own.
            if child.get_name() == "path"
                && child
                    .get_attributes()
                    .is_some_and(|attrs| !attrs.contains_key("id"))
            {
                visit(child);
            } else {
                visit_paths(child.as_mut(), visit);
            }
        }
    }
}

#[cfg(test)]
mod tests;
