// std imports
use std::io::Cursor;

// local imports
use super::*;
use crate::testing::recording;

#[test]
fn parse_reads_header_and_output_events() {
    let input = concat!(
        "{\"version\":2,\"width\":80,\"height\":24}\n",
        "[0.5,\"o\",\"hello\"]\n",
        "[0.6,\"i\",\"ignored\"]\n",
        "[0.7,\"m\",\"marker\"]\n",
        "[0.8,\"r\",\"120x40\"]\n",
        "[1.0,\"o\",\"world\"]\n",
    );
    let recording = parse(Cursor::new(input)).unwrap();
    assert_eq!(recording.width, 80);
    assert_eq!(recording.height, 24);
    assert_eq!(
        recording.events,
        vec![
            Event {
                time: 0.5,
                data: "hello".to_owned(),
            },
            Event {
                time: 1.0,
                data: "world".to_owned(),
            },
        ]
    );
}

#[test]
fn parse_skips_blank_lines() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n\n[1,\"o\",\"x\"]\n\n";
    let recording = parse(Cursor::new(input)).unwrap();
    assert_eq!(recording.events.len(), 1);
}

#[test]
fn parse_rejects_empty_input() {
    let error = parse(Cursor::new("")).unwrap_err();
    assert!(error.to_string().contains("empty cast file"));
}

#[test]
fn parse_rejects_missing_version() {
    let error = parse(Cursor::new("{\"width\":80,\"height\":24}\n")).unwrap_err();
    assert!(error.to_string().contains("missing version"));
}

#[test]
fn parse_v3_accumulates_time_across_non_output_events() {
    let cast = concat!(
        "{\"version\":3,\"term\":{\"cols\":20,\"rows\":5}}\n",
        "# a comment\n",
        "[0.1,\"o\",\"A\"]\n",
        "[0.05,\"m\",\"\"]\n",
        "[0.15,\"o\",\"B\"]\n",
    );
    assert_eq!(
        parse(Cursor::new(cast)).unwrap(),
        recording(&[(0.1, "A"), (0.3, "B")])
    );
}

#[test]
fn parse_v3_rejects_missing_or_invalid_terminal_dimensions() {
    for header in [
        "{\"version\":3}",
        "{\"version\":3,\"term\":{\"cols\":0,\"rows\":5}}",
    ] {
        assert!(parse(Cursor::new(header)).is_err());
    }
}

#[test]
fn parse_v3_rejects_elapsed_time_overflow() {
    let input =
        "{\"version\":3,\"term\":{\"cols\":20,\"rows\":5}}\n[1e19,\"m\",\"\"]\n[1e19,\"o\",\"A\"]";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("elapsed time on line 3"));
}

#[test]
fn parse_rejects_unsupported_version() {
    let error = parse(Cursor::new("{\"version\":4,\"width\":80,\"height\":24}\n")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("unsupported asciicast version 4")
    );
}

#[test]
fn parse_rejects_missing_dimensions() {
    let missing_width = parse(Cursor::new("{\"version\":2,\"height\":24}\n")).unwrap_err();
    assert!(missing_width.to_string().contains("missing width"));

    let missing_height = parse(Cursor::new("{\"version\":2,\"width\":80}\n")).unwrap_err();
    assert!(missing_height.to_string().contains("missing height"));
}

#[test]
fn parse_rejects_zero_dimensions() {
    let error = parse(Cursor::new("{\"version\":2,\"width\":0,\"height\":24}\n")).unwrap_err();
    assert!(error.to_string().contains("greater than zero"));
}

#[test]
fn parse_rejects_oversized_dimensions() {
    let error = parse(Cursor::new(
        "{\"version\":2,\"width\":70000,\"height\":24}\n",
    ))
    .unwrap_err();
    assert!(error.to_string().contains("out of range"));
}

#[test]
fn parse_rejects_malformed_event() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\nnot json\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("line 2"));
}

#[test]
fn parse_rejects_event_without_time() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[\"o\",\"x\"]\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("no time"));
}

#[test]
fn parse_rejects_negative_time() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[-1,\"o\",\"x\"]\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("invalid time"));
}

#[test]
fn parse_accepts_empty_output_data() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[1,\"o\",\"\"]\n";
    let recording = parse(Cursor::new(input)).unwrap();
    assert_eq!(recording.events[0].data, String::new());
}

#[test]
fn parse_rejects_output_event_without_data() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[1,\"o\"]\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("line 2"));
}

#[test]
fn parse_rejects_non_string_output_data() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[1,\"o\",123]\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("line 2"));
    assert!(error.to_string().contains("no string data"));
}

#[test]
fn parse_ignores_unknown_event_with_non_string_data() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[1,\"i\",123]\n";
    let recording = parse(Cursor::new(input)).unwrap();
    assert!(recording.events.is_empty());
}

#[test]
fn parse_rejects_event_that_is_not_an_array() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n{\"time\":1}\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("is not an array"));
}

#[test]
fn parse_accepts_boundary_grid() {
    let input = "{\"version\":2,\"width\":2000,\"height\":1000}\n";
    let recording = parse(Cursor::new(input)).unwrap();
    assert_eq!((recording.width, recording.height), (2000, 1000));
}

#[test]
fn parse_rejects_grid_above_budget() {
    let input = "{\"version\":2,\"width\":2000,\"height\":1001}\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("maximum supported"));
}

#[test]
fn parse_rejects_oversized_empty_recording() {
    let input = "{\"version\":2,\"width\":65535,\"height\":65535}\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("maximum supported"));
}

#[test]
fn parse_rejects_missing_event_type() {
    let input = "{\"version\":2,\"width\":4,\"height\":1}\n[0]\n";
    assert!(
        parse(Cursor::new(input))
            .unwrap_err()
            .to_string()
            .contains("line 2")
    );
}

#[test]
fn reader_failure_keeps_the_event_line_and_io_error() {
    use std::io::{self, BufReader, Read};

    struct BrokenReader;

    impl Read for BrokenReader {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("input disconnected"))
        }
    }

    let prefix = b"{\"version\":2,\"width\":80,\"height\":5}\n[0,\"o\",\"hi\"]\n";
    let error = super::parse(BufReader::new(prefix.as_slice().chain(BrokenReader))).unwrap_err();
    assert_eq!(error.to_string(), "error reading cast event #3");
    let cause = error.downcast_ref::<io::Error>().unwrap();
    assert_eq!(cause.to_string(), "input disconnected");
}
