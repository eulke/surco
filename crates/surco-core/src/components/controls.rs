//! Structured interactive form control pieces: [`TextArea`], [`Select`], and [`Toggle`].

use surco_tokens::{Fill, Tone};

pub use crate::boxes::SelectStyle;
use crate::boxes::{Boxes, Element, SelectOption};
use crate::cells::Cells;
use crate::diagram::Shape;
use crate::glyphs::{EdgeKind, Glyphs};
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret, window_rows};
use crate::prompt::{Selection, TextAreaState};
use crate::width::INDENT;

/// Multi-line text input piece with visible caret and selection highlighting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TextArea {
    pub label: String,
    pub value: String,
    pub selection: Selection,
    pub hint: String,
    pub rows: usize,
    pub focused: bool,
    pub part: Option<String>,
}

impl TextArea {
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: String::new(),
            selection: Selection::collapsed(0),
            hint: String::new(),
            rows: 4,
            focused: true,
            part: None,
        }
    }

    #[must_use]
    pub fn from_state(label: impl Into<String>, state: &TextAreaState) -> Self {
        Self {
            label: label.into(),
            value: state.value().to_string(),
            selection: state.selection(),
            hint: String::new(),
            rows: 4,
            focused: true,
            part: None,
        }
    }

    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        let v = value.into();
        let end = v.len();
        self.value = v;
        self.selection = Selection::collapsed(end);
        self
    }

    #[must_use]
    pub fn selection(mut self, selection: Selection) -> Self {
        self.selection = selection;
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    #[must_use]
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Sets an explicit local [`crate::PartId`] segment for this control
    /// (defaults to `"textarea"` when unset).
    #[must_use]
    pub fn part(mut self, id: impl Into<String>) -> Self {
        self.part = Some(id.into());
        self
    }
}

impl Piece for TextArea {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let width = to.width.cells();
        if width < 4 {
            return Vec::new();
        }
        let glyphs = to.glyphs;
        let [tl, tr, bl, br] = glyphs.corners(Shape::Round);
        let h = glyphs.joint(false, false, true, true, EdgeKind::Open);
        let v = glyphs.joint(true, true, false, false, EdgeKind::Open);
        let inside = width.saturating_sub(4);

        let mut out = Vec::new();
        if !self.label.trim().is_empty() {
            out.push(to.cut(&Line::new().push(Tone::Strong, to.text(&self.label).into_owned())));
        }
        out.push(Line::new().push(
            Tone::Muted,
            format!("{tl}{}{tr}", h.to_string().repeat(width.saturating_sub(2))),
        ));

        let (sel_start, sel_end) = self.selection.range();
        let state = TextAreaState::holding(self.value.as_str());
        let (caret_row, caret_col_bytes) = state.line_col(self.selection.head);

        let text_lines: Vec<&str> = self.value.split('\n').collect();
        let shown_rows = self.rows.max(text_lines.len()).min(self.rows.max(1));
        let start_row = caret_row.saturating_sub(shown_rows.saturating_sub(1));

        let mut byte_cursor = 0usize;
        for (idx, line_str) in text_lines.iter().enumerate() {
            let line_start = byte_cursor;
            let line_end = line_start + line_str.len();
            byte_cursor = line_end + 1;
            if idx < start_row || idx >= start_row + shown_rows {
                continue;
            }
            let rendered = if self.value.is_empty() && idx == 0 && !self.hint.is_empty() {
                Line::new().push(Tone::Muted, to.truncate(&self.hint, inside))
            } else if !self.selection.is_empty() && sel_end > line_start && sel_start < line_end {
                let s0 = sel_start.saturating_sub(line_start).min(line_str.len());
                let s1 = sel_end.saturating_sub(line_start).min(line_str.len());
                let mut l = Line::new();
                if s0 > 0 {
                    l = l.push(Tone::Plain, to.text(&line_str[..s0]).into_owned());
                }
                if s1 > s0 {
                    l = l.push_filled(
                        Tone::Strong,
                        Fill::Selection,
                        to.text(&line_str[s0..s1]).into_owned(),
                    );
                }
                if s1 < line_str.len() {
                    l = l.push(Tone::Plain, to.text(&line_str[s1..]).into_owned());
                }
                to.cut_to(&l, inside)
            } else {
                to.cut_to(
                    &Line::new().push(Tone::Plain, to.text(line_str).into_owned()),
                    inside,
                )
            };
            let pad = inside.saturating_sub(to.measure(&rendered.text()));
            let mut row_line = Line::new()
                .push(Tone::Muted, format!("{v} "))
                .then(rendered)
                .plain(" ".repeat(pad))
                .push(Tone::Muted, format!(" {v}"));
            if self.focused && idx == caret_row {
                let prefix_w = to.measure(&line_str[..caret_col_bytes.min(line_str.len())]);
                let caret_cell = (2 + prefix_w).min(width.saturating_sub(2));
                row_line = row_line.with_caret(caret_cell);
            }
            out.push(row_line);
        }

