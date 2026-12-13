use std::collections::{BTreeMap, BTreeSet};

use crate::v2::color::{Oklch, Rgb, Rgba};
use crate::v2::export::{
    CssExportOptions, export_css_bundle, export_default_css_bundle, export_default_dtcg_json,
    export_default_ts_tokens, export_dtcg_json, export_ts_tokens, theme_to_css_vars,
    write_rgba_css,
};
use crate::v2::theme::Theme;

/// Strict pure-Rust RFC 8259 JSON AST for validating `export_dtcg_json` with zero deps.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    fn as_object(&self) -> &BTreeMap<String, Json> {
        match self {
            Self::Object(map) => map,
            other => panic!("expected JSON object, got {other:?}"),
        }
    }

    fn as_array(&self) -> &[Json] {
        match self {
            Self::Array(items) => items,
            other => panic!("expected JSON array, got {other:?}"),
        }
    }

    fn as_str(&self) -> &str {
        match self {
            Self::Str(s) => s,
            other => panic!("expected JSON string, got {other:?}"),
        }
    }

    fn as_f64(&self) -> f64 {
        match self {
            Self::Number(n) => *n,
            other => panic!("expected JSON number, got {other:?}"),
        }
    }

    fn get(&self, key: &str) -> &Json {
        self.as_object()
            .get(key)
            .unwrap_or_else(|| panic!("missing JSON key `{key}`"))
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(input: &'a str) -> Result<Json, String> {
        let mut p = Self {
            bytes: input.as_bytes(),
            pos: 0,
        };
        p.skip_ws();
        let val = p.parse_value()?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(format!("trailing bytes at offset {}", p.pos));
        }
        Ok(val)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(Json::Str),
            Some(b't') => self.expect_literal(b"true", Json::Bool(true)),
            Some(b'f') => self.expect_literal(b"false", Json::Bool(false)),
            Some(b'n') => self.expect_literal(b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            other => Err(format!("unexpected byte {other:?} at offset {}", self.pos)),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at offset {}", self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected string key at offset {}", self.pos));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at offset {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            if map.insert(key.clone(), val).is_some() {
                return Err(format!("duplicate JSON object key `{key}`"));
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(map));
                }
                other => {
                    return Err(format!(
                        "expected ',' or '}}' at offset {}, found {other:?}",
                        self.pos
                    ));
                }
            }
        }
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                other => {
                    return Err(format!(
                        "expected ',' or ']' at offset {}, found {other:?}",
                        self.pos
                    ));
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // '"'
        let mut out = String::new();
        while let Some(b) = self.peek() {
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = self
                        .peek()
                        .ok_or_else(|| format!("unterminated escape at {}", self.pos))?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            if self.pos + 4 > self.bytes.len() {
                                return Err(format!("truncated \\u escape at {}", self.pos));
                            }
                            let hex = core::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                                .map_err(|_| "invalid utf8 in \\u escape".to_string())?;
                            let code = u32::from_str_radix(hex, 16)
                                .map_err(|_| format!("invalid hex `{hex}` in \\u escape"))?;
                            let ch = char::from_u32(code)
                                .ok_or_else(|| format!("invalid scalar U+{code:04X}"))?;
                            out.push(ch);
                            self.pos += 4;
                        }
                        other => {
                            return Err(format!(
                                "invalid escape byte 0x{other:02x} at {}",
                                self.pos
                            ));
                        }
                    }
                }
                0x00..=0x1F => {
                    return Err(format!(
                        "unescaped control char 0x{b:02x} at offset {}",
                        self.pos
                    ));
                }
                _ => {
                    let rest = core::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|_| "invalid utf8 in string".to_string())?;
                    let ch = rest
                        .chars()
                        .next()
                        .ok_or_else(|| "unexpected EOF in string".to_string())?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(format!("leading zero in number at offset {start}"));
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid number at offset {start}")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("missing fractional digits at offset {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("missing exponent digits at offset {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = core::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid utf8 in number".to_string())?;
        let val: f64 = text
            .parse()
            .map_err(|_| format!("unparseable float `{text}`"))?;
        Ok(Json::Number(val))
    }
}

