use std::{
    collections::{HashMap, VecDeque},
    io::{self, BufRead, BufReader, BufWriter},
    mem,
    panic::{self, AssertUnwindSafe},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use finl_unicode::grapheme_clusters::Graphemes;
use num_traits::FromPrimitive;
use portable_pty::{ChildKiller, CommandBuilder, PtySize, native_pty_system};
use termwiz::{
    cell::{AttributeChange, CellAttributes},
    color::{ColorAttribute, SrgbaTuple},
    escape::{
        Action, CSI, ControlCode, OneBased, OperatingSystemCommand,
        csi::{
            Cursor, DecPrivateMode, DecPrivateModeCode, Edit, EraseInDisplay, EraseInLine, Mode,
            Sgr,
        },
        osc::{ColorOrQuery, DynamicColorNumber},
        parser::Parser,
    },
    surface::{Change, Line, Position, SEQ_ZERO, SequenceNo, Surface, change::ChangeSequence},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Options for configuring the terminal.
#[derive(Debug, Default)]
pub struct Options {
    pub cols: Option<u16>,
    pub rows: Option<u16>,
    pub background: Option<SrgbaTuple>,
    pub foreground: Option<SrgbaTuple>,
    pub env: HashMap<String, String>,
}

/// Represents a terminal with a surface, parser, state, and size.
pub struct Terminal {
    env: HashMap<String, String>,
    surface: Surface,
    primary_screen: Option<(Surface, State)>,
    parser: Parser,
    state: State,
    size: PtySize,
}

fn parse_actions(parser: &mut Parser, bytes: &[u8]) -> Vec<Action> {
    let mut actions = Vec::new();
    parser.parse(bytes, |action| action.append_to(&mut actions));
    actions
}

/// Separates complete graphemes from prefixes visible at event boundaries.
/// Controls retain their original positions and end printable runs.
fn replay_printable_runs(
    actions: impl Iterator<Item = (usize, Action)>,
    mut apply: impl FnMut(Option<usize>, Option<Action>, &str) -> Result<()>,
) -> Result<()> {
    let is_print = |action: &Action| matches!(action, Action::Print(_) | Action::PrintString(_));
    let mut actions = actions.peekable();
    let mut text = String::new();
    let mut ends = Vec::new();
    while let Some((index, action)) = actions.next() {
        if !actions.peek().is_some_and(|(_, action)| is_print(action)) {
            apply(actions.peek().map(|(index, _)| *index), Some(action), "")?;
            continue;
        }
        match action {
            Action::Print(ch) => text.push(ch),
            Action::PrintString(print) => text.push_str(&print),
            action => {
                apply(actions.peek().map(|(index, _)| *index), Some(action), "")?;
                continue;
            }
        }
        ends.push((index, text.len()));
        while let Some((index, action)) = actions.peek() {
            match action {
                Action::Print(ch) => text.push(*ch),
                Action::PrintString(print) => text.push_str(print),
                _ => break,
            }
            ends.push((*index, text.len()));
            actions.next();
        }

        let mut graphemes = Graphemes::new(&text).peekable();
        let mut end = 0;
        let mut boundaries = ends.drain(..).peekable();
        while let Some((_, limit)) = boundaries.next() {
            let start = end;
            while let Some(grapheme) = graphemes.next_if(|grapheme| end + grapheme.len() <= limit) {
                end += grapheme.len();
            }
            let complete = (end > start).then(|| Action::PrintString(text[start..end].to_owned()));
            let next = boundaries
                .peek()
                .map(|(index, _)| *index)
                .or_else(|| actions.peek().map(|(index, _)| *index));
            apply(next, complete, &text[end..limit])?;
        }
        text.clear();
    }
    Ok(())
}

impl Terminal {
    /// Creates a new terminal with the given options.
    pub fn new(options: Options) -> Self {
        let cols = options.cols.unwrap_or(80);
        let rows = options.rows.unwrap_or(24);
        let background = options
            .background
            .unwrap_or(SrgbaTuple::from_hsla(0.0, 0.0, 0.9, 1.0));
        let foreground = options
            .foreground
            .unwrap_or(SrgbaTuple::from_hsla(0.0, 0.0, 0.75, 1.0));

        // Define terminal size.
        let size = PtySize {
            cols,
            rows,
            pixel_width: 0,
            pixel_height: 0,
        };

        Self {
            env: options.env,
            surface: Surface::new(cols.into(), rows.into()),
            primary_screen: None,
            parser: Parser::new(),
            state: State::new(background, foreground, rows as usize),
            size,
        }
    }

    /// Returns a reference to the terminal's surface.
    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    /// Returns the background color of the terminal.
    pub fn background(&self) -> SrgbaTuple {
        self.state.background
    }

    /// Returns the foreground color of the terminal.
    pub fn foreground(&self) -> SrgbaTuple {
        self.state.foreground
    }

    /// Feeds input from the reader to the terminal and writes output to the writer.
    pub fn feed(&mut self, mut reader: impl BufRead, mut writer: impl io::Write) -> Result<()> {
        loop {
            let buffer = reader.fill_buf().context("error reading PTY")?;
            if buffer.is_empty() {
                return Ok(());
            }

            for action in parse_actions(&mut self.parser, buffer) {
                self.apply_input_action(action, &mut writer, false);
            }
            let len = buffer.len();
            reader.consume(len);
        }
    }

    /// Replays output and visits only the event boundaries selected by the caller.
    /// A split grapheme's visible prefix is rendered only for selected boundaries.
    pub fn replay<'a, T>(
        &mut self,
        events: impl ExactSizeIterator<Item = &'a str>,
        mut select: impl FnMut(usize) -> Option<T>,
        mut visit: impl FnMut(T, &Surface, SrgbaTuple, SrgbaTuple) -> Result<()>,
    ) -> Result<()> {
        let mut parser = std::mem::take(&mut self.parser);
        let event_count = events.len();
        let mut actions = events
            .enumerate()
            .flat_map(|(index, event)| {
                parse_actions(&mut parser, event.as_bytes())
                    .into_iter()
                    .map(move |action| (index, action))
            })
            .peekable();

        let mut next_visit = 0;
        let mut sink = io::sink();
        let mut visit_events = |end, terminal: &Self, prefix: &str| -> Result<()> {
            let mut selections = (next_visit..end).filter_map(&mut select).peekable();
            next_visit = end;
            if selections.peek().is_none() {
                return Ok(());
            }
            let preview = (!prefix.is_empty()).then(|| {
                let mut surface = terminal.surface.clone();
                let mut state = State::new(
                    terminal.background(),
                    terminal.foreground(),
                    surface.dimensions().1,
                );
                state.attributes = terminal.state.attributes.clone();
                state.scrollback_limit = 0;
                Self::apply_action_with_autowrap(
                    &mut surface,
                    &mut state,
                    &mut io::sink(),
                    Action::PrintString(prefix.to_owned()),
                );
                surface
            });
            for selection in selections {
                visit(
                    selection,
                    preview.as_ref().unwrap_or(&terminal.surface),
                    terminal.foreground(),
                    terminal.background(),
                )?;
            }
            Ok(())
        };
        let first = actions.peek().map_or(event_count, |(index, _)| *index);
        let result = visit_events(first, self, "").and_then(|()| {
            replay_printable_runs(actions, |next, action, prefix| {
                if let Some(action) = action {
                    self.apply_input_action(action, &mut sink, true);
                }
                visit_events(next.unwrap_or(event_count), self, prefix)
            })
        });
        self.parser = parser;
        result
    }

    fn apply_input_action(&mut self, action: Action, writer: &mut dyn io::Write, replay: bool) {
        const ALTERNATE: DecPrivateMode =
            DecPrivateMode::Code(DecPrivateModeCode::ClearAndEnableAlternateScreen);
        match action {
            Action::CSI(CSI::Mode(Mode::SetDecPrivateMode(ALTERNATE))) if replay => {
                if self.primary_screen.is_none() {
                    let (cols, rows) = self.surface.dimensions();
                    let mut state = State::new(self.state.background, self.state.foreground, rows);
                    state.attributes = self.state.attributes.clone();
                    let mut surface = Surface::new(cols, rows);
                    let (x, y) = normalized_cursor(&self.surface);
                    move_cursor(&mut surface, x, y);
                    self.primary_screen = Some((
                        std::mem::replace(&mut self.surface, surface),
                        std::mem::replace(&mut self.state, state),
                    ));
                }
                let seq = erase_display(&mut self.surface, &self.state.attributes);
                self.surface.flush_changes_older_than(seq);
            }
            Action::CSI(CSI::Mode(Mode::ResetDecPrivateMode(ALTERNATE))) if replay => {
                if let Some((surface, mut state)) = self.primary_screen.take() {
                    state.background = self.state.background;
                    state.foreground = self.state.foreground;
                    self.surface = surface;
                    self.state = state;
                }
            }
            action => {
                let seq = Self::apply_action_with_autowrap(
                    &mut self.surface,
                    &mut self.state,
                    writer,
                    action,
                );
                self.surface.flush_changes_older_than(seq);
            }
        }
    }

    /// Runs a command in the terminal with an optional timeout.
    pub fn run(&mut self, mut cmd: CommandBuilder, timeout: Option<Duration>) -> Result<()> {
        for (key, value) in &self.env {
            cmd.env(key, value);
        }

        if cmd.get_cwd().is_none() {
            cmd.cwd(".");
        }

        // Create a PTY pair using portable-pty.
        let pty = native_pty_system();
        let pair = pty.openpty(self.size)?;

        let reader = BufReader::new(pair.master.try_clone_reader()?);
        let mut child = pair.slave.spawn_command(cmd)?;
        let killer = child.clone_killer();

        let writer = pair.master.take_writer()?;
        let writer = ThreadedWriter::new(Box::new(writer));
        let writer = DetachableWriter::new(Box::new(BufWriter::new(writer)));

        let exited = &AtomicBool::new(false);
        thread::scope(|s| {
            let wr = writer.clone();
            let feed_killer = child.clone_killer();
            let thread =
                s.spawn(move || stop_on_failure(feed_killer, exited, || self.feed(reader, wr)));

            with_timeout(timeout, killer, s, || {
                let status = child.wait();
                exited.store(true, Ordering::SeqCst);
                status
            })?;

            log::debug!("drop writer");
            writer.detach().flush()?;

            log::debug!("drop child");
            drop(child);

            log::debug!("drop pty pair");
            drop(pair);

            log::debug!("join processing thread");
            thread.join().expect("output processing panics are caught")
        })?;

        Ok(())
    }

    pub fn recommended_width(&self) -> u16 {
        self.process_logical_lines_with_accumulator(0, |max_width, width| {
            if width > *max_width {
                *max_width = width;
            }
        }) as u16
    }

    /// Core logical line processor that handles the transcript iteration and logical line detection.
    /// This unified implementation serves both reference-based (width calculation) and owned (line joining) use cases.
    fn process_transcript_logical_lines<T, F>(&self, mut accumulator: T, mut processor: F) -> T
    where
        F: FnMut(&mut T, LogicalLineState),
    {
        let mut state = LogicalLineState::new();

        // Process scrollback lines (already owned, borrow as &Line)
        for line in &self.state.scrollback {
            state.process_line(line, &mut accumulator, &mut processor);
        }

        // Process visible lines (as Cow references, avoid into_owned())
        for cow_line in self.surface.screen_lines() {
            let line = cow_line.as_ref();
            state.process_line(line, &mut accumulator, &mut processor);
        }

        // Finalize any remaining logical line
        state.finalize(&mut accumulator, &mut processor);

        accumulator
    }

    /// Process logical lines from the transcript with a flexible accumulator pattern.
    /// Iterates over transcript references without cloning for optimal performance.
    fn process_logical_lines_with_accumulator<T, F>(&self, accumulator: T, mut callback: F) -> T
    where
        F: FnMut(&mut T, usize),
    {
        self.process_transcript_logical_lines(accumulator, |acc, state| {
            if let Some(width) = state.logical_line_width {
                callback(acc, width);
            }
        })
    }

    pub fn set_width(&mut self, width: u16) {
        // Rewrap using keep-height strategy; do not change the viewport height here.
        self.rewrap_surface(width as usize);
        // Update only reported columns
        self.size.cols = width;
    }

    pub fn recommended_height(&self) -> u16 {
        let (width, _) = self.surface.dimensions();
        let mut total_rows = 0;
        let mut trailing_empty_rows = 0;

        self.process_logical_lines_with_accumulator((), |_acc, logical_width| {
            // Calculate rows needed for this logical line using ceiling division
            let rows_needed = if logical_width == 0 {
                1 // Empty logical lines still take one row
            } else {
                logical_width.div_ceil(width)
            };

            let is_empty = logical_width == 0;
            if is_empty {
                trailing_empty_rows += rows_needed;
            } else {
                // Non-empty line found, reset trailing counter
                total_rows += trailing_empty_rows + rows_needed;
                trailing_empty_rows = 0;
            }
        });

        // Don't count trailing empty logical lines
        total_rows as u16
    }

    pub fn set_height(&mut self, height: u16) {
        let w = self.surface.dimensions().0;
        self.unscroll_to_window(w, height as usize);
        self.size.rows = height;
    }

    /// Build owned transcript lines (scrollback + visible).
    /// This clones data and is used when owned Lines are needed for operations
    /// like wrapping. For read-only operations, consider transcript_line_refs().
    fn transcript_lines(&self) -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        // append scrollback lines (chronological order)
        for ln in &self.state.scrollback {
            out.push(ln.clone());
        }
        // append current visible rows
        for cow in self.surface.screen_lines() {
            out.push(cow.into_owned());
        }
        out
    }

    fn trimmed_line_width(line: &Line) -> usize {
        // Find rightmost visually occupied cell — either non-whitespace text or
        // a cell with a non-default background color (e.g. colored spaces).
        let mut rightmost_end = 0;
        for cell in line.visible_cells() {
            if !Self::is_blank_cell(&cell) {
                let end = cell.cell_index() + cell.width().max(1);
                rightmost_end = rightmost_end.max(end);
            }
        }
        rightmost_end
    }

    fn join_logical_lines(&self, lines: Vec<Line>) -> Vec<Line> {
        self.join_logical_lines_from_iter(lines.into_iter())
    }

    /// Join logical lines from an iterator of owned Lines using the unified core processor.
    fn join_logical_lines_from_iter<I>(&self, lines: I) -> Vec<Line>
    where
        I: Iterator<Item = Line>,
    {
        let seq = self.surface.current_seqno();
        let mut result = Vec::new();

        // Create a mock processor state for the line iterator
        let mut state = LogicalLineState::new();
        let mut current_line: Option<Line> = None;

        for line in lines {
            let this_wrapped = line.last_cell_was_wrapped();

            match current_line.as_mut() {
                // Continue the current logical line
                Some(current) if state.prev_wrapped => current.append_line(line, seq),
                // Finish previous logical line and start new one
                _ => result.extend(current_line.replace(line)),
            }

            state.prev_wrapped = this_wrapped;
        }

        // Push the final logical line
        result.extend(current_line);

        result
    }

    /// Unscroll and reflow the terminal to display content at a new width and height.
    ///
    /// This is the core reflow operation that reconstructs the full terminal transcript
    /// from scrollback and visible content, reflows it to new dimensions, and updates
    /// both the surface and internal state to match.
    ///
    /// # Process
    /// 1. Reflow full transcript (scrollback + visible) to new width
    /// 2. Determine which lines fit in the new window height
    /// 3. Rebuild scrollback with lines above the visible window
    /// 4. Apply visible window lines to the surface
    /// 5. Update wrap flags to match the reflowed content
    ///
    /// # Use Cases
    /// - Terminal resize (width and/or height changes)
    /// - Manual reflow operations
    /// - Switching between different display modes
    ///
    /// # Performance
    /// - O(transcript_size) for reflow computation
    /// - O(window_height) for surface updates
    /// - Preserves all content attributes during reflow
    fn unscroll_to_window(&mut self, new_width: usize, window_height: usize) {
        let reflowed = self.reflow_transcript_to_width(new_width);
        let window_start = reflowed.len().saturating_sub(window_height);

        self.rebuild_scrollback_from_reflowed(&reflowed, window_start);
        self.apply_reflowed_window_to_surface(&reflowed, window_start, new_width, window_height);
    }

    /// Reflow the complete terminal transcript to the specified width.
    ///
    /// Joins logical lines from the full transcript (scrollback + visible content),
    /// wraps them to the new width, and trims trailing blank rows.
    ///
    /// # Returns
    /// Vector of reflowed Lines ready for display or further processing.
    /// Trailing empty rows are removed to avoid unnecessary blank space.
    fn reflow_transcript_to_width(&self, new_width: usize) -> Vec<Line> {
        let seq = self.surface.current_seqno();
        let logicals = self.join_logical_lines(self.transcript_lines());

        let mut reflowed: Vec<Line> = Vec::new();
        for ln in logicals {
            reflowed.extend(Self::wrap_line(ln, new_width, seq));
        }

        // Trim trailing blank rows to avoid empty tail
        while reflowed
            .last()
            .map(|ln| ln.visible_cells().all(|c| Self::is_blank_cell(&c)))
            .unwrap_or(false)
        {
            reflowed.pop();
        }

        reflowed
    }

    /// Returns true if a cell is visually blank — a space with no non-default background color.
    fn is_blank_cell(cell: &termwiz::surface::line::CellRef) -> bool {
        cell.str().trim().is_empty() && cell.attrs().background() == ColorAttribute::Default
    }

    /// Wrap a logical line to the given width, preserving cells with non-default background
    /// colors even when they contain only whitespace.
    ///
    /// termwiz's built-in `Line::wrap()` strips trailing space cells unconditionally,
    /// which discards background-colored spaces (e.g. colored bar decorations). This
    /// replacement uses the same splitting logic but keeps any trailing cell that has a
    /// non-default background color.
    fn wrap_line(line: Line, width: usize, seq: SequenceNo) -> Vec<Line> {
        let cells: Vec<_> = line.visible_cells().collect();

        // Find the rightmost cell that should be kept: non-whitespace text OR colored background.
        let last_visible = cells.iter().rposition(|c| !Self::is_blank_cell(c));

        let Some(end_idx) = last_visible else {
            return vec![line];
        };

        let cells = &cells[..=end_idx];

        let mut lines: Vec<Line> = vec![];
        let mut delta = 0usize;

        for cell in cells {
            let need_new_line = lines
                .last()
                .map(|ln: &Line| ln.len() + cell.width() > width)
                .unwrap_or(true);

            if need_new_line {
                if let Some(prev) = lines.last_mut() {
                    prev.set_last_cell_was_wrapped(true, seq);
                }
                lines.push(Line::new(seq));
                delta = cell.cell_index();
            }

            let ln = lines.last_mut().unwrap();
            ln.set_cell_grapheme(
                cell.cell_index() - delta,
                cell.str(),
                cell.width(),
                (*cell.attrs()).clone(),
                seq,
            );
        }

        lines
    }

    /// Rebuild the scrollback buffer from reflowed content above the visible window.
    ///
    /// Clears the current scrollback and repopulates it with lines that fall
    /// above the visible window in the reflowed content. This maintains the
    /// scrollback limit during the rebuild process.
    fn rebuild_scrollback_from_reflowed(&mut self, reflowed: &[Line], window_start: usize) {
        self.state.scrollback.clear();
        for ln in reflowed.iter().take(window_start) {
            self.state.push_scrollback_line(ln.clone());
        }
    }

    /// Apply reflowed window content to the surface and update internal state.
    ///
    /// Resizes the surface to match the new dimensions, renders the visible
    /// window lines, and updates wrap flags to match the reflowed content.
    /// This ensures the surface and state remain synchronized.
    fn apply_reflowed_window_to_surface(
        &mut self,
        reflowed: &[Line],
        window_start: usize,
        new_width: usize,
        window_height: usize,
    ) {
        // Resize surface to the requested dimensions
        self.surface.resize(new_width, window_height);

        // Render the bottom window rows into the surface
        for row in 0..window_height {
            if let Some(ln) = reflowed.get(window_start + row) {
                self.replace_row_with_line(row, ln);
            }
        }

        // Row diffs can leave the pen set to the last reconstructed cell.
        restore_attributes(&mut self.surface, &self.state.attributes);

        // Update wrap flags for visible rows
        self.state.ensure_height(window_height);
        for row in 0..window_height {
            if let Some(flag) = self.state.wrap_flags.get_mut(row) {
                let wrapped = reflowed
                    .get(window_start + row)
                    .map(|ln| ln.last_cell_was_wrapped())
                    .unwrap_or(false); // Missing reflowed line means not wrapped
                *flag = wrapped;
            }
        }
    }

    /// Rewrap the whole surface to `new_width`, merging previously wrapped rows,
    /// while keeping the current viewport height unchanged.
    fn rewrap_surface(&mut self, new_width: usize) -> usize {
        let (_, h) = self.surface.dimensions();
        self.unscroll_to_window(new_width, h);
        self.surface.current_seqno()
    }

    fn replace_row_with_line(&mut self, row: usize, ln: &Line) {
        let (w, _) = self.surface.dimensions();
        // Preserve current cursor position to avoid interfering with ongoing printing
        let (cur_x, cur_y) = self.surface.cursor_position();

        // Create a 1-row temp screen that contains exactly the desired line content.
        let mut tmp = Surface::new(w, 1);

        // Emit a compact stream of changes for ln into tmp.
        let mut seq = ChangeSequence::new(1, w);
        let mut last_attr = None;

        for cell in ln.visible_cells() {
            let x = cell.cell_index();

            // Move cursor to the correct x for this run
            seq.add(Change::CursorPosition {
                x: Position::Absolute(x),
                y: Position::Absolute(0),
            });

            // Update attributes only when they change
            if last_attr.as_ref() != Some(cell.attrs()) {
                seq.add(Change::AllAttributes(cell.attrs().clone()));
                last_attr = Some(cell.attrs().clone());
            }

            // Append the grapheme(s)
            seq.add(Change::Text(cell.str().to_owned()));
        }

        tmp.add_changes(seq.consume());

        // Compute minimal diff for that single row and apply it to the real surface
        let changes = self.surface.diff_region(0, row, w, 1, &tmp, 0, 0);
        self.surface.add_changes(changes);

        // Restore cursor position
        self.surface.add_change(Change::CursorPosition {
            x: Position::Absolute(cur_x),
            y: Position::Absolute(cur_y),
        });
    }

    /// Applies an action to the terminal's surface and state, and writes output to the writer.
    fn apply_action(
        surface: &mut Surface,
        st: &mut State,
        mut writer: impl io::Write,
        action: Action,
    ) -> SequenceNo {
        match action {
            Action::Print(ch) => surface.add_change(ch),
            Action::PrintString(s) => surface.add_change(s),
            Action::Control(code) => match code {
                ControlCode::LineFeed | ControlCode::VerticalTab | ControlCode::FormFeed => {
                    surface.add_change("\r\n")
                }
                ControlCode::CarriageReturn => surface.add_change("\r"),
                ControlCode::HorizontalTab => surface.add_change(Change::CursorPosition {
                    x: Position::Absolute(tabulate(surface.cursor_position().0, 1)),
                    y: Position::Relative(0),
                }),
                ControlCode::Backspace => {
                    surface.add_change(Change::CursorPosition {
                        x: Position::Relative(-1),
                        y: Position::Relative(0),
                    });
                    surface.add_change(" ");
                    surface.add_change(Change::CursorPosition {
                        x: Position::Relative(-1),
                        y: Position::Relative(0),
                    })
                }
                _ => {
                    log::debug!("unsupported: Control({code:?})");
                    SEQ_ZERO
                }
            },
            Action::CSI(csi) => match csi {
                CSI::Sgr(sgr) => match sgr {
                    Sgr::Reset => {
                        st.attributes = CellAttributes::default();
                        surface.add_change(Change::AllAttributes(st.attributes.clone()))
                    }
                    Sgr::Intensity(intensity) => {
                        let change = AttributeChange::Intensity(intensity);
                        st.attributes.apply_change(&change);
                        surface.add_change(Change::Attribute(change))
                    }
                    Sgr::Underline(underline) => {
                        let change = AttributeChange::Underline(underline);
                        st.attributes.apply_change(&change);
                        surface.add_change(Change::Attribute(change))
                    }
                    Sgr::UnderlineColor(_) => SEQ_ZERO,
                    Sgr::Blink(_) => SEQ_ZERO,
                    Sgr::Inverse(inverse) => {
                        let change = AttributeChange::Reverse(inverse);
                        st.attributes.apply_change(&change);
                        surface.add_change(Change::Attribute(change))
                    }
                    Sgr::Foreground(color) => {
                        let change = AttributeChange::Foreground(color.into());
                        st.attributes.apply_change(&change);
                        surface.add_change(Change::Attribute(change))
                    }
                    Sgr::Background(color) => {
                        let change = AttributeChange::Background(color.into());
                        st.attributes.apply_change(&change);
                        surface.add_change(Change::Attribute(change))
                    }
                    Sgr::Italic(italic) => {
                        let change = AttributeChange::Italic(italic);
                        st.attributes.apply_change(&change);
                        surface.add_change(Change::Attribute(change))
                    }
                    Sgr::StrikeThrough(enabled) => {
                        let change = AttributeChange::StrikeThrough(enabled);
                        st.attributes.apply_change(&change);
                        surface.add_change(Change::Attribute(change))
                    }
                    Sgr::Invisible(enabled) => {
                        let change = AttributeChange::Invisible(enabled);
                        st.attributes.apply_change(&change);
                        surface.add_change(Change::Attribute(change))
                    }
                    Sgr::Font(_) => SEQ_ZERO,
                    Sgr::VerticalAlign(_) => SEQ_ZERO,
                    Sgr::Overline(_) => SEQ_ZERO,
                },
                CSI::Cursor(cursor) => match cursor {
                    Cursor::BackwardTabulation(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Absolute(tabulate_back(
                            surface.cursor_position().0,
                            n as usize,
                        )),
                        y: Position::Relative(0),
                    }),
                    Cursor::ForwardTabulation(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Absolute(tabulate(surface.cursor_position().0, n as usize)),
                        y: Position::Relative(0),
                    }),
                    Cursor::TabulationClear(_) => SEQ_ZERO,
                    Cursor::TabulationControl(_) => SEQ_ZERO,
                    Cursor::CharacterAbsolute(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Absolute(n.as_zero_based() as usize),
                        y: Position::Relative(0),
                    }),
                    Cursor::CharacterAndLinePosition { line, col } => {
                        surface.add_change(Change::CursorPosition {
                            x: Position::Absolute(col.as_zero_based() as usize),
                            y: Position::Absolute(line.as_zero_based() as usize),
                        })
                    }
                    Cursor::CharacterPositionForward(n) => {
                        surface.add_change(Change::CursorPosition {
                            x: Position::Relative(n as isize),
                            y: Position::Relative(0),
                        })
                    }
                    Cursor::CharacterPositionBackward(n) => {
                        surface.add_change(Change::CursorPosition {
                            x: Position::Relative(-(n as isize)),
                            y: Position::Relative(0),
                        })
                    }
                    Cursor::CharacterPositionAbsolute(n) => {
                        surface.add_change(Change::CursorPosition {
                            x: Position::Absolute(n.as_zero_based() as usize),
                            y: Position::Relative(0),
                        })
                    }
                    Cursor::LinePositionForward(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Relative(0),
                        y: Position::Relative(n as isize),
                    }),
                    Cursor::LinePositionBackward(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Relative(0),
                        y: Position::Relative(-(n as isize)),
                    }),
                    Cursor::LinePositionAbsolute(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Absolute(0),
                        y: Position::Absolute(n as usize),
                    }),
                    Cursor::Up(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Relative(0),
                        y: Position::Relative(-(n as isize)),
                    }),
                    Cursor::Down(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Relative(0),
                        y: Position::Relative(n as isize),
                    }),
                    Cursor::Right(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Relative(n as isize),
                        y: Position::Relative(0),
                    }),
                    Cursor::Left(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Relative(-(n as isize)),
                        y: Position::Relative(0),
                    }),
                    Cursor::NextLine(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Absolute(0),
                        y: Position::Relative(n as isize),
                    }),
                    Cursor::PrecedingLine(n) => surface.add_change(Change::CursorPosition {
                        x: Position::Absolute(0),
                        y: Position::Relative(-(n as isize)),
                    }),
                    Cursor::Position { line, col } => surface.add_change(Change::CursorPosition {
                        x: Position::Absolute(col.as_zero_based() as usize),
                        y: Position::Absolute(line.as_zero_based() as usize),
                    }),
                    Cursor::SaveCursor => {
                        st.positions.push(surface.cursor_position());
                        SEQ_ZERO
                    }
                    Cursor::RestoreCursor => {
                        if let Some((x, y)) = st.positions.pop() {
                            surface.add_change(Change::CursorPosition {
                                x: Position::Absolute(x),
                                y: Position::Absolute(y),
                            })
                        } else {
                            SEQ_ZERO
                        }
                    }
                    Cursor::LineTabulation(_) => SEQ_ZERO,
                    Cursor::SetTopAndBottomMargins { .. } => SEQ_ZERO,
                    Cursor::SetLeftAndRightMargins { .. } => SEQ_ZERO,
                    Cursor::CursorStyle(_) => SEQ_ZERO,
                    Cursor::ActivePositionReport { .. } => SEQ_ZERO,
                    Cursor::RequestActivePositionReport => {
                        log::debug!("RequestActivePositionReport");
                        let col = OneBased::from_zero_based(surface.cursor_position().0 as u32);
                        let line = OneBased::from_zero_based(surface.cursor_position().1 as u32);
                        let report = CSI::Cursor(Cursor::ActivePositionReport { line, col });
                        log::debug!("ActivePositionReport {report:?}");
                        write!(writer, "{report}").ok();
                        writer.flush().ok();
                        SEQ_ZERO
                    }
                },
                CSI::Device(device) => {
                    log::debug!("unsupported: CSI::Device({device:?})");
                    SEQ_ZERO
                }
                CSI::Mode(mode) => {
                    log::debug!("unsupported: CSI::Mode({mode:?})");
                    SEQ_ZERO
                }
                // termwiz clears by indexing the current row, which may not exist.
                CSI::Edit(Edit::EraseInDisplay(_) | Edit::EraseInLine(_))
                    if matches!(surface.dimensions(), (0, _) | (_, 0)) =>
                {
                    SEQ_ZERO
                }
                CSI::Edit(edit) => match edit {
                    Edit::EraseInDisplay(EraseInDisplay::EraseDisplay) => {
                        erase_display(surface, &st.attributes)
                    }
                    Edit::EraseInDisplay(EraseInDisplay::EraseToEndOfDisplay) => {
                        erase_to_end_of_display(surface, &st.attributes)
                    }
                    Edit::EraseInDisplay(EraseInDisplay::EraseToStartOfDisplay) => {
                        erase_to_start_of_display(surface, &st.attributes)
                    }
                    Edit::EraseInLine(EraseInLine::EraseLine) => {
                        erase_line(surface, &st.attributes)
                    }
                    Edit::EraseInLine(EraseInLine::EraseToEndOfLine) => {
                        erase_to_end_of_line(surface, &st.attributes)
                    }
                    Edit::EraseInLine(EraseInLine::EraseToStartOfLine) => {
                        erase_to_start_of_line(surface, &st.attributes)
                    }
                    _ => {
                        log::debug!("unsupported: CSI::Edit({edit:?})");
                        SEQ_ZERO
                    }
                },
                CSI::Window(window) => {
                    log::debug!("unsupported: CSI::Window({window:?})");
                    SEQ_ZERO
                }
                CSI::Mouse(mouse) => {
                    log::debug!("unsupported: CSI::Mouse({mouse:?})");
                    SEQ_ZERO
                }
                CSI::Keyboard(keyboard) => {
                    log::debug!("unsupported: CSI::Keyboard({keyboard:?})");
                    SEQ_ZERO
                }
                CSI::SelectCharacterPath(p, n) => {
                    log::debug!("unsupported: CSI::SelectCharacterPath({p:?}, {n:?})");
                    SEQ_ZERO
                }
                CSI::Unspecified(v) => {
                    log::debug!("unsupported: CSI::Unspecified({v:?})");
                    SEQ_ZERO
                }
            },
            Action::DeviceControl(mode) => {
                log::debug!("unsupported: DeviceControl({mode:?})");
                SEQ_ZERO
            }
            Action::OperatingSystemCommand(cmd) => match *cmd {
                OperatingSystemCommand::ChangeDynamicColors(first_color, colors) => {
                    for (idx, color) in (first_color as u8..=u8::MAX).zip(colors) {
                        let which_color: Option<DynamicColorNumber> = FromPrimitive::from_u8(idx);
                        log::debug!("ChangeDynamicColors({which_color:?}): {color:?}");
                        if let Some(which_color) = which_color {
                            // Answers a query with the current color, or returns the color to set.
                            let mut set_or_query = |current: SrgbaTuple| match color {
                                ColorOrQuery::Query => {
                                    let response = OperatingSystemCommand::ChangeDynamicColors(
                                        which_color,
                                        vec![ColorOrQuery::Color(current)],
                                    );
                                    log::debug!("Color Query response {response:?}");
                                    write!(writer, "{response}").ok();
                                    writer.flush().ok();
                                    None
                                }
                                ColorOrQuery::Color(c) => {
                                    log::debug!("{which_color:?} set to {c}", c = c.to_string());
                                    Some(c)
                                }
                            };
                            match which_color {
                                DynamicColorNumber::TextForegroundColor => {
                                    st.foreground =
                                        set_or_query(st.foreground).unwrap_or(st.foreground);
                                }
                                DynamicColorNumber::TextBackgroundColor => {
                                    st.background =
                                        set_or_query(st.background).unwrap_or(st.background);
                                }
                                DynamicColorNumber::TextCursorColor => {
                                    st.cursor = set_or_query(st.cursor.unwrap_or(st.foreground))
                                        .or(st.cursor);
                                }
                                DynamicColorNumber::HighlightForegroundColor => {
                                    st.highlight_foreground = set_or_query(
                                        st.highlight_foreground.unwrap_or(st.background),
                                    )
                                    .or(st.highlight_foreground);
                                }
                                DynamicColorNumber::HighlightBackgroundColor => {
                                    st.highlight_background = set_or_query(
                                        st.highlight_background.unwrap_or(st.foreground),
                                    )
                                    .or(st.highlight_background);
                                }
                                DynamicColorNumber::MouseForegroundColor
                                | DynamicColorNumber::MouseBackgroundColor
                                | DynamicColorNumber::TektronixForegroundColor
                                | DynamicColorNumber::TektronixBackgroundColor
                                | DynamicColorNumber::TektronixCursorColor => {
                                    log::debug!(
                                        "unsupported: ChangeDynamicColors({which_color:?})"
                                    );
                                }
                            }
                        }
                    }
                    SEQ_ZERO
                }
                OperatingSystemCommand::ResetDynamicColor(which_color) => {
                    log::debug!("ResetDynamicColor({which_color:?})");
                    match which_color {
                        DynamicColorNumber::TextCursorColor => st.cursor = None,
                        DynamicColorNumber::HighlightForegroundColor => {
                            st.highlight_foreground = None
                        }
                        DynamicColorNumber::HighlightBackgroundColor => {
                            st.highlight_background = None
                        }
                        DynamicColorNumber::TextForegroundColor
                        | DynamicColorNumber::TextBackgroundColor
                        | DynamicColorNumber::MouseForegroundColor
                        | DynamicColorNumber::MouseBackgroundColor
                        | DynamicColorNumber::TektronixForegroundColor
                        | DynamicColorNumber::TektronixBackgroundColor
                        | DynamicColorNumber::TektronixCursorColor => {
                            log::debug!("unsupported: ResetDynamicColor({which_color:?})")
                        }
                    }
                    SEQ_ZERO
                }
                _ => {
                    log::debug!("unsupported: OperatingSystemCommand({cmd:?})");
                    SEQ_ZERO
                }
            },
            Action::Esc(esc) => match esc {
                termwiz::escape::Esc::Code(termwiz::escape::EscCode::StringTerminator) => SEQ_ZERO,
                _ => {
                    log::debug!("unsupported: Esc({esc:?})");
                    SEQ_ZERO
                }
            },
            Action::XtGetTcap(cap) => {
                log::debug!("unsupported: XtGetTcap({cap:?})");
                SEQ_ZERO
            }
            Action::Sixel(sixel) => {
                log::debug!("unsupported: Sixel({sixel:?})");
                SEQ_ZERO
            }
            Action::KittyImage(image) => {
                log::debug!("unsupported: KittyImage({image:?})");
                SEQ_ZERO
            }
        }
    }
}