        let drawn_body = text_lines.len().saturating_sub(start_row).min(shown_rows);
        for _ in drawn_body..shown_rows {
            out.push(
                Line::new()
                    .push(Tone::Muted, format!("{v} "))
                    .plain(" ".repeat(inside))
                    .push(Tone::Muted, format!(" {v}")),
            );
        }

        out.push(Line::new().push(
            Tone::Muted,
            format!("{bl}{}{br}", h.to_string().repeat(width.saturating_sub(2))),
        ));
        if !self.hint.is_empty() && !self.value.is_empty() {
            out.push(to.cut(&Line::new().push(Tone::Muted, to.text(&self.hint).into_owned())));
        }
        out
    }

    fn markup(&self, _to: &Markup) -> String {
        let mut out = if self.label.trim().is_empty() {
            String::new()
        } else {
            format!("**{}**\n\n", markup::plain_text(&self.label))
        };
        let body = markup::normalize_newlines(&self.value);
        let fence = markup::fence(&body);
        out.push_str(&format!("{fence}\n{body}\n{fence}"));
        out
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let seg = self
            .part
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("textarea");
        Element::Field {
            part: to.part(seg),
            label: self.label.clone(),
            value: self.value.clone(),
            selection: self.selection,
            hint: self.hint.clone(),
            multiline: true,
        }
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        self.focused.then_some(self)
    }
}

impl LaysRegion for TextArea {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let mut combined = Vec::new();
        if !within.above.is_empty() {
            combined.extend(within.above.cells_with_rhythm(to, within.close));
            if !within.close && !combined.is_empty() {
                combined.push(Line::new());
            }
        }
        let self_lines = self.cells(to);
        let caret_row = find_caret(&self_lines).map(|(r, _)| combined.len() + r);
        combined.extend(self_lines);
        if !within.under.is_empty() {
            let under = within.under.cells_with_rhythm(to, within.close);
            if !under.is_empty() {
                if !within.close && !combined.is_empty() {
                    combined.push(Line::new());
                }
                combined.extend(under);
            }
        }
        if within.above.is_empty() && within.under.is_empty() {
            let kept: Vec<Line> = combined.into_iter().take(within.rows).collect();
            let caret = find_caret(&kept);
            return Paned {
                lines: kept,
                caret,
                laid: Default::default(),
            };
        }
        window_rows(to, &combined, within.rows, within.sight, caret_row)
    }
}

/// Structured closed-list selector control (`Select`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Select {
    pub label: String,
    pub selected: String,
    pub options: Vec<(String, String)>,
    pub style: SelectStyle,
    pub hint: Option<String>,
    pub placeholder: Option<String>,
    pub part: Option<String>,
    pub focused: bool,
}

impl Select {
    #[must_use]
    pub fn new(
        label: impl Into<String>,
        options: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        let opts: Vec<(String, String)> = options
            .into_iter()
            .map(|(v, l)| (v.into(), l.into()))
            .collect();
        let selected = opts.first().map(|(v, _)| v.clone()).unwrap_or_default();
        Self {
            label: label.into(),
            selected,
            options: opts,
            style: SelectStyle::Dropdown,
            hint: None,
            placeholder: None,
            part: None,
            focused: false,
        }
    }