#[test]
fn strict_rfc8259_json_parser_rejects_malformed_inputs() {
    for bad in [
        r#"{"a": 1,}"#,
        r#"[1, 2,]"#,
        r#"{"a": 1, "a": 2}"#,
        r#"{"n": 01}"#,
        r#"{"n": .5}"#,
        r#"{"n": 1.}"#,
        r#"{"n": +1}"#,
        r#"{"n": NaN}"#,
        "{\"s\": \"raw\nnewline\"}",
        r#"{"s": "\x20"}"#,
        r#"{} trailing"#,
    ] {
        assert!(
            JsonParser::parse(bad).is_err(),
            "RFC 8259 parser must reject malformed input: {bad}"
        );
    }
}

#[test]
fn rgba_css_alpha_formatting_is_deterministic_and_trims_zeros() {
    let mut s = String::new();
    write_rgba_css(&mut s, Rgba(0, 0, 0, 0));
    assert_eq!(s, "rgb(0 0 0 / 0)");

    s.clear();
    write_rgba_css(&mut s, Rgba(15, 17, 23, 255));
    assert_eq!(s, "rgb(15 17 23 / 1)");

    s.clear();
    write_rgba_css(&mut s, Rgba(0, 0, 0, 102));
    assert_eq!(s, "rgb(0 0 0 / 0.4)");

    s.clear();
    write_rgba_css(&mut s, Rgba(0, 0, 0, 143));
    assert_eq!(s, "rgb(0 0 0 / 0.561)");
}

#[test]
fn css_bundle_enforces_exact_cascade_order_options_and_tailwind_v4_bindings() {
    let default_css = export_default_css_bundle(&CssExportOptions::default());
    assert!(default_css.starts_with("/* Generated by surco-tokens. Do not edit by hand. */\n"));
    assert!(!default_css.contains("@theme inline"));

    // Verify exact 9-step cascade ordering.
    let markers = [
        ":root,\n[data-theme=\"light\"] {",
        "@media (prefers-color-scheme: dark) {\n  :root:not([data-theme=\"light\"]) {",
        "[data-theme=\"dark\"] {",
        "@media (prefers-contrast: more) {\n  :root:not([data-theme=\"dark\"]):not([data-contrast=\"standard\"]) {",
        "@media (prefers-color-scheme: dark) and (prefers-contrast: more) {\n  :root:not([data-theme=\"light\"]):not([data-contrast=\"standard\"]) {",
        "[data-theme=\"light\"][data-contrast=\"high\"] {",
        "[data-theme=\"dark\"][data-contrast=\"high\"] {",
        "[data-density=\"compact\"] {",
        "[data-density=\"default\"] {",
        "[data-density=\"comfortable\"] {",
        "@media (prefers-reduced-motion: reduce) {",
    ];
    let mut prev_pos = 0usize;
    for marker in markers {
        let pos = default_css
            .find(marker)
            .unwrap_or_else(|| panic!("missing CSS cascade block: {marker}"));
        assert!(
            pos >= prev_pos,
            "CSS cascade block out of order: `{marker}` at {pos} < {prev_pos}"
        );
        prev_pos = pos;
    }

    // `include_media_queries: false` suppresses all `@media` blocks while keeping attribute selectors.
    let no_media = export_default_css_bundle(&CssExportOptions {
        include_media_queries: false,
        ..CssExportOptions::default()
    });
    assert!(!no_media.contains("@media"));
    assert!(no_media.contains("[data-theme=\"dark\"]"));
    assert!(no_media.contains("[data-theme=\"dark\"][data-contrast=\"high\"]"));
    assert!(no_media.contains("[data-density=\"compact\"]"));

    // `include_tailwind_theme: true` emits Tailwind v4 `@theme inline` referencing only declared vars.
    let tw_css = export_default_css_bundle(&CssExportOptions {
        include_tailwind_theme: true,
        ..CssExportOptions::default()
    });
    let tw_start = tw_css
        .find("@theme inline {")
        .expect("missing @theme inline block");
    let root_end = tw_css.find("\n}\n").expect("missing :root end");
    let root_block = &tw_css[..root_end];
    let tw_block = &tw_css[tw_start..];

    let mut referenced_count = 0usize;
    for line in tw_block.lines() {
        if let Some(idx) = line.find("var(--") {
            let rest = &line[idx + 4..];
            let end = rest.find(')').expect("closing ')' in var()");
            let var_name = &rest[..end];
            assert!(
                root_block.contains(&format!("{var_name}:")),
                "Tailwind binding references undeclared CSS var `{var_name}`"
            );
            referenced_count += 1;
        }
    }
    assert!(
        referenced_count >= 100,
        "expected comprehensive Tailwind v4 mappings, got {referenced_count}"
    );
    assert!(tw_block.contains("--color-surface-raised: var(--s-surface-raised);"));
    assert!(tw_block.contains("--color-ink-primary: var(--s-ink-primary);"));
    assert!(tw_block.contains("--color-border-default: var(--s-border-default);"));
    assert!(tw_block.contains("--shadow-md: var(--s-shadow-md);"));
    assert!(tw_block.contains("--ease-standard: var(--s-ease-standard);"));

    // Custom prefix & sanitization against CSS injection.
    let custom_vars = theme_to_css_vars(&Theme::dark(), "surco");
    assert!(custom_vars.contains("color-scheme: dark;"));
    assert!(custom_vars.contains("--surco-surface-base: #101318;"));
    assert!(custom_vars.contains("--surco-surface-scrim: rgb(0 0 0 / 0.561);"));

    let empty_prefix = theme_to_css_vars(&Theme::light(), "");
    assert!(empty_prefix.contains("--surface-base: #ffffff;"));

    let sanitized = theme_to_css_vars(&Theme::dark(), "--my; } body { --app--");
    assert!(!sanitized.contains("body {"));
    assert!(sanitized.contains("--mybody--app-surface-base:"));

    // Determinism across repeated exports and custom theme support.
    let again = export_css_bundle(
        &Theme::light(),
        &Theme::dark(),
        &Theme::high_contrast_light(),
        &Theme::high_contrast_dark(),
        &CssExportOptions::default(),
    );
    assert_eq!(default_css, again);
}

