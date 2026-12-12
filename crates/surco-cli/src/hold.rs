//! Inline interactive prompt holder over [`Asks`] and [`surco_tty`].

use std::fmt;
use std::io::{self, Write, stdout};

use surco_core::{Asked, Asks, Cells, Glyphs, Letters, Motion, Press, Width, find_caret};
use surco_tokens::Theme;
use surco_tty::{Event, InlineRegion, Paint, Reader, line_with_theme, terminal_size};

use crate::env::TerminalEnv;
use crate::policy::ColorWhen;

/// Why an inline prompt ended without returning an answer.
#[derive(Debug)]
pub enum NoAnswer {
    /// The user pressed Escape / declined.
    Declined,
    /// The user pressed Ctrl-C.
    Interrupted,
    /// Terminal input is not interactive or closed before answering.
    Closed,
    /// Underlying terminal I/O failure.
    Io(io::Error),
}

impl fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Declined => write!(f, "prompt declined"),
            Self::Interrupted => write!(f, "prompt interrupted"),
            Self::Closed => write!(f, "terminal is not interactive or closed"),
            Self::Io(err) => write!(f, "terminal I/O error: {err}"),
        }
    }
}

impl std::error::Error for NoAnswer {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for NoAnswer {
    fn from(err: io::Error) -> Self {
        if err.kind() == io::ErrorKind::NotConnected {
            Self::Closed
        } else {
            Self::Io(err)
        }
    }
}

/// Holds any [`Asks`] prompt in place under the terminal cursor until it
/// produces an answer, is declined, or is interrupted.
pub fn hold<P: Asks>(
    prompt: &mut P,
    env: &TerminalEnv,
    when: ColorWhen,
) -> Result<P::Answer, NoAnswer> {
    let paint = env.paint(true, when);
    let theme = Theme::for_ground(paint.ground());
    hold_with_theme(prompt, env, paint, &theme)
}

/// Holds any [`Asks`] prompt in place with an explicit [`Paint`] and [`Theme`].
pub fn hold_with_theme<P: Asks>(
    prompt: &mut P,
    env: &TerminalEnv,
    paint: Paint,
    theme: &Theme,
) -> Result<P::Answer, NoAnswer> {
    let mut region = InlineRegion::interactive()?;
    let (reader, rx) = Reader::spawn()?;
    let mut columns = terminal_size().map(|(c, _)| usize::from(c)).unwrap_or(80);
    let mut out = stdout();

    draw_prompt(prompt, env, columns, paint, theme, &mut region, &mut out)?;

    let outcome = loop {
        match rx.recv() {
            Ok(Event::Stroke(stroke)) => match prompt.take(Asked::Key(stroke)) {
                Press::Answer(answer) => break Ok(answer),
                Press::Decline => break Err(NoAnswer::Declined),
                Press::Interrupt => break Err(NoAnswer::Interrupted),
                Press::Stay | Press::Moved => {
                    draw_prompt(prompt, env, columns, paint, theme, &mut region, &mut out)?;
                }
            },
            Ok(Event::Paste(text)) => match prompt.take(Asked::Paste(text)) {
                Press::Answer(answer) => break Ok(answer),
                Press::Decline => break Err(NoAnswer::Declined),
                Press::Interrupt => break Err(NoAnswer::Interrupted),
                Press::Stay | Press::Moved => {
                    draw_prompt(prompt, env, columns, paint, theme, &mut region, &mut out)?;
                }
            },
            Ok(Event::Resize { columns: c, .. }) => {
                columns = usize::from(c);
                draw_prompt(prompt, env, columns, paint, theme, &mut region, &mut out)?;
            }
            Ok(Event::Suspend) => {
                region.suspend(&mut out)?;
                columns = terminal_size()
                    .map(|(c, _)| usize::from(c))
                    .unwrap_or(columns);
                draw_prompt(prompt, env, columns, paint, theme, &mut region, &mut out)?;
            }
            Ok(Event::Closed) | Err(_) => break Err(NoAnswer::Closed),
        }
    };

    let _ = region.clear(&mut out);
    reader.shutdown();
    drop(region);
    outcome
}

/// Drives any [`Asks`] prompt headlessly over a scripted stream of [`Event`]s,
/// capturing every rendered frame (used by tests and deterministic drivers).
pub fn hold_scripted<P: Asks>(
    prompt: &mut P,
    events: impl IntoIterator<Item = Event>,
    glyphs: Glyphs,
    mut columns: usize,
    paint: Paint,
    theme: &Theme,
) -> (Result<P::Answer, NoAnswer>, Vec<Vec<String>>) {
    let mut frames = Vec::new();
    frames.push(render_prompt_lines(prompt, glyphs, columns, paint, theme).0);

    let mut result = Err(NoAnswer::Closed);
    for event in events {
        match event {
            Event::Stroke(stroke) => match prompt.take(Asked::Key(stroke)) {
                Press::Answer(ans) => {
                    result = Ok(ans);
                    break;
                }
                Press::Decline => {
                    result = Err(NoAnswer::Declined);
                    break;
                }
                Press::Interrupt => {
                    result = Err(NoAnswer::Interrupted);
                    break;
                }
                Press::Stay | Press::Moved => {
                    frames.push(render_prompt_lines(prompt, glyphs, columns, paint, theme).0);
                }
            },
            Event::Paste(text) => match prompt.take(Asked::Paste(text)) {
                Press::Answer(ans) => {
                    result = Ok(ans);
                    break;
                }
                Press::Decline => {
                    result = Err(NoAnswer::Declined);
                    break;
                }
                Press::Interrupt => {
                    result = Err(NoAnswer::Interrupted);
                    break;
                }
                Press::Stay | Press::Moved => {
                    frames.push(render_prompt_lines(prompt, glyphs, columns, paint, theme).0);
                }
            },
            Event::Resize { columns: c, .. } => {
                columns = usize::from(c);
                frames.push(render_prompt_lines(prompt, glyphs, columns, paint, theme).0);
            }
            Event::Suspend => {
                frames.push(render_prompt_lines(prompt, glyphs, columns, paint, theme).0);
            }
            Event::Closed => {
                result = Err(NoAnswer::Closed);
                break;
            }
        }
    }
    (result, frames)
}

fn draw_prompt<P: Asks>(
    prompt: &P,
    env: &TerminalEnv,
    columns: usize,
    paint: Paint,
    theme: &Theme,
    region: &mut InlineRegion,
    out: &mut impl Write,
) -> io::Result<()> {
    let (lines, cursor) = render_prompt_lines(prompt, env.glyphs(), columns, paint, theme);
    region.draw(out, &lines, cursor)
}

fn render_prompt_lines<P: Asks>(
    prompt: &P,
    glyphs: Glyphs,
    columns: usize,
    paint: Paint,
    theme: &Theme,
) -> (Vec<String>, Option<(usize, usize)>) {
    let cells = Cells {
        glyphs,
        width: Width::exact(columns.max(1)),
        motion: Motion::Still,
        letters: match glyphs {
            Glyphs::Ascii => Letters::Ascii,
            Glyphs::Unicode => Letters::AsWritten,
        },
    };
    let doc = prompt.doc();
    let lines = doc.cells(&cells);
    let cursor = find_caret(&lines);
    let painted = lines
        .iter()
        .map(|l| line_with_theme(theme, paint, l))
        .collect();
    (painted, cursor)
}
