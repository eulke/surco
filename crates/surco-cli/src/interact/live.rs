//! Inline non-alt-screen live region for progress and status updates.

use std::io;

use surco_core::components::Noted;
use surco_core::{Doc, Line};

use super::emit_noted;
use super::host::PromptHost;
use super::paint_line;
use super::place::Place;
use crate::paint::{BELL, TITLE_RESTORED, title_saved};
use crate::{Placed, Terminal};

/// Synchronized inline live region built on [`Place`] and [`PromptHost`].
///
/// Updates overwrite only the live region rows without touching the alternate
/// screen, and [`LiveRegion::write_above`] / [`LiveRegion::suspend`] cleanly
/// erase and restore the region around scrollback writes or interactive prompts.
#[derive(Debug, Default)]
pub struct LiveRegion {
    place: Place,
    last_lines: Option<Vec<Line>>,
    active: bool,
    suspended: bool,
    title_set: bool,
    bell_on_finish: bool,
}

impl LiveRegion {
    /// Creates an inactive inline [`LiveRegion`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Rings the terminal bell (`BEL`) when [`LiveRegion::finish`] completes.
    #[must_use]
    pub const fn bell_on_finish(mut self, bell: bool) -> Self {
        self.bell_on_finish = bell;
        self
    }

    /// Sets the terminal window title while this live region is active,
    /// saving the prior title so [`LiveRegion::finish`] restores it.
    pub fn set_title<H: PromptHost + ?Sized>(
        &mut self,
        host: &mut H,
        title: &str,
    ) -> io::Result<()> {
        if !host.is_attended() {
            return Ok(());
        }
        let seq = title_saved(title);
        host.write_bytes(seq.as_bytes())?;
        host.flush()?;
        self.title_set = true;
        Ok(())
    }

    /// Returns `true` when the live region has an active frame.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// Returns `true` when currently suspended.
    #[must_use]
    pub const fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// Renders `doc` and redraws the inline live region in place.
    ///
    /// On unattended hosts (`!host.is_attended()`), caches `doc` without
    /// writing cursor-movement escapes.
    pub fn update<H: PromptHost + ?Sized>(&mut self, host: &mut H, doc: &Doc) -> io::Result<()> {
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        let mut terminal = Terminal::on(look);
        if let Some(theme) = host.theme().cloned() {
            terminal = terminal.with_theme(theme);
        }
        let lines = terminal.lines(doc);
        self.update_lines(host, &lines)
    }

    /// Redraws pre-rendered `lines` into the inline live region.
    pub fn update_lines<H: PromptHost + ?Sized>(
        &mut self,
        host: &mut H,
        lines: &[Line],
    ) -> io::Result<()> {
        self.last_lines = Some(lines.to_vec());
        self.active = true;
        if self.suspended || !host.is_attended() {
            return Ok(());
        }
        self.draw_cached(host)
    }

    /// Emits `lines` to scrollback above the live region, temporarily erasing
    /// the live region and redrawing it afterwards.
    pub fn write_above<H: PromptHost + ?Sized>(
        &mut self,
        host: &mut H,
        lines: &[Line],
    ) -> io::Result<()> {
        if host.is_attended() && self.place.is_drawn() {
            self.place.erase(host)?;
        }
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        let theme = host.theme().cloned();
        for line in lines {
            let rendered = paint_line(line, &look, theme.as_ref());
            host.emit_line(&rendered)?;
        }
        if self.active && !self.suspended && host.is_attended() {
            self.draw_cached(host)?;
        }
        Ok(())
    }

    /// Suspends the live region (erasing it and restoring the cursor) so an
    /// interactive prompt can safely occupy the terminal.
    pub fn suspend<H: PromptHost + ?Sized>(&mut self, host: &mut H) -> io::Result<()> {
        if self.suspended {
            return Ok(());
        }
        self.suspended = true;
        if host.is_attended() {
            self.place.erase(host)?;
            let cursor = host.cursor_escape(true);
            if !cursor.is_empty() {
                host.write_bytes(cursor.as_bytes())?;
                host.flush()?;
            }
        }
        Ok(())
    }

    /// Resumes a suspended live region and redraws its last frame if active.
    pub fn resume<H: PromptHost + ?Sized>(&mut self, host: &mut H) -> io::Result<()> {
        if !self.suspended {
            return Ok(());
        }
        self.suspended = false;
        if self.active && host.is_attended() {
            self.draw_cached(host)?;
        }
        Ok(())
    }

    /// Erases the live region, restores cursor visibility and window title,
    /// optionally rings the bell, and emits an optional [`Noted`] summary line.
    pub fn finish<H: PromptHost + ?Sized>(
        &mut self,
        host: &mut H,
        summary: Option<&Noted>,
    ) -> io::Result<()> {
        if host.is_attended() {
            self.place.erase(host)?;
            let mut tail = String::from(host.cursor_escape(true));
            if self.title_set {
                tail.push_str(TITLE_RESTORED);
                self.title_set = false;
            }
            if self.bell_on_finish {
                tail.push_str(BELL);
            }
            if !tail.is_empty() {
                host.write_bytes(tail.as_bytes())?;
                host.flush()?;
            }
        }
        self.active = false;
        self.suspended = false;
        self.last_lines = None;

        if let Some(noted) = summary {
            let (columns, _) = host.size()?;
            let look = host.look(columns);
            emit_noted(host, noted, &look)?;
        }
        Ok(())
    }

    fn draw_cached<H: PromptHost + ?Sized>(&mut self, host: &mut H) -> io::Result<()> {
        let Some(lines) = self.last_lines.as_ref() else {
            return Ok(());
        };
        let (columns, rows) = host.size()?;
        let look = host.look(columns);
        let max_rows = rows.saturating_sub(1);
        let mut clipped = lines.clone();
        if clipped.len() > max_rows {
            clipped.truncate(max_rows);
        }
        let placed = Placed {
            lines: clipped,
            cursor: None,
            laid: None,
        };
        self.place.draw(host, &placed, &look)
    }
}
