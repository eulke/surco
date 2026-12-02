//! HTML token highlighting rules, including inline `<style>` and `<script>` sub-walks.

use std::ops::Range;

use super::within;
use crate::code::lex::{DEEPEST, Kind, Language, Token};
use crate::line::Syntax;

/// Highlights HTML tokens, delegating inline `<style>` and `<script>` bodies to
/// CSS and Script highlighters with shifted byte offsets.
pub(super) fn highlight_html(
    text: &str,
    tokens: &[Token],
    depth: usize,
) -> Vec<(Range<usize>, Syntax)> {
    let mut colored = Vec::new();
    let mut at = 0usize;
    let mut in_tag = false;
    let mut in_doctype = false;
    let mut after_eq = false;
    let mut embedded: Option<(Language, &str)> = None;

    let said = |idx: usize| -> &str { &text[tokens[idx].range.clone()] };
    let is_sign = |idx: usize, s: &str| -> bool {
        tokens
            .get(idx)
            .is_some_and(|t| t.kind == Kind::Sign && &text[t.range.clone()] == s)
    };
    let is_name = |idx: usize| -> bool { tokens.get(idx).is_some_and(|t| t.kind == Kind::Name) };

    while at < tokens.len() {
        let token = &tokens[at];
        match token.kind {
            Kind::Space => {
                at += 1;
            }
            Kind::Comment => {
                colored.push((token.range.clone(), Syntax::Comment));
                at += 1;
            }
            Kind::Text => {
                colored.push((token.range.clone(), Syntax::Text));
                after_eq = false;
                at += 1;
            }
            Kind::Number => {
                if in_tag {
                    colored.push((token.range.clone(), Syntax::Number));
                    after_eq = false;
                }
                at += 1;
            }
            Kind::Sign if !in_tag && said(at) == "<" => {
                if is_sign(at + 1, "!")
                    && is_name(at + 2)
                    && said(at + 2).eq_ignore_ascii_case("doctype")
                {
                    colored.push((
                        tokens[at].range.start..tokens[at + 2].range.end,
                        Syntax::Keyword,
                    ));
                    in_tag = true;
                    in_doctype = true;
                    after_eq = false;
                    at += 3;
                } else if is_sign(at + 1, "/") && is_name(at + 2) {
                    let end = html_ident_end(text, tokens, at + 2, false);
                    colored.push((
                        tokens[at + 2].range.start..tokens[end].range.end,
                        Syntax::Type,
                    ));
                    in_tag = true;
                    in_doctype = false;
                    after_eq = false;
                    embedded = None;
                    at = end + 1;
                } else if is_name(at + 1) {
                    let end = html_ident_end(text, tokens, at + 1, false);
                    let tag_range = tokens[at + 1].range.start..tokens[end].range.end;
                    let tag_name = &text[tag_range.clone()];
                    colored.push((tag_range, Syntax::Type));
                    in_tag = true;
                    in_doctype = false;
                    after_eq = false;
                    embedded = if tag_name.eq_ignore_ascii_case("style") {
                        Some((Language::Css, "style"))
                    } else if tag_name.eq_ignore_ascii_case("script") {
                        Some((Language::Script, "script"))
                    } else {
                        None
                    };
                    at = end + 1;
                } else {
                    at += 1;
                }
            }
            Kind::Sign if !in_tag && said(at) == "&" => {
                if let Some(end) = html_entity_end(tokens, at, text) {
                    colored.push((tokens[at].range.start..tokens[end].range.end, Syntax::Macro));
                    at = end + 1;
                } else {
                    at += 1;
                }
            }
            Kind::Sign if in_tag && said(at) == ">" => {
                let self_closing = at > 0 && is_sign(at - 1, "/");
                let body_start = token.range.end;
                in_tag = false;
                in_doctype = false;
                after_eq = false;
                at += 1;
                if let Some((sub_lang, close_tag)) = embedded.take().filter(|_| !self_closing) {
                    let end_tok = find_closing_tag_token(text, tokens, at, close_tag);
                    let body_end = tokens.get(end_tok).map_or(text.len(), |t| t.range.start);
                    if body_start < body_end && depth < DEEPEST {
                        let inner = within(&text[body_start..body_end], Some(sub_lang), depth + 1);
                        colored.extend(
                            inner
                                .into_iter()
                                .map(|(r, s)| (body_start + r.start..body_start + r.end, s)),
                        );
                    }
                    at = end_tok;
                }
            }
            Kind::Sign if in_tag && said(at) == "=" => {
                after_eq = true;
                at += 1;
            }
            Kind::Name if in_tag => {
                if in_doctype {
                    colored.push((token.range.clone(), Syntax::Type));
                    at += 1;
                } else if after_eq {
                    after_eq = false;
                    at += 1;
                } else {
                    let end = html_ident_end(text, tokens, at, true);
                    colored.push((
                        tokens[at].range.start..tokens[end].range.end,
                        Syntax::Attribute,
                    ));
                    at = end + 1;
                }
            }
            _ => {
                at += 1;
            }
        }
    }

    colored
}

fn html_ident_end(text: &str, tokens: &[Token], mut end: usize, allow_dot: bool) -> usize {
    while let Some(sep) = tokens.get(end + 1) {
        if sep.kind != Kind::Sign {
            break;
        }
        let s = &text[sep.range.clone()];
        let is_sep = s == "-" || s == ":" || (allow_dot && s == ".");
        if !is_sep {
            break;
        }
        if tokens
            .get(end + 2)
            .is_some_and(|t| matches!(t.kind, Kind::Name | Kind::Number))
        {
            end += 2;
        } else {
            break;
        }
    }
    end
}

fn html_entity_end(tokens: &[Token], at: usize, text: &str) -> Option<usize> {
    let next = tokens.get(at + 1)?;
    if next.kind == Kind::Name {
        let semi = tokens.get(at + 2)?;
        return (semi.kind == Kind::Sign && &text[semi.range.clone()] == ";").then_some(at + 2);
    }
    if next.kind == Kind::Sign && &text[next.range.clone()] == "#" {
        let code = tokens.get(at + 2)?;
        if matches!(code.kind, Kind::Name | Kind::Number) {
            let semi = tokens.get(at + 3)?;
            return (semi.kind == Kind::Sign && &text[semi.range.clone()] == ";").then_some(at + 3);
        }
    }
    None
}

fn find_closing_tag_token(text: &str, tokens: &[Token], from: usize, close_tag: &str) -> usize {
    let mut idx = from;
    while idx + 2 < tokens.len() {
        if tokens[idx].kind == Kind::Sign
            && &text[tokens[idx].range.clone()] == "<"
            && tokens[idx + 1].kind == Kind::Sign
            && &text[tokens[idx + 1].range.clone()] == "/"
            && tokens[idx + 2].kind == Kind::Name
            && text[tokens[idx + 2].range.clone()].eq_ignore_ascii_case(close_tag)
            && match tokens.get(idx + 3) {
                None => true,
                Some(next) if next.kind == Kind::Space => matches!(
                    text.as_bytes().get(next.range.start),
                    Some(b' ' | b'\t' | b'\n' | b'\r')
                ),
                Some(next) if next.kind == Kind::Sign => {
                    matches!(&text[next.range.clone()], ">" | "/")
                }
                _ => false,
            }
        {
            return idx;
        }
        idx += 1;
    }
    tokens.len()
}