    #[must_use]
    pub fn selected(mut self, value: impl Into<String>) -> Self {
        self.selected = value.into();
        self
    }

    /// Marks this selector as unanswered (`selected` cleared to `""`).
    #[must_use]
    pub fn unselected(mut self) -> Self {
        self.selected.clear();
        self
    }

    /// Chooses the graphical presentation style (`Dropdown` or `Chips`).
    #[must_use]
    pub fn style(mut self, style: SelectStyle) -> Self {
        self.style = style;
        self
    }

    /// Attaches a secondary explanatory hint shown beneath or beside the control.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Sets placeholder text shown when no option is selected (`unselected()`).
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets an explicit local [`crate::PartId`] segment for this control
    /// (defaults to `"select"` when unset).
    #[must_use]
    pub fn part(mut self, id: impl Into<String>) -> Self {
        self.part = Some(id.into());
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    #[must_use]
    pub fn selected_label(&self) -> &str {
        if self.selected.is_empty() {
            return "";
        }
        self.options
            .iter()
            .find(|(v, _)| v == &self.selected)
            .map_or(self.selected.as_str(), |(_, l)| l.as_str())
    }
}

impl Piece for Select {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let mut line = Line::new().plain(INDENT);
        if !self.label.trim().is_empty() {
            line = line.push(Tone::Muted, format!("{}  ", to.text(&self.label)));
        }
        let ptr_tone = if self.focused {
            Tone::NeedsYou
        } else {
            Tone::Muted
        };
        let sep = to.glyphs.spaced_sep();
        let has_selection =
            !self.selected.is_empty() && self.options.iter().any(|(val, _)| val == &self.selected);
        if !has_selection
            && let Some(placeholder) = self.placeholder.as_deref().filter(|p| !p.is_empty())
        {
            line = line.push(Tone::Muted, format!("({})", to.text(placeholder)));
            if !self.options.is_empty() {
                line = line.push(Tone::Faint, sep.as_str());
            }
        }
        for (idx, (val, lbl)) in self.options.iter().enumerate() {
            if idx > 0 {
                line = line.push(Tone::Faint, sep.as_str());
            }
            if !self.selected.is_empty() && val == &self.selected {
                line = line
                    .push(ptr_tone, format!("{} ", to.glyphs.pointer()))
                    .push(Tone::Strong, to.text(lbl).into_owned());
            } else {
                line = line.push(Tone::Muted, to.text(lbl).into_owned());
            }
        }
        let mut out = vec![to.cut(&line)];
        if let Some(hint) = self.hint.as_deref().filter(|h| !h.is_empty()) {
            let room = to.width.cells().saturating_sub(to.measure(INDENT));
            for part in to.wrap_text(hint, room) {
                out.push(to.cut(&Line::new().plain(INDENT).push(Tone::Muted, part)));
            }
        }
        out
    }

    fn markup(&self, to: &Markup) -> String {
        let sep = to.glyphs().spaced_sep();
        let has_selection =
            !self.selected.is_empty() && self.options.iter().any(|(v, _)| v == &self.selected);
        let mut parts = Vec::new();
        if !has_selection
            && let Some(placeholder) = self.placeholder.as_deref().filter(|p| !p.is_empty())
        {
            parts.push(format!("_{}_", markup::plain_text(placeholder)));
        }
        for (v, l) in &self.options {
            if !self.selected.is_empty() && v == &self.selected {
                parts.push(format!(
                    "{} **{}**",
                    to.glyphs().pointer(),
                    markup::plain_text(l)
                ));
            } else {
                parts.push(markup::plain_text(l));
            }
        }
        let joined = parts.join(&sep);
        let base = if self.label.trim().is_empty() {
            joined
        } else {
            format!("**{}**: {joined}", markup::plain_text(&self.label))
        };
        match self.hint.as_deref().filter(|h| !h.is_empty()) {
            Some(hint) => format!("{base}\n\n_{}_", markup::plain_text(hint)),
            None => base,
        }
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let seg = self
            .part
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("select");
        Element::Select {
            part: to.part(seg),
            label: self.label.clone(),
            selected: self.selected.clone(),
            options: self
                .options
                .iter()
                .map(|(value, label)| SelectOption {
                    value: value.clone(),
                    label: label.clone(),
                })
                .collect(),
            style: self.style,
            hint: self.hint.clone(),
            placeholder: self.placeholder.clone(),
        }
    }
}

