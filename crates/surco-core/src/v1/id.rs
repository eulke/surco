//! Hierarchical node identity ([`NodeId`]), structured in-app [`Location`],
//! and centralized overridable host chrome copy ([`Strings`]).

use core::fmt;

/// Stable hierarchical identifier attached to interactive and keyed nodes.
///
/// Built incrementally from a parent scope via [`NodeId::child`], avoiding
/// fragile string-prefix conventions across views and hosts.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(String);

impl NodeId {
    /// Returns the root empty scope.
    #[must_use]
    pub const fn root() -> Self {
        Self(String::new())
    }

    /// Creates a [`NodeId`] from a path string, normalizing leading, trailing,
    /// and consecutive `/` separators.
    #[must_use]
    pub fn new(raw: impl AsRef<str>) -> Self {
        Self(normalize_node_path(raw.as_ref()))
    }

    /// Appends one normalized path segment beneath `self`, separating with `/`.
    ///
    /// Empty segments and slash-only segments return a clone of `self`.
    #[must_use]
    pub fn child(&self, segment: impl AsRef<str>) -> Self {
        let clean = normalize_node_path(segment.as_ref());
        if clean.is_empty() {
            return self.clone();
        }
        if self.0.is_empty() {
            return Self(clean);
        }
        let mut out = String::with_capacity(self.0.len() + 1 + clean.len());
        out.push_str(&self.0);
        out.push('/');
        out.push_str(&clean);
        Self(out)
    }

    /// Returns the raw slash-delimited string representation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns `true` when this identifier is the root empty scope.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Iterates over the non-empty hierarchical path segments.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|s| !s.is_empty())
    }

    /// Returns the trailing leaf segment, if any.
    #[must_use]
    pub fn leaf(&self) -> Option<&str> {
        self.segments().last()
    }

    /// Returns the parent scope, or `None` when at the root.
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        if self.0.is_empty() {
            return None;
        }
        match self.0.rsplit_once('/') {
            Some((head, _)) => Some(Self(head.to_string())),
            None => Some(Self::root()),
        }
    }
}

fn normalize_node_path(raw: &str) -> String {
    let mut out = String::new();
    for seg in raw.split('/').map(str::trim).filter(|s| !s.is_empty()) {
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(seg);
    }
    out
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for NodeId {
    fn from(s: &str) -> Self {
        Self::new(s)
    }
}

impl From<String> for NodeId {
    fn from(s: String) -> Self {
        Self::new(s)
    }
}

impl AsRef<str> for NodeId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Structured in-app navigation address carrying path segments, query pairs,
/// optional fragment, and history replacement semantics.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Location {
    pub segments: Vec<String>,
    pub query: Vec<(String, String)>,
    pub fragment: Option<String>,
    /// When `true`, replaces the active history entry instead of pushing a new one.
    pub replace: bool,
}

impl Location {
    /// Parses a relative path string such as `"/runs/42?tab=logs#tail"`.
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let (before_frag, fragment) = match trimmed.split_once('#') {
            Some((head, frag)) => (head, (!frag.is_empty()).then(|| frag.to_string())),
            None => (trimmed, None),
        };
        let (path_part, query_part) = match before_frag.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (before_frag, None),
        };
        let segments = path_part
            .split('/')
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        let mut query = Vec::new();
        if let Some(q) = query_part {
            for pair in q.split('&').filter(|p| !p.is_empty()) {
                match pair.split_once('=') {
                    Some((k, v)) => query.push((k.to_string(), v.to_string())),
                    None => query.push((pair.to_string(), String::new())),
                }
            }
        }
        Self {
            segments,
            query,
            fragment,
            replace: false,
        }
    }

    /// Creates a location intended to push onto navigation history.
    #[must_use]
    pub fn push(raw: &str) -> Self {
        let mut loc = Self::parse(raw);
        loc.replace = false;
        loc
    }

    /// Creates a location intended to replace the current history entry.
    #[must_use]
    pub fn replace(raw: &str) -> Self {
        let mut loc = Self::parse(raw);
        loc.replace = true;
        loc
    }

    /// Looks up the first query value matching `key`.
    #[must_use]
    pub fn query_param(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find_map(|(k, v)| (k == key).then_some(v.as_str()))
    }

    /// Formats the location as a canonical leading-slash path with optional query and fragment.
    #[must_use]
    pub fn to_path_string(&self) -> String {
        let mut out = String::from("/");
        for (i, seg) in self.segments.iter().enumerate() {
            if i > 0 {
                out.push('/');
            }
            out.push_str(seg);
        }
        if !self.query.is_empty() {
            out.push('?');
            for (i, (k, v)) in self.query.iter().enumerate() {
                if i > 0 {
                    out.push('&');
                }
                out.push_str(k);
                if !v.is_empty() {
                    out.push('=');
                    out.push_str(v);
                }
            }
        }
        if let Some(frag) = &self.fragment {
            out.push('#');
            out.push_str(frag);
        }
        out
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_path_string())
    }
}

/// Centralized overridable chrome strings used by built-in components and hosts.
///
/// Defaults to clear, concise English copy so consumers can localize every
/// framework-generated label in one place without forking components or hosts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Strings {
    pub close: String,
    pub copy: String,
    pub copied: String,
    pub no_items: String,
    pub no_data: String,
    pub skip_to_content: String,
    pub search_placeholder: String,
    pub clear: String,
    pub loading: String,
    pub required: String,
    pub dismiss: String,
    pub select_placeholder: String,
    pub show_more: String,
    pub show_less: String,
    pub zoom_in: String,
    pub zoom_out: String,
    pub zoom_reset: String,
    pub fit_view: String,
    pub auto_layout: String,
}

impl Default for Strings {
    fn default() -> Self {
        Self::english()
    }
}

impl Strings {
    /// Default English host chrome copy.
    #[must_use]
    pub fn english() -> Self {
        Self {
            close: String::from("Close"),
            copy: String::from("Copy"),
            copied: String::from("Copied"),
            no_items: String::from("No items"),
            no_data: String::from("No data"),
            skip_to_content: String::from("Skip to content"),
            search_placeholder: String::from("Search…"),
            clear: String::from("Clear"),
            loading: String::from("Loading…"),
            required: String::from("Required"),
            dismiss: String::from("Dismiss"),
            select_placeholder: String::from("Select an option…"),
            show_more: String::from("Show more"),
            show_less: String::from("Show less"),
            zoom_in: String::from("Zoom in"),
            zoom_out: String::from("Zoom out"),
            zoom_reset: String::from("Reset zoom"),
            fit_view: String::from("Fit view"),
            auto_layout: String::from("Auto-layout"),
        }
    }
}
