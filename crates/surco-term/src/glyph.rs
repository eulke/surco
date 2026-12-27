//! Terminal glyph sets (Unicode & ASCII), exhaustive icon mappings, and
//! UAX #29 extended grapheme cluster measurement, sanitization, truncation,
//! and word wrapping.

use surco_core::IconKind;
use surco_core::graph::{EdgeKind, GraphShape};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Visual glyph set used for box borders, rules, indicators, and icons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GlyphSet {
    /// Clean rounded Unicode box drawing and geometric indicators.
    #[default]
    Unicode,
    /// Strict 7-bit printable ASCII fallback for plain logs and deterministic snapshots.
    Ascii,
}

impl GlyphSet {
    #[must_use]
    pub const fn top_left(self) -> &'static str {
        match self {
            Self::Unicode => "╭",
            Self::Ascii => "+",
        }
    }

    #[must_use]
    pub const fn top_right(self) -> &'static str {
        match self {
            Self::Unicode => "╮",
            Self::Ascii => "+",
        }
    }

    #[must_use]
    pub const fn bottom_left(self) -> &'static str {
        match self {
            Self::Unicode => "╰",
            Self::Ascii => "+",
        }
    }

    #[must_use]
    pub const fn bottom_right(self) -> &'static str {
        match self {
            Self::Unicode => "╯",
            Self::Ascii => "+",
        }
    }

    #[must_use]
    pub const fn h_line(self) -> &'static str {
        match self {
            Self::Unicode => "─",
            Self::Ascii => "-",
        }
    }

    #[must_use]
    pub const fn v_line(self) -> &'static str {
        match self {
            Self::Unicode => "│",
            Self::Ascii => "|",
        }
    }

    #[must_use]
    pub const fn thick_v_bar(self) -> &'static str {
        match self {
            Self::Unicode => "┃",
            Self::Ascii => "|",
        }
    }

    #[must_use]
    pub const fn ellipsis(self) -> &'static str {
        match self {
            Self::Unicode => "…",
            Self::Ascii => "...",
        }
    }

    #[must_use]
    pub const fn bullet(self) -> &'static str {
        match self {
            Self::Unicode => "•",
            Self::Ascii => "*",
        }
    }

    #[must_use]
    pub const fn password_dot(self) -> &'static str {
        match self {
            Self::Unicode => "•",
            Self::Ascii => "*",
        }
    }

    #[must_use]
    pub const fn disclosure_open(self) -> &'static str {
        match self {
            Self::Unicode => "▾",
            Self::Ascii => "v",
        }
    }

    #[must_use]
    pub const fn disclosure_closed(self) -> &'static str {
        match self {
            Self::Unicode => "▸",
            Self::Ascii => ">",
        }
    }

    #[must_use]
    pub const fn checkbox(self, checked: Option<bool>) -> &'static str {
        match (self, checked) {
            (Self::Unicode, Some(true)) => "☑",
            (Self::Unicode, Some(false)) => "☐",
            (Self::Unicode, None) => "⊟",
            (Self::Ascii, Some(true)) => "[x]",
            (Self::Ascii, Some(false)) => "[ ]",
            (Self::Ascii, None) => "[-]",
        }
    }

    #[must_use]
    pub const fn switch(self, on: bool) -> &'static str {
        match (self, on) {
            (Self::Unicode, true) => "●─",
            (Self::Unicode, false) => "─○",
            (Self::Ascii, true) => "[ON ]",
            (Self::Ascii, false) => "[OFF]",
        }
    }

    #[must_use]
    pub const fn bar_filled(self) -> &'static str {
        match self {
            Self::Unicode => "█",
            Self::Ascii => "#",
        }
    }

    #[must_use]
    pub const fn bar_empty(self) -> &'static str {
        match self {
            Self::Unicode => "░",
            Self::Ascii => "-",
        }
    }

    #[must_use]
    pub const fn scroll_track(self) -> &'static str {
        match self {
            Self::Unicode => "┆",
            Self::Ascii => ":",
        }
    }

    #[must_use]
    pub const fn scroll_thumb(self) -> &'static str {
        match self {
            Self::Unicode => "█",
            Self::Ascii => "#",
        }
    }

    #[must_use]
    pub const fn tree_branch(self) -> &'static str {
        match self {
            Self::Unicode => "├─ ",
            Self::Ascii => "|- ",
        }
    }

    #[must_use]
    pub const fn tree_last(self) -> &'static str {
        match self {
            Self::Unicode => "└─ ",
            Self::Ascii => "`- ",
        }
    }

    #[must_use]
    pub const fn tree_pipe(self) -> &'static str {
        match self {
            Self::Unicode => "│  ",
            Self::Ascii => "|  ",
        }
    }

    /// Em-dash separator (`—` in Unicode, `--` in strict 7-bit ASCII).
    #[must_use]
    pub const fn em_dash(self) -> &'static str {
        match self {
            Self::Unicode => "—",
            Self::Ascii => "--",
        }
    }

    /// Directed arrowhead pointing right, left, down, or up for graph edges.
    #[must_use]
    pub const fn arrow_right(self) -> char {
        match self {
            Self::Unicode => '▶',
            Self::Ascii => '>',
        }
    }

    #[must_use]
    pub const fn arrow_left(self) -> char {
        match self {
            Self::Unicode => '◀',
            Self::Ascii => '<',
        }
    }

    #[must_use]
    pub const fn arrow_down(self) -> char {
        match self {
            Self::Unicode => '▼',
            Self::Ascii => 'v',
        }
    }

    #[must_use]
    pub const fn arrow_up(self) -> char {
        match self {
            Self::Unicode => '▲',
            Self::Ascii => '^',
        }
    }

    /// Four box corners `[top_left, top_right, bottom_left, bottom_right]` for a [`GraphShape`].
    #[must_use]
    pub const fn graph_corners(self, shape: GraphShape) -> [char; 4] {
        match (self, shape) {
            (Self::Unicode, GraphShape::Box) => ['┌', '┐', '└', '┘'],
            (Self::Unicode, GraphShape::Round) => ['╭', '╮', '╰', '╯'],
            (Self::Unicode, GraphShape::Decision) => ['◇', '◇', '◇', '◇'],
            (Self::Ascii, GraphShape::Box) => ['+', '+', '+', '+'],
            (Self::Ascii, GraphShape::Round) => ['/', '\\', '\\', '/'],
            (Self::Ascii, GraphShape::Decision) => ['<', '>', '<', '>'],
        }
    }

    /// Box-drawing joint glyph for a cell traversed by orthogonal graph edge lines.
    #[must_use]
    pub const fn box_joint(
        self,
        up: bool,
        down: bool,
        left: bool,
        right: bool,
        kind: EdgeKind,
    ) -> char {
        match self {
            Self::Ascii => match (up || down, left || right) {
                (true, true) => '+',
                (true, false) => match kind {
                    EdgeKind::Dotted => ':',
                    EdgeKind::Thick => '#',
                    _ => '|',
                },
                (false, true) => match kind {
                    EdgeKind::Dotted => '.',
                    EdgeKind::Thick => '=',
                    _ => '-',
                },
                (false, false) => ' ',
            },
            Self::Unicode => match (up, down, left, right) {
                (false, false, true, true)
                | (false, false, true, false)
                | (false, false, false, true) => match kind {
                    EdgeKind::Thick => '━',
                    EdgeKind::Dotted => '┄',
                    _ => '─',
                },
                (true, true, false, false)
                | (true, false, false, false)
                | (false, true, false, false) => match kind {
                    EdgeKind::Thick => '┃',
                    EdgeKind::Dotted => '┆',
                    _ => '│',
                },
                (false, true, false, true) => match kind {
                    EdgeKind::Thick => '┏',
                    _ => '┌',
                },
                (false, true, true, false) => match kind {
                    EdgeKind::Thick => '┓',
                    _ => '┐',
                },
                (true, false, false, true) => match kind {
                    EdgeKind::Thick => '┗',
                    _ => '└',
                },
                (true, false, true, false) => match kind {
                    EdgeKind::Thick => '┛',
                    _ => '┘',
                },
                (true, true, false, true) => '├',
                (true, true, true, false) => '┤',
                (false, true, true, true) => '┬',
                (true, false, true, true) => '┴',
                (true, true, true, true) => '┼',
                (false, false, false, false) => ' ',
            },
        }
    }
}

