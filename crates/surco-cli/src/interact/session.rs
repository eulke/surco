//! Synchronous inline event loop driving any [`Answerable`] prompt on a
//! [`PromptHost`].

use std::io;
use std::time::Duration;

use surco_core::{Answerable, Press, Stroke};

use super::host::{HostEvent, PromptHost, TerminalGuard};
use super::keys::pasted_strokes;
use super::place::Place;
use super::{Answered, NoAnswer};
use crate::Terminal;

const POLL_TICK: Duration = Duration::from_millis(100);

enum Ended<T> {
    Answer(T),
    Decline,
    Interrupt,
}

/// Runs `prompt` synchronously on `host` inside an inline redraw loop until
/// answered, declined, or interrupted.
///
/// Always erases the inline prompt region before leaving raw mode so output
/// emitted afterwards starts cleanly where the prompt stood.
pub fn hold<H: PromptHost + ?Sized, P: Answerable>(
    host: &mut H,
    prompt: &mut P,
) -> Answered<P::Answer> {
    if !host.is_attended() {
        return Err(NoAnswer::Unreadable(io::Error::new(
            io::ErrorKind::NotConnected,
            "not an interactive terminal",
        )));
    }

    host.discard_pending()?;
    let mut guard = TerminalGuard::raw(host)?;
    let mut place = Place::default();
    let ended = hold_until_it_ends(guard.host_mut(), prompt, &mut place);
    let erased = place.erase(guard.host_mut());
    drop(guard);
    erased?;

    match ended? {
        Ended::Answer(value) => Ok(value),
        Ended::Decline => Err(NoAnswer::Declined),
        Ended::Interrupt => Err(NoAnswer::Interrupted),
    }
}

fn hold_until_it_ends<H: PromptHost + ?Sized, P: Answerable>(
    host: &mut H,
    prompt: &mut P,
    place: &mut Place,
) -> Answered<Ended<P::Answer>> {
    redraw(host, prompt, place)?;

    loop {
        if host.should_stop() {
            return Ok(Ended::Interrupt);
        }
        match host.poll_event(POLL_TICK)? {
            None => {
                if host.should_stop() {
                    return Ok(Ended::Interrupt);
                }
                if host.size()? != place.size() {
                    redraw(host, prompt, place)?;
                }
            }
            Some(HostEvent::Resize { .. }) => {
                redraw(host, prompt, place)?;
            }
            Some(HostEvent::Paste(text)) => {
                if !prompt.typing() {
                    continue;
                }
                let mut changed = false;
                for stroke in pasted_strokes(&text, true) {
                    changed = true;
                    match prompt.press(stroke) {
                        Press::Stay | Press::Moved => {}
                        Press::Answer(value) => return Ok(Ended::Answer(value)),
                        Press::Decline => return Ok(Ended::Decline),
                        Press::Interrupt => return Ok(Ended::Interrupt),
                    }
                }
                if changed {
                    redraw(host, prompt, place)?;
                }
            }
            Some(HostEvent::Stroke(stroke)) => {
                if stroke == Stroke::Ignored {
                    continue;
                }
                match prompt.press(stroke) {
                    Press::Stay | Press::Moved => redraw(host, prompt, place)?,
                    Press::Answer(value) => return Ok(Ended::Answer(value)),
                    Press::Decline => return Ok(Ended::Decline),
                    Press::Interrupt => return Ok(Ended::Interrupt),
                }
            }
        }
    }
}

fn redraw<H: PromptHost + ?Sized, P: Answerable>(
    host: &mut H,
    prompt: &mut P,
    place: &mut Place,
) -> io::Result<()> {
    let (columns, rows) = host.size()?;
    let look = host.look(columns);
    let block = prompt.block(&look);
    let mut terminal = Terminal::on(look);
    if let Some(theme) = host.theme().cloned() {
        terminal = terminal.with_theme(theme);
    }
    let placed = terminal.held(&block, columns, rows);
    if let Some(laid) = placed.laid {
        prompt.laid(laid);
    }
    place.draw(host, &placed, &look)
}