/// Represents the internal state of the terminal emulator.
///
/// This structure maintains critical state information for proper terminal operation:
/// - Scroll-aware wrap detection for accurate reflow behavior
/// - Scrollback buffer to preserve content that scrolls off-screen
/// - Color state for rendering
///
/// # Performance Characteristics
/// - `wrap_flags`: O(1) access, O(height) space
/// - `scrollback`: O(1) push/pop, O(scrollback_limit) space
/// - Operations are optimized for streaming terminal output
#[derive(Debug)]
struct State {
    /// Saved cursor positions (currently unused legacy field)
    positions: Vec<(usize, usize)>,
    /// Active SGR drawing attributes
    attributes: CellAttributes,
    /// Default background color for the terminal
    background: SrgbaTuple,
    /// Default foreground color for the terminal
    foreground: SrgbaTuple,
    /// Text cursor color, if set by the program; the foreground color otherwise
    cursor: Option<SrgbaTuple>,
    /// Highlight foreground color, if set by the program; the background color otherwise
    highlight_foreground: Option<SrgbaTuple>,
    /// Highlight background color, if set by the program; the foreground color otherwise
    highlight_background: Option<SrgbaTuple>,
    /// Per-row wrap flags indicating which physical rows are soft-wrapped.
    /// Index corresponds to surface row, value indicates if that row wrapped to the next.
    /// This is essential for accurate logical line reconstruction during reflow.
    wrap_flags: Vec<bool>,
    /// Scrollback buffer preserving lines that have scrolled off the visible surface.
    /// Maintains full Line objects with attributes for proper transcript reconstruction.
    /// Newest lines are at the back, oldest at the front.
    scrollback: VecDeque<Line>,
    /// Maximum number of lines to keep in scrollback before trimming oldest entries
    scrollback_limit: usize,
}