/// Maps every [`IconKind`] to a compact Unicode or ASCII terminal glyph.
#[must_use]
pub const fn icon_glyph(icon: IconKind, glyphs: GlyphSet) -> &'static str {
    match glyphs {
        GlyphSet::Unicode => match icon {
            IconKind::ChevronRight => "›",
            IconKind::ChevronLeft => "‹",
            IconKind::ChevronUp => "⌃",
            IconKind::ChevronDown => "⌄",
            IconKind::ArrowRight => "→",
            IconKind::ArrowLeft => "←",
            IconKind::ArrowUp => "↑",
            IconKind::ArrowDown => "↓",
            IconKind::ArrowUpRight => "↗",
            IconKind::Home => "⌂",
            IconKind::Menu => "≡",
            IconKind::SidebarLeft => "◧",
            IconKind::SidebarRight => "◨",
            IconKind::ExternalLink => "↗",
            IconKind::Plus => "+",
            IconKind::Minus => "−",
            IconKind::Close => "×",
            IconKind::Check => "✓",
            IconKind::Copy => "⧉",
            IconKind::Paste => "⎘",
            IconKind::Cut => "✂",
            IconKind::Edit => "✎",
            IconKind::Trash => "⌫",
            IconKind::Save => "⇣",
            IconKind::Undo => "↶",
            IconKind::Redo => "↷",
            IconKind::Refresh => "↻",
            IconKind::Download => "↓",
            IconKind::Upload => "↑",
            IconKind::Share => "⤴",
            IconKind::Search => "⌕",
            IconKind::Filter => "▽",
            IconKind::SortAsc => "▲",
            IconKind::SortDesc => "▼",
            IconKind::Info => "ℹ",
            IconKind::Success => "✓",
            IconKind::Warning => "▲",
            IconKind::Danger => "✕",
            IconKind::LimitReached => "!",
            IconKind::Help => "?",
            IconKind::Bell => "♪",
            IconKind::Clock => "◷",
            IconKind::Sparkles => "✦",
            IconKind::Lock => "▪",
            IconKind::Unlock => "▫",
            IconKind::Play => "▶",
            IconKind::Pause => "⏸",
            IconKind::Stop => "■",
            IconKind::StepForward => "⏭",
            IconKind::FastForward => "»",
            IconKind::Rewind => "«",
            IconKind::Maximize => "⤢",
            IconKind::Minimize => "⤡",
            IconKind::File => "▤",
            IconKind::FileCode => "⌘",
            IconKind::FileDiff => "±",
            IconKind::Folder => "▸",
            IconKind::FolderOpen => "▾",
            IconKind::Terminal => ">",
            IconKind::Code => "‹›",
            IconKind::GitBranch => "⎇",
            IconKind::GitCommit => "◉",
            IconKind::GitMerge => "⑂",
            IconKind::GitPullRequest => "⇅",
            IconKind::Bug => "◈",
            IconKind::Database => "⛁",
            IconKind::Server => "▣",
            IconKind::Sun => "☀",
            IconKind::Moon => "☾",
            IconKind::Contrast => "◐",
            IconKind::Eye => "◉",
            IconKind::EyeOff => "◌",
            IconKind::Settings => "⚙",
            IconKind::Sliders => "☰",
            IconKind::Layers => "❐",
            IconKind::LayoutGrid => "⊞",
            IconKind::LayoutList => "☰",
            IconKind::ChartBar => "▊",
            IconKind::ChartLine => "∿",
            IconKind::Workflow => "◇",
            IconKind::MoreHorizontal => "…",
        },
        GlyphSet::Ascii => match icon {
            IconKind::ChevronRight => ">",
            IconKind::ChevronLeft => "<",
            IconKind::ChevronUp => "^",
            IconKind::ChevronDown => "v",
            IconKind::ArrowRight => "->",
            IconKind::ArrowLeft => "<-",
            IconKind::ArrowUp => "^",
            IconKind::ArrowDown => "v",
            IconKind::ArrowUpRight => "^>",
            IconKind::Home => "H",
            IconKind::Menu => "=",
            IconKind::SidebarLeft => "[|",
            IconKind::SidebarRight => "|]",
            IconKind::ExternalLink => "^>",
            IconKind::Plus => "+",
            IconKind::Minus => "-",
            IconKind::Close => "x",
            IconKind::Check => "v",
            IconKind::Copy => "cp",
            IconKind::Paste => "ps",
            IconKind::Cut => "ct",
            IconKind::Edit => "ed",
            IconKind::Trash => "rm",
            IconKind::Save => "sv",
            IconKind::Undo => "<-",
            IconKind::Redo => "->",
            IconKind::Refresh => "r",
            IconKind::Download => "dl",
            IconKind::Upload => "ul",
            IconKind::Share => "sh",
            IconKind::Search => "/",
            IconKind::Filter => "f",
            IconKind::SortAsc => "^",
            IconKind::SortDesc => "v",
            IconKind::Info => "i",
            IconKind::Success => "+",
            IconKind::Warning => "!",
            IconKind::Danger => "X",
            IconKind::LimitReached => "!",
            IconKind::Help => "?",
            IconKind::Bell => "!",
            IconKind::Clock => "t",
            IconKind::Sparkles => "*",
            IconKind::Lock => "#",
            IconKind::Unlock => "o",
            IconKind::Play => ">",
            IconKind::Pause => "||",
            IconKind::Stop => "[]",
            IconKind::StepForward => ">|",
            IconKind::FastForward => ">>",
            IconKind::Rewind => "<<",
            IconKind::Maximize => "+",
            IconKind::Minimize => "-",
            IconKind::File => "F",
            IconKind::FileCode => "C",
            IconKind::FileDiff => "D",
            IconKind::Folder => ">",
            IconKind::FolderOpen => "v",
            IconKind::Terminal => ">_",
            IconKind::Code => "<>",
            IconKind::GitBranch => "Y",
            IconKind::GitCommit => "o",
            IconKind::GitMerge => "M",
            IconKind::GitPullRequest => "PR",
            IconKind::Bug => "B",
            IconKind::Database => "DB",
            IconKind::Server => "S",
            IconKind::Sun => "L",
            IconKind::Moon => "D",
            IconKind::Contrast => "C",
            IconKind::Eye => "o",
            IconKind::EyeOff => "-",
            IconKind::Settings => "*",
            IconKind::Sliders => "=",
            IconKind::Layers => "#",
            IconKind::LayoutGrid => "#",
            IconKind::LayoutList => "=",
            IconKind::ChartBar => "|",
            IconKind::ChartLine => "~",
            IconKind::Workflow => "<>",
            IconKind::MoreHorizontal => "...",
        },
    }
}