#[test]
fn dtcg_json_parses_strict_rfc8259_and_roundtrips_all_themes_shadows_and_scales() {
    let json_text = export_default_dtcg_json();
    assert_eq!(
        json_text,
        export_dtcg_json(
            &Theme::light(),
            &Theme::dark(),
            &Theme::high_contrast_light(),
            &Theme::high_contrast_dark(),
        )
    );

    let root = JsonParser::parse(&json_text).expect("exported DTCG JSON must be strict RFC 8259");
    let themes = root.get("themes");

    for (key, preset) in [
        ("light", Theme::light()),
        ("dark", Theme::dark()),
        ("highContrastLight", Theme::high_contrast_light()),
        ("highContrastDark", Theme::high_contrast_dark()),
    ] {
        let theme_obj = themes.get(key);
        let base_tok = theme_obj.get("surfaces").get("base");
        assert_eq!(base_tok.get("$type").as_str(), "color");
        let val = base_tok.get("$value");
        assert_eq!(val.get("colorSpace").as_str(), "srgb");
        assert_eq!(val.get("hex").as_str(), format!("{}", preset.surfaces.base));
        assert!((val.get("alpha").as_f64() - 1.0).abs() < 1e-6);

        let comps = val.get("components").as_array();
        assert_eq!(comps.len(), 3);
        let Rgb(r, g, b) = preset.surfaces.base;
        assert!((comps[0].as_f64() - f64::from(r) / 255.0).abs() < 1e-3);
        assert!((comps[1].as_f64() - f64::from(g) / 255.0).abs() < 1e-3);
        assert!((comps[2].as_f64() - f64::from(b) / 255.0).abs() < 1e-3);

        // Verify surco.oklch extension matches Oklch::from_srgb.
        let ext = base_tok.get("$extensions").get("surco.oklch");
        let expected_oklch = Oklch::from_srgb(preset.surfaces.base);
        assert!((ext.get("l").as_f64() - f64::from(expected_oklch.l)).abs() < 1e-3);
        assert!((ext.get("c").as_f64() - f64::from(expected_oklch.c)).abs() < 1e-3);
        assert!((ext.get("h").as_f64() - f64::from(expected_oklch.h)).abs() < 0.05);

        // Verify translucent scrim preserves alpha and 6-digit hex.
        let scrim_val = theme_obj.get("surfaces").get("scrim").get("$value");
        assert_eq!(scrim_val.get("hex").as_str().len(), 7);
        assert!(scrim_val.get("alpha").as_f64() > 0.0 && scrim_val.get("alpha").as_f64() < 1.0);

        // Verify all 8 dataviz series and 8 syntax tokens exist.
        assert_eq!(theme_obj.get("dataviz").get("series").as_object().len(), 8);
        assert_eq!(theme_obj.get("syntax").as_object().len(), 8);

        // Verify polarity-specific shadows live inside each theme.
        let shadows = theme_obj.get("shadows");
        for level in ["sm", "md", "lg"] {
            let tok = shadows.get(level);
            assert_eq!(tok.get("$type").as_str(), "shadow");
            assert_eq!(tok.get("$value").as_array().len(), 2);
        }
    }

    // Light vs Dark shadows must differ faithfully (`ShadowScale::LIGHT` vs `ShadowScale::DARK`).
    assert_ne!(
        themes.get("light").get("shadows").get("md"),
        themes.get("dark").get("shadows").get("md"),
        "polarity-specific light and dark shadows must differ"
    );

    // Verify global scales.
    let scales = root.get("scales");
    assert_eq!(scales.get("typography").as_object().len(), 7);
    let body_typo = scales.get("typography").get("body");
    assert_eq!(body_typo.get("$type").as_str(), "typography");
    assert_eq!(
        body_typo.get("$value").get("fontSize").get("unit").as_str(),
        "px"
    );
    assert!(
        (body_typo
            .get("$value")
            .get("fontSize")
            .get("value")
            .as_f64()
            - 14.0)
            .abs()
            < 1e-6
    );

    let sp_lg = scales.get("spacing").get("lg");
    assert_eq!(sp_lg.get("$type").as_str(), "dimension");
    assert_eq!(sp_lg.get("$value").get("unit").as_str(), "px");
    assert!((sp_lg.get("$value").get("value").as_f64() - 16.0).abs() < 1e-6);

    let fast = scales.get("motion").get("duration").get("fast");
    assert_eq!(fast.get("$type").as_str(), "duration");
    assert_eq!(fast.get("$value").get("unit").as_str(), "ms");
    assert!((fast.get("$value").get("value").as_f64() - 120.0).abs() < 1e-6);

    let ease_std = scales.get("motion").get("easing").get("standard");
    assert_eq!(ease_std.get("$type").as_str(), "cubicBezier");
    let pts = ease_std.get("$value").as_array();
    assert_eq!(pts.len(), 4);
    assert!((pts[0].as_f64() - 0.2).abs() < 1e-6);
    assert!((pts[3].as_f64() - 1.0).abs() < 1e-6);
}

