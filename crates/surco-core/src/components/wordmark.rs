//! Two-row product wordmark with optional version, tagline, and centering.

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::glyphs::Glyphs;
use crate::line::{Line, Tone};
use crate::markup::{self, Markup};
use crate::piece::Piece;

const META_GAP: usize = 2;

/// Parameterized two-row block-letter wordmark with an ASCII fallback,
/// optional version string, and optional tagline.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Wordmark {
    pub rows: [String; 2],
    pub ascii: String,
    pub version: Option<String>,
    pub tagline: Option<String>,
    pub centered: bool,
}

impl Wordmark {
    #[must_use]
    pub fn new(rows: [impl Into<String>; 2], ascii: impl Into<String>) -> Self {
        let [top, bottom] = rows;
        Self {
            rows: [top.into(), bottom.into()],
            ascii: ascii.into(),
            version: None,
            tagline: None,
            centered: false,
        }
    }

    #[must_use]
    pub fn centered(rows: [impl Into<String>; 2], ascii: impl Into<String>) -> Self {
        Self::new(rows, ascii).with_centered(true)
    }

    #[must_use]
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    #[must_use]
    pub fn tagline(mut self, tagline: impl Into<String>) -> Self {
        self.tagline = Some(tagline.into());
        self
    }

    #[must_use]
    pub fn with_centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }

    #[must_use]
    pub fn lines_for(&self, glyphs: Glyphs) -> [&str; 2] {
        glyphs.wordmark([self.rows[0].as_str(), self.rows[1].as_str()], &self.ascii)
    }
}

impl Piece for Wordmark {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let cells = to.width.cells();
        if cells == 0 {
            return Vec::new();
        }
        let [r0, r1] = self.lines_for(to.glyphs);
        let r0 = to.text(r0);
        let r1 = to.text(r1);
        let ascii = to.text(&self.ascii);
        let version = self
            .version
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .map(|v| to.text(v));
        let tagline = self
            .tagline
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .map(|t| to.text(t));

        if version.is_none() && tagline.is_none() {
            if to.measure(&r0) > cells || to.measure(&r1) > cells {
                return Vec::new();
            }
            return [r0, r1]
                .into_iter()
                .map(|row| {
                    place_row(
                        Line::new().push(Tone::Strong, row.into_owned()),
                        self.centered,
                        cells,
                        to,
                    )
                })
                .collect();
        }

        let art_w = to.measure(&r0).max(to.measure(&r1));
        let row0_need = art_w + version.as_deref().map_or(0, |v| META_GAP + to.measure(v));
        let use_art = art_w > 0 && row0_need <= cells;

        let (top_art, bot_art, col_w) = if use_art {
            (r0.as_ref(), r1.as_ref(), art_w)
        } else if !ascii.is_empty() && to.measure(&ascii) <= cells {
            (ascii.as_ref(), "", to.measure(&ascii))
        } else {
            return Vec::new();
        };

        let mut row0 = Line::new().push(Tone::Strong, top_art);
        if let Some(v) = version.as_deref() {
            let pad = col_w.saturating_sub(to.measure(top_art));
            let candidate = row0
                .clone()
                .plain(" ".repeat(pad + META_GAP))
                .push(Tone::Muted, v);
            if to.measure(&candidate.text()) <= cells {
                row0 = candidate;
            } else if !use_art {
                row0 = to.cut(&Line::new().push(Tone::Strong, top_art));
            }
        }

        let mut out = vec![place_row(row0, self.centered, cells, to)];

        if !bot_art.is_empty() || tagline.is_some() {
            let mut row1 = if !bot_art.is_empty() {
                Line::new().push(Tone::Strong, bot_art)
            } else {
                Line::new()
            };
            if let Some(t) = tagline.as_deref() {
                if !bot_art.is_empty() {
                    let pad = col_w.saturating_sub(to.measure(bot_art));
                    if col_w + META_GAP < cells {
                        row1 = to.cut(&row1.plain(" ".repeat(pad + META_GAP)).push(Tone::Muted, t));
                    }
                } else {
                    row1 = to.cut(&Line::new().push(Tone::Muted, t));
                }
            }
            out.push(place_row(row1, self.centered, cells, to));
        } else {
            out.push(Line::new());
        }

        out
    }

    fn markup(&self, _to: &Markup) -> String {
        let version = self
            .version
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty());
        let tagline = self
            .tagline
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        if version.is_none() && tagline.is_none() {
            return String::new();
        }
        let mut head = if self.ascii.trim().is_empty() {
            String::new()
        } else {
            format!("**{}**", markup::plain_text(self.ascii.trim()))
        };
        if let Some(ver) = version {
            if !head.is_empty() {
                head.push(' ');
            }
            head.push_str(&markup::code_span(ver));
        }
        match (head.is_empty(), tagline) {
            (true, Some(tag)) => format!("_{}_", markup::plain_text(tag)),
            (false, Some(tag)) => format!("{head}  \n_{}_", markup::plain_text(tag)),
            (_, None) => head,
        }
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let mut label = self.ascii.clone();
        if let Some(ver) = &self.version
            && !ver.is_empty()
        {
            if !label.is_empty() {
                label.push(' ');
            }
            label.push_str(ver);
        }
        let art = Element::Art {
            label,
            rows: self.rows.to_vec(),
        };
        if let Some(tag) = self
            .tagline
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Element::column(
                surco_tokens::Space::Xs,
                vec![
                    art,
                    Element::Text {
                        role: surco_tokens::TypeRole::Caption,
                        lines: vec![Line::new().push(Tone::Muted, tag)],
                        wrap: true,
                    },
                ],
            )
        } else {
            art
        }
    }
}

fn place_row(line: Line, centered: bool, cells: usize, to: &Cells) -> Line {
    if !centered || line.text().is_empty() {
        return line;
    }
    let w = to.measure(&line.text());
    let before = cells.saturating_sub(w).div_ceil(2);
    line.under(&" ".repeat(before))
}
