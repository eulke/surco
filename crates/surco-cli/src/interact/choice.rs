//! Filterable single-choice and multi-select list prompts.

use surco_core::components::{ChoiceList, ChoiceRow, Choices, Legend, Noted};
use surco_core::{Answerable, Block, Glyphs, Look, Mark, Press, Stroke};

use super::host::PromptHost;
use super::session::hold;
use super::{Answered, EscapeAction, emit_noted};

/// One selectable option in [`ChoiceListPrompt`] or [`MultiSelectPrompt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceItem<T> {
    /// Short identifier shown in the first column.
    pub name: String,
    /// Optional human-readable description shown beside the name.
    pub label: Option<String>,
    /// Optional tradeoff or cost suffix.
    pub cost: Option<String>,
    /// Optional shortcut key column label.
    pub key: Option<String>,
    /// Typed value returned when this item is chosen.
    pub value: T,
}

impl<T> ChoiceItem<T> {
    /// Creates a choice item with `name` and `value`.
    #[must_use]
    pub fn new(name: impl Into<String>, value: T) -> Self {
        Self {
            name: name.into(),
            label: None,
            cost: None,
            key: None,
            value,
        }
    }

    /// Sets the description label shown beside this item's name.
    #[must_use]
    pub fn said(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the cost or tradeoff note shown after the description.
    #[must_use]
    pub fn cost(mut self, cost: impl Into<String>) -> Self {
        self.cost = Some(cost.into());
        self
    }

    /// Sets a key label displayed in wide choice lists.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    fn to_row(&self, display_name: String) -> ChoiceRow {
        let mut row = ChoiceRow::new(display_name);
        if let Some(label) = &self.label {
            row = row.said(label.as_str());
        }
        if let Some(cost) = &self.cost {
            row = row.cost(cost.as_str());
        }
        if let Some(key) = &self.key {
            row = row.key(key.as_str());
        }
        row
    }
}

/// Interactive single-choice list prompt with tiered fuzzy filtering.
#[derive(Debug, Clone)]
pub struct ChoiceListPrompt<T> {
    items: Vec<ChoiceItem<T>>,
    filter: String,
    at: usize,
    escape: EscapeAction,
    filter_enabled: bool,
    emit_noted: bool,
}

impl<T> ChoiceListPrompt<T> {
    /// Creates a filterable choice list over `items`.
    #[must_use]
    pub fn new(items: impl IntoIterator<Item = ChoiceItem<T>>) -> Self {
        Self {
            items: items.into_iter().collect(),
            filter: String::new(),
            at: 0,
            escape: EscapeAction::Cancel,
            filter_enabled: true,
            emit_noted: true,
        }
    }

    /// Sets the legend text shown for `Esc`.
    #[must_use]
    pub const fn escape(mut self, escape: EscapeAction) -> Self {
        self.escape = escape;
        self
    }

    /// Moves the initial highlight to `index` (clamped to bounds).
    #[must_use]
    pub fn pointing_at(mut self, index: usize) -> Self {
        self.at = index.min(self.items.len().saturating_sub(1));
        self
    }

    /// Enables or disables typing-to-filter (enabled by default).
    #[must_use]
    pub const fn filter_enabled(mut self, enabled: bool) -> Self {
        self.filter_enabled = enabled;
        self
    }

    /// Controls whether [`prompt_choice`] emits a [`Noted`] scrollback line.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }

    /// Returns the active filter string if non-empty.
    #[must_use]
    pub fn filter(&self) -> Option<&str> {
        (!self.filter.is_empty()).then_some(self.filter.as_str())
    }

    /// Returns indices of items matching the current filter in ranked order.
    #[must_use]
    pub fn matching(&self) -> Vec<usize> {
        matching_indices(&self.items, &self.filter)
    }

    /// Returns the currently highlighted item if the filtered list is non-empty.
    #[must_use]
    pub fn pointed(&self) -> Option<&ChoiceItem<T>> {
        self.pointed_index().and_then(|idx| self.items.get(idx))
    }

    /// Returns the original item index of the currently highlighted item if the
    /// filtered list is non-empty.
    #[must_use]
    pub fn pointed_index(&self) -> Option<usize> {
        let matched = self.matching();
        matched
            .get(self.at.min(matched.len().saturating_sub(1)))
            .copied()
    }