#[test]
fn ts_tokens_match_strict_ts7_contract_and_align_with_css_vars() {
    let ts = export_default_ts_tokens();
    assert_eq!(
        ts,
        export_ts_tokens(
            &Theme::light(),
            &Theme::dark(),
            &Theme::high_contrast_light(),
            &Theme::high_contrast_dark(),
        )
    );
    assert!(ts.starts_with("// Generated by surco-tokens. Do not edit by hand.\n"));

    for required in [
        "export type ThemeMode =",
        "\"high-contrast-light\"",
        "\"high-contrast-dark\"",
        "export type Tone =",
        "export type SyntaxRole =",
        "\"ty\"",
        "\"macro_name\"",
        "export type DataVizSeries = readonly [",
        "export interface SurcoThemeTokens {",
        "export const SURCO_THEMES = {",
        "} as const satisfies Record<ThemeMode, SurcoThemeTokens>;",
        "export const SURCO_CSS_VARS = {",
        "} as const;",
    ] {
        assert!(ts.contains(required), "missing TS export piece: {required}");
    }

    // Balanced delimiters check.
    let mut braces = 0i32;
    let mut brackets = 0i32;
    for ch in ts.chars() {
        match ch {
            '{' => braces += 1,
            '}' => braces -= 1,
            '[' => brackets += 1,
            ']' => brackets -= 1,
            _ => {}
        }
        assert!(braces >= 0 && brackets >= 0, "unbalanced delimiters in TS");
    }
    assert_eq!(braces, 0);
    assert_eq!(brackets, 0);

    // Every CSS custom property listed in SURCO_CSS_VARS must be declared in the default CSS bundle.
    let css = export_default_css_bundle(&CssExportOptions::default());
    let vars_start = ts
        .find("export const SURCO_CSS_VARS = {")
        .expect("SURCO_CSS_VARS");
    let vars_section = &ts[vars_start..];
    let mut checked_vars = BTreeSet::new();
    let mut rest = vars_section;
    while let Some(start) = rest.find("\"--s-") {
        let after = &rest[start + 1..];
        let end = after.find('"').expect("closing quote");
        let css_var = &after[..end];
        assert!(
            css.contains(&format!("{css_var}:")),
            "SURCO_CSS_VARS references `{css_var}` missing from default CSS bundle"
        );
        checked_vars.insert(css_var.to_string());
        rest = &after[end + 1..];
    }
    assert!(
        checked_vars.len() >= 90,
        "expected full CSS var coverage in SURCO_CSS_VARS, got {}",
        checked_vars.len()
    );
}