impl State {
    /// Creates a new state with the given background and foreground colors.
    fn new(background: SrgbaTuple, foreground: SrgbaTuple, height: usize) -> Self {
        Self {
            background,
            foreground,
            cursor: None,
            highlight_foreground: None,
            highlight_background: None,
            positions: Vec::new(),
            attributes: CellAttributes::default(),
            wrap_flags: vec![false; height],
            scrollback: VecDeque::new(),
            scrollback_limit: 10_000,
        }
    }

    /// Ensure the wrap ledger has the specified height, clearing new slots.
    fn ensure_height(&mut self, height: usize) {
        if self.wrap_flags.len() != height {
            self.wrap_flags.resize(height, false);
        }
    }

    /// Rotate the ledger upward by one row to mirror a screen scroll up.
    /// The new bottom row is cleared (no wrap).
    fn rotate_on_scroll(&mut self) {
        if !self.wrap_flags.is_empty() {
            self.wrap_flags.remove(0);
            self.wrap_flags.push(false);
        }
    }

    /// Push a line into scrollback and enforce the limit.
    fn push_scrollback_line(&mut self, line: Line) {
        self.scrollback.push_back(line);
        self.trim_scrollback_to_limit();
    }

    /// Ensure scrollback does not exceed the configured limit.
    fn trim_scrollback_to_limit(&mut self) {
        while self.scrollback.len() > self.scrollback_limit {
            self.scrollback.pop_front();
        }
    }
}