/// Structured boolean switch control (`Toggle`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Toggle {
    pub label: String,
    pub hint: Option<String>,
    pub checked: bool,
    pub focused: bool,
    pub part: Option<String>,
}

impl Toggle {
    #[must_use]
    pub fn new(label: impl Into<String>, checked: bool) -> Self {
        Self {
            label: label.into(),
            hint: None,
            checked,
            focused: false,
            part: None,
        }
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Sets an explicit local [`crate::PartId`] segment for this control
    /// (defaults to `"toggle"` when unset).
    #[must_use]
    pub fn part(mut self, id: impl Into<String>) -> Self {
        self.part = Some(id.into());
        self
    }
}

impl Piece for Toggle {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let box_str = match (self.checked, to.glyphs) {
            (true, Glyphs::Unicode) => "[✓]",
            (true, Glyphs::Ascii) => "[x]",
            (false, _) => "[ ]",
        };
        let box_tone = if self.checked {
            Tone::Done
        } else {
            Tone::Muted
        };
        let lead = if self.focused {
            Line::new().push(Tone::NeedsYou, format!("{} ", to.glyphs.pointer()))
        } else {
            Line::new().plain(INDENT)
        };
        let mut line = lead.push(box_tone, box_str).plain(" ").push(
            if self.focused {
                Tone::Strong
            } else {
                Tone::Plain
            },
            to.text(&self.label).into_owned(),
        );
        if let Some(hint) = self.hint.as_deref().filter(|h| !h.is_empty()) {
            line = line
                .push(Tone::Faint, to.glyphs.spaced_sep())
                .push(Tone::Muted, to.text(hint).into_owned());
        }
        vec![to.cut(&line)]
    }

