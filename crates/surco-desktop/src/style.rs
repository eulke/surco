//! Resolved 24-bit typography styles, text runs, and styled lines for desktop
//! text shaping.

use surco_core::{Fill, Rgb, Syntax, Tone};
use surco_tokens::{Ansi, Color, Layer};

use crate::theme::Theme;

/// Resolved desktop text style carrying 24-bit sRGB colors and typographic flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    /// Foreground text color in 24-bit sRGB.
    pub fg: Rgb,
    /// Optional background fill color in 24-bit sRGB.
    pub bg: Option<Rgb>,
    /// Bold weight.
    pub bold: bool,
    /// Reduced emphasis (dimmed ink).
    pub dim: bool,
    /// Italic slant (such as syntax comments).
    pub italic: bool,
    /// Monospace font family (commands, syntax tokens, code fills).
    pub monospace: bool,
    /// Optional background corner radius in logical pixels (pills and inline code).
    pub radius_px: Option<u16>,
}

impl Style {
    /// Plain body style using the theme's default ink and no background fill.
    #[must_use]
    pub const fn plain(theme: &Theme) -> Self {
        Self {
            fg: theme.page().ink,
            bg: None,
            bold: false,
            dim: false,
            italic: false,
            monospace: false,
            radius_px: None,
        }
    }

    /// Resolves a desktop [`Style`] from `tone` and optional span/line [`Fill`]s.
    #[must_use]
    pub fn resolve(
        theme: &Theme,
        tone: Tone,
        own_fill: Option<Fill>,
        line_fill: Option<Fill>,
    ) -> Self {
        let token_style =
            theme
                .tokens()
                .style(Layer::Truecolor(theme.ground()), tone, own_fill, line_fill);
        let mut resolved = Self::from_tokens(theme, token_style);
        let effective_fill = own_fill.or(line_fill);
        resolved.dim = matches!(tone, Tone::Muted | Tone::Faint);
        resolved.italic = matches!(tone, Tone::Code(Syntax::Comment));
        resolved.monospace = matches!(tone, Tone::Command | Tone::Code(_))
            || matches!(effective_fill, Some(Fill::Code));
        resolved.radius_px = match effective_fill {
            Some(Fill::Pill) => Some(theme.radius().sm_px),
            Some(Fill::Code | Fill::Added | Fill::Removed) => Some(theme.radius().xs_px),
            _ => None,
        };
        resolved
    }

    /// Converts a [`surco_tokens::Style`] into a pure 24-bit desktop [`Style`],
    /// mapping any ANSI-16 color slot to its corresponding semantic 24-bit [`Rgb`].
    #[must_use]
    pub const fn from_tokens(theme: &Theme, style: surco_tokens::Style) -> Self {
        let fg = match style.fg {
            Some(color) => resolve_color(theme, color),
            None => theme.page().ink,
        };
        let bg = match style.bg {
            Some(color) => Some(resolve_color(theme, color)),
            None => None,
        };
        Self {
            fg,
            bg,
            bold: style.bold,
            dim: style.dim,
            italic: false,
            monospace: false,
            radius_px: None,
        }
    }

    /// Convenience constructor resolving `tone` with no background fill.
    #[must_use]
    pub fn for_tone(theme: &Theme, tone: Tone) -> Self {
        Self::resolve(theme, tone, None, None)
    }

    /// Convenience constructor resolving a syntax highlighting token.
    #[must_use]
    pub fn for_syntax(theme: &Theme, syntax: Syntax) -> Self {
        Self::resolve(theme, Tone::Code(syntax), None, None)
    }

    /// Resolves a desktop [`Style`] for `span` under optional `line_fill`.
    #[must_use]
    pub fn for_span(theme: &Theme, span: &surco_core::Span, line_fill: Option<Fill>) -> Self {
        Self::resolve(theme, span.tone, span.fill, line_fill)
    }
}

const fn resolve_color(theme: &Theme, color: Color) -> Rgb {
    match color {
        Color::Rgb(r, g, b) => Rgb::new(r, g, b),
        Color::Ansi(ansi) => match ansi {
            Ansi::Red => theme.tones().failed,
            Ansi::Green => theme.tones().done,
            Ansi::Yellow => theme.tones().caution,
            Ansi::Magenta => theme.tones().needs_you,
            Ansi::Cyan => theme.tones().running,
        },
    }
}

/// One styled run of text with an optional hyperlink target.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextRun {
    /// Text content of this run.
    pub text: String,
    /// Resolved 24-bit style and typography attributes.
    pub style: Style,
    /// Optional hyperlink URI associated with this run.
    pub link: Option<String>,
}