/// A writer that sends data to a separate thread for writing.
struct ThreadedWriter {
    sender: Sender<WriterMessage>,
}

impl ThreadedWriter {
    /// Creates a new threaded writer.
    fn new(mut writer: Box<dyn io::Write + Send>) -> Self {
        let (sender, receiver) = channel::<WriterMessage>();

        std::thread::spawn(move || {
            while let Ok(msg) = receiver.recv() {
                match msg {
                    WriterMessage::Data(buf) => {
                        if writer.write(&buf).is_err() {
                            break;
                        }
                    }
                    WriterMessage::Flush => {
                        if writer.flush().is_err() {
                            break;
                        }
                    }
                }
            }
        });

        Self { sender }
    }
}

impl io::Write for ThreadedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.sender
            .send(WriterMessage::Data(buf.to_vec()))
            .map_err(|err| io::Error::new(io::ErrorKind::BrokenPipe, err))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.sender
            .send(WriterMessage::Flush)
            .map_err(|err| io::Error::new(io::ErrorKind::BrokenPipe, err))?;
        Ok(())
    }
}

/// Messages that can be sent to the threaded writer.
enum WriterMessage {
    Data(Vec<u8>),
    Flush,
}

/// A writer that can be detached and replaced.
#[derive(Clone)]
struct DetachableWriter {
    inner: Arc<Mutex<Box<dyn io::Write + Send>>>,
}