/// Sanitizes inline text for single-row terminal painting: expands `\t` to two
/// spaces, replaces line breaks with spaces, and strips C0/C1 control characters
/// (preventing raw escape injection from untrusted text).
#[must_use]
pub fn sanitize_inline_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\t' => out.push_str("  "),
            '\n' | '\r' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Computes the terminal column display width (`0`, `1`, or `2`) of a single
/// UAX #29 extended grapheme cluster.
#[must_use]
pub fn grapheme_width(grapheme: &str) -> usize {
    if grapheme == "\t" {
        return 2;
    }
    if grapheme.is_empty() || grapheme.chars().all(char::is_control) {
        return 0;
    }
    UnicodeWidthStr::width(grapheme).min(2)
}

/// Computes the total terminal display width of `text` over UAX #29 graphemes.
#[must_use]
pub fn display_width(text: &str) -> usize {
    let clean = sanitize_inline_text(text);
    clean.graphemes(true).map(grapheme_width).sum()
}

/// Truncates `text` to fit within `max_cols` terminal cells without splitting
/// any UAX #29 grapheme cluster, appending `ellipsis` when truncated.
#[must_use]
pub fn truncate_graphemes(text: &str, max_cols: usize, ellipsis: &str) -> String {
    let clean = sanitize_inline_text(text);
    if max_cols == 0 {
        return String::new();
    }
    let total: usize = clean.graphemes(true).map(grapheme_width).sum();
    if total <= max_cols {
        return clean;
    }
    let ellipsis_w: usize = ellipsis.graphemes(true).map(grapheme_width).sum();
    if ellipsis_w >= max_cols {
        // Fit as many graphemes of ellipsis (or text if ellipsis is wider) as allowed.
        let mut out = String::new();
        let mut used = 0usize;
        for g in ellipsis.graphemes(true) {
            let w = grapheme_width(g);
            if used + w > max_cols {
                break;
            }
            out.push_str(g);
            used += w;
        }
        return out;
    }
    let budget = max_cols - ellipsis_w;
    let mut out = String::new();
    let mut used = 0usize;
    for g in clean.graphemes(true) {
        let w = grapheme_width(g);
        if used + w > budget {
            break;
        }
        out.push_str(g);
        used += w;
    }
    out.push_str(ellipsis);
    out
}