    fn choices(&self) -> Option<Choices> {
        let matched = self.matching();
        if matched.is_empty() {
            return None;
        }
        let rows: Vec<ChoiceRow> = matched
            .iter()
            .filter_map(|&idx| {
                self.items
                    .get(idx)
                    .map(|item| item.to_row(item.name.clone()))
            })
            .collect();
        let clamped = self.at.min(rows.len().saturating_sub(1));
        Some(Choices::new(rows).at(clamped))
    }

    fn legend(&self) -> Legend {
        let mut legend = Legend::new().arrows("choose");
        if self.filter_enabled {
            legend = legend.typing("to filter");
        }
        legend
            .key("enter", "select")
            .key("esc", self.escape.label())
    }
}

impl<T: Clone> Answerable for ChoiceListPrompt<T> {
    type Answer = T;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        let count = self.matching().len();
        match stroke {
            Stroke::Up | Stroke::BackTab => {
                if count > 0 {
                    self.at = if self.at == 0 { count - 1 } else { self.at - 1 };
                }
                Press::Stay
            }
            Stroke::Down | Stroke::Tab => {
                if count > 0 {
                    self.at = (self.at + 1) % count;
                }
                Press::Stay
            }
            Stroke::Insert(ch) if self.filter_enabled && !ch.is_control() => {
                self.filter.push(ch);
                self.at = 0;
                Press::Stay
            }
            Stroke::Backspace if self.filter_enabled && !self.filter.is_empty() => {
                self.filter.pop();
                self.at = 0;
                Press::Stay
            }
            Stroke::Enter => match self.pointed() {
                Some(item) => Press::Answer(item.value.clone()),
                None => Press::Stay,
            },
            Stroke::Decline => Press::Decline,
            Stroke::Interrupt => Press::Interrupt,
            _ => Press::Stay,
        }
    }

    fn typing(&self) -> bool {
        false
    }

    fn block(&self, _look: &Look) -> Block {
        let mut list = match self.choices() {
            Some(choices) => ChoiceList::new(choices),
            None => ChoiceList::empty(),
        };
        if let Some(filter) = self.filter() {
            list = list.filter(filter);
        }
        Block::ChoiceList(list.legend(self.legend()))
    }
}

/// Runs `prompt` synchronously on `host`, emitting a [`Noted`] scrollback line
/// on selection when enabled.
pub fn prompt_choice<H: PromptHost + ?Sized, T: Clone>(
    host: &mut H,
    mut prompt: ChoiceListPrompt<T>,
) -> Answered<T> {
    let emit = prompt.emit_noted;
    let value = hold(host, &mut prompt)?;
    if emit && let Some(item) = prompt.pointed() {
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        let summary = match &item.label {
            Some(label) => format!("{} — {label}", item.name),
            None => item.name.clone(),
        };
        emit_noted(host, &Noted::new(Mark::Done, summary), &look)?;
    }
    Ok(value)
}

/// Interactive multi-select list prompt with `Space` toggling, fuzzy filtering,
/// and min/max selection constraints.
#[derive(Debug, Clone)]
pub struct MultiSelectPrompt<T> {
    items: Vec<ChoiceItem<T>>,
    selected: Vec<bool>,
    filter: String,
    at: usize,
    min_selected: usize,
    max_selected: Option<usize>,
    escape: EscapeAction,
    filter_enabled: bool,
    refused: Option<String>,
    emit_noted: bool,
}

impl<T> MultiSelectPrompt<T> {
    /// Creates a multi-select prompt over `items` with nothing preselected.
    #[must_use]
    pub fn new(items: impl IntoIterator<Item = ChoiceItem<T>>) -> Self {
        let items: Vec<ChoiceItem<T>> = items.into_iter().collect();
        let len = items.len();
        Self {
            items,
            selected: vec![false; len],
            filter: String::new(),
            at: 0,
            min_selected: 0,
            max_selected: None,
            escape: EscapeAction::Cancel,
            filter_enabled: true,
            refused: None,
            emit_noted: true,
        }
    }

    /// Marks the given original item `indices` as initially selected.
    #[must_use]
    pub fn preselected(mut self, indices: impl IntoIterator<Item = usize>) -> Self {
        for idx in indices {
            if let Some(slot) = self.selected.get_mut(idx) {
                *slot = true;
            }
        }
        self
    }

    /// Requires at least `min` selected items before `Enter` succeeds.
    #[must_use]
    pub const fn min_selected(mut self, min: usize) -> Self {
        self.min_selected = min;
        self
    }

    /// Limits selection to at most `max` items.
    #[must_use]
    pub const fn max_selected(mut self, max: usize) -> Self {
        self.max_selected = Some(max);
        self
    }