impl DetachableWriter {
    /// Creates a new detachable writer.
    fn new(writer: Box<dyn io::Write + Send>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(writer)),
        }
    }

    /// Detaches the current writer and replaces it with a sink.
    fn detach(&self) -> Box<dyn io::Write + Send> {
        self.replace(Box::new(io::sink()))
    }

    /// Replaces the current writer with a new one.
    fn replace(&self, writer: Box<dyn io::Write + Send>) -> Box<dyn io::Write + Send> {
        let mut inner = self.inner.lock().unwrap();
        mem::replace(&mut inner, writer)
    }
}

impl io::Write for DetachableWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.lock().unwrap().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.lock().unwrap().flush()
    }
}

/// Runs output processing and stops the program if processing fails or panics,
/// so that waiting for the program does not hang.
///
/// Once the program has exited and been reaped, its process id may belong to
/// another process, so `exited` must be set as soon as the wait returns, and no
/// signal is sent after that.
fn stop_on_failure(
    mut killer: Box<dyn ChildKiller + Send + Sync>,
    exited: &AtomicBool,
    process: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let result = panic::catch_unwind(AssertUnwindSafe(process))
        .unwrap_or_else(|_| Err(anyhow!("terminal output processing panicked")));
    if let Err(err) = &result {
        log::debug!("output processing failed: {err:#}");
        if !exited.load(Ordering::SeqCst) {
            let _ = killer.kill();
        }
    }
    result
}

