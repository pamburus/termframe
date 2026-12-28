use super::Number;

#[test]
fn number_reads_integers_and_fractions_from_json() {
    assert_eq!(serde_json::from_str::<Number>("2").unwrap(), Number::Int(2));
    assert_eq!(
        serde_json::from_str::<Number>("0.5").unwrap(),
        Number::Float(0.5)
    );
}

#[test]
fn number_rejects_overflow_after_conversion_to_f32() {
    assert!(serde_json::from_str::<Number>("1e100").is_err());
    assert_eq!(serde_json::from_str::<Number>("-0.5").unwrap().f32(), -0.5);
}