    /// Sets the legend text shown for `Esc`.
    #[must_use]
    pub const fn escape(mut self, escape: EscapeAction) -> Self {
        self.escape = escape;
        self
    }

    /// Enables or disables typing-to-filter (enabled by default).
    #[must_use]
    pub const fn filter_enabled(mut self, enabled: bool) -> Self {
        self.filter_enabled = enabled;
        self
    }

    /// Controls whether [`prompt_multi_select`] emits a [`Noted`] scrollback line.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }

    /// Returns the number of currently selected items.
    #[must_use]
    pub fn selected_count(&self) -> usize {
        self.selected.iter().filter(|&&on| on).count()
    }

    /// Returns indices of items matching the current filter.
    #[must_use]
    pub fn matching(&self) -> Vec<usize> {
        matching_indices(&self.items, &self.filter)
    }

    fn build_choice_list(&self, glyphs: Glyphs) -> ChoiceList {
        let matched = self.matching();
        let empty_mark = match glyphs {
            Glyphs::Unicode => '◌',
            Glyphs::Ascii => '-',
        };
        let picked_mark = glyphs.picked();
        let choices = if matched.is_empty() {
            None
        } else {
            let rows: Vec<ChoiceRow> = matched
                .iter()
                .filter_map(|&idx| {
                    let item = self.items.get(idx)?;
                    let mark = if self.selected.get(idx).copied().unwrap_or(false) {
                        picked_mark
                    } else {
                        empty_mark
                    };
                    Some(item.to_row(format!("{mark} {}", item.name)))
                })
                .collect();
            let clamped = self.at.min(rows.len().saturating_sub(1));
            Some(Choices::new(rows).at(clamped))
        };

        let mut list = match choices {
            Some(choices) => ChoiceList::new(choices),
            None => ChoiceList::empty(),
        };
        if !self.filter.is_empty() {
            list = list.filter(self.filter.as_str());
        }
        let mut legend = Legend::new()
            .arrows("move")
            .key("space", "toggle")
            .key("enter", "confirm");
        if self.filter_enabled {
            legend = legend.typing("filter");
        }
        list.legend(legend.key("esc", self.escape.label()))
    }
}

impl<T: Clone> Answerable for MultiSelectPrompt<T> {
    type Answer = Vec<T>;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        let matched = self.matching();
        let count = matched.len();
        match stroke {
            Stroke::Up | Stroke::BackTab => {
                if count > 0 {
                    self.at = if self.at == 0 { count - 1 } else { self.at - 1 };
                }
                Press::Stay
            }
            Stroke::Down | Stroke::Tab => {
                if count > 0 {
                    self.at = (self.at + 1) % count;
                }
                Press::Stay
            }
            Stroke::Insert(' ') => {
                let current_count = self.selected_count();
                if let Some(&orig_idx) = matched.get(self.at.min(count.saturating_sub(1)))
                    && let Some(slot) = self.selected.get_mut(orig_idx)
                {
                    if *slot {
                        *slot = false;
                        self.refused = None;
                    } else if self.max_selected.is_some_and(|max| current_count >= max) {
                        self.refused = self.max_selected.map(|max| format!("select at most {max}"));
                    } else {
                        *slot = true;
                        self.refused = None;
                    }
                }
                Press::Stay
            }
            Stroke::Insert(ch) if self.filter_enabled && !ch.is_control() => {
                self.filter.push(ch);
                self.at = 0;
                self.refused = None;
                Press::Stay
            }
            Stroke::Backspace if self.filter_enabled && !self.filter.is_empty() => {
                self.filter.pop();
                self.at = 0;
                self.refused = None;
                Press::Stay
            }
            Stroke::Enter => {
                let selected_count = self.selected_count();
                if selected_count < self.min_selected {
                    self.refused = Some(format!("select at least {} item(s)", self.min_selected));
                    return Press::Stay;
                }
                if let Some(max) = self.max_selected
                    && selected_count > max
                {
                    self.refused = Some(format!("select at most {max}"));
                    return Press::Stay;
                }
                let picked = self
                    .items
                    .iter()
                    .zip(&self.selected)
                    .filter(|&(_, &on)| on)
                    .map(|(item, _)| item.value.clone())
                    .collect();
                Press::Answer(picked)
            }
            Stroke::Decline => Press::Decline,
            Stroke::Interrupt => Press::Interrupt,
            _ => Press::Stay,
        }
    }

    fn typing(&self) -> bool {
        false
    }

    fn block(&self, look: &Look) -> Block {
        let mut list = self.build_choice_list(look.glyphs);
        if let Some(refused) = &self.refused {
            list.legend = list
                .legend
                .key(look.glyphs.mark(Mark::Failed).to_string(), refused.as_str());
        }
        Block::ChoiceList(list)
    }
}