fn with_timeout<'scope, R, F>(
    timeout: Option<Duration>,
    mut killer: Box<dyn ChildKiller + Send + Sync>,
    s: &'scope thread::Scope<'scope, '_>,
    f: F,
) -> R
where
    F: FnOnce() -> R,
{
    if let Some(timeout) = timeout {
        let t = s.spawn(move || {
            thread::park_timeout(timeout);
            let _ = killer.kill();
        });
        let result = f();
        log::debug!("unpark timeout thread");
        t.thread().unpark();
        log::debug!("join timeout thread");
        t.join().unwrap();
        log::debug!("done");
        result
    } else {
        f()
    }
}

fn tabulate(pos: usize, n: usize) -> usize {
    pos + (TAB_STOP * n - pos % TAB_STOP)
}

fn tabulate_back(pos: usize, n: usize) -> usize {
    pos.saturating_sub(pos % TAB_STOP + TAB_STOP * (n - 1))
}

const TAB_STOP: usize = 8;

/// State tracker for logical line processing that handles the wrap detection logic.
/// This consolidates the logical line detection algorithm used by both width calculation
/// and line joining operations.
struct LogicalLineState {
    logical_line_width: Option<usize>,
    prev_wrapped: bool,
}

impl LogicalLineState {
    fn new() -> Self {
        Self {
            logical_line_width: None,
            prev_wrapped: false,
        }
    }

