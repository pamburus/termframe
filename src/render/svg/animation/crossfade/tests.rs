use super::*;

#[test]
fn uses_the_sampling_interval_without_stretching_a_held_frame() {
    let timeline = Timeline::new(&[20.0, 80.0, 100.0], vec![10.0, 30.0, 90.0], 90.0);
    assert_eq!(timeline.starts, [0.0, 20.0, 80.0]);
    assert_eq!(timeline.ends, [10.0, 30.0, 90.0]);
    assert_eq!(timeline.loop_start, 90.0);
    assert!(timeline.keyframes(0).contains("90% { opacity: 0; visibility: hidden; pointer-events: none; animation-timing-function: linear }"));
    assert!(timeline.keyframes(2).contains("90% { opacity: 1; visibility: visible; pointer-events: auto; animation-timing-function: linear }"));
}

#[test]
fn rounded_overlap_holds_until_the_sample_and_loop_boundaries() {
    let timeline = Timeline::new(&[50.0, 100.0], vec![5e-29, 50.0], 100.0);
    assert_eq!(timeline.starts[1], timeline.ends[1]);
    assert_eq!(timeline.loop_start, 100.0);
    // At a shared percentage, the last stop wins: the outgoing frame is hidden
    // and the incoming frame is shown from the sample boundary.
    assert_eq!(
        timeline.keyframes(0),
        [
            hold(0.0, true),
            fade(50.0, true),
            hold(50.0, false),
            fade(100.0, false),
            hold(100.0, true),
        ]
        .join(" ")
    );
    assert_eq!(
        timeline.keyframes(1),
        [
            hold(0.0, false),
            fade(50.0, false),
            hold(50.0, true),
            fade(100.0, true),
            hold(100.0, false),
        ]
        .join(" ")
    );
}