/// Runs a [`MultiSelectPrompt`] synchronously on `host`, emitting a [`Noted`]
/// scrollback summary on completion when enabled.
pub fn prompt_multi_select<H: PromptHost + ?Sized, T: Clone>(
    host: &mut H,
    mut prompt: MultiSelectPrompt<T>,
) -> Answered<Vec<T>> {
    let emit = prompt.emit_noted;
    let selected = hold(host, &mut prompt)?;
    if emit {
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        let names: Vec<&str> = prompt
            .items
            .iter()
            .zip(&prompt.selected)
            .filter_map(|(item, &on)| on.then_some(item.name.as_str()))
            .collect();
        let summary = if names.is_empty() {
            "selected none".to_string()
        } else {
            format!("selected {}", names.join(", "))
        };
        emit_noted(host, &Noted::new(Mark::Done, summary), &look)?;
    }
    Ok(selected)
}

fn matching_indices<T>(items: &[ChoiceItem<T>], filter: &str) -> Vec<usize> {
    let query = filter.trim().to_lowercase();
    if query.is_empty() {
        return (0..items.len()).collect();
    }

    let mut ranked: Vec<(u8, usize, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let name_lower = item.name.to_lowercase();
            let label_lower = item.label.as_deref().map(str::to_lowercase);
            let tier = match_tier(&query, &name_lower, label_lower.as_deref())?;
            let tie = if tier == 3 {
                let score = jaro_winkler(&query, &name_lower);
                ((1.0 - score).clamp(0.0, 1.0) * 1000.0) as usize
            } else {
                0
            };
            Some((tier, tie, idx))
        })
        .collect();
    ranked.sort_unstable();
    ranked.into_iter().map(|(_, _, idx)| idx).collect()
}

fn jaro_winkler(a: &str, b: &str) -> f64 {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    if a_chars.is_empty() && b_chars.is_empty() {
        return 1.0;
    }
    if a_chars.is_empty() || b_chars.is_empty() {
        return 0.0;
    }
    let match_dist = (a_chars.len().max(b_chars.len()) / 2).saturating_sub(1);
    let mut a_matched = vec![false; a_chars.len()];
    let mut b_matched = vec![false; b_chars.len()];
    let mut matches = 0usize;

    for (i, &ac) in a_chars.iter().enumerate() {
        let start = i.saturating_sub(match_dist);
        let end = (i + match_dist + 1).min(b_chars.len());
        for j in start..end {
            if !b_matched[j] && ac == b_chars[j] {
                a_matched[i] = true;
                b_matched[j] = true;
                matches += 1;
                break;
            }
        }
    }
    if matches == 0 {
        return 0.0;
    }
    let mut transpositions = 0usize;
    let mut k = 0usize;
    for (i, &matched) in a_matched.iter().enumerate() {
        if !matched {
            continue;
        }
        while !b_matched[k] {
            k += 1;
        }
        if a_chars[i] != b_chars[k] {
            transpositions += 1;
        }
        k += 1;
    }
    let m = matches as f64;
    let jaro = (m / a_chars.len() as f64
        + m / b_chars.len() as f64
        + (m - (transpositions as f64) / 2.0) / m)
        / 3.0;
    let prefix = a_chars
        .iter()
        .zip(b_chars.iter())
        .take(4)
        .take_while(|(x, y)| x == y)
        .count() as f64;
    jaro + prefix * 0.1 * (1.0 - jaro)
}

fn match_tier(query: &str, name: &str, label: Option<&str>) -> Option<u8> {
    let candidates = std::iter::once(name).chain(label);
    let mut best: Option<u8> = None;
    for hay in candidates {
        let tier = if hay == query {
            Some(0)
        } else if hay.starts_with(query) {
            Some(1)
        } else if hay.contains(query) {
            Some(2)
        } else if holds_in_order(query, hay) {
            Some(3)
        } else {
            None
        };
        if let Some(t) = tier {
            best = Some(best.map_or(t, |prev| prev.min(t)));
        }
    }
    best
}

fn holds_in_order(needle: &str, haystack: &str) -> bool {
    let mut hay = haystack.chars();
    for ch in needle.chars() {
        if !hay.any(|c| c == ch) {
            return false;
        }
    }
    true
}
