use super::*;
use svg::Document;

/// Returns the markup of a reference to the shared path `name`.
fn reference(name: &str) -> String {
    format!("<use href=\"#{}\"/>", svg_id(name))
}

/// Returns the attribute that names the shared path `name`.
fn id_attribute(name: &str) -> String {
    format!("id=\"{}\"", svg_id(name))
}

#[test]
fn shares_only_paths_that_save_space() {
    let repeated = element::Path::new()
        .set(
            "d",
            "M0,0 H10 V20 H30 V40 H50 V60 H70 V80 H90 V100 H110 V120 H130 V140 Z",
        )
        .set("fill", "var(--background)");
    let short = element::Path::new().set("d", "M0,0");
    let identified = repeated.clone().set("id", "keep");
    let frame = || RenderedSvg {
        document: Document::new().add(
            element::Group::new()
                .add(repeated.clone())
                .add(short.clone())
                .add(identified.clone()),
        ),
        size: (100.0, 100.0),
    };
    let mut frames = [frame(), frame()];
    let mut definitions = None;

    let inline_size: usize = frames
        .iter()
        .map(|frame| resolved_len(&frame.document.to_string()))
        .sum();
    share_paths(&mut frames, &mut definitions);

    let definitions = definitions.unwrap();
    assert_eq!(Node::get_children(&definitions).unwrap().len(), 1);
    let definition = definitions.to_string();
    assert!(definition.contains(&id_attribute("p0")));
    assert!(definition.contains("fill=\"var(--background)\""));
    assert!(
        definition
            .contains("d=\"M0,0 H10 V20 H30 V40 H50 V60 H70 V80 H90 V100 H110 V120 H130 V140 Z\"")
    );
    let mut shared_size = resolved_len(&definition) + 1;
    for frame in frames {
        let markup = frame.document.to_string();
        assert_eq!(markup.matches(&reference("p0")).count(), 1);
        assert!(!markup.contains(&repeated.to_string()));
        assert!(markup.find(&reference("p0")).unwrap() < markup.find(&short.to_string()).unwrap());
        shared_size += resolved_len(&markup);
        assert!(markup.contains(&short.to_string()));
        assert!(markup.contains(&identified.to_string()));
    }
    assert!(shared_size < inline_size);
}

#[test]
fn counts_the_cost_of_a_new_definitions_container() {
    let path = element::Path::new().set(
        "d",
        "M0,0 H10 V20 H30 V40 H50 V60 H70 V80 H90 V100 H110 V120 H130 V140 H150",
    );
    let make_frames = || {
        std::array::from_fn::<_, 2, _>(|_| RenderedSvg {
            document: Document::new().add(path.clone()),
            size: (100.0, 100.0),
        })
    };
    let mut frames = make_frames();
    let mut definitions = None;
    share_paths(&mut frames, &mut definitions);
    assert!(definitions.is_none());
    assert!(
        frames
            .iter()
            .all(|frame| frame.document.to_string().contains(&path.to_string()))
    );

    let mut frames = make_frames();
    let mut definitions =
        Some(element::Definitions::new().add(element::Group::new().set("id", "existing")));
    share_paths(&mut frames, &mut definitions);
    assert!(
        definitions
            .unwrap()
            .to_string()
            .contains(&id_attribute("p0"))
    );
    assert!(
        frames
            .iter()
            .all(|frame| frame.document.to_string().contains(&reference("p0")))
    );
}