    fn markup(&self, _to: &Markup) -> String {
        let mark = if self.checked { "x" } else { " " };
        let base = format!("- [{mark}] {}", markup::plain_text(&self.label));
        match self.hint.as_deref().filter(|h| !h.is_empty()) {
            Some(hint) => format!("{base} — _{}_", markup::plain_text(hint)),
            None => base,
        }
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let seg = self
            .part
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("toggle");
        Element::Toggle {
            part: to.part(seg),
            label: self.label.clone(),
            hint: self.hint.clone(),
            checked: self.checked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Form, FormRow, FormValue, TypedAnswer, TypedRow, WordChoice};
    use crate::prompt::{Asked, Asks, Press, SelectPrompt, Stroke};

    #[test]
    fn select_unselected_placeholder_hint_and_style_render_across_media() {
        let sel = Select::new(
            "Environment",
            [("dev", "Development"), ("prod", "Production")],
        )
        .style(SelectStyle::Chips)
        .unselected()
        .placeholder("Pick one")
        .hint("Applies to next deploy")
        .part("env");

        let unicode_text: Vec<String> = sel
            .cells(&Cells::unicode(80))
            .iter()
            .map(Line::text)
            .collect();
        assert!(unicode_text[0].contains("(Pick one)"), "{unicode_text:?}");
        assert!(unicode_text[0].contains("Development"), "{unicode_text:?}");
        assert!(
            !unicode_text[0].contains(Glyphs::Unicode.pointer()),
            "unselected must not paint pointer: {unicode_text:?}"
        );
        assert!(
            unicode_text[1].contains("Applies to next deploy"),
            "{unicode_text:?}"
        );

        let ascii_text: Vec<String> = sel.cells(&Cells::plain()).iter().map(Line::text).collect();
        assert!(ascii_text.iter().all(|l| l.is_ascii()));
        assert!(ascii_text[0].contains("(Pick one)"));

        let md = sel.markup(&Markup::forge());
        assert!(md.contains("_Pick one_"), "{md}");
        assert!(md.contains("_Applies to next deploy_"), "{md}");

        let el = sel.boxes(&Boxes::default());
        match el {
            Element::Select {
                part,
                selected,
                style,
                hint,
                placeholder,
                ..
            } => {
                assert_eq!(part.as_str(), "env");
                assert!(selected.is_empty());
                assert_eq!(style, SelectStyle::Chips);
                assert_eq!(hint.as_deref(), Some("Applies to next deploy"));
                assert_eq!(placeholder.as_deref(), Some("Pick one"));
            }
            other => panic!("expected Element::Select, got {other:?}"),
        }
    }

    #[test]
    fn select_prompt_unselected_requires_selection_before_enter() {
        let sel = Select::new("Mode", [("a", "Alpha"), ("b", "Beta")]).unselected();
        let mut prompt = SelectPrompt::new(sel);
        assert_eq!(prompt.take(Asked::Key(Stroke::Enter)), Press::Stay);
        assert_eq!(prompt.take(Asked::Key(Stroke::Right)), Press::Stay);
        assert_eq!(
            prompt.take(Asked::Key(Stroke::Enter)),
            Press::Answer("a".to_string())
        );
    }

    #[test]
    fn typed_answer_focused_false_omits_caret_and_custom_part_works() {
        let focused = TypedAnswer::new(Line::new().plain("First"), TypedRow::new("> "))
            .focused(true)
            .part("first");
        let blurred = TypedAnswer::new(Line::new().plain("Second"), TypedRow::new("> "))
            .focused(false)
            .part("second");

        assert!(find_caret(&focused.cells(&Cells::unicode(60))).is_some());
        assert!(find_caret(&blurred.cells(&Cells::unicode(60))).is_none());
        assert!(focused.lays_region().is_some());
        assert!(blurred.lays_region().is_none());

        let out = blurred.boxes(&Boxes::default()).outline();
        assert!(out.contains(r#"part="second""#), "{out}");
    }

    #[test]
    fn controls_part_override_applies_to_textarea_toggle_and_word_choice() {
        let ctx = Boxes::default();
        let ta_out = TextArea::new("Notes").part("notes").boxes(&ctx).outline();
        assert!(ta_out.contains(r#"part="notes""#), "{ta_out}");

        let tog_out = Toggle::new("Confirm", true)
            .part("confirm")
            .boxes(&ctx)
            .outline();
        assert!(tog_out.contains(r#"part="confirm""#), "{tog_out}");

        let wc_out = WordChoice::new(["yes".into(), "no".into()])
            .part("choice")
            .boxes(&ctx)
            .outline();
        assert!(wc_out.contains(r#"part="choice/w0""#), "{wc_out}");
        assert!(wc_out.contains(r#"part="choice/w1""#), "{wc_out}");
    }

    #[test]
    fn form_renders_select_and_toggle_rows_across_all_media() {
        let form = Form::new()
            .row(FormRow::new(FormValue::Select(
                Select::new("Track", [("stable", "Stable"), ("beta", "Beta")])
                    .style(SelectStyle::Chips)
                    .selected("beta"),
            )))
            .row(FormRow::new(FormValue::Toggle(
                Toggle::new("Dry run", true).hint("no side effects"),
            )));

        let cells_txt: String = form
            .cells(&Cells::unicode(80))
            .iter()
            .map(Line::text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(cells_txt.contains("Track"), "{cells_txt}");
        assert!(cells_txt.contains("Beta"), "{cells_txt}");
        assert!(cells_txt.contains("Dry run"), "{cells_txt}");
        assert!(cells_txt.contains("no side effects"), "{cells_txt}");

        let md = form.markup(&Markup::forge());
        assert!(md.contains("**Track**"), "{md}");
        assert!(md.contains("- [x] Dry run"), "{md}");

        let outline = form.boxes(&Boxes::default()).outline();
        assert!(outline.contains("style=Chips"), "{outline}");
        assert!(outline.contains("Toggle("), "{outline}");
    }
}
