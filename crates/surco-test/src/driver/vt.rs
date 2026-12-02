//! In-memory VT100 terminal emulation, snapshots, and synchronized-frame
//! replay helpers for [`TestDriver`](super::TestDriver).

use std::fmt;
use std::io;
use std::num::NonZeroU16;

use surco_cli::paint::{SYNC_BEGIN, SYNC_END};
use surco_core::width::cell_width;

/// Errors returned by [`TestDriver`](super::TestDriver) operations and checks.
#[derive(Debug)]
pub enum DriverError {
    /// Underlying I/O error from a terminal backend or headless runner.
    Io(io::Error),
    /// Invalid terminal dimensions (`cols` or `rows` was zero or out of range).
    InvalidSize { cols: u16, rows: u16 },
    /// Attempted to drive a prompt or TUI driver after it already terminated.
    AlreadyFinished,
    /// Layout, content, or ASCII invariant check failed.
    Assertion(String),
    /// Inline prompt terminated with decline, interrupt, or host error.
    #[cfg(feature = "interact")]
    Prompt(surco_cli::interact::NoAnswer),
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "driver I/O error: {err}"),
            Self::InvalidSize { cols, rows } => {
                write!(f, "invalid terminal dimensions: {cols}x{rows}")
            }
            Self::AlreadyFinished => f.write_str("driver session has already finished"),
            Self::Assertion(msg) => f.write_str(msg),
            #[cfg(feature = "interact")]
            Self::Prompt(err) => write!(f, "prompt ended without an answer: {err}"),
        }
    }
}

impl std::error::Error for DriverError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            #[cfg(feature = "interact")]
            Self::Prompt(err) => Some(err),
            Self::InvalidSize { .. } | Self::AlreadyFinished | Self::Assertion(_) => None,
        }
    }
}

impl From<io::Error> for DriverError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

#[cfg(feature = "interact")]
impl From<surco_cli::interact::NoAnswer> for DriverError {
    fn from(err: surco_cli::interact::NoAnswer) -> Self {
        Self::Prompt(err)
    }
}

/// Snapshot of a parsed VT100 terminal screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VtScreen {
    /// Viewport width in columns.
    pub cols: u16,
    /// Viewport height in rows.
    pub rows_count: u16,
    /// Right-trimmed text of each visible row (`0..rows_count`).
    pub rows: Vec<String>,
    /// Full terminal text contents returned by `vt100::Screen::contents`.
    pub contents: String,
    /// Zero-based `(row, col)` cursor position.
    pub cursor: (u16, u16),
    /// Whether the terminal cursor is currently hidden (`DECRST 25`).
    pub cursor_hidden: bool,
    /// Whether the terminal is currently on the alternate screen (`DECSET 1049`).
    pub alternate_screen: bool,
    /// Whether bracketed paste mode is currently enabled (`DECSET 2004`).
    pub bracketed_paste: bool,
    /// Whether mouse reporting is currently active.
    pub mouse_captured: bool,
}

impl VtScreen {
    /// Builds a [`VtScreen`] snapshot from a `vt100::Screen`.
    #[must_use]
    pub fn from_raw(screen: &vt100::Screen) -> Self {
        let (rows_count, cols) = screen.size();
        let rows: Vec<String> = screen
            .rows(0, cols.get())
            .map(|row| row.trim_end().to_string())
            .collect();
        Self {
            cols: cols.get(),
            rows_count: rows_count.get(),
            rows,
            contents: screen.contents(),
            cursor: screen.cursor_position(),
            cursor_hidden: screen.hide_cursor(),
            alternate_screen: screen.alternate_screen(),
            bracketed_paste: screen.bracketed_paste(),
            mouse_captured: screen.mouse_protocol_mode() != vt100::MouseProtocolMode::None,
        }
    }

    /// Returns `true` if `needle` appears anywhere in the visible screen text.
    #[must_use]
    pub fn holds(&self, needle: &str) -> bool {
        self.contents.contains(needle) || self.rows.join("\n").contains(needle)
    }

    /// Counts non-overlapping occurrences of `needle` across visible rows.
    #[must_use]
    pub fn count(&self, needle: &str) -> usize {
        if needle.is_empty() {
            return 0;
        }
        self.rows
            .iter()
            .map(|row| row.matches(needle).count())
            .sum()
    }

    /// Returns the right-trimmed text of 0-based row `y`, if within bounds.
    #[must_use]
    pub fn row(&self, y: u16) -> Option<&str> {
        self.rows.get(usize::from(y)).map(String::as_str)
    }

    /// Returns `true` when every visible character across all rows is ASCII.
    #[must_use]
    pub fn is_ascii(&self) -> bool {
        self.rows.iter().all(|row| row.is_ascii())
    }

    /// Returns the maximum display width across all right-trimmed rows.
    #[must_use]
    pub fn max_row_width(&self) -> usize {
        self.rows
            .iter()
            .map(|row| cell_width(row))
            .max()
            .unwrap_or(0)
    }
}

/// Stateful in-memory VT100 terminal emulator wrapping `vt100::Parser`.
pub struct VtTerminal {
    parser: vt100::Parser,
    cols: u16,
    rows: u16,
}

impl fmt::Debug for VtTerminal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VtTerminal")
            .field("cols", &self.cols)
            .field("rows", &self.rows)
            .field("cursor", &self.parser.screen().cursor_position())
            .field("alternate_screen", &self.parser.screen().alternate_screen())
            .finish()
    }
}