/// Sequence of styled [`TextRun`]s sharing an optional line-level background fill.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct StyledLine {
    /// Ordered text runs along this line.
    pub runs: Vec<TextRun>,
    /// Optional line-wide 24-bit background color.
    pub line_bg: Option<Rgb>,
}

impl StyledLine {
    /// Converts a [`surco_core::Line`] into a [`StyledLine`] resolved against `theme`.
    #[must_use]
    pub fn from_core(line: &surco_core::Line, theme: &Theme) -> Self {
        let line_fill = line.fill();
        let line_bg = line_fill.map(|fill| theme.fill_color(fill, Tone::Plain));
        let runs = line
            .spans()
            .iter()
            .map(|span| TextRun {
                text: span.text.clone(),
                style: Style::for_span(theme, span, line_fill),
                link: span.link.clone(),
            })
            .collect();
        Self { runs, line_bg }
    }

    /// Creates a single-run plain line using `theme`'s default ink.
    #[must_use]
    pub fn plain(text: impl Into<String>, theme: &Theme) -> Self {
        let text = text.into();
        let runs = if text.is_empty() {
            Vec::new()
        } else {
            vec![TextRun {
                text,
                style: Style::plain(theme),
                link: None,
            }]
        };
        Self {
            runs,
            line_bg: None,
        }
    }

    /// Returns `true` when this line holds zero text runs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// Concatenates the plain text across all runs.
    #[must_use]
    pub fn plain_text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_resolve_sets_typography_colors_and_radii() {
        let theme = Theme::dark();

        let comment = Style::for_syntax(&theme, Syntax::Comment);
        assert!(comment.italic);
        assert!(comment.monospace);
        assert_eq!(comment.fg, theme.syntax().comment);

        let cmd = Style::for_tone(&theme, Tone::Command);
        assert!(cmd.bold);
        assert!(cmd.monospace);

        let muted = Style::for_tone(&theme, Tone::Muted);
        assert!(muted.dim);
        assert_eq!(muted.fg, theme.tones().muted);

        let pill = Style::resolve(&theme, Tone::Done, Some(Fill::Pill), None);
        assert_eq!(pill.fg, theme.fills().pill_ink);
        assert_eq!(pill.bg, Some(theme.tones().done));
        assert_eq!(pill.radius_px, Some(theme.radius().sm_px));

        let line_code = Style::resolve(&theme, Tone::Plain, None, Some(Fill::Code));
        assert!(line_code.monospace);
        assert_eq!(line_code.bg, Some(theme.fills().code));
        assert_eq!(line_code.radius_px, Some(theme.radius().xs_px));

        let own_code = Style::resolve(&theme, Tone::Plain, Some(Fill::Code), None);
        assert!(own_code.monospace);
        assert_eq!(own_code.radius_px, Some(theme.radius().xs_px));

        let line_code_core = surco_core::Line::new().plain("x + y").filled(Fill::Code);
        let styled_code = StyledLine::from_core(&line_code_core, &theme);
        assert_eq!(styled_code.runs.len(), 1);
        assert!(styled_code.runs[0].style.monospace);
    }

    #[test]
    fn style_from_tokens_maps_ansi_to_24bit_rgb_without_leaking_ansi() {
        let theme = Theme::light();
        let ansi_style = surco_tokens::Style {
            bold: true,
            dim: true,
            fg: Some(Color::Ansi(Ansi::Green)),
            bg: Some(Color::Ansi(Ansi::Cyan)),
        };
        let resolved = Style::from_tokens(&theme, ansi_style);
        assert_eq!(resolved.fg, theme.tones().done);
        assert_eq!(resolved.bg, Some(theme.tones().running));
        assert!(resolved.bold);
        assert!(resolved.dim);
    }

    #[test]
    fn styled_line_preserves_links_and_fill_precedence() {
        let theme = Theme::dark();
        let core_line = surco_core::Line::new()
            .link(Tone::Plain, "https://example.com", "docs")
            .plain(" ")
            .push_filled(Tone::Done, Fill::Pill, "pass")
            .filled(Fill::Tint);

        let styled = StyledLine::from_core(&core_line, &theme);
        assert_eq!(styled.line_bg, Some(theme.fills().tint));
        assert_eq!(styled.plain_text(), "docs pass");
        assert_eq!(styled.runs[0].link.as_deref(), Some("https://example.com"));
        assert_eq!(styled.runs[2].style.bg, Some(theme.tones().done));
        assert!(!styled.plain_text().contains('\x1b'));
    }
}
