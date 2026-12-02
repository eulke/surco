//! CSS and SCSS token highlighting rules.

use super::{Read, Reading, is_code};
use crate::code::lex::Kind;
use crate::line::Syntax;

impl Reading<'_> {
    /// Highlights a CSS number and an optional trailing `%` unit.
    pub(super) fn css_number(&self, at: usize) -> Read {
        if self.is_sign(Some(at + 1), "%") {
            self.through(at, at + 1, Syntax::Number)
        } else {
            self.one(at, Syntax::Number)
        }
    }

    /// Highlights CSS/SCSS sigil constructs (`#`, `.`, `@`, `$`, `-`/`--`, `:`, `!`).
    pub(super) fn css_sign(&self, at: usize) -> Read {
        match self.said(at) {
            "#" => self.css_hash(at),
            "." => self.css_dot(at),
            "@" => self.css_at_rule(at),
            "$" => self.css_scss_var(at),
            "-" => self.css_dash(at),
            ":" => self.css_colon(at),
            "!" => self.css_bang(at),
            _ => self.plain(at),
        }
    }

    /// Highlights CSS identifiers: properties, functions, media keywords, or element selectors.
    pub(super) fn css_name(&self, at: usize) -> Read {
        let end = self.css_ident_end(at);
        if self.css_starts_declaration_head(at) && self.css_has_decl_colon_after(end) {
            return self.through(at, end, Syntax::Keyword);
        }
        if self.is_sign(Some(end + 1), "(") {
            return self.through(at, end, Syntax::Function);
        }
        if end == at
            && matches!(self.said(at), "and" | "or" | "not" | "only" | "from" | "to")
            && !self.css_in_value(at)
        {
            return self.one(at, Syntax::Keyword);
        }
        if self.css_in_selector(at) {
            return self.through(at, end, Syntax::Type);
        }
        (Vec::new(), end + 1)
    }

    fn css_hash(&self, at: usize) -> Read {
        let Some(next) = self.tokens.get(at + 1) else {
            return self.plain(at);
        };
        if !matches!(next.kind, Kind::Name | Kind::Number) {
            return self.plain(at);
        }
        let end = self.css_ident_end(at + 1);
        let body = self.said(at + 1);
        let hex_len = matches!(body.len(), 3 | 4 | 6 | 8);
        if end == at + 1
            && hex_len
            && body.bytes().all(|b| b.is_ascii_hexdigit())
            && !self.css_before_open_brace(end + 1)
        {
            return self.through(at, at + 1, Syntax::Number);
        }
        self.through(at, end, Syntax::Type)
    }

    fn css_dot(&self, at: usize) -> Read {
        let Some(next) = self.tokens.get(at + 1) else {
            return self.plain(at);
        };
        let after_ident = at
            .checked_sub(1)
            .is_some_and(|prev| matches!(self.tokens[prev].kind, Kind::Name | Kind::Number));
        if next.kind == Kind::Number && !after_ident {
            return self.through(at, at + 1, Syntax::Number);
        }
        if next.kind == Kind::Name && !self.css_in_value(at) {
            let end = self.css_ident_end(at + 1);
            return self.through(at, end, Syntax::Type);
        }
        self.plain(at)
    }

    fn css_at_rule(&self, at: usize) -> Read {
        if self.is_name(at + 1) {
            let end = self.css_ident_end(at + 1);
            self.through(at, end, Syntax::Attribute)
        } else {
            self.plain(at)
        }
    }

    fn css_scss_var(&self, at: usize) -> Read {
        if self
            .tokens
            .get(at + 1)
            .is_some_and(|t| matches!(t.kind, Kind::Name | Kind::Number))
        {
            let end = self.css_ident_end(at + 1);
            self.through(at, end, Syntax::Macro)
        } else {
            self.plain(at)
        }
    }

    fn css_dash(&self, at: usize) -> Read {
        if self.is_sign(Some(at + 1), "-")
            && self
                .tokens
                .get(at + 2)
                .is_some_and(|t| matches!(t.kind, Kind::Name | Kind::Number))
        {
            let end = self.css_ident_end(at + 2);
            let syntax =
                if self.css_starts_declaration_head(at) && self.css_has_decl_colon_after(end) {
                    Syntax::Keyword
                } else {
                    Syntax::Macro
                };
            return self.through(at, end, syntax);
        }
        if self.is_name(at + 1) {
            let end = self.css_ident_end(at + 1);
            if self.css_starts_declaration_head(at) && self.css_has_decl_colon_after(end) {
                return self.through(at, end, Syntax::Keyword);
            }
            if self.is_sign(Some(end + 1), "(") {
                return self.through(at, end, Syntax::Function);
            }
        }
        self.plain(at)
    }

    fn css_colon(&self, at: usize) -> Read {
        if self.is_sign(Some(at + 1), ":") && self.is_name(at + 2) {
            let end = self.css_ident_end(at + 2);
            return self.through(at, end, Syntax::Attribute);
        }
        if self.is_name(at + 1) && !self.css_is_declaration(at + 1) {
            let end = self.css_ident_end(at + 1);
            return self.through(at, end, Syntax::Attribute);
        }
        self.plain(at)
    }

    fn css_bang(&self, at: usize) -> Read {
        let Some(name) = self
            .after(at)
            .filter(|&n| self.is_name(n) && self.said(n).eq_ignore_ascii_case("important"))
        else {
            return self.plain(at);
        };
        let has_comment = (at + 1..name).any(|idx| self.tokens[idx].kind == Kind::Comment);
        if !has_comment {
            return self.through(at, name, Syntax::Keyword);
        }
        let mut stretches = vec![(self.tokens[at].range.clone(), Syntax::Keyword)];
        for idx in at + 1..name {
            if self.tokens[idx].kind == Kind::Comment {
                stretches.push((self.tokens[idx].range.clone(), Syntax::Comment));
            }
        }
        stretches.push((self.tokens[name].range.clone(), Syntax::Keyword));
        (stretches, name + 1)
    }

    /// Extends a hyphenated CSS identifier from `end` across adjacent `-` + name/number segments.
    fn css_ident_end(&self, mut end: usize) -> usize {
        while self.is_sign(Some(end + 1), "-")
            && self
                .tokens
                .get(end + 2)
                .is_some_and(|t| matches!(t.kind, Kind::Name | Kind::Number))
        {
            end += 2;
        }
        end
    }

    /// Whether `at` can open a CSS property declaration or `@media` feature condition.
    fn css_starts_declaration_head(&self, at: usize) -> bool {
        let Some(prev) = self.before(at) else {
            return true;
        };
        match (self.tokens[prev].kind, self.said(prev)) {
            (Kind::Sign, "{" | ";" | "}") => true,
            (Kind::Sign, "(") => {
                // Allow media/supports feature conditions `(min-width: 768px)` while
                // rejecting function arguments such as `url(https://...)`.
                let Some(before) = self.before(prev) else {
                    return true;
                };
                if self.tokens[before].kind != Kind::Name {
                    return true;
                }
                matches!(self.said(before), "and" | "or" | "not" | "only")
                    || self.is_sign(self.before(before), "@")
            }
            _ => false,
        }
    }

    /// Whether `end` is followed by a single `:` that introduces a declaration value.
    fn css_has_decl_colon_after(&self, end: usize) -> bool {
        let Some(colon) = self.after(end) else {
            return false;
        };
        self.is_sign(Some(colon), ":")
            && !self.is_sign(Some(colon + 1), ":")
            && self.css_is_declaration(colon + 1)
    }

    /// Scans forward from `from` (just past `:`) to tell declarations (`;`, `}`, or matching `)`)
    /// from rule selectors (`{`).
    fn css_is_declaration(&self, from: usize) -> bool {
        let mut paren_depth = 0usize;
        for idx in from..self.tokens.len() {
            if !is_code(&self.tokens[idx]) {
                continue;
            }
            if self.tokens[idx].kind == Kind::Sign {
                match self.said(idx) {
                    "(" => paren_depth += 1,
                    ")" => {
                        if paren_depth == 0 {
                            return true;
                        }
                        paren_depth -= 1;
                    }
                    ";" | "}" if paren_depth == 0 => return true,
                    "{" if paren_depth == 0 => return false,
                    _ => {}
                }
            }
        }
        false
    }

    /// Whether scanning forward from `from` encounters `{` before `;`, `}`, or `)` at depth 0.
    fn css_before_open_brace(&self, from: usize) -> bool {
        let mut paren_depth = 0usize;
        for idx in from..self.tokens.len() {
            if !is_code(&self.tokens[idx]) {
                continue;
            }
            if self.tokens[idx].kind == Kind::Sign {
                match self.said(idx) {
                    "(" => paren_depth += 1,
                    ")" => {
                        if paren_depth == 0 {
                            return false;
                        }
                        paren_depth -= 1;
                    }
                    "{" if paren_depth == 0 => return true,
                    ";" | "}" if paren_depth == 0 => return false,
                    _ => {}
                }
            }
        }
        false
    }

    /// Whether `at` stands inside a declaration value (after `:` on the current statement).
    fn css_in_value(&self, at: usize) -> bool {
        let mut idx = at;
        let mut paren_depth = 0usize;
        while let Some(prev) = self.before(idx) {
            if self.tokens[prev].kind == Kind::Sign {
                match self.said(prev) {
                    ")" => paren_depth += 1,
                    "(" => {
                        if paren_depth == 0 {
                            return self.before(prev).is_some_and(|fn_tok| {
                                self.tokens[fn_tok].kind == Kind::Name
                                    && self.said(fn_tok).eq_ignore_ascii_case("url")
                            });
                        }
                        paren_depth -= 1;
                    }
                    "{" | "}" | ";" if paren_depth == 0 => return false,
                    ":" if paren_depth == 0 && !self.is_sign(prev.checked_sub(1), ":") => {
                        return true;
                    }
                    _ => {}
                }
            }
            idx = prev;
        }
        false
    }

    /// Whether `at` stands in a selector before `{` (and outside `@rule` preludes or declaration values).
    fn css_in_selector(&self, at: usize) -> bool {
        if self.css_in_value(at) || !self.css_before_open_brace(at + 1) {
            return false;
        }
        let mut idx = at;
        while let Some(prev) = self.before(idx) {
            if self.tokens[prev].kind == Kind::Sign {
                match self.said(prev) {
                    "@" => return false,
                    "{" | "}" | ";" => return true,
                    "(" | ")" => return false,
                    _ => {}
                }
            }
            idx = prev;
        }
        true
    }
}