/// Wraps `text` into lines each fitting within `max_cols` terminal columns,
/// preferring word boundaries and falling back to grapheme-safe splitting on
/// long tokens. Always returns at least one line (empty string if `text` is empty).
#[must_use]
pub fn wrap_graphemes(text: &str, max_cols: usize) -> Vec<String> {
    if max_cols == 0 {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    for raw_para in text.split('\n') {
        let para = sanitize_inline_text(raw_para);
        if para.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut cur_w = 0usize;

        for word in para.split(' ') {
            if word.is_empty() {
                if !current.is_empty() && cur_w < max_cols {
                    current.push(' ');
                    cur_w += 1;
                }
                continue;
            }
            let word_w: usize = word.graphemes(true).map(grapheme_width).sum();
            if current.is_empty() {
                if word_w <= max_cols {
                    current.push_str(word);
                    cur_w = word_w;
                } else {
                    push_hard_wrapped(word, max_cols, &mut current, &mut cur_w, &mut lines);
                }
            } else if cur_w + 1 + word_w <= max_cols {
                current.push(' ');
                current.push_str(word);
                cur_w += 1 + word_w;
            } else {
                lines.push(core::mem::take(&mut current));
                cur_w = 0;
                if word_w <= max_cols {
                    current.push_str(word);
                    cur_w = word_w;
                } else {
                    push_hard_wrapped(word, max_cols, &mut current, &mut cur_w, &mut lines);
                }
            }
        }
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn push_hard_wrapped(
    word: &str,
    max_cols: usize,
    current: &mut String,
    cur_w: &mut usize,
    lines: &mut Vec<String>,
) {
    for g in word.graphemes(true) {
        let w = grapheme_width(g);
        if w > max_cols {
            // A 2-col grapheme cannot fit in a 1-col viewport; skip cleanly.
            continue;
        }
        if *cur_w + w > max_cols && !current.is_empty() {
            lines.push(core::mem::take(current));
            *cur_w = 0;
        }
        current.push_str(g);
        *cur_w += w;
    }
}