    fn process_line<T, F>(&mut self, line: &Line, accumulator: &mut T, processor: &mut F)
    where
        F: FnMut(&mut T, LogicalLineState),
    {
        let this_wrapped = line.last_cell_was_wrapped();
        let line_width = Terminal::trimmed_line_width(line);

        if self.prev_wrapped {
            // Continue the current logical line
            self.logical_line_width = Some(self.logical_line_width.unwrap_or(0) + line_width);
        } else {
            // Finish previous logical line and start new one
            if self.logical_line_width.is_some() {
                processor(accumulator, *self);
            }
            self.logical_line_width = Some(line_width);
        }

        self.prev_wrapped = this_wrapped;
    }

    fn finalize<T, F>(&mut self, accumulator: &mut T, processor: &mut F)
    where
        F: FnMut(&mut T, LogicalLineState),
    {
        if self.logical_line_width.is_some() {
            processor(accumulator, *self);
        }
    }
}

impl Copy for LogicalLineState {}

impl Clone for LogicalLineState {
    fn clone(&self) -> Self {
        *self
    }
}

impl Terminal {
    /// Apply a terminal action while detecting and recording automatic line wrapping.
    ///
    /// This is the core terminal processing method that:
    /// 1. Captures lines that will be scrolled out before applying scrolling actions
    /// 2. Applies the action to the surface using termwiz's built-in processing
    /// 3. Detects when automatic wrapping occurred by comparing cursor positions
    /// 4. Marks wrapped rows in the wrap ledger for accurate reflow later
    ///
    /// # Autowrap Detection Algorithm
    /// - For `Print(char)`: Uses character width to predict wrapping
    /// - For `PrintString`: Estimates total wraps from display width
    /// - For other actions: Handles scrolling effects
    ///
    /// # Performance
    /// - O(1) for simple print operations
    /// - O(N) for PrintString where N is string display width
    /// - Minimizes row mutations to avoid mid-stream corruption
    ///
    /// # Returns
    /// The sequence number from the surface after applying the action
    fn apply_action_with_autowrap(
        surface: &mut Surface,
        st: &mut State,
        writer: &mut dyn io::Write,
        action: Action,
    ) -> SequenceNo {
        // Cursor prior to applying the action
        let (x0, y0) = surface.cursor_position();

        // Capture scrolled-out rows (scrollback) before applying actions that will scroll
        {
            let (w, h) = surface.dimensions();
            match &action {
                Action::Print(ch) => {
                    if *ch != '\n'
                        && *ch != '\r'
                        && let Some(ch_width) = UnicodeWidthChar::width(*ch)
                        && ch_width > 0
                    {
                        let cap = w.saturating_sub(x0);
                        if y0 == h.saturating_sub(1) && ch_width > cap {
                            // one row will scroll out from the top
                            if let Some(cow) = surface.screen_lines().first() {
                                st.push_scrollback_line(cow.clone().into_owned());
                            }
                        }
                    }
                }
                Action::PrintString(s) => {
                    // For PrintString at bottom that would cause multiple scrolls, split it
                    // into chunks where each chunk causes at most one scroll (like Print does).
                    // This prevents scrolling out content we just wrote.
                    let disp_width = UnicodeWidthStr::width(s.as_str());
                    if disp_width > 0 {
                        let cap = w.saturating_sub(x0);
                        let total_wraps = if disp_width > cap {
                            1 + (disp_width - cap - 1) / w
                        } else {
                            0
                        };

                        // Check if this would cause multiple bottom scrolls
                        if total_wraps > 1 && y0 >= h.saturating_sub(1) {
                            // The surface wraps before the next grapheme when its
                            // cursor is past the right margin. Apply one grapheme
                            // at a time here so even an overwide emoji advances.
                            for grapheme in Graphemes::new(s) {
                                let wraps = surface.cursor_position().0 >= w;
                                if wraps && let Some(row) = surface.screen_lines().first() {
                                    st.push_scrollback_line(row.clone().into_owned());
                                }
                                let seq = surface.add_change(grapheme);
                                if wraps {
                                    st.rotate_on_scroll();
                                    if h >= 2 {
                                        let row = h - 2;
                                        st.wrap_flags[row] = true;
                                        Self::mark_row_soft_wrapped(surface, row, seq);
                                    }
                                }
                            }
                            return surface.current_seqno();
                        } else if total_wraps == 1 && y0 >= h.saturating_sub(1) {
                            // Single bottom scroll: capture top row (standard behavior)
                            if let Some(cow) = surface.screen_lines().first() {
                                st.push_scrollback_line(cow.clone().into_owned());
                            }
                        }
                    }
                }
                Action::Control(code) => {
                    if matches!(
                        code,
                        ControlCode::LineFeed | ControlCode::VerticalTab | ControlCode::FormFeed
                    ) && y0 == h.saturating_sub(1)
                        && let Some(cow) = surface.screen_lines().first()
                    {
                        st.push_scrollback_line(cow.clone().into_owned());
                    }
                }
                _ => {}
            }
        }

        // Apply the original action
        let seq = Self::apply_action(surface, st, writer, action.clone());

        // Keep the ledger height in sync with the surface.
        let (w, h) = surface.dimensions();
        st.ensure_height(h);

        // If this was printing and we crossed rows, that indicates autowraps.
        // Additionally, detect the bottom-scroll case where wrapping occurs but y doesn't change:
        // when xpos exceeded width on entry (x0 >= width) and after printing we observed x1 < x0.
        match action {
            // Width-aware single-char wrap detection to mark/rotate the wrap ledger precisely.
            Action::Print(ch) if ch != '\n' && ch != '\r' => {
                let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0); // Control chars have 0 width
                if ch_width > 0 {
                    let cap = w.saturating_sub(x0);
                    if ch_width > cap {
                        // This print will trigger a wrap
                        if y0 < h.saturating_sub(1) {
                            // Wrapped within buffer: mark current row y0
                            if let Some(flag) = st.wrap_flags.get_mut(y0) {
                                *flag = true;
                            }
                            Self::mark_row_soft_wrapped(surface, y0, seq);
                        } else {
                            // Bottom scroll wrap: rotate ledger and mark h-2
                            st.rotate_on_scroll();
                            if h >= 2 {
                                let r = h - 2;
                                if let Some(flag) = st.wrap_flags.get_mut(r) {
                                    *flag = true;
                                }
                                Self::mark_row_soft_wrapped(surface, r, seq);
                            }
                        }
                    }
                }
            }
            Action::PrintString(ref s) => {
                // Estimate wraps for this chunk using display width.
                let disp_width = UnicodeWidthStr::width(s.as_str());
                let cap = w.saturating_sub(x0);
                if disp_width > 0 {
                    let total_wraps = if disp_width > cap {
                        1 + (disp_width - cap - 1) / w
                    } else {
                        0
                    };
                    if total_wraps > 0 {
                        let rows_available = h.saturating_sub(1).saturating_sub(y0);
                        let wraps_before_bottom = total_wraps.min(rows_available);
                        let bottom_wraps = total_wraps.saturating_sub(wraps_before_bottom);
                        // First, mark wraps within the buffer before hitting bottom.
                        for r in y0..(y0 + wraps_before_bottom) {
                            if let Some(flag) = st.wrap_flags.get_mut(r) {
                                *flag = true;
                            }
                            Self::mark_row_soft_wrapped(surface, r, seq);
                        }
                        // Then, handle bottom scroll wraps by rotating the ledger and marking h-2.
                        for _ in 0..bottom_wraps {
                            st.rotate_on_scroll();
                            if h >= 2 {
                                let r = h - 2;
                                if let Some(flag) = st.wrap_flags.get_mut(r) {
                                    *flag = true;
                                }
                                Self::mark_row_soft_wrapped(surface, r, seq);
                            }
                        }
                    }
                }
            }
            // For LF/VT/FF at bottom: a scroll up occurs and y may remain unchanged.
            Action::Control(code)
                if matches!(
                    code,
                    ControlCode::LineFeed | ControlCode::VerticalTab | ControlCode::FormFeed
                ) && y0 == h.saturating_sub(1) =>
            {
                st.rotate_on_scroll();
            }
            _ => {}
        }

