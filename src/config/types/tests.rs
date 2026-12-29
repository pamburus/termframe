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

#[test]
fn constraints_compose_with_storage_types() {
    use super::{Bounded, NonNegative, Positive};

    type Level = Bounded<u8, -1, 10>;
    let schema = serde_json::to_value(schemars::schema_for!(Level)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for (input, valid) in [(-1, false), (0, true), (10, true), (11, false)] {
        let value = serde_json::json!(input);
        assert_eq!(validator.is_valid(&value), valid);
        assert_eq!(serde_json::from_value::<Level>(value).is_ok(), valid);
    }
    assert!(Positive::<f32>::new(f32::INFINITY).is_err());
    assert!(NonNegative::<i16>::new(-1).is_err());
    assert!(Bounded::<i16, 2, 5>::new(1).is_err());
    assert!(Positive::<Number>::try_from(Number::from(0.5)).is_ok());
}

#[test]
fn custom_minimum_checks_the_same_boundary_as_its_schema() {
    use super::constrained::{Bounds, Constrained};
    struct AboveOne;
    impl Bounds for AboveOne {
        const MIN: i32 = 1;
        const EXCLUSIVE: bool = true;
        fn name(inner: &str) -> String {
            format!("AboveOne{inner}")
        }
    }
    type Scale = Constrained<f64, AboveOne>;
    let schema = serde_json::to_value(schemars::schema_for!(Scale)).unwrap();
    assert_eq!(schema["exclusiveMinimum"], 1);
    assert!(Scale::new(1.0).is_err());
    assert!(Scale::new(1.1).is_ok());
}