impl VtTerminal {
    /// Creates a new VT100 terminal emulator of size `cols x rows`.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`.
    pub fn new(cols: u16, rows: u16) -> Result<Self, DriverError> {
        let nz_cols = NonZeroU16::new(cols).ok_or(DriverError::InvalidSize { cols, rows })?;
        let nz_rows = NonZeroU16::new(rows).ok_or(DriverError::InvalidSize { cols, rows })?;
        Ok(Self {
            parser: vt100::Parser::new(nz_rows, nz_cols, 0),
            cols,
            rows,
        })
    }

    /// Feeds raw terminal bytes into the VT100 parser.
    pub fn process(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
    }

    /// Resizes the VT100 terminal grid to `cols x rows`.
    ///
    /// Note that `vt100` `0.18` truncates or pads existing rows rather than
    /// reflowing previously wrapped lines. Full-screen `surco-tui` frames
    /// overwrite every cell cleanly after a resize, whereas inline
    /// `surco-cli::interact` tests shrinking across wrapped lines should inspect
    /// per-frame snapshots via [`replay_frames`] or `current_frame_screen`.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`.
    pub fn set_size(&mut self, cols: u16, rows: u16) -> Result<(), DriverError> {
        let nz_cols = NonZeroU16::new(cols).ok_or(DriverError::InvalidSize { cols, rows })?;
        let nz_rows = NonZeroU16::new(rows).ok_or(DriverError::InvalidSize { cols, rows })?;
        self.parser.set_size(nz_rows, nz_cols);
        self.cols = cols;
        self.rows = rows;
        Ok(())
    }

    /// Resets the VT100 terminal to a fresh blank grid of the same dimensions.
    pub fn reset(&mut self) {
        if let (Some(nz_rows), Some(nz_cols)) =
            (NonZeroU16::new(self.rows), NonZeroU16::new(self.cols))
        {
            self.parser = vt100::Parser::new(nz_rows, nz_cols, 0);
        }
    }

    /// Returns the current `(cols, rows)` dimensions.
    #[must_use]
    pub const fn size(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }

    /// Captures a [`VtScreen`] snapshot of the current terminal state.
    #[must_use]
    pub fn snapshot(&self) -> VtScreen {
        VtScreen::from_raw(self.parser.screen())
    }

    /// Returns the underlying `vt100::Screen` for low-level cell inspection.
    #[must_use]
    pub fn raw_screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// Returns the cell at zero-based `(row, col)`, if within bounds.
    #[must_use]
    pub fn cell(&self, row: u16, col: u16) -> Option<&vt100::Cell> {
        self.parser.screen().cell(row, col)
    }
}

/// Extracts synchronized frame payloads delimited by `SYNC_BEGIN` (`\x1b[?2026h`)
/// and `SYNC_END` (`\x1b[?2026l`).
#[must_use]
pub fn split_sync_frames(bytes: &[u8]) -> Vec<&[u8]> {
    let begin = SYNC_BEGIN.as_bytes();
    let end = SYNC_END.as_bytes();
    let mut frames = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel_start) = find_subslice(&bytes[cursor..], begin) {
        let body_start = cursor + rel_start + begin.len();
        let Some(rel_end) = find_subslice(&bytes[body_start..], end) else {
            break;
        };
        let body_end = body_start + rel_end;
        frames.push(&bytes[body_start..body_end]);
        cursor = body_end + end.len();
    }
    frames
}

/// Replays `bytes` through a fresh `(cols, rows)` [`VtTerminal`], capturing a
/// [`VtScreen`] snapshot at each `SYNC_END` boundary (or a single snapshot of
/// all bytes when no synchronized frame markers appear).
///
/// # Errors
/// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`.
pub fn replay_frames(cols: u16, rows: u16, bytes: &[u8]) -> Result<Vec<VtScreen>, DriverError> {
    let mut vt = VtTerminal::new(cols, rows)?;
    let begin = SYNC_BEGIN.as_bytes();
    let end = SYNC_END.as_bytes();
    let mut snapshots = Vec::new();
    let mut processed_to = 0usize;
    let mut scan = 0usize;

    while let Some(rel_start) = find_subslice(&bytes[scan..], begin) {
        let body_start = scan + rel_start + begin.len();
        let Some(rel_end) = find_subslice(&bytes[body_start..], end) else {
            break;
        };
        let frame_end = body_start + rel_end + end.len();
        vt.process(&bytes[processed_to..frame_end]);
        snapshots.push(vt.snapshot());
        processed_to = frame_end;
        scan = frame_end;
    }

    if snapshots.is_empty() && !bytes.is_empty() {
        vt.process(bytes);
        snapshots.push(vt.snapshot());
    }

    Ok(snapshots)
}

pub(crate) fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vt_terminal_rejects_zero_dimensions_without_panicking() {
        assert!(matches!(
            VtTerminal::new(0, 24),
            Err(DriverError::InvalidSize { cols: 0, rows: 24 })
        ));
        assert!(matches!(
            VtTerminal::new(80, 0),
            Err(DriverError::InvalidSize { cols: 80, rows: 0 })
        ));
    }

    #[test]
    fn split_and_replay_sync_frames_capture_every_frame() {
        let stream = format!(
            "{SYNC_BEGIN}first frame{SYNC_END}\x1b[2J\x1b[H{SYNC_BEGIN}second frame{SYNC_END}"
        );
        let parts = split_sync_frames(stream.as_bytes());
        assert_eq!(
            parts,
            vec![b"first frame".as_slice(), b"second frame".as_slice()]
        );

        let Ok(frames) = replay_frames(40, 10, stream.as_bytes()) else {
            panic!("replay_frames should succeed");
        };
        assert_eq!(frames.len(), 2);
        assert!(frames[0].holds("first frame"));
        assert!(!frames[0].holds("second frame"));
        assert!(frames[1].holds("second frame"));
    }
}
