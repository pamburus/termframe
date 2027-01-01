use super::*;
use std::collections::HashMap;
use std::io::Cursor;

#[test]
fn test_autowrap_marks_wrapped_lines() {
    let mut term = Terminal::new(Options {
        cols: Some(3),
        rows: Some(3),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut reader = Cursor::new(b"abcdef".as_ref());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    let rw = term.recommended_width();
    assert_eq!(rw, 6, "recommended width should be 6 to fit");

    let lines = term.surface().screen_lines();
    assert!(
        lines[0].last_cell_was_wrapped(),
        "first line should be marked as soft-wrapped"
    );

    let l0: String = lines[0]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();
    let l1: String = lines[1]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();

    assert_eq!(l0.trim_end(), "abc");
    assert_eq!(l1.trim_end(), "def");
}

#[test]
fn test_explicit_newline_not_marked_wrapped() {
    let mut term = Terminal::new(Options {
        cols: Some(5),
        rows: Some(3),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut reader = Cursor::new(b"abc\ndef".as_ref());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    let lines = term.surface().screen_lines();
    assert!(
        !lines[0].last_cell_was_wrapped(),
        "explicit newline must not be marked as soft-wrapped"
    );
}

#[test]
fn test_print_single_char_bottom_scroll() {
    // Test that Print action with a single character causing bottom scroll
    // correctly captures scrollback (covers the Print branch in scrollback capture)
    // Feed characters one at a time to avoid consolidation into PrintString
    let mut term = Terminal::new(Options {
        cols: Some(4),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut writer = Vec::new();

    // Fill first row with single character feeds
    for ch in ['A', 'B', 'C', 'D'] {
        let mut reader = Cursor::new(vec![ch as u8]);
        term.feed(&mut reader, &mut writer).unwrap();
    }

    // Move to next row with newline
    let mut reader = Cursor::new(b"\n");
    term.feed(&mut reader, &mut writer).unwrap();

    // Fill most of second row (bottom row)
    for ch in ['E', 'F', 'G'] {
        let mut reader = Cursor::new(vec![ch as u8]);
        term.feed(&mut reader, &mut writer).unwrap();
    }

    // Now at position (3, 1), 1 column left
    // Feed a wide character that won't fit (triggers wrap and scroll)
    let mut reader = Cursor::new("🔥".as_bytes());
    term.feed(&mut reader, &mut writer).unwrap();

    // Should have captured row 0 ("ABCD") in scrollback
    assert_eq!(
        term.state.scrollback.len(),
        1,
        "Should have one line in scrollback"
    );

    let scrollback_line = &term.state.scrollback[0];
    let text: String = scrollback_line
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();
    assert_eq!(text.trim(), "ABCD", "Scrollback should contain 'ABCD'");
}

#[test]
fn test_autowrap_marks_on_bottom_scroll() {
    // width=3, height=2 to force bottom scroll on the 7th char
    let mut term = Terminal::new(Options {
        cols: Some(3),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut reader = std::io::Cursor::new(b"abcdefg".as_ref());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    let lines = term.surface().screen_lines();

    // After bottom scroll caused by 'g', the line that just wrapped (previous bottom row)
    // has moved up by one row. It is now row 0 and must be marked as wrapped.
    assert!(
        lines[0].last_cell_was_wrapped(),
        "row 0 should be soft-wrapped after bottom scroll"
    );

    // Validate visible content is not corrupted.
    let r0: String = lines[0]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();
    let r1: String = lines[1]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();

    assert_eq!(
        r0.trim_end(),
        "def",
        "row 0 should contain the wrapped prior bottom line"
    );
    assert_eq!(
        r1.trim_end(),
        "g",
        "row 1 should start with 'g' after scroll"
    );
}

#[test]
fn test_multiple_bottom_scrolls_preserve_wrap_and_content() {
    // width=3, height=2, long input to trigger multiple bottom scrolls
    let mut term = Terminal::new(Options {
        cols: Some(3),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    // 12 chars: will cause several wraps and two bottom scrolls
    let mut reader = std::io::Cursor::new(b"abcdefghijkl".as_ref());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    let lines = term.surface().screen_lines();

    // After multiple scrolls, we expect:
    //   row 0 == "ghi" (wrapped), row 1 == "jkl"
    let r0: String = lines[0]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();
    let r1: String = lines[1]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();

    assert_eq!(
        r0.trim_end(),
        "ghi",
        "row 0 content must be intact after multiple scrolls"
    );
    assert_eq!(
        r1.trim_end(),
        "jkl",
        "row 1 content must be intact after multiple scrolls"
    );

    // The row that just wrapped prior to the last scroll should be marked as wrapped.
    assert!(
        lines[0].last_cell_was_wrapped(),
        "row 0 should be soft-wrapped after multiple bottom scrolls"
    );
}

#[test]
fn test_recommended_width_autowrap() {
    let mut term = Terminal::new(Options {
        cols: Some(3),
        rows: Some(3),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut reader = Cursor::new(b"abcdef".as_ref());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    // A single logical line "abcdef" should yield recommended_width = 6
    assert_eq!(term.recommended_width(), 6);
}

#[test]
fn test_recommended_width_with_scrollback_optimization() {
    // Test that the optimized recommended_width implementation works correctly
    // with both scrollback and visible content, including wrapped lines
    let mut term = Terminal::new(Options {
        cols: Some(6),
        rows: Some(3),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    // First line: "hello!" (6 chars, fits in one row)
    let mut reader = Cursor::new(b"hello!\n".as_ref());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    // Second line: "verylongline" (12 chars, wraps to 2 rows: "verylo" + "ngline")
    let mut reader = Cursor::new(b"verylongline\n".as_ref());
    term.feed(&mut reader, &mut writer).unwrap();

    // Third line: "short" (5 chars, fits in one row)
    let mut reader = Cursor::new(b"short\n".as_ref());
    term.feed(&mut reader, &mut writer).unwrap();

    // At this point we should have scrolled since we have more than 3 rows of content
    // The recommended width should be 12 (from "verylongline")
    assert_eq!(term.recommended_width(), 12);

    // Add another very long line to test with more scrollback content
    let mut reader = Cursor::new(b"superlonglinethatis21".as_ref());
    term.feed(&mut reader, &mut writer).unwrap();

    // Now the recommended width should be 21
    assert_eq!(term.recommended_width(), 21);

    // Verify that we can still measure correctly with different content distributions
    // across scrollback and visible areas
    let surface_height = term.surface.dimensions().1;
    let scrollback_count = term.state.scrollback.len();

    // Ensure we actually have content in both scrollback and visible areas
    assert!(scrollback_count > 0, "Should have scrollback content");
    assert!(surface_height > 0, "Should have visible content");
}

#[test]
fn test_long_lines_with_scroll_no_merge_and_correct_width() {
    // width=8, height=7; two long logical lines that will soft-wrap
    let mut term = Terminal::new(Options {
        cols: Some(8),
        rows: Some(7),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let s1: String = "A".repeat(17); // 17 columns
    let s2: String = "B".repeat(18); // 18 columns
    let input = format!("{}\n{}\n", s1, s2);

    let mut reader = std::io::Cursor::new(input.into_bytes());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    // Reconstruct logical lines by joining rows while the previous row was wrapped.
    let mut logicals: Vec<String> = Vec::new();
    let mut acc = String::new();
    let mut prev_wrapped = false;

    for cow in term.surface().screen_lines() {
        let line = cow;
        let mut text = String::new();
        for cell in line.visible_cells() {
            text.push_str(cell.str());
        }
        let trimmed = text.trim_end();

        if !acc.is_empty() && !prev_wrapped {
            logicals.push(acc);
            acc = String::new();
        }
        acc.push_str(trimmed);
        prev_wrapped = line.last_cell_was_wrapped();
    }
    if !acc.is_empty() {
        logicals.push(acc);
    }

    // We expect at least the last two logical lines to be the ones we input,
    // and they must not have been merged together.
    assert!(
        logicals.len() >= 2,
        "expected at least two logical lines after wrapping"
    );
    let n = logicals.len();
    assert_eq!(
        logicals[n - 2].len(),
        17,
        "first long logical line length mismatch"
    );
    assert_eq!(
        logicals[n - 1].len(),
        18,
        "second long logical line length mismatch"
    );
    assert!(
        logicals[n - 2].chars().all(|c| c == 'A'),
        "first logical line content corrupted"
    );
    assert!(
        logicals[n - 1].chars().all(|c| c == 'B'),
        "second logical line content corrupted"
    );

    // The recommended width should match the longest logical line
    assert_eq!(term.recommended_width(), 18);
}

#[test]
fn test_many_long_lines_scroll_no_corruption() {
    // width=8, height=5; produce many long lines to force multiple scrolls.
    let mut term = Terminal::new(Options {
        cols: Some(8),
        rows: Some(5),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    // Generate 12 lines alternating characters to detect any cross-line merging.
    let mut input = String::new();
    for i in 0..12 {
        let ch = if i % 2 == 0 { 'X' } else { 'Y' };
        let line: String = ch.to_string().repeat(13); // each 13 cols
        input.push_str(&line);
        input.push('\n');
    }

    let mut reader = std::io::Cursor::new(input.into_bytes());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    // Reconstruct logical lines
    let mut logicals: Vec<String> = Vec::new();
    let mut acc = String::new();
    let mut prev_wrapped = false;

    for cow in term.surface().screen_lines() {
        let line = cow;
        let mut text = String::new();
        for cell in line.visible_cells() {
            text.push_str(cell.str());
        }
        let trimmed = text.trim_end();

        if !acc.is_empty() && !prev_wrapped {
            logicals.push(acc);
            acc = String::new();
        }
        acc.push_str(trimmed);
        prev_wrapped = line.last_cell_was_wrapped();
    }
    if !acc.is_empty() {
        logicals.push(acc);
    }

    assert!(
        !logicals.is_empty(),
        "expected at least one logical line after feeding many lines"
    );

    // Check that the last few logical lines are intact and not merged with each other.
    let k = logicals.len().min(5);
    for j in 0..k {
        let s = &logicals[logicals.len() - 1 - j];
        assert!(
            s.chars().all(|c| c == 'X') || s.chars().all(|c| c == 'Y'),
            "logical line contains mixed characters (corruption): {:?}",
            s
        );
        assert_eq!(
            s.len(),
            13,
            "logical line length should be 13 after join across wraps"
        );
    }

    // The recommended width should match the longest logical line
    assert_eq!(term.recommended_width(), 13);
}

#[test]
fn test_ledger_rotates_on_lf_at_bottom() {
    // width=4, height=2; write enough to reach bottom, then LF to cause scroll
    let mut term = Terminal::new(Options {
        cols: Some(4),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    // "abcdef" wraps into bottom; "\n" triggers scroll from bottom
    let mut reader = Cursor::new("abcdef\n".as_bytes());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    // After LF at bottom, the screen should have scrolled:
    // top row contains prior content, bottom is blank.
    let lines = term.surface().screen_lines();
    let top: String = lines[0]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();
    let bot: String = lines[1]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();

    assert!(
        !top.trim_end().is_empty(),
        "top row should contain scrolled content after LF at bottom"
    );
    assert!(
        bot.trim_end().is_empty(),
        "bottom row should be blank after scroll from LF"
    );
}

#[test]
fn test_bottom_autowrap_printstring_marks_previous_row() {
    // width=3, height=2 to force bottom autowrap within a single PrintString
    let mut term = Terminal::new(Options {
        cols: Some(3),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut reader = Cursor::new(b"abcdefg".as_ref());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    let lines = term.surface().screen_lines();
    // The row that wrapped before the bottom scroll should now be row 0 and be marked wrapped
    assert!(
        lines[0].last_cell_was_wrapped(),
        "previous bottom row (now row 0) should be marked as soft-wrapped after bottom autowrap"
    );
}

#[test]
fn test_unscroll_rewrap_height_minimal_small_width() {
    // Minimal small-width repro: initial 8x2, three logical lines of length 9 each.
    // They will scroll out during feed, then we unscroll+rewrap and ensure height is 3.
    let mut term = Terminal::new(Options {
        cols: Some(8),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let data = "AAAAAAAAA\nBBBBBBBBB\nCCCCCCCCC\n";
    let mut reader = std::io::Cursor::new(data.as_bytes());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    // Full transcript width should be 9
    assert_eq!(term.recommended_width(), 9);

    // After rewrap to width=9, all three lines fit as single rows
    term.set_width(9);
    assert_eq!(term.recommended_height(), 3);
}

#[test]
fn test_building_blocks_reusability() {
    // Test that our building blocks work correctly and can be reused for different computations
    let mut term = Terminal::new(Options {
        cols: Some(6),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    // Add some content: "hello\n" + "verylongline\n" + "short"
    let mut reader = Cursor::new(b"hello\nverylongline\nshort".as_ref());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    // Test different uses of the same building block
    let recommended_width = term.recommended_width();

    // Demonstrate reusability: count logical lines
    let logical_line_count = term.process_logical_lines_with_accumulator(0, |count, _width| {
        *count += 1;
    });

    // Demonstrate reusability: compute total width
    let total_width = term.process_logical_lines_with_accumulator(0, |total, width| {
        *total += width;
    });

    // Verify expected values
    assert_eq!(
        recommended_width, 12,
        "longest line should be 'verylongline' (12 chars)"
    );
    assert_eq!(logical_line_count, 3, "should have 3 logical lines");
    assert_eq!(
        total_width,
        5 + 12 + 5,
        "total should be sum of all logical line widths"
    );

    // Verify that our building block produces the same recommended_width as the original would
    // by checking it matches the longest individual logical line
    let mut max_individual = 0;
    term.process_logical_lines_with_accumulator((), |_acc, width| {
        if width > max_individual {
            max_individual = width;
        }
    });
    assert_eq!(recommended_width as usize, max_individual);
}

#[test]
fn test_unscroll_on_height_increase_minimal_small_width() {
    // Start 8x2; after set_width(9) we still see only bottom 2 lines.
    // Increasing height to 3 must unscroll the earliest line into view.
    let mut term = Terminal::new(Options {
        cols: Some(8),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let data = "AAAAAAAAA\nBBBBBBBBB\nCCCCCCCCC\n";
    let mut reader = std::io::Cursor::new(data.as_bytes());
    let mut writer = Vec::new();
    term.feed(&mut reader, &mut writer).unwrap();

    // Width across the full transcript is 9
    assert_eq!(term.recommended_width(), 9);

    // Change width only; keep height at 2 (bottom window shows last two lines)
    term.set_width(9);
    assert_eq!(term.surface().dimensions().1, 2);

    // Now increase height to 3; this should unscroll one more row into the visible window
    term.set_height(3);
    assert_eq!(term.surface().dimensions().1, 3);

    // Verify the top visible row is now the first logical line
    let lines = term.surface().screen_lines();
    let top: String = lines[0]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();
    assert_eq!(top.trim_end(), "AAAAAAAAA");
}

#[test]
fn test_wrap_flags_edge_case_empty() {
    // Test when wrap_flags might be in edge state
    let mut term = Terminal::new(Options {
        cols: Some(3),
        rows: Some(1),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut writer = Vec::new();

    // With height 1, create a scenario that tests wrap flag rotation
    let mut reader = Cursor::new(b"abc");
    term.feed(&mut reader, &mut writer).unwrap();

    // Force a scroll with more content
    let mut reader = Cursor::new(b"def");
    term.feed(&mut reader, &mut writer).unwrap();

    // Verify terminal state is consistent
    assert_eq!(term.surface().dimensions().0, 3);
    assert_eq!(term.surface().dimensions().1, 1);
}

#[test]
fn test_printstring_very_wide_character_breaks_loop() {
    let mut term = Terminal::new(Options {
        cols: Some(1),
        rows: Some(2),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut writer = Vec::new();

    // Fill first row to move to bottom
    let mut reader = Cursor::new(b"a");
    term.feed(&mut reader, &mut writer).unwrap();

    // Move to bottom row
    let mut reader = Cursor::new(b"\n");
    term.feed(&mut reader, &mut writer).unwrap();

    // Now at bottom with no space left - feed PrintString with emoji
    // This should trigger multiple wraps and the chunk_chars == 0 safety break
    let mut reader = Cursor::new("🔥🔥🔥".as_bytes());
    term.feed(&mut reader, &mut writer).unwrap();

    // Verify terminal doesn't crash and maintains consistent state
    let (w, h) = term.surface().dimensions();
    assert_eq!(w, 1);
    assert_eq!(h, 2);
}

#[test]
fn test_print_wrap_within_buffer() {
    let mut term = Terminal::new(Options {
        cols: Some(4),
        rows: Some(3),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });

    let mut writer = Vec::new();

    // Fill first row completely
    let mut reader = Cursor::new(b"AAAA");
    term.feed(&mut reader, &mut writer).unwrap();

    // Now feed a wide character that won't fit, triggering wrap within buffer (row 0 -> row 1)
    // We're at row 0, position (4,0), and feed a 2-width emoji
    let mut reader = Cursor::new("🔥".as_bytes());
    term.feed(&mut reader, &mut writer).unwrap();

    // Verify wrap occurred and we're not at bottom (still have room)
    let lines = term.surface().screen_lines();
    assert!(
        lines[0].last_cell_was_wrapped(),
        "Row 0 should be marked as wrapped"
    );

    // Verify content layout
    let r0: String = lines[0]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect();
    assert_eq!(
        r0.trim_end(),
        "AAAA",
        "Row 0 should contain original content"
    );
}

#[test]
fn test_recommended_width_counts_colored_spaces() {
    // A line with background-colored spaces should contribute to recommended_width,
    // even though the text content is just whitespace.
    // ESC[48;2;255;0;0m sets red background, then "   " are colored spaces, then ESC[0m resets.
    // The line ends at column 5 (2 regular chars + 3 colored spaces).
    let mut term = make_term(20, 5);
    feed(&mut term, b"ab\x1b[48;2;255;0;0m   \x1b[0m\n");
    assert_eq!(term.recommended_width(), 5);
}

#[test]
fn test_recommended_width_ignores_default_bg_spaces() {
    // Trailing spaces with default background should not inflate the recommended width.
    let mut term = make_term(20, 5);
    feed(&mut term, b"ab   \n");
    assert_eq!(term.recommended_width(), 2);
}

fn make_term(cols: u16, rows: u16) -> Terminal {
    Terminal::new(Options {
        cols: Some(cols),
        rows: Some(rows),
        background: None,
        foreground: None,
        env: HashMap::new(),
    })
}

fn feed(term: &mut Terminal, data: &[u8]) {
    term.feed(Cursor::new(data), &mut Vec::new()).unwrap();
}

fn visible_line_text(term: &Terminal, row: usize) -> String {
    term.surface().screen_lines()[row]
        .visible_cells()
        .map(|c| c.str().to_string())
        .collect()
}

#[test]
fn test_show_command_in_surface() {
    let mut term = make_term(80, 5);

    feed(&mut term, b"$ \x1b[1mgit status -s\x1b[0m\n");
    feed(&mut term, b" M src/main.rs\n");

    let line0 = visible_line_text(&term, 0);
    assert!(line0.contains("$ "), "line 0 missing prompt: {line0:?}");
    assert!(
        line0.contains("git status -s"),
        "line 0 missing command: {line0:?}"
    );

    let line1 = visible_line_text(&term, 1);
    assert!(
        line1.contains("M src/main.rs"),
        "line 1 missing output: {line1:?}"
    );
}

#[test]
fn test_show_command_with_special_chars() {
    let mut term = make_term(80, 3);

    let cmd_line = crate::command::to_terminal("$ ", "echo", &["Hello, World!".to_string()], None);
    feed(&mut term, &cmd_line);

    let line0 = visible_line_text(&term, 0);
    assert!(line0.contains("$ "), "line 0 missing prompt: {line0:?}");
    assert!(line0.contains("echo"), "line 0 missing command: {line0:?}");
}

fn terminal_with(cols: u16, rows: u16, input: &[u8]) -> Terminal {
    let mut term = Terminal::new(Options {
        cols: Some(cols),
        rows: Some(rows),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });
    let mut writer = Vec::new();
    term.feed(Cursor::new(input), &mut writer).unwrap();
    term
}

fn screen_line(term: &Terminal, row: usize) -> String {
    term.surface()
        .screen_chars_to_string()
        .lines()
        .nth(row)
        .unwrap_or_default()
        .trim_end()
        .to_owned()
}

#[test]
fn test_erase_to_start_of_line_keeps_text_after_cursor() {
    let term = terminal_with(6, 3, b"top\r\nABCDE\r\nbelow\x1b[2;3H\x1b[1K");
    assert_eq!(screen_line(&term, 0), "top");
    assert_eq!(screen_line(&term, 1), "   DE");
    assert_eq!(screen_line(&term, 2), "below");
    assert_eq!(term.surface().cursor_position(), (2, 1));
}

#[test]
fn test_erase_to_start_of_line_at_column_zero() {
    let term = terminal_with(20, 5, b"ABCDE\x1b[1;1H\x1b[1K");
    assert_eq!(screen_line(&term, 0), " BCDE");
    assert_eq!(term.surface().cursor_position(), (0, 0));
}

#[test]
fn test_erase_to_end_of_line() {
    let term = terminal_with(6, 3, b"top\r\nABCDE\r\nbelow\x1b[2;3H\x1b[0K");
    assert_eq!(screen_line(&term, 0), "top");
    assert_eq!(screen_line(&term, 1), "AB");
    assert_eq!(screen_line(&term, 2), "below");
    assert_eq!(term.surface().cursor_position(), (2, 1));
}

#[test]
fn test_erase_whole_line_keeps_cursor() {
    let term = terminal_with(6, 3, b"top\r\nABCDE\r\nbelow\x1b[2;3H\x1b[2K");
    assert_eq!(screen_line(&term, 0), "top");
    assert_eq!(screen_line(&term, 1), "");
    assert_eq!(screen_line(&term, 2), "below");
    assert_eq!(term.surface().cursor_position(), (2, 1));
}

#[test]
fn test_erase_to_start_of_display() {
    let term = terminal_with(20, 5, b"AAA\r\nBBB\r\nCCC\x1b[2;2H\x1b[1J");
    assert_eq!(screen_line(&term, 0), "");
    assert_eq!(screen_line(&term, 1), "  B");
    assert_eq!(screen_line(&term, 2), "CCC");
    assert_eq!(term.surface().cursor_position(), (1, 1));
}

#[test]
fn test_erase_display_keeps_cursor() {
    let term = terminal_with(5, 3, b"AAA\r\nBBB\r\nCCC\x1b[2;2H\x1b[44m\x1b[2J");
    for row in 0..3 {
        assert_eq!(screen_line(&term, row), "");
        for col in 0..5 {
            assert_eq!(
                cell_at(&term, row, col).background(),
                ColorAttribute::PaletteIndex(4)
            );
        }
    }
    assert_eq!(term.surface().cursor_position(), (1, 1));
}

#[test]
fn test_erase_to_end_of_display() {
    let term = terminal_with(5, 3, b"AAA\r\nBBB\r\nCCC\x1b[2;2H\x1b[0J");
    assert_eq!(screen_line(&term, 0), "AAA");
    assert_eq!(screen_line(&term, 1), "B");
    assert_eq!(screen_line(&term, 2), "");
    assert_eq!(term.surface().cursor_position(), (1, 1));
}

fn background_at(term: &Terminal, col: usize) -> ColorAttribute {
    term.surface().screen_lines()[0]
        .get_cell(col)
        .map_or(ColorAttribute::Default, |cell| cell.attrs().background())
}

fn assert_implicit_tail_preserved(input: &[u8]) {
    let mut term = terminal_with(5, 1, input);
    assert_eq!(term.surface().cursor_position(), (0, 0));
    assert_eq!(screen_line(&term, 0), "");
    assert_eq!(
        cell_at(&term, 0, 0).background(),
        ColorAttribute::PaletteIndex(4)
    );
    for col in 1..5 {
        assert_eq!(
            background_at(&term, col),
            ColorAttribute::Default,
            "column {col}"
        );
    }
    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "X");
    assert_eq!(
        cell_at(&term, 0, 0).background(),
        ColorAttribute::PaletteIndex(4)
    );
}

#[test]
fn test_erase_to_start_of_line_preserves_implicit_blanks() {
    assert_implicit_tail_preserved(b"A\x1b[K\x1b[44m\x1b[1;1H\x1b[1K");
}

#[test]
fn test_erase_to_start_of_display_preserves_implicit_blanks() {
    assert_implicit_tail_preserved(b"A\x1b[K\x1b[44m\x1b[1;1H\x1b[1J");
}

#[test]
fn test_erase_to_start_preserves_mixed_tail() {
    for edit in ["1K", "1J"] {
        let mut term = terminal_with(6, 1, b"AB\x1b[42m C\x1b[0m\x1b[K\x1b[1;2H\x1b[1;31;44m");
        term.feed(Cursor::new(format!("\x1b[{edit}")), io::sink())
            .unwrap();
        assert_eq!(term.surface().cursor_position(), (1, 0));
        assert_eq!(screen_line(&term, 0), "   C");
        for col in 0..2 {
            assert_eq!(
                cell_at(&term, 0, col).background(),
                ColorAttribute::PaletteIndex(4)
            );
        }
        for col in 2..4 {
            assert_eq!(
                cell_at(&term, 0, col).background(),
                ColorAttribute::PaletteIndex(2)
            );
        }
        for col in 4..6 {
            assert_eq!(background_at(&term, col), ColorAttribute::Default);
        }
        term.feed(Cursor::new(b"X"), io::sink()).unwrap();
        assert_eq!(screen_line(&term, 0), " X C");
        let pen = cell_at(&term, 0, 1);
        assert_eq!(pen.foreground(), ColorAttribute::PaletteIndex(1));
        assert_eq!(pen.background(), ColorAttribute::PaletteIndex(4));
        assert_eq!(pen.intensity(), termwiz::cell::Intensity::Bold);
    }
}

#[test]
fn test_reflow_preserves_reset_pen() {
    for input in [b"\x1b[2KX".as_slice(), b"X"] {
        let mut term = terminal_with(6, 1, b"A\x1b[44mB\x1b[0m");
        term.set_width(1);
        assert_eq!(screen_line(&term, 0), "B");
        assert_eq!(
            cell_at(&term, 0, 0).background(),
            ColorAttribute::PaletteIndex(4)
        );
        term.feed(Cursor::new(input), io::sink()).unwrap();
        assert_eq!(screen_line(&term, 0), "X");
        assert_eq!(cell_at(&term, 0, 0), CellAttributes::default(), "{input:?}");
    }
}

#[test]
fn test_reflow_preserves_styled_pen() {
    let mut term = terminal_with(6, 1, b"AB\x1b[1;3;4;7;8;9;31;44m");
    let expected = cell_at(&terminal_with(6, 1, b"\x1b[1;3;4;7;8;9;31;44mX"), 0, 0);
    term.set_width(1);
    assert_eq!(cell_at(&term, 0, 0), CellAttributes::default());
    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(cell_at(&term, 0, 0), expected);
}

#[test]
fn test_erase_to_start_of_line_preserves_attributes() {
    let term = terminal_with(20, 5, b"\x1b[31mABCDE\x1b[0m\x1b[1;3H\x1b[1K");
    assert_eq!(screen_line(&term, 0), "   DE");
    let lines = term.surface().screen_lines();
    let cell = lines[0].get_cell(3).unwrap();
    assert_eq!(
        cell.attrs().foreground(),
        ColorAttribute::PaletteIndex(1),
        "text after the cursor must keep its foreground color"
    );
}

fn cell_at(term: &Terminal, row: usize, col: usize) -> CellAttributes {
    let lines = term.surface().screen_lines();
    lines[row].get_cell(col).unwrap().attrs().clone()
}

#[test]
fn test_erase_to_end_of_line_pending_wrap() {
    let mut term = terminal_with(3, 3, b"ABC\x1b[0K");
    assert_eq!(screen_line(&term, 0), "AB");
    assert_eq!(term.surface().cursor_position(), (2, 0));

    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "ABX");
    assert_eq!(screen_line(&term, 1), "");
}

#[test]
fn test_erase_to_end_of_display_pending_wrap() {
    let mut term = terminal_with(3, 3, b"ABC\x1b[0J");
    assert_eq!(screen_line(&term, 0), "AB");
    assert_eq!(term.surface().cursor_position(), (2, 0));

    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "ABX");
    assert_eq!(screen_line(&term, 1), "");
}

#[test]
fn test_erase_to_start_of_line_pending_wrap() {
    let mut term = terminal_with(3, 3, b"ABC\x1b[1K");
    assert_eq!(screen_line(&term, 0), "");
    assert_eq!(term.surface().cursor_position(), (2, 0));

    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "  X");
    assert_eq!(screen_line(&term, 1), "");
}

#[test]
fn test_erase_whole_line_pending_wrap() {
    let mut term = terminal_with(3, 3, b"ABC\x1b[2K");
    assert_eq!(screen_line(&term, 0), "");
    assert_eq!(term.surface().cursor_position(), (2, 0));

    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "  X");
}

#[test]
fn test_erase_display_pending_wrap() {
    let mut term = terminal_with(3, 3, b"ABC\x1b[2J");
    assert_eq!(screen_line(&term, 0), "");
    assert_eq!(term.surface().cursor_position(), (2, 0));

    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "  X");
}

#[test]
fn test_single_column_pending_wrap() {
    let mut term = terminal_with(1, 2, b"A\x1b[0K");
    assert_eq!(screen_line(&term, 0), "");
    assert_eq!(term.surface().cursor_position(), (0, 0));

    term.feed(Cursor::new(b"B"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "B");
    assert_eq!(screen_line(&term, 1), "");
}

#[test]
fn test_erase_uses_active_background() {
    type EraseCase = (&'static [u8], &'static [(usize, usize)]);
    let cases: &[EraseCase] = &[
        (b"ABC\x1b[44m\x1b[1;1H\x1b[0J", &[(0, 0), (4, 4)]),
        (b"ABC\r\nDEF\x1b[44m\x1b[2;2H\x1b[1J", &[(0, 0), (1, 0)]),
        (b"ABC\x1b[44m\x1b[2J", &[(0, 0), (4, 4)]),
        (b"ABC\x1b[44m\x1b[1;1H\x1b[0K", &[(0, 0), (0, 4)]),
        (b"ABCDE\x1b[44m\x1b[1;3H\x1b[1K", &[(0, 0), (0, 2)]),
        (b"ABC\x1b[44m\x1b[2K", &[(0, 0), (0, 4)]),
    ];

    for (input, cells) in cases {
        let term = terminal_with(5, 5, input);
        for &(row, col) in *cells {
            assert_eq!(
                cell_at(&term, row, col).background(),
                ColorAttribute::PaletteIndex(4),
                "cleared cell must use the active background for {input:?}"
            );
        }
    }
}

#[test]
fn test_erase_to_start_of_line_restores_active_pen() {
    let mut term = terminal_with(5, 2, b"\x1b[31mABCDE\x1b[1;1H\x1b[1K");
    term.feed(Cursor::new(b"X"), io::sink()).unwrap();

    assert_eq!(screen_line(&term, 0), "XBCDE");
    assert_eq!(
        cell_at(&term, 0, 0).foreground(),
        ColorAttribute::PaletteIndex(1),
        "text after erase must use the restored red pen"
    );
}

#[test]
fn test_erase_to_start_of_line_restores_default_pen_and_retained_attributes() {
    let mut term = terminal_with(5, 2, b"AB\x1b[31mC\x1b[0mDE\x1b[1;1H\x1b[1K");
    term.feed(Cursor::new(b"X"), io::sink()).unwrap();

    assert_eq!(screen_line(&term, 0), "XBCDE");
    assert_eq!(
        cell_at(&term, 0, 0).foreground(),
        ColorAttribute::Default,
        "the active default pen must be restored"
    );
    assert_eq!(
        cell_at(&term, 0, 2).foreground(),
        ColorAttribute::PaletteIndex(1),
        "retained cells must keep their own attributes"
    );
}

#[test]
fn test_erase_to_start_of_line_restores_bold_and_reverse() {
    let mut term = terminal_with(5, 2, b"\x1b[1m\x1b[7mAB\x1b[1;1H\x1b[1K");
    term.feed(Cursor::new(b"X"), io::sink()).unwrap();

    let attrs = cell_at(&term, 0, 0);
    assert_eq!(attrs.intensity(), termwiz::cell::Intensity::Bold);
    assert!(attrs.reverse());
}

#[test]
fn test_erase_to_start_of_display_restores_active_pen() {
    let mut term = terminal_with(5, 3, b"\x1b[31mABC\r\nDEF\x1b[2;1H\x1b[1J");
    term.feed(Cursor::new(b"X"), io::sink()).unwrap();

    assert_eq!(screen_line(&term, 1), "XEF");
    assert_eq!(
        cell_at(&term, 1, 0).foreground(),
        ColorAttribute::PaletteIndex(1),
        "text after 1J must use the restored red pen"
    );
}

#[test]
fn test_erase_actions_advance_sequence_number() {
    let mut term = Terminal::new(Options {
        cols: Some(5),
        rows: Some(3),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });
    let edits = [
        Edit::EraseInDisplay(EraseInDisplay::EraseDisplay),
        Edit::EraseInDisplay(EraseInDisplay::EraseToEndOfDisplay),
        Edit::EraseInDisplay(EraseInDisplay::EraseToStartOfDisplay),
        Edit::EraseInLine(EraseInLine::EraseLine),
        Edit::EraseInLine(EraseInLine::EraseToEndOfLine),
        Edit::EraseInLine(EraseInLine::EraseToStartOfLine),
    ];

    for edit in edits {
        let before = term.surface.current_seqno();
        let seq = Terminal::apply_action(
            &mut term.surface,
            &mut term.state,
            io::sink(),
            Action::CSI(CSI::Edit(edit)),
        );
        assert!(seq > before, "erase must advance the prune point");
        assert_eq!(seq, term.surface.current_seqno());
    }
}

#[test]
fn test_repeated_erases_prune_the_change_log() {
    let mut term = terminal_with(5, 3, b"abc");
    for _ in 0..1000 {
        let before = term.surface.current_seqno();
        term.feed(Cursor::new(b"\x1b[1J"), io::sink()).unwrap();
        let (after, changes) = term.surface.get_changes(before);
        assert!(after > before);
        // A pruned sequence requires a full repaint instead of a borrowed delta.
        assert!(matches!(changes, std::borrow::Cow::Owned(_)));
    }
}

#[test]
fn test_erase_single_cell_pending_wrap_and_pen() {
    for edit in ["0J", "1J", "2J", "0K", "1K", "2K"] {
        let mut term = terminal_with(1, 1, b"\x1b[1;3;4;7;8;9;31;44mA");
        let pen = cell_at(&term, 0, 0);
        let sequence = format!("\x1b[{edit}");
        term.feed(Cursor::new(sequence.as_bytes()), io::sink())
            .unwrap();
        assert_eq!(term.surface.cursor_position(), (0, 0), "{edit}");
        assert_eq!(screen_line(&term, 0), "", "{edit}");
        assert_eq!(cell_at(&term, 0, 0).background(), pen.background());
        term.feed(Cursor::new(b"X"), io::sink()).unwrap();
        assert_eq!(screen_line(&term, 0), "X", "{edit}");
        assert_eq!(cell_at(&term, 0, 0), pen, "{edit}");
    }
}

#[test]
fn test_erase_saved_lines_leaves_visible_screen_intact() {
    let term = terminal_with(5, 2, b"ABC\x1b[3JX");
    assert_eq!(screen_line(&term, 0), "ABCX");
}

#[test]
fn test_erase_to_start_of_line_preserves_wide_character() {
    let mut term = terminal_with(10, 2, "A界B".as_bytes());
    term.feed(Cursor::new(b"\x1b[1;1H\x1b[1K"), io::sink())
        .unwrap();

    assert_eq!(screen_line(&term, 0), " 界B");

    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "X界B");
}

#[test]
fn test_erase_to_start_of_line_preserves_combining_character() {
    let mut term = terminal_with(10, 2, "Ae\u{301}B".as_bytes());
    term.feed(Cursor::new(b"\x1b[1;1H\x1b[1K"), io::sink())
        .unwrap();

    assert_eq!(screen_line(&term, 0), " e\u{301}B");

    term.feed(Cursor::new(b"X"), io::sink()).unwrap();
    assert_eq!(screen_line(&term, 0), "Xe\u{301}B");
}

#[test]
fn test_sgr_state_tracking_covers_styles() {
    let term = terminal_with(5, 2, b"\x1b[4m\x1b[3m\x1b[9m\x1b[8mAB");
    let attrs = cell_at(&term, 0, 0);

    assert_eq!(attrs.underline(), termwiz::cell::Underline::Single);
    assert!(attrs.italic());
    assert!(attrs.strikethrough());
    assert!(attrs.invisible());
}

#[test]
fn test_erase_on_empty_surfaces_is_a_noop() {
    for (cols, rows) in [(4, 0), (0, 4), (0, 0)] {
        let mut term = terminal_with(cols, rows, b"");
        let before = term.surface.current_seqno();
        for edit in ["1K", "0K", "2K", "0J", "1J", "2J"] {
            let sequence = format!("\x1b[{edit}");
            term.feed(Cursor::new(sequence.as_bytes()), io::sink())
                .unwrap();
            assert_eq!(term.surface.current_seqno(), before, "{cols}x{rows} {edit}");
            assert_eq!(term.surface.cursor_position(), (0, 0));
        }
    }
}

fn color_term() -> Terminal {
    Terminal::new(Options {
        cols: Some(10),
        rows: Some(2),
        background: Some(SrgbaTuple(0.0, 0.0, 0.0, 1.0)),
        foreground: Some(SrgbaTuple(1.0, 1.0, 1.0, 1.0)),
        env: HashMap::new(),
    })
}

fn feed_str(term: &mut Terminal, input: &str) -> String {
    let mut writer = Vec::new();
    term.feed(Cursor::new(input.as_bytes()), &mut writer)
        .unwrap();
    String::from_utf8(writer).unwrap()
}

#[test]
fn test_cursor_color_query_defaults_to_foreground() {
    let mut term = color_term();
    let response = feed_str(&mut term, "\x1b]12;?\x07hi");
    assert_eq!(response, "\x1b]12;rgb:ffff/ffff/ffff\x1b\\");
    assert_eq!(screen_line(&term, 0), "hi");
}

#[test]
fn test_cursor_color_set_then_query() {
    let mut term = color_term();
    let response = feed_str(&mut term, "\x1b]12;#ff0000\x07\x1b]12;?\x07");
    assert_eq!(response, "\x1b]12;rgb:ffff/0000/0000\x1b\\");
}

#[test]
fn test_cursor_color_query_follows_later_foreground_change() {
    let mut term = color_term();
    let response = feed_str(&mut term, "\x1b]12;?\x07\x1b]10;#00ff00\x07\x1b]12;?\x07");
    assert_eq!(
        response,
        "\x1b]12;rgb:ffff/ffff/ffff\x1b\\\x1b]12;rgb:0000/ffff/0000\x1b\\"
    );
}

#[test]
fn test_background_color_set_then_query() {
    let mut term = color_term();
    let response = feed_str(&mut term, "\x1b]11;?\x07\x1b]11;#0000ff\x07\x1b]11;?\x07");
    assert_eq!(
        response,
        "\x1b]11;rgb:0000/0000/0000\x1b\\\x1b]11;rgb:0000/0000/ffff\x1b\\"
    );
    assert_eq!(term.background(), SrgbaTuple(0.0, 0.0, 1.0, 1.0));
}

#[test]
fn test_text_colors_reset_independently_to_startup_colors() {
    let mut term = color_term();
    feed_str(&mut term, "\x1b]10;#ff0000\x07\x1b]11;#0000ff\x07");
    let response = feed_str(&mut term, "\x1b]110\x07\x1b]10;?\x07\x1b]11;?\x07");
    assert_eq!(
        response,
        "\x1b]10;rgb:ffff/ffff/ffff\x1b\\\x1b]11;rgb:0000/0000/ffff\x1b\\"
    );

    let response = feed_str(&mut term, "\x1b]10;#00ff00\x07\x1b]111\x07\x1b]11;?\x07");
    assert_eq!(response, "\x1b]11;rgb:0000/0000/0000\x1b\\");
    assert_eq!(term.foreground(), SrgbaTuple(0.0, 1.0, 0.0, 1.0));
}

#[test]
fn test_alternate_screen_resets_to_terminal_startup_colors() {
    let mut term = color_term();
    let initial = (term.foreground(), term.background());
    let changed = (
        SrgbaTuple(1.0, 0.0, 0.0, 1.0),
        SrgbaTuple(0.0, 0.0, 1.0, 1.0),
    );
    let events = [
        "\x1b]10;#ff0000\x07\x1b]11;#0000ff\x07",
        "\x1b[?1049h",
        "\x1b]110\x07\x1b]111\x07",
        "\x1b[?1049l",
    ];
    let mut frames = Vec::new();
    term.replay(events.into_iter(), Some, |_, _, foreground, background| {
        frames.push((foreground, background));
    });
    assert_eq!(frames, [changed, changed, initial, initial]);
    assert_eq!((term.foreground(), term.background()), initial);
}

#[test]
fn test_cursor_and_highlight_colors_reset_to_defaults() {
    let mut term = color_term();
    feed_str(
        &mut term,
        "\x1b]12;#ff0000\x07\x1b]17;#ff0000\x07\x1b]19;#ff0000\x07\x1b]112\x07\x1b]117\x07\x1b]119\x07",
    );
    let response = feed_str(&mut term, "\x1b]12;?\x07\x1b]17;?\x07\x1b]19;?\x07");
    assert_eq!(
        response,
        "\x1b]12;rgb:ffff/ffff/ffff\x1b\\\x1b]17;rgb:ffff/ffff/ffff\x1b\\\x1b]19;rgb:0000/0000/0000\x1b\\"
    );
}

#[test]
fn test_highlight_colors_query_defaults_and_set() {
    // OSC 17 is the highlight background color, OSC 19 the highlight foreground color.
    let mut term = color_term();
    let response = feed_str(&mut term, "\x1b]17;?\x07\x1b]19;?\x07");
    assert_eq!(
        response,
        "\x1b]17;rgb:ffff/ffff/ffff\x1b\\\x1b]19;rgb:0000/0000/0000\x1b\\"
    );

    let response = feed_str(
        &mut term,
        "\x1b]17;#00ff00\x07\x1b]19;#0000ff\x07\x1b]17;?\x07\x1b]19;?\x07",
    );
    assert_eq!(
        response,
        "\x1b]17;rgb:0000/ffff/0000\x1b\\\x1b]19;rgb:0000/0000/ffff\x1b\\"
    );
}

#[test]
fn test_mouse_and_tektronix_colors_are_ignored() {
    // Evaluate debug log arguments so that the lines logging ignored colors are covered.
    log::set_max_level(log::LevelFilter::Debug);
    let mut term = color_term();
    let response = feed_str(
        &mut term,
        "\x1b]13;#ff0000\x07\x1b]14;?\x07\x1b]15;#ff0000\x07\x1b]16;?\x07\x1b]18;#ff0000\x07\x1b]113\x07ok",
    );
    assert_eq!(response, "");
    assert_eq!(screen_line(&term, 0), "ok");
}

#[test]
fn replay_preserves_separate_carriage_return_and_line_feed_events() {
    let mut terminal = Terminal::new(Options {
        cols: Some(8),
        rows: Some(2),
        ..Default::default()
    });
    let mut positions = Vec::new();
    terminal.replay(
        ["ABC", "\r", "\nX"].into_iter(),
        Some,
        |_, surface, _, _| {
            positions.push(surface.cursor_position());
        },
    );
    assert_eq!(positions, [(3, 0), (0, 0), (1, 1)]);
}

#[test]
fn replay_discards_scrollback_on_both_screens() {
    let mut term = Terminal::new(Options {
        cols: Some(3),
        rows: Some(1),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });
    let limit = term.state.scrollback_limit;
    for event in ["a\nb", "\x1b[?1049hc\nd", "\x1b[?1049le\nf"] {
        term.replay([event].into_iter(), Some, |_, _, _, _| {});
        assert!(term.state.scrollback.is_empty(), "{event:?}");
        if let Some((_, primary)) = &term.primary_screen {
            assert_eq!(primary.scrollback_limit, limit);
        }
    }
    feed_str(&mut term, "\n");
    assert_eq!(term.state.scrollback.len(), 1);
}

#[test]
fn try_replay_stops_at_the_first_visitor_error_and_restores_scrollback() {
    let mut terminal = Terminal::new(Options::default());
    let limit = terminal.state.scrollback_limit;
    let mut visited = Vec::new();
    let result = terminal.try_replay(["A", "B", "C"].into_iter(), Some, |index, _, _, _| {
        visited.push(index);
        if index == 1 {
            return Err("capture failed");
        }
        Ok(())
    });
    assert_eq!(result, Err("capture failed"));
    assert_eq!(visited, [0, 1]);
    assert_eq!(terminal.state.scrollback_limit, limit);
}
