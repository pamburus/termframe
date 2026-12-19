use super::*;

#[test]
fn rounds_both_coordinates() {
    assert_eq!((1.125_f32, 2.25_f32).r2p(1), (1.1, 2.3));
}
