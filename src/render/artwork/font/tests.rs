use super::*;

#[test]
fn uses_the_maximum_variable_weight_in_svg_attributes() {
    assert_eq!(svg_weight(FontWeight::Normal), "normal");
    assert_eq!(svg_weight(FontWeight::Variable(300, 600)), "600");
}

#[test]
fn css_family_preserves_names_that_need_quoting() {
    assert_eq!(css_family("Fixture Mono"), "Fixture Mono");
    assert_eq!(css_family("Fixture, Mono"), "'Fixture, Mono'");
    assert_eq!(css_family("-2 Mono"), "'-2 Mono'");
    assert_eq!(css_family("Inherit"), "'Inherit'");
    assert_eq!(css_family("0 Font"), "'0 Font'");
    assert_eq!(css_family(" Font "), "' Font '");
    assert_eq!(css_family("A  B"), "'A  B'");
    assert_eq!(css_family("A<'\nB"), r"'A\3c \27 \a B'");
}