        seq
    }

    /// Mark a specific row as soft-wrapped by setting the wrapped bit on its last cell.
    /// Writes the updated line back to the surface via a minimal diff.
    fn mark_row_soft_wrapped(surface: &mut Surface, row: usize, _seq: SequenceNo) {
        let (w, h) = surface.dimensions();
        if row >= h || w == 0 {
            return;
        }

        // In-place: mark the wrapped flag on the last visible cell in the row.
        // First compute the last visible cell index without holding a mutable borrow.
        let idx = surface
            .screen_lines()
            .get(row)
            .and_then(|line| line.visible_cells().last().map(|c| c.cell_index()))
            .unwrap_or(w.saturating_sub(1)); // Empty line wraps at last column

        // Now take a mutable borrow and flip the bit in place.
        let mut rows = surface.screen_cells();
        let cells = &mut rows[row];

        cells[idx].attrs_mut().set_wrapped(true);
    }
}

/// Restores the active SGR drawing attributes and returns the latest sequence.
fn restore_attributes(surface: &mut Surface, attributes: &CellAttributes) -> SequenceNo {
    surface.add_change(Change::AllAttributes(attributes.clone()));
    surface.current_seqno()
}

/// Returns the cursor position with pending wrap normalized to the last column.
fn normalized_cursor(surface: &Surface) -> (usize, usize) {
    let (x, y) = surface.cursor_position();
    let (width, _) = surface.dimensions();
    (x.min(width.saturating_sub(1)), y)
}

fn move_cursor(surface: &mut Surface, x: usize, y: usize) {
    if surface.cursor_position() != (x, y) {
        surface.add_change(Change::CursorPosition {
            x: Position::Absolute(x),
            y: Position::Absolute(y),
        });
    }
}

/// Erases the whole display without moving the cursor.
fn erase_display(surface: &mut Surface, attributes: &CellAttributes) -> SequenceNo {
    let (x, y) = normalized_cursor(surface);
    surface.add_change(Change::ClearScreen(attributes.background()));
    move_cursor(surface, x, y);
    restore_attributes(surface, attributes)
}

/// Erases from the cursor to the end of the display.
fn erase_to_end_of_display(surface: &mut Surface, attributes: &CellAttributes) -> SequenceNo {
    let (x, y) = normalized_cursor(surface);
    move_cursor(surface, x, y);
    surface.add_change(Change::ClearToEndOfScreen(attributes.background()));
    restore_attributes(surface, attributes)
}

/// Erases the whole current line without moving the cursor.
fn erase_line(surface: &mut Surface, attributes: &CellAttributes) -> SequenceNo {
    let (x, y) = normalized_cursor(surface);
    move_cursor(surface, 0, y);
    surface.add_change(Change::ClearToEndOfLine(attributes.background()));
    move_cursor(surface, x, y);
    restore_attributes(surface, attributes)
}

/// Erases from the cursor to the end of the current line.
fn erase_to_end_of_line(surface: &mut Surface, attributes: &CellAttributes) -> SequenceNo {
    let (x, y) = normalized_cursor(surface);
    move_cursor(surface, x, y);
    surface.add_change(Change::ClearToEndOfLine(attributes.background()));
    restore_attributes(surface, attributes)
}

/// Erases from the start of the current line through the cursor.
///
/// Paint only the prefix. A full-row clear would also recolor implicit
/// trailing blanks that termwiz has trimmed from the stored line.
fn erase_to_start_of_line(surface: &mut Surface, attributes: &CellAttributes) -> SequenceNo {
    let (x, y) = normalized_cursor(surface);
    let mut blank = CellAttributes::default();
    blank.set_background(attributes.background());
    move_cursor(surface, 0, y);
    surface.add_change(Change::AllAttributes(blank));
    surface.add_change(Change::Text(" ".repeat(x + 1)));
    move_cursor(surface, x, y);
    restore_attributes(surface, attributes)
}

/// Erases from the start of the display through the cursor.
fn erase_to_start_of_display(surface: &mut Surface, attributes: &CellAttributes) -> SequenceNo {
    let (x, y) = normalized_cursor(surface);
    for row in 0..y {
        move_cursor(surface, 0, row);
        surface.add_change(Change::ClearToEndOfLine(attributes.background()));
    }
    move_cursor(surface, x, y);
    erase_to_start_of_line(surface, attributes)
}

#[cfg(test)]
mod tests;
