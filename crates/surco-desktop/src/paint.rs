//! Color, token, keyboard, and UTF-16 helpers for the GPUI desktop host.

use gpui::{Hsla, Keystroke, Rgba};
use surco_core::prompt::{Key, Mods, Stroke};
use surco_tokens::{Fill, Rgb, Space, Syntax, Theme, Tone, TypeRole};

/// Base spacing unit in logical pixels (1 unit = 4px).
pub const SPACE_UNIT_PX: f32 = 4.0;
/// Base body font size in logical pixels.
pub const BODY_PX: f32 = 14.0;

/// Converts a Surco [`Rgb`] token to GPUI [`Hsla`].
#[must_use]
pub fn hsla(Rgb(r, g, b): Rgb) -> Hsla {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }
    .into()
}

/// Resolves a [`Tone`] foreground [`Rgb`] color in `theme`.
#[must_use]
pub const fn tone_rgb(theme: &Theme, tone: Tone) -> Rgb {
    match tone {
        Tone::Plain | Tone::Command => theme.page.ink,
        Tone::Strong => theme.tones.strong,
        Tone::Muted => theme.tones.muted,
        Tone::Faint => theme.tones.faint,
        Tone::Done => theme.tones.done,
        Tone::Failed => theme.tones.failed,
        Tone::Running => theme.tones.running,
        Tone::NeedsYou => theme.tones.needs_you,
        Tone::Caution => theme.tones.caution,
        Tone::Added => theme.tones.added,
        Tone::Removed => theme.tones.removed,
        Tone::Code(syntax) => match syntax {
            Syntax::Keyword => theme.syntax.keyword,
            Syntax::Type => theme.syntax.ty,
            Syntax::Function => theme.syntax.function,
            Syntax::Text => theme.syntax.text,
            Syntax::Number => theme.syntax.number,
            Syntax::Comment => theme.syntax.comment,
            Syntax::Attribute => theme.syntax.attribute,
            Syntax::Macro => theme.syntax.macro_name,
        },
    }
}

/// Resolves a [`Tone`] foreground color in `theme`.
#[must_use]
pub fn tone_color(theme: &Theme, tone: Tone) -> Hsla {
    hsla(tone_rgb(theme, tone))
}

/// Resolves an optional [`Fill`] background color in `theme`.
#[must_use]
pub fn fill_color(theme: &Theme, fill: Fill) -> Option<Hsla> {
    theme.fill_rgb(fill).map(hsla)
}

/// Resolves a unitless [`Space`] token into logical pixels.
#[must_use]
pub fn space_px(theme: &Theme, space: Space) -> f32 {
    let units = match space {
        Space::None => 0,
        Space::Xs => theme.spacing.xs,
        Space::Sm => theme.spacing.sm,
        Space::Md => theme.spacing.md,
        Space::Lg => theme.spacing.lg,
        Space::Xl => theme.spacing.xl,
        Space::Xxl => theme.spacing.xxl,
    };
    f32::from(units) * SPACE_UNIT_PX
}

/// Resolves a [`TypeRole`] into logical font pixels.
#[must_use]
pub fn role_px(theme: &Theme, role: TypeRole) -> f32 {
    let milli = match role {
        TypeRole::Title1 => theme.typography.title1.ratio_milli,
        TypeRole::Title2 => theme.typography.title2.ratio_milli,
        TypeRole::Title3 => theme.typography.title3.ratio_milli,
        TypeRole::Body => theme.typography.body.ratio_milli,
        TypeRole::Label => theme.typography.label.ratio_milli,
        TypeRole::Caption => theme.typography.caption.ratio_milli,
        TypeRole::Code => theme.typography.code.ratio_milli,
    };
    BODY_PX * (f32::from(milli) / 1000.0)
}

/// Maps a GPUI [`Keystroke`] into Surco's canonical [`Stroke`] vocabulary.
#[must_use]
pub fn map_keystroke(ks: &Keystroke) -> Option<Stroke> {
    let mods = Mods {
        control: ks.modifiers.control,
        alt: ks.modifiers.alt,
        shift: ks.modifiers.shift,
        command: ks.modifiers.platform,
    };
    if mods.control && !mods.alt && !mods.command && ks.key.eq_ignore_ascii_case("c") {
        return Some(Stroke::Interrupt);
    }
    match ks.key.as_str() {
        "enter" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Enter)
        } else {
            Stroke::Enter
        }),
        "escape" => Some(Stroke::Decline),
        "tab" => Some(if mods == Mods::SHIFT {
            Stroke::BackTab
        } else if !mods.any() {
            Stroke::Tab
        } else {
            Stroke::Chord(mods, Key::Tab)
        }),
        "backspace" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Backspace)
        } else {
            Stroke::Backspace
        }),
        "delete" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Delete)
        } else {
            Stroke::Delete
        }),
        "left" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Left)
        } else {
            Stroke::Left
        }),
        "right" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Right)
        } else {
            Stroke::Right
        }),
        "up" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Up)
        } else {
            Stroke::Up
        }),
        "down" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Down)
        } else {
            Stroke::Down
        }),
        "home" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Home)
        } else {
            Stroke::Home
        }),
        "end" => Some(if mods.any() {
            Stroke::Chord(mods, Key::End)
        } else {
            Stroke::End
        }),
        "pageup" => Some(if mods.any() {
            Stroke::Chord(mods, Key::PageUp)
        } else {
            Stroke::PageUp
        }),
        "pagedown" => Some(if mods.any() {
            Stroke::Chord(mods, Key::PageDown)
        } else {
            Stroke::PageDown
        }),
        "space" => Some(if !mods.control && !mods.alt && !mods.command {
            Stroke::Char(' ')
        } else {
            Stroke::Chord(mods, Key::Char(' '))
        }),
        other => {
            if let Some(kc) = &ks.key_char
                && !mods.control
                && !mods.alt
                && !mods.command
            {
                let mut chars = kc.chars();
                if let (Some(ch), None) = (chars.next(), chars.next())
                    && !ch.is_control()
                {
                    return Some(Stroke::Char(ch));
                }
            }
            let mut chars = other.chars();
            let ch = chars.next()?;
            if chars.next().is_some() || ch.is_control() {
                return None;
            }
            if !mods.control && !mods.alt && !mods.command {
                Some(Stroke::Char(ch))
            } else {
                Some(Stroke::Chord(mods, Key::Char(ch)))
            }
        }
    }
}

/// Converts a UTF-8 byte index in `text` to a UTF-16 code unit offset.
#[must_use]
pub fn utf8_to_utf16(text: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(text.len());
    let mut end = clamped;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].encode_utf16().count()
}

/// Converts a UTF-16 code unit offset in `text` to a UTF-8 byte index.
#[must_use]
pub fn utf16_to_utf8(text: &str, utf16_idx: usize) -> usize {
    let mut units = 0usize;
    for (byte, ch) in text.char_indices() {
        if units >= utf16_idx {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}
