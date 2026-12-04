//! Strict DAG, surface isolation, lint metadata, and purity architecture
//! guard for the `surco` workspace.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DepKind {
    Normal,
    Dev,
    Build,
}

#[derive(Debug, Clone)]
struct Dep {
    name: String,
    optional: bool,
    kind: DepKind,
    target: Option<String>,
    default_features: Option<bool>,
    features: Vec<String>,
}

#[derive(Debug, Default)]
struct Manifest {
    package: BTreeMap<String, String>,
    bin_names: Vec<String>,
    workspace_members: Vec<String>,
    workspace_package: BTreeMap<String, String>,
    workspace_deps: Vec<Dep>,
    workspace_lints_rust: BTreeMap<String, String>,
    workspace_lints_clippy: BTreeMap<String, String>,
    lints: BTreeMap<String, String>,
    features: BTreeSet<String>,
    feature_values: BTreeMap<String, Vec<String>>,
    deps: Vec<Dep>,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b'#' => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn unquote(val: &str) -> String {
    let trimmed = val.trim();
    if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn split_toml_kv(stmt: &str) -> Option<(&str, &str)> {
    let bytes = stmt.as_bytes();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b'=' => return Some((stmt[..idx].trim(), stmt[idx + 1..].trim())),
            _ => {}
        }
    }
    None
}

fn parse_string_array(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let mut item = String::new();
            let mut escaped = false;
            for c in chars.by_ref() {
                if escaped {
                    item.push(c);
                    escaped = false;
                } else if quote == '"' && c == '\\' {
                    escaped = true;
                } else if c == quote {
                    break;
                } else {
                    item.push(c);
                }
            }
            out.push(item);
        }
    }
    out
}

fn split_target_dep_parts(rest: &str) -> Option<(String, &str)> {
    let bytes = rest.as_bytes();
    let mut idx = 0;
    if let Some(&first) = bytes.first() {
        if first == b'\'' {
            idx = 1;
            while idx < bytes.len() && bytes[idx] != b'\'' {
                idx += 1;
            }
            if idx >= bytes.len() {
                return None;
            }
            idx += 1;
        } else if first == b'"' {
            idx = 1;
            let mut escaped = false;
            while idx < bytes.len() {
                if escaped {
                    escaped = false;
                } else if bytes[idx] == b'\\' {
                    escaped = true;
                } else if bytes[idx] == b'"' {
                    break;
                }
                idx += 1;
            }
            if idx >= bytes.len() {
                return None;
            }
            idx += 1;
        } else {
            while idx < bytes.len() && bytes[idx] != b'.' {
                idx += 1;
            }
        }
    }
    (idx < bytes.len() && bytes[idx] == b'.').then(|| (unquote(&rest[..idx]), &rest[idx + 1..]))
}

fn parse_dep_section(section: &str) -> Option<(DepKind, Option<String>, Option<String>)> {
    if section == "dependencies" {
        return Some((DepKind::Normal, None, None));
    }
    if section == "dev-dependencies" {
        return Some((DepKind::Dev, None, None));
    }
    if section == "build-dependencies" {
        return Some((DepKind::Build, None, None));
    }
    if let Some(sub) = section.strip_prefix("dependencies.") {
        return Some((DepKind::Normal, Some(sub.to_string()), None));
    }
    if let Some(sub) = section.strip_prefix("dev-dependencies.") {
        return Some((DepKind::Dev, Some(sub.to_string()), None));
    }
    if let Some(sub) = section.strip_prefix("build-dependencies.") {
        return Some((DepKind::Build, Some(sub.to_string()), None));
    }
    if let Some(rest) = section.strip_prefix("target.")
        && let Some((target, tail)) = split_target_dep_parts(rest)
    {
        if tail == "dependencies" {
            return Some((DepKind::Normal, None, Some(target)));
        }
        if tail == "dev-dependencies" {
            return Some((DepKind::Dev, None, Some(target)));
        }
        if tail == "build-dependencies" {
            return Some((DepKind::Build, None, Some(target)));
        }
        if let Some(sub) = tail.strip_prefix("dependencies.") {
            return Some((DepKind::Normal, Some(sub.to_string()), Some(target)));
        }
        if let Some(sub) = tail.strip_prefix("dev-dependencies.") {
            return Some((DepKind::Dev, Some(sub.to_string()), Some(target)));
        }
        if let Some(sub) = tail.strip_prefix("build-dependencies.") {
            return Some((DepKind::Build, Some(sub.to_string()), Some(target)));
        }
    }
    None
}

#[derive(Default)]
struct InlineDepAttrs {
    optional: bool,
    default_features: Option<bool>,
    features: Vec<String>,
}

fn split_top_level_commas(raw: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = raw.as_bytes();
    let mut start = 0usize;
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut depth = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                parts.push(raw[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = raw[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn parse_inline_dep(val: &str) -> InlineDepAttrs {
    let mut attrs = InlineDepAttrs::default();
    let trimmed = val.trim();
    let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return attrs;
    };
    for part in split_top_level_commas(inner) {
        let Some((k, v)) = split_toml_kv(part) else {
            continue;
        };
        match k {
            "optional" if v == "true" => attrs.optional = true,
            "default-features" if v == "true" => attrs.default_features = Some(true),
            "default-features" if v == "false" => attrs.default_features = Some(false),
            "features" => attrs.features.extend(parse_string_array(v)),
            _ => {}
        }
    }
    attrs
}

fn upsert_dep_field(
    deps: &mut Vec<Dep>,
    name: String,
    kind: DepKind,
    target: Option<String>,
    key: &str,
    val: &str,
) {
    let idx = if let Some(pos) = deps
        .iter()
        .position(|d| d.name == name && d.kind == kind && d.target == target)
    {
        pos
    } else {
        deps.push(Dep {
            name,
            optional: false,
            kind,
            target,
            default_features: None,
            features: Vec::new(),
        });
        deps.len() - 1
    };
    let dep = &mut deps[idx];
    let subkey = key.split('.').next_back().unwrap_or(key);
    match subkey {
        "optional" if val == "true" => dep.optional = true,
        "default-features" if val == "true" => dep.default_features = Some(true),
        "default-features" if val == "false" => dep.default_features = Some(false),
        "features" => {
            for f in parse_string_array(val) {
                if !dep.features.contains(&f) {
                    dep.features.push(f);
                }
            }
        }
        _ => {
            if key == dep.name || !key.contains('.') {
                let inline = parse_inline_dep(val);
                dep.optional |= inline.optional;
                if let Some(df) = inline.default_features {
                    dep.default_features = Some(df);
                }
                for f in inline.features {
                    if !dep.features.contains(&f) {
                        dep.features.push(f);
                    }
                }
            }
        }
    }
}

fn parse_manifest(path: &Path) -> Manifest {
    let raw = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut manifest = Manifest::default();
    let mut section = String::new();
    let mut pending_stmt = String::new();
    let mut bracket_depth: i32 = 0;

    let mut statements = Vec::new();
    for line in raw.lines() {
        let clean = strip_toml_comment(line).trim();
        if clean.is_empty() {
            continue;
        }
        if bracket_depth == 0 && clean.starts_with('[') && clean.ends_with(']') {
            if !pending_stmt.is_empty() {
                statements.push(std::mem::take(&mut pending_stmt));
            }
            statements.push(clean.to_string());
            continue;
        }
        if !pending_stmt.is_empty() {
            pending_stmt.push(' ');
        }
        pending_stmt.push_str(clean);
        let mut in_double = false;
        let mut in_single = false;
        let mut escaped = false;
        for b in clean.bytes() {
            if in_double {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_double = false;
                }
                continue;
            }
            if in_single {
                if b == b'\'' {
                    in_single = false;
                }
                continue;
            }
            match b {
                b'"' => in_double = true,
                b'\'' => in_single = true,
                b'[' | b'{' => bracket_depth += 1,
                b']' | b'}' => bracket_depth -= 1,
                _ => {}
            }
        }
        if bracket_depth <= 0 {
            bracket_depth = 0;
            statements.push(std::mem::take(&mut pending_stmt));
        }
    }
    if !pending_stmt.is_empty() {
        statements.push(pending_stmt);
    }

    for stmt in statements {
        if stmt.starts_with("[[") && stmt.ends_with("]]") {
            section = format!("[[{}]]", stmt[2..stmt.len() - 2].trim());
            continue;
        }
        if stmt.starts_with('[') && stmt.ends_with(']') {
            section = stmt[1..stmt.len() - 1].trim().to_string();
            if let Some((kind, Some(crate_name), target)) = parse_dep_section(&section) {
                let dep_name = unquote(&crate_name);
                if !manifest
                    .deps
                    .iter()
                    .any(|d| d.name == dep_name && d.kind == kind && d.target == target)
                {
                    manifest.deps.push(Dep {
                        name: dep_name,
                        optional: false,
                        kind,
                        target,
                        default_features: None,
                        features: Vec::new(),
                    });
                }
            }
            continue;
        }
        let Some((key, val)) = split_toml_kv(&stmt) else {
            continue;
        };
        match section.as_str() {
            "package" => {
                manifest.package.insert(key.to_string(), unquote(val));
            }
            "[[bin]]" if key == "name" => {
                manifest.bin_names.push(unquote(val));
            }
            "workspace" if key == "members" => {
                manifest.workspace_members = parse_string_array(val);
            }
            "workspace.package" => {
                manifest
                    .workspace_package
                    .insert(key.to_string(), unquote(val));
            }
            "workspace.dependencies" => {
                let dep_name = key.split('.').next().map(unquote).unwrap_or_default();
                upsert_dep_field(
                    &mut manifest.workspace_deps,
                    dep_name,
                    DepKind::Normal,
                    None,
                    key,
                    val,
                );
            }
            "workspace.lints.rust" => {
                manifest
                    .workspace_lints_rust
                    .insert(key.to_string(), unquote(val));
            }
            "workspace.lints.clippy" => {
                manifest
                    .workspace_lints_clippy
                    .insert(key.to_string(), unquote(val));
            }
            "lints" => {
                manifest.lints.insert(key.to_string(), unquote(val));
            }
            "features" => {
                let name = unquote(key);
                manifest.features.insert(name.clone());
                manifest
                    .feature_values
                    .insert(name, parse_string_array(val));
            }
            other => {
                if let Some((kind, subcrate, target)) = parse_dep_section(other) {
                    if let Some(crate_name) = subcrate {
                        let dep_name = unquote(&crate_name);
                        upsert_dep_field(&mut manifest.deps, dep_name, kind, target, key, val);
                    } else {
                        let dep_name = key.split('.').next().map(unquote).unwrap_or_default();
                        upsert_dep_field(&mut manifest.deps, dep_name, kind, target, key, val);
                    }
                }
            }
        }
    }
    manifest
}

fn crate_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let crates_root = root.join("crates");
    let mut dirs = Vec::new();
    for entry in fs::read_dir(&crates_root).expect("read crates/") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_dir() && path.join("Cargo.toml").is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            dirs.push((name, path));
        }
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    dirs
}

fn collect_non_test_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some("tests") {
                continue;
            }
            collect_non_test_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs")
            && path.file_name().and_then(|n| n.to_str()) != Some("tests.rs")
        {
            out.push(path);
        }
    }
}

fn collect_all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_all_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn strip_comments_preserving_newlines(src: &str) -> String {
    let b = src.as_bytes();
    let len = b.len();
    let mut out = Vec::with_capacity(len);
    let mut i = 0;

    while i < len {
        // Line comment
        if i + 1 < len && b[i] == b'/' && b[i + 1] == b'/' {
            out.push(b' ');
            out.push(b' ');
            i += 2;
            while i < len && b[i] != b'\n' {
                out.push(b' ');
                i += 1;
            }
            continue;
        }
        // Nested block comment
        if i + 1 < len && b[i] == b'/' && b[i + 1] == b'*' {
            out.push(b' ');
            out.push(b' ');
            i += 2;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if i + 1 < len && b[i] == b'/' && b[i + 1] == b'*' {
                    out.push(b' ');
                    out.push(b' ');
                    depth += 1;
                    i += 2;
                } else if i + 1 < len && b[i] == b'*' && b[i + 1] == b'/' {
                    out.push(b' ');
                    out.push(b' ');
                    depth -= 1;
                    i += 2;
                } else {
                    out.push(if b[i] == b'\n' { b'\n' } else { b' ' });
                    i += 1;
                }
            }
            continue;
        }
        // Raw string: r#*"..."#* / br#*"..."#* / cr#*"..."#*
        if let Some((prefix_len, hashes)) = match_raw_string_start(b, i) {
            for k in 0..prefix_len {
                out.push(b[i + k]);
            }
            i += prefix_len;
            while i < len {
                let ch = b[i];
                out.push(ch);
                i += 1;
                if ch == b'"' && i + hashes <= len && b[i..i + hashes].iter().all(|&c| c == b'#') {
                    out.extend(std::iter::repeat_n(b'#', hashes));
                    i += hashes;
                    break;
                }
            }
            continue;
        }
        // Normal/byte/C string
        let str_prefix = if b[i] == b'"' {
            Some(1)
        } else if i + 1 < len && matches!(b[i], b'b' | b'c') && b[i + 1] == b'"' {
            Some(2)
        } else {
            None
        };
        if let Some(plen) = str_prefix {
            for k in 0..plen {
                out.push(b[i + k]);
            }
            i += plen;
            let mut escaped = false;
            while i < len {
                let ch = b[i];
                out.push(ch);
                i += 1;
                if escaped {
                    escaped = false;
                } else if ch == b'\\' {
                    escaped = true;
                } else if ch == b'"' {
                    break;
                }
            }
            continue;
        }
        // Char literal vs lifetime: `'x'` or `'\...'`
        if b[i] == b'\''
            && let Some(end) = match_char_literal_end(b, i)
        {
            while i <= end {
                out.push(b[i]);
                i += 1;
            }
            continue;
        }
        out.push(b[i]);
        i += 1;
    }

    String::from_utf8(out).expect("valid UTF-8 after newline-preserving comment strip")
}

fn match_raw_string_start(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let len = b.len();
    let start = if b[i] == b'r' {
        if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
            return None;
        }
        i + 1
    } else if i + 1 < len && matches!(b[i], b'b' | b'c') && b[i + 1] == b'r' {
        if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
            return None;
        }
        i + 2
    } else {
        return None;
    };
    let mut j = start;
    while j < len && b[j] == b'#' {
        j += 1;
    }
    if j < len && b[j] == b'"' {
        Some((j + 1 - i, j - start))
    } else {
        None
    }
}

fn match_char_literal_end(b: &[u8], i: usize) -> Option<usize> {
    let len = b.len();
    if i + 2 >= len {
        return None;
    }
    if b[i + 1] == b'\\' {
        let mut j = i + 2;
        if j < len && b[j] == b'\'' {
            j += 1;
        }
        while j < len && b[j] != b'\n' {
            if b[j] == b'\'' {
                return Some(j);
            }
            j += 1;
        }
        None
    } else {
        // UTF-8 single scalar followed immediately by `'`
        let rest = std::str::from_utf8(&b[i + 1..]).ok()?;
        let ch = rest.chars().next()?;
        let next = i + 1 + ch.len_utf8();
        if next < len && b[next] == b'\'' {
            Some(next)
        } else {
            None
        }
    }
}

fn strip_cfg_test_items(src: &str) -> String {
    let mut bytes = src.as_bytes().to_vec();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        // Skip strings/char literals so `#[cfg(test)]` inside a string literal isn't treated as an attribute
        if let Some((plen, hashes)) = match_raw_string_start(&bytes, i) {
            i += plen;
            while i < len {
                if bytes[i] == b'"'
                    && i + hashes <= len
                    && bytes[i + 1..i + 1 + hashes].iter().all(|&c| c == b'#')
                {
                    i += 1 + hashes;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'"' {
            i += 1;
            let mut esc = false;
            while i < len {
                if esc {
                    esc = false;
                } else if bytes[i] == b'\\' {
                    esc = true;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if let Some(attr_end) = match_cfg_test_attr(&bytes, i) {
            let mut j = attr_end;
            // Skip whitespace and chained attributes on the same item
            loop {
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j + 1 < len && bytes[j] == b'#' && bytes[j + 1] == b'[' {
                    let mut depth = 0usize;
                    while j < len {
                        if bytes[j] == b'[' {
                            depth += 1;
                        } else if bytes[j] == b']' {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        j += 1;
                    }
                    continue;
                }
                break;
            }

            // Scan item until `;` at paren/bracket depth 0, or balanced `{ ... }`
            let mut paren_depth = 0usize;
            let mut item_end = j;
            while item_end < len {
                if let Some((plen, hashes)) = match_raw_string_start(&bytes, item_end) {
                    item_end += plen;
                    while item_end < len {
                        if bytes[item_end] == b'"'
                            && item_end + hashes <= len
                            && bytes[item_end + 1..item_end + 1 + hashes]
                                .iter()
                                .all(|&c| c == b'#')
                        {
                            item_end += 1 + hashes;
                            break;
                        }
                        item_end += 1;
                    }
                    continue;
                }
                if bytes[item_end] == b'"' {
                    item_end += 1;
                    let mut esc = false;
                    while item_end < len {
                        if esc {
                            esc = false;
                        } else if bytes[item_end] == b'\\' {
                            esc = true;
                        } else if bytes[item_end] == b'"' {
                            item_end += 1;
                            break;
                        }
                        item_end += 1;
                    }
                    continue;
                }
                if bytes[item_end] == b'\''
                    && let Some(end) = match_char_literal_end(&bytes, item_end)
                {
                    item_end = end + 1;
                    continue;
                }
                match bytes[item_end] {
                    b'(' | b'[' => {
                        paren_depth += 1;
                        item_end += 1;
                    }
                    b')' | b']' => {
                        paren_depth = paren_depth.saturating_sub(1);
                        item_end += 1;
                    }
                    b';' if paren_depth == 0 => {
                        item_end += 1;
                        break;
                    }
                    b'{' if paren_depth == 0 => {
                        let mut brace_depth = 0usize;
                        while item_end < len {
                            if let Some((plen, hashes)) = match_raw_string_start(&bytes, item_end) {
                                item_end += plen;
                                while item_end < len {
                                    if bytes[item_end] == b'"'
                                        && item_end + hashes <= len
                                        && bytes[item_end + 1..item_end + 1 + hashes]
                                            .iter()
                                            .all(|&c| c == b'#')
                                    {
                                        item_end += 1 + hashes;
                                        break;
                                    }
                                    item_end += 1;
                                }
                                continue;
                            }
                            if bytes[item_end] == b'"' {
                                item_end += 1;
                                let mut esc = false;
                                while item_end < len {
                                    if esc {
                                        esc = false;
                                    } else if bytes[item_end] == b'\\' {
                                        esc = true;
                                    } else if bytes[item_end] == b'"' {
                                        item_end += 1;
                                        break;
                                    }
                                    item_end += 1;
                                }
                                continue;
                            }
                            if bytes[item_end] == b'\''
                                && let Some(end) = match_char_literal_end(&bytes, item_end)
                            {
                                item_end = end + 1;
                                continue;
                            }
                            if bytes[item_end] == b'{' {
                                brace_depth += 1;
                            } else if bytes[item_end] == b'}' {
                                brace_depth -= 1;
                                if brace_depth == 0 {
                                    item_end += 1;
                                    break;
                                }
                            }
                            item_end += 1;
                        }
                        break;
                    }
                    _ => item_end += 1,
                }
            }
            for byte in &mut bytes[i..item_end] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
            i = item_end;
            continue;
        }
        i += 1;
    }

    String::from_utf8(bytes).expect("valid UTF-8 after cfg(test) strip")
}

fn match_cfg_test_attr(b: &[u8], i: usize) -> Option<usize> {
    if i + 1 >= b.len() || b[i] != b'#' || b[i + 1] != b'[' {
        return None;
    }
    let mut j = i + 2;
    while j < b.len() && b[j] != b']' {
        if b[j] == b'[' {
            return None;
        }
        j += 1;
    }
    if j >= b.len() {
        return None;
    }
    let inside: String = std::str::from_utf8(&b[i + 2..j])
        .ok()?
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    (inside == "cfg(test)").then_some(j + 1)
}

fn strip_comments_and_cfg_test(src: &str) -> String {
    strip_cfg_test_items(&strip_comments_preserving_newlines(src))
}

fn strip_strings_preserving_newlines(src: &str) -> String {
    let b = src.as_bytes();
    let len = b.len();
    let mut out = Vec::with_capacity(len);
    let mut i = 0;
    while i < len {
        if let Some((plen, hashes)) = match_raw_string_start(b, i) {
            for k in 0..plen {
                out.push(if b[i + k] == b'\n' { b'\n' } else { b' ' });
            }
            i += plen;
            while i < len {
                let ch = b[i];
                out.push(if ch == b'\n' { b'\n' } else { b' ' });
                i += 1;
                if ch == b'"' && i + hashes <= len && b[i..i + hashes].iter().all(|&c| c == b'#') {
                    out.extend(std::iter::repeat_n(b' ', hashes));
                    i += hashes;
                    break;
                }
            }
            continue;
        }
        let str_prefix = if b[i] == b'"' {
            Some(1)
        } else if i + 1 < len && matches!(b[i], b'b' | b'c') && b[i + 1] == b'"' {
            Some(2)
        } else {
            None
        };
        if let Some(plen) = str_prefix {
            for k in 0..plen {
                out.push(if b[i + k] == b'\n' { b'\n' } else { b' ' });
            }
            i += plen;
            let mut esc = false;
            while i < len {
                let ch = b[i];
                out.push(if ch == b'\n' { b'\n' } else { b' ' });
                i += 1;
                if esc {
                    esc = false;
                } else if ch == b'\\' {
                    esc = true;
                } else if ch == b'"' {
                    break;
                }
            }
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).expect("valid UTF-8 after string strip")
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_ident(haystack: &str, needle: &str) -> bool {
    let hb = haystack.as_bytes();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_char(hb[abs - 1]);
        let after = abs + needle.len();
        let after_ok = after >= hb.len() || !is_ident_char(hb[after]);
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn contains_prefix_ident(haystack: &str, prefix: &str) -> bool {
    let hb = haystack.as_bytes();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(prefix) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_char(hb[abs - 1]);
        if before_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn contains_ident_phrase(haystack: &str, phrase: &str) -> bool {
    let hb = haystack.as_bytes();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(phrase) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_char(hb[abs - 1]);
        let after = abs + phrase.len();
        let after_ok = after >= hb.len() || !is_ident_char(hb[after]);
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn collapse_ascii_whitespace(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut prev_ws = false;
    for ch in src.chars() {
        if ch.is_ascii_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

fn scan_forbidden_allow_attrs(file: &Path, code_only: &str, is_surco_test: bool) -> Vec<String> {
    let mut violations = Vec::new();
    let bytes = code_only.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut line = 1usize;

    while i < len {
        if bytes[i] == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        let attr_info =
            if i + 2 < len && bytes[i] == b'#' && bytes[i + 1] == b'!' && bytes[i + 2] == b'[' {
                Some((true, i + 3))
            } else if i + 1 < len && bytes[i] == b'#' && bytes[i + 1] == b'[' {
                Some((false, i + 2))
            } else {
                None
            };
        let Some((is_inner, body_start)) = attr_info else {
            i += 1;
            continue;
        };

        let attr_line = line;
        let mut j = body_start;
        let mut depth = 1usize;
        while j < len && depth > 0 {
            match bytes[j] {
                b'[' => depth += 1,
                b']' => depth -= 1,
                b'\n' => line += 1,
                _ => {}
            }
            j += 1;
        }
        if depth == 0 {
            let inside = &code_only[body_start..j - 1];
            let compact: String = inside
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect();
            if compact.contains("allow(") {
                if compact.contains("unsafe_code") {
                    violations.push(format!(
                        "{}:{}: forbidden `{}` allow for `unsafe_code`",
                        file.display(),
                        attr_line,
                        if is_inner { "#![...]" } else { "#[...]" }
                    ));
                }
                let allowed_cfg_test_unreachable =
                    compact == "cfg_attr(test,allow(clippy::unreachable))";
                if !allowed_cfg_test_unreachable {
                    let forbidden_lints: &[&str] = if is_inner || !is_surco_test {
                        &[
                            "clippy::unwrap_used",
                            "clippy::expect_used",
                            "clippy::panic",
                            "clippy::unreachable",
                        ]
                    } else {
                        &[
                            "clippy::unwrap_used",
                            "clippy::expect_used",
                            "clippy::unreachable",
                        ]
                    };
                    for lint in forbidden_lints {
                        if compact.contains(lint) {
                            violations.push(format!(
                                "{}:{}: forbidden `{}` allow for `{lint}`",
                                file.display(),
                                attr_line,
                                if is_inner { "#![...]" } else { "#[...]" }
                            ));
                        }
                    }
                }
            }
        }
        i = j;
    }

    violations
}

fn scan_forbidden_std_imports(file: &Path, code_only: &str) -> Vec<String> {
    let mut violations = Vec::new();
    let forbidden_mods = ["io", "fs", "net", "process", "env", "os"];
    let bytes = code_only.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut line = 1usize;

    while i < len {
        if bytes[i] == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(b"std")
            && (i == 0 || !is_ident_char(bytes[i - 1]))
            && (i + 3 >= len || !is_ident_char(bytes[i + 3]))
        {
            let mut j = i + 3;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j + 1 < len && bytes[j] == b':' && bytes[j + 1] == b':' {
                j += 2;
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && bytes[j] == b'{' {
                    let brace_start = j + 1;
                    let mut depth = 1usize;
                    let mut k = brace_start;
                    while k < len && depth > 0 {
                        match bytes[k] {
                            b'{' => depth += 1,
                            b'}' => depth -= 1,
                            _ => {}
                        }
                        k += 1;
                    }
                    let inside_end = if depth == 0 { k - 1 } else { k };
                    let inside = &code_only[brace_start..inside_end];
                    for mod_name in forbidden_mods {
                        if contains_ident(inside, mod_name) {
                            violations.push(format!(
                                "{}:{}: forbidden `std::{{...{mod_name}...}}` import",
                                file.display(),
                                line
                            ));
                        }
                    }
                } else {
                    let rest = &bytes[j..];
                    for mod_name in forbidden_mods {
                        if rest.starts_with(mod_name.as_bytes())
                            && (mod_name.len() >= rest.len()
                                || !is_ident_char(rest[mod_name.len()]))
                        {
                            violations.push(format!(
                                "{}:{}: forbidden `std::{mod_name}` usage",
                                file.display(),
                                line
                            ));
                        }
                    }
                }
            }
        }
        i += 1;
    }

    violations
}

fn scan_forbidden_ansi_escapes(file: &Path, cleaned: &str) -> Vec<String> {
    let mut violations = Vec::new();
    for (line_idx, line) in cleaned.lines().enumerate() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("\\x1b") {
            violations.push(format!(
                "{}:{}: forbidden ANSI hex escape `\\x1b`",
                file.display(),
                line_idx + 1
            ));
        }
        let mut rest = line;
        while let Some(pos) = rest.find("\\u{") {
            let after = &rest[pos + 3..];
            if let Some(end) = after.find('}') {
                let hex = &after[..end];
                if !hex.is_empty() && hex.len() <= 6 && u32::from_str_radix(hex, 16) == Ok(0x1b) {
                    violations.push(format!(
                        "{}:{}: forbidden ANSI unicode escape `\\u{{{hex}}}`",
                        file.display(),
                        line_idx + 1
                    ));
                }
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
    }
    violations
}

fn scan_crate_sources(
    crate_dir: &Path,
    forbidden_substrings: &[&str],
    yunta_vocab: bool,
) -> Vec<String> {
    let mut files = Vec::new();
    let src_dir = crate_dir.join("src");
    if src_dir.is_dir() {
        collect_non_test_rs_files(&src_dir, &mut files);
    }
    let mut violations = Vec::new();
    for file in files {
        let raw = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let cleaned = strip_comments_and_cfg_test(&raw);
        for (line_idx, line) in cleaned.lines().enumerate() {
            for &pat in forbidden_substrings {
                if line.contains(pat) {
                    violations.push(format!(
                        "{}:{}: forbidden pattern `{pat}`",
                        file.display(),
                        line_idx + 1
                    ));
                }
            }
            if yunta_vocab {
                for ident in ["Standing", "Furrow", "Ribbon", "NodeTable", "AtAGlance"] {
                    if contains_ident(line, ident) {
                        violations.push(format!(
                            "{}:{}: forbidden Yunta domain identifier `{ident}`",
                            file.display(),
                            line_idx + 1
                        ));
                    }
                }
                for prefix in ["YUNTA_", "yunta_"] {
                    if contains_prefix_ident(line, prefix) {
                        violations.push(format!(
                            "{}:{}: forbidden Yunta prefix `{prefix}`",
                            file.display(),
                            line_idx + 1
                        ));
                    }
                }
                if line.contains("\"yunta\"") {
                    violations.push(format!(
                        "{}:{}: forbidden literal \"yunta\"",
                        file.display(),
                        line_idx + 1
                    ));
                }
            }
        }
    }
    violations
}

fn extract_deny_blocks(compact: &str) -> Vec<&str> {
    compact
        .split("#![deny(")
        .skip(1)
        .filter_map(|rest| rest.split_once(")]").map(|(block, _)| block))
        .collect()
}

fn deny_blocks_contain_lint(blocks: &[&str], required: &str) -> bool {
    blocks
        .iter()
        .any(|block| block.split(',').any(|item| item == required))
}

#[test]
fn workspace_lints_and_metadata_are_enforced_across_every_crate() {
    const EXPECTED_CRATES: [&str; 9] = [
        "surco-cli",
        "surco-core",
        "surco-desktop",
        "surco-markdown",
        "surco-studio",
        "surco-test",
        "surco-tokens",
        "surco-tui",
        "surco-web",
    ];

    let root = workspace_root();
    let root_manifest = parse_manifest(&root.join("Cargo.toml"));

    assert_eq!(
        root_manifest
            .workspace_package
            .get("rust-version")
            .map(String::as_str),
        Some("1.98")
    );
    assert_eq!(
        root_manifest
            .workspace_package
            .get("license")
            .map(String::as_str),
        Some("Apache-2.0")
    );
    assert_eq!(
        root_manifest
            .workspace_package
            .get("publish")
            .map(String::as_str),
        Some("false")
    );
    assert_eq!(
        root_manifest
            .workspace_lints_rust
            .get("unsafe_code")
            .map(String::as_str),
        Some("forbid")
    );
    for lint in ["unwrap_used", "expect_used", "panic", "unreachable"] {
        assert_eq!(
            root_manifest
                .workspace_lints_clippy
                .get(lint)
                .map(String::as_str),
            Some("deny"),
            "missing workspace clippy deny for {lint}"
        );
    }

    let crates = crate_dirs(&root);
    let discovered_names: Vec<&str> = crates.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        discovered_names, EXPECTED_CRATES,
        "workspace crates/* directories must match the exact 9-crate set"
    );

    let mut sorted_members = root_manifest.workspace_members.clone();
    sorted_members.sort();
    let expected_members: Vec<String> = EXPECTED_CRATES
        .iter()
        .map(|name| format!("crates/{name}"))
        .collect();
    assert_eq!(
        sorted_members, expected_members,
        "root [workspace].members must match the exact 9-crate set"
    );
    assert_eq!(
        root_manifest.workspace_members.len(),
        EXPECTED_CRATES.len(),
        "root [workspace].members must not contain duplicate entries"
    );

    let member_set: BTreeSet<&str> = root_manifest
        .workspace_members
        .iter()
        .map(String::as_str)
        .collect();

    let mut violations = Vec::new();
    for (dir_name, path) in &crates {
        let rel = format!("crates/{dir_name}");
        assert!(
            member_set.contains(rel.as_str()),
            "{rel} exists on disk but is missing from [workspace] members"
        );
        let manifest = parse_manifest(&path.join("Cargo.toml"));
        assert_eq!(
            manifest
                .package
                .get("rust-version.workspace")
                .map(String::as_str),
            Some("true"),
            "{dir_name}: rust-version.workspace must be true"
        );
        assert_eq!(
            manifest
                .package
                .get("license.workspace")
                .map(String::as_str),
            Some("true"),
            "{dir_name}: license.workspace must be true"
        );
        assert_eq!(
            manifest.package.get("publish").map(String::as_str),
            Some("false"),
            "{dir_name}: publish must be false"
        );
        assert_eq!(
            manifest.lints.get("workspace").map(String::as_str),
            Some("true"),
            "{dir_name}: [lints] workspace = true required"
        );

        let is_surco_test = dir_name == "surco-test";
        violations.extend(scan_crate_sources(path, &[], true));
        for root_file in [path.join("src/lib.rs"), path.join("src/main.rs")] {
            if !root_file.is_file() {
                continue;
            }
            let raw = fs::read_to_string(&root_file)
                .unwrap_or_else(|e| panic!("{}: {e}", root_file.display()));
            let stripped = strip_strings_preserving_newlines(&strip_comments_and_cfg_test(&raw));
            let compact: String = stripped
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect();
            if !compact.contains("#![forbid(unsafe_code)]") {
                violations.push(format!(
                    "{}: missing explicit `#![forbid(unsafe_code)]`",
                    root_file.display()
                ));
            }
            let deny_blocks = extract_deny_blocks(&compact);
            for required in [
                "clippy::unwrap_used",
                "clippy::expect_used",
                "clippy::panic",
                "clippy::unreachable",
            ] {
                if !deny_blocks_contain_lint(&deny_blocks, required) {
                    violations.push(format!(
                        "{}: missing `{required}` in crate-root `#![deny(...)]`",
                        root_file.display()
                    ));
                }
            }
        }
        let mut files = Vec::new();
        if path.join("src").is_dir() {
            collect_non_test_rs_files(&path.join("src"), &mut files);
        }
        for file in files {
            let raw =
                fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let code_only = strip_strings_preserving_newlines(&strip_comments_and_cfg_test(&raw));
            violations.extend(scan_forbidden_allow_attrs(&file, &code_only, is_surco_test));
            for (idx, line) in code_only.lines().enumerate() {
                if contains_ident(line, "unsafe") {
                    violations.push(format!(
                        "{}:{}: forbidden `unsafe` keyword in non-test source",
                        file.display(),
                        idx + 1
                    ));
                }
            }
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn surco_tokens_has_zero_required_external_deps_and_pure_source() {
    let root = workspace_root();
    let tokens_dir = root.join("crates/surco-tokens");
    let manifest = parse_manifest(&tokens_dir.join("Cargo.toml"));

    for dep in &manifest.deps {
        assert_eq!(
            dep.kind,
            DepKind::Normal,
            "surco-tokens must have zero dev/build deps, found {dep:?}"
        );
        assert!(
            dep.name == "serde" && dep.optional,
            "surco-tokens may only depend on optional serde, found {dep:?}"
        );
    }

    let mut violations = scan_crate_sources(
        &tokens_dir,
        &[
            "std::io",
            "std::fs",
            "std::net",
            "std::process",
            "std::env",
            "std::os::",
            "crossterm",
            "ratatui",
            "tokio",
            "\\x1b",
            "\\u{1b}",
            "\\033",
            "\\e",
            "<html",
            "<!DOCTYPE",
            "--s-",
        ],
        true,
    );
    let mut files = Vec::new();
    collect_non_test_rs_files(&tokens_dir.join("src"), &mut files);
    for file in files {
        let raw = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let cleaned = strip_comments_and_cfg_test(&raw);
        let code_only = strip_strings_preserving_newlines(&cleaned);
        violations.extend(scan_forbidden_std_imports(&file, &code_only));
        violations.extend(scan_forbidden_ansi_escapes(&file, &cleaned));
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn surco_core_is_pure_and_free_of_io_platform_ansi_html_tui_and_yunta_vocab() {
    let root = workspace_root();
    let core_dir = root.join("crates/surco-core");
    let manifest = parse_manifest(&core_dir.join("Cargo.toml"));

    let allowed: BTreeSet<&str> = ["surco-tokens", "serde", "unicode-width", "strsim", "clap"]
        .into_iter()
        .collect();
    for dep in &manifest.deps {
        assert_eq!(
            dep.kind,
            DepKind::Normal,
            "surco-core must have zero dev/build deps, found {dep:?}"
        );
        assert!(
            allowed.contains(dep.name.as_str()),
            "unexpected dependency in surco-core: {}",
            dep.name
        );
        if dep.name == "clap" {
            assert!(dep.optional, "clap in surco-core must be optional");
        }
    }

    let mut violations = scan_crate_sources(
        &core_dir,
        &[
            "std::io",
            "std::fs",
            "std::net",
            "std::process",
            "std::env",
            "std::os::",
            "crossterm",
            "ratatui",
            "tokio",
            "console",
            "indicatif",
            "nix",
            "\\x1b",
            "\\u{1b}",
            "\\033",
            "\\e",
            "<html",
            "<!DOCTYPE",
            "<style",
            "<svg",
            "--s-",
        ],
        true,
    );
    let mut files = Vec::new();
    collect_non_test_rs_files(&core_dir.join("src"), &mut files);
    for file in files {
        let raw = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let cleaned = strip_comments_and_cfg_test(&raw);
        let code_only = strip_strings_preserving_newlines(&cleaned);
        violations.extend(scan_forbidden_std_imports(&file, &code_only));
        violations.extend(scan_forbidden_ansi_escapes(&file, &cleaned));
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn surco_cli_gates_crossterm_behind_interact_and_forbids_tui_or_yunta_vocab() {
    let root = workspace_root();
    let cli_dir = root.join("crates/surco-cli");
    let manifest = parse_manifest(&cli_dir.join("Cargo.toml"));

    let allowed: BTreeSet<&str> = ["surco-tokens", "surco-core", "clap", "crossterm", "nix"]
        .into_iter()
        .collect();
    for dep in &manifest.deps {
        assert!(
            allowed.contains(dep.name.as_str()),
            "surco-cli may not depend on `{}`",
            dep.name
        );
        if matches!(dep.name.as_str(), "clap" | "crossterm" | "nix") {
            assert!(dep.optional, "`{}` in surco-cli must be optional", dep.name);
        }
        if dep.name == "nix" {
            assert_eq!(
                dep.target.as_deref(),
                Some("cfg(unix)"),
                "nix in surco-cli must be strictly gated under [target.'cfg(unix)'.dependencies]"
            );
        }
    }

    assert_eq!(
        manifest.feature_values.get("default").map(Vec::as_slice),
        Some(["interact".to_string()].as_slice()),
        "surco-cli default feature must be [\"interact\"]"
    );
    assert_eq!(
        manifest.feature_values.get("interact").map(Vec::as_slice),
        Some(["dep:crossterm".to_string(), "dep:nix".to_string()].as_slice()),
        "surco-cli interact feature must be [\"dep:crossterm\", \"dep:nix\"]"
    );
    for (feat, vals) in &manifest.feature_values {
        if feat != "default" && feat != "interact" {
            for val in vals {
                assert!(
                    !val.contains("crossterm") && !val.contains("nix") && val != "interact",
                    "non-interact feature `{feat}` must not pull `{val}`"
                );
            }
        }
    }

    // Verify `--no-default-features` resolves zero crossterm/TUI/async deps.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let tree_out = Command::new(&cargo)
        .current_dir(&root)
        .args([
            "tree",
            "-p",
            "surco-cli",
            "--no-default-features",
            "--locked",
            "--offline",
        ])
        .output()
        .expect("run cargo tree -p surco-cli --no-default-features");
    assert!(
        tree_out.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&tree_out.stderr)
    );
    let tree_text = String::from_utf8_lossy(&tree_out.stdout);
    for forbidden_crate in [
        "crossterm",
        "ratatui",
        "tokio",
        "futures-core",
        "console",
        "nix",
        "indicatif",
    ] {
        assert!(
            !tree_text.lines().any(|line| {
                line.split_whitespace().any(|tok| {
                    tok == forbidden_crate || tok.starts_with(&format!("{forbidden_crate} "))
                }) || contains_ident(line, forbidden_crate)
            }),
            "surco-cli --no-default-features resolved forbidden `{forbidden_crate}`:\n{tree_text}"
        );
    }

    // Verify default features resolve `crossterm` (via `interact`) and zero TUI/async/unix deps.
    let default_tree_out = Command::new(&cargo)
        .current_dir(&root)
        .args(["tree", "-p", "surco-cli", "--locked", "--offline"])
        .output()
        .expect("run cargo tree -p surco-cli");
    assert!(
        default_tree_out.status.success(),
        "cargo tree -p surco-cli failed: {}",
        String::from_utf8_lossy(&default_tree_out.stderr)
    );
    let default_tree_text = String::from_utf8_lossy(&default_tree_out.stdout);
    assert!(
        default_tree_text
            .lines()
            .any(|line| contains_ident(line, "crossterm")),
        "surco-cli default build must resolve `crossterm` via `interact`:\n{default_tree_text}"
    );
    for forbidden_crate in ["ratatui", "tokio", "futures-core", "console", "indicatif"] {
        assert!(
            !default_tree_text.lines().any(|line| {
                line.split_whitespace().any(|tok| {
                    tok == forbidden_crate || tok.starts_with(&format!("{forbidden_crate} "))
                }) || contains_ident(line, forbidden_crate)
            }),
            "surco-cli default build resolved forbidden `{forbidden_crate}`:\n{default_tree_text}"
        );
    }

    let win_tree_out = Command::new(&cargo)
        .current_dir(&root)
        .args([
            "tree",
            "-p",
            "surco-cli",
            "--target",
            "x86_64-pc-windows-msvc",
            "-f",
            "{p}",
            "--locked",
            "--offline",
        ])
        .output()
        .expect("run cargo tree -p surco-cli windows target");
    assert!(
        win_tree_out.status.success(),
        "cargo tree -p surco-cli windows target failed: {}",
        String::from_utf8_lossy(&win_tree_out.stderr)
    );
    let win_tree_text = String::from_utf8_lossy(&win_tree_out.stdout);
    assert!(
        !win_tree_text.lines().any(|l| contains_ident(l, "nix")),
        "surco-cli Windows target pulled `nix`:\n{win_tree_text}"
    );

    // Verify `lib.rs` gates `pub mod interact;` behind `#[cfg(feature = "interact")]`.
    let lib_raw =
        fs::read_to_string(cli_dir.join("src/lib.rs")).expect("read surco-cli/src/lib.rs");
    let lib_code = strip_comments_and_cfg_test(&lib_raw);
    let lib_norm = collapse_ascii_whitespace(&lib_code);
    assert!(
        lib_norm.contains("#[cfg(feature = \"interact\")] pub mod interact;"),
        "surco-cli/src/lib.rs must gate `pub mod interact;` behind `#[cfg(feature = \"interact\")]`"
    );

    let mut violations = scan_crate_sources(
        &cli_dir,
        &["ratatui", "tokio", "console", "indicatif"],
        true,
    );
    let interact_dir = cli_dir.join("src/interact");
    let host_rs = interact_dir.join("host.rs");
    let lib_path = cli_dir.join("src/lib.rs");
    let mut files = Vec::new();
    collect_non_test_rs_files(&cli_dir.join("src"), &mut files);
    for file in files {
        let raw = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let cleaned = strip_comments_and_cfg_test(&raw);
        let code_only = strip_strings_preserving_newlines(&cleaned);
        let normalized = collapse_ascii_whitespace(&code_only);
        if file != host_rs {
            for (line_idx, line) in cleaned.lines().enumerate() {
                if contains_ident(line, "nix") {
                    violations.push(format!(
                        "{}:{}: `nix` is only permitted inside #[cfg(unix)] blocks in src/interact/host.rs",
                        file.display(),
                        line_idx + 1
                    ));
                }
            }
        } else {
            assert!(
                normalized.contains("#[cfg(unix)]"),
                "src/interact/host.rs must guard `nix` with #[cfg(unix)]"
            );
            for (line_idx, line) in code_only.lines().enumerate() {
                if contains_ident(line, "nix") {
                    let prefix: String = code_only
                        .lines()
                        .take(line_idx)
                        .collect::<Vec<_>>()
                        .join("\n");
                    assert!(
                        prefix.contains("#[cfg(unix)]"),
                        "{}:{}: `nix` must appear inside #[cfg(unix)] block",
                        file.display(),
                        line_idx + 1
                    );
                }
            }
        }
        if !file.starts_with(&interact_dir) {
            for (line_idx, line) in cleaned.lines().enumerate() {
                if line.contains("crossterm") {
                    violations.push(format!(
                        "{}:{}: `crossterm` is only allowed inside src/interact/**",
                        file.display(),
                        line_idx + 1
                    ));
                }
            }
            if file != lib_path && contains_ident_phrase(&normalized, "mod interact") {
                violations.push(format!(
                    "{}: unexpected `mod interact` outside lib.rs",
                    file.display()
                ));
            }
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn surco_tui_isolates_surco_cli_gates_nix_to_unix_and_keeps_default_sync() {
    let root = workspace_root();
    let root_manifest = parse_manifest(&root.join("Cargo.toml"));
    let ws_cli = root_manifest
        .workspace_deps
        .iter()
        .find(|d| d.name == "surco-cli")
        .expect("surco-cli in [workspace.dependencies]");
    assert_eq!(
        ws_cli.default_features,
        Some(false),
        "workspace dep `surco-cli` must set `default-features = false`"
    );

    let tui_dir = root.join("crates/surco-tui");
    let manifest = parse_manifest(&tui_dir.join("Cargo.toml"));

    let allowed_normal: BTreeSet<&str> = [
        "surco-tokens",
        "surco-core",
        "surco-cli",
        "ratatui",
        "crossterm",
        "tokio",
        "futures-core",
        "nix",
    ]
    .into_iter()
    .collect();
    let allowed_dev: BTreeSet<&str> = ["vt100", "tempfile"].into_iter().collect();

    for dep in &manifest.deps {
        match dep.kind {
            DepKind::Normal => assert!(
                allowed_normal.contains(dep.name.as_str()),
                "unexpected dependency in surco-tui: {dep:?}"
            ),
            DepKind::Dev => assert!(
                allowed_dev.contains(dep.name.as_str()),
                "unexpected dev-dependency in surco-tui (must never depend on surco-test): {dep:?}"
            ),
            DepKind::Build => panic!("surco-tui must have zero build-dependencies, found {dep:?}"),
        }
    }

    let cli_dep = manifest
        .deps
        .iter()
        .find(|d| d.name == "surco-cli" && d.kind == DepKind::Normal)
        .expect("surco-cli dependency in surco-tui");
    assert!(cli_dep.target.is_none());
    assert_eq!(
        cli_dep.default_features,
        Some(false),
        "surco-tui must depend on surco-cli with default-features = false"
    );
    assert!(
        !cli_dep.features.iter().any(|f| f == "interact"),
        "surco-tui must never enable surco-cli/interact"
    );

    let nix_deps: Vec<&Dep> = manifest.deps.iter().filter(|d| d.name == "nix").collect();
    assert_eq!(nix_deps.len(), 1, "expected single cfg(unix) nix dep");
    assert_eq!(
        nix_deps[0].target.as_deref(),
        Some("cfg(unix)"),
        "nix in surco-tui must be strictly gated under [target.'cfg(unix)'.dependencies]"
    );

    for opt_dep in ["tokio", "futures-core"] {
        let dep = manifest
            .deps
            .iter()
            .find(|d| d.name == opt_dep && d.kind == DepKind::Normal)
            .unwrap_or_else(|| panic!("expected `{opt_dep}` in surco-tui"));
        assert!(dep.optional, "`{opt_dep}` in surco-tui must be optional");
    }

    assert_eq!(
        manifest.feature_values.get("default").map(Vec::as_slice),
        Some([].as_slice()),
        "surco-tui default feature must be []"
    );
    let async_feats = manifest
        .feature_values
        .get("async")
        .expect("surco-tui must define `async` feature");
    for required in ["dep:tokio", "dep:futures-core", "crossterm/event-stream"] {
        assert!(
            async_feats.iter().any(|f| f == required),
            "surco-tui `async` feature missing `{required}`"
        );
    }
    for (feat, vals) in &manifest.feature_values {
        for val in vals {
            assert!(
                !val.contains("surco-cli/interact") && !val.contains("interact"),
                "surco-tui feature `{feat}` must never pull `{val}`"
            );
            if feat != "async" {
                assert!(
                    !val.contains("tokio") && !val.contains("futures-core"),
                    "non-async feature `{feat}` must not pull `{val}`"
                );
            }
        }
    }

    // Verify `cargo tree` invariants on `surco-tui` and `surco-test --no-default-features`.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());

    let default_tree = Command::new(&cargo)
        .current_dir(&root)
        .args([
            "tree",
            "-p",
            "surco-tui",
            "-f",
            "{p} [{f}]",
            "--locked",
            "--offline",
        ])
        .output()
        .expect("cargo tree -p surco-tui");
    assert!(
        default_tree.status.success(),
        "{}",
        String::from_utf8_lossy(&default_tree.stderr)
    );
    let default_text = String::from_utf8_lossy(&default_tree.stdout);
    let cli_lines: Vec<&str> = default_text
        .lines()
        .filter(|l| l.contains("surco-cli "))
        .collect();
    assert!(
        !cli_lines.is_empty(),
        "missing surco-cli in:\n{default_text}"
    );
    for line in cli_lines {
        assert!(
            line.contains("[]"),
            "surco-tui default tree enabled features on surco-cli: {line}"
        );
    }
    for forbidden in [
        "tokio",
        "futures-core",
        "console",
        "indicatif",
        "surco-test",
    ] {
        assert!(
            !default_text.lines().any(|l| contains_ident(l, forbidden)),
            "surco-tui default tree resolved forbidden `{forbidden}`:\n{default_text}"
        );
    }

    let all_tree = Command::new(&cargo)
        .current_dir(&root)
        .args([
            "tree",
            "-p",
            "surco-tui",
            "--all-features",
            "-f",
            "{p} [{f}]",
            "--locked",
            "--offline",
        ])
        .output()
        .expect("cargo tree -p surco-tui --all-features");
    assert!(
        all_tree.status.success(),
        "{}",
        String::from_utf8_lossy(&all_tree.stderr)
    );
    let all_text = String::from_utf8_lossy(&all_tree.stdout);
    for line in all_text.lines().filter(|l| l.contains("surco-cli ")) {
        assert!(
            line.contains("[]"),
            "surco-tui --all-features pulled features on surco-cli: {line}"
        );
    }

    let win_tree = Command::new(&cargo)
        .current_dir(&root)
        .args([
            "tree",
            "-p",
            "surco-tui",
            "--target",
            "x86_64-pc-windows-msvc",
            "-f",
            "{p}",
            "--locked",
            "--offline",
        ])
        .output()
        .expect("cargo tree -p surco-tui windows target");
    assert!(
        win_tree.status.success(),
        "{}",
        String::from_utf8_lossy(&win_tree.stderr)
    );
    let win_text = String::from_utf8_lossy(&win_tree.stdout);
    assert!(
        !win_text.lines().any(|l| contains_ident(l, "nix")),
        "surco-tui Windows target pulled `nix`:\n{win_text}"
    );

    let test_no_default = Command::new(&cargo)
        .current_dir(&root)
        .args([
            "tree",
            "-p",
            "surco-test",
            "--no-default-features",
            "-f",
            "{p} [{f}]",
            "--locked",
            "--offline",
        ])
        .output()
        .expect("cargo tree -p surco-test --no-default-features");
    assert!(
        test_no_default.status.success(),
        "{}",
        String::from_utf8_lossy(&test_no_default.stderr)
    );
    let test_no_default_text = String::from_utf8_lossy(&test_no_default.stdout);
    for line in test_no_default_text
        .lines()
        .filter(|l| l.contains("surco-cli "))
    {
        assert!(
            line.contains("[]"),
            "surco-test --no-default-features pulled features on surco-cli: {line}"
        );
    }

    // Source purity checks on crates/surco-tui/src.
    let mut violations = scan_crate_sources(
        &tui_dir,
        &["console", "indicatif", "gpui", "surco_cli::interact"],
        true,
    );
    let mut files = Vec::new();
    collect_non_test_rs_files(&tui_dir.join("src"), &mut files);
    let full_screen_path = tui_dir.join("src/full_screen.rs");
    for file in files {
        let raw = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let cleaned = strip_comments_and_cfg_test(&raw);
        let code_only = strip_strings_preserving_newlines(&cleaned);
        let normalized = collapse_ascii_whitespace(&code_only);
        if normalized.contains("surco_cli::interact")
            || normalized.contains("surco_cli :: interact")
        {
            violations.push(format!(
                "{}: forbidden `surco_cli::interact` usage",
                file.display()
            ));
        }
        if normalized.contains("surco_cli") && contains_ident(&normalized, "interact") {
            violations.push(format!(
                "{}: suspicious `interact` reference alongside `surco_cli`",
                file.display()
            ));
        }
        if file != full_screen_path {
            for (idx, line) in code_only.lines().enumerate() {
                if contains_ident(line, "nix") {
                    violations.push(format!(
                        "{}:{}: `nix` is only permitted inside cfg(unix) block in full_screen.rs",
                        file.display(),
                        idx + 1
                    ));
                }
            }
        } else {
            // Confirm `nix` in full_screen.rs is strictly gated behind `#[cfg(unix)]`.
            assert!(
                normalized.contains("#[cfg(unix)]"),
                "full_screen.rs must guard `nix` with #[cfg(unix)]"
            );
            for (idx, line) in code_only.lines().enumerate() {
                if contains_ident(line, "nix") {
                    let prefix: String = code_only.lines().take(idx).collect::<Vec<_>>().join("\n");
                    assert!(
                        prefix.contains("#[cfg(unix)]"),
                        "{}:{}: `nix` must appear inside #[cfg(unix)] block",
                        file.display(),
                        idx + 1
                    );
                }
            }
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn sibling_surfaces_are_isolated_and_non_terminal_surfaces_stay_pure() {
    let root = workspace_root();
    let siblings = [
        ("surco-cli", "surco_cli"),
        ("surco-markdown", "surco_markdown"),
        ("surco-web", "surco_web"),
        ("surco-desktop", "surco_desktop"),
    ];

    let mut violations = Vec::new();
    for &(name, _) in &siblings {
        let dir = root.join("crates").join(name);
        let manifest = parse_manifest(&dir.join("Cargo.toml"));

        for dep in &manifest.deps {
            assert!(
                !siblings
                    .iter()
                    .any(|&(other, _)| other != name && other == dep.name),
                "{name} must never depend on sibling `{}`",
                dep.name
            );
            assert!(
                dep.name != "surco-test" && dep.name != "surco-tui",
                "{name} must never depend on `{}`",
                dep.name
            );
        }

        if name != "surco-cli" {
            for dep in &manifest.deps {
                assert!(
                    matches!(dep.name.as_str(), "surco-tokens" | "surco-core"),
                    "{name} may only depend on surco-tokens and surco-core, found `{}`",
                    dep.name
                );
            }
        }

        let forbidden_siblings: Vec<&str> = siblings
            .iter()
            .filter(|&&(other_name, _)| other_name != name)
            .map(|&(_, other_ident)| other_ident)
            .collect();

        let mut files = Vec::new();
        collect_non_test_rs_files(&dir.join("src"), &mut files);
        for file in files {
            let raw =
                fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let cleaned = strip_comments_and_cfg_test(&raw);
            for (idx, line) in cleaned.lines().enumerate() {
                for &other_ident in &forbidden_siblings {
                    if contains_ident(line, other_ident) {
                        violations.push(format!(
                            "{}:{}: {name} references sibling `{other_ident}`",
                            file.display(),
                            idx + 1
                        ));
                    }
                }
            }
        }

        if name != "surco-cli" {
            let mut extra = vec![
                "\\x1b",
                "\\u{1b}",
                "\\033",
                "\\e",
                "crossterm",
                "ratatui",
                "tokio",
                "gpui",
            ];
            if name == "surco-desktop" {
                extra.extend([
                    "std::io",
                    "std::fs",
                    "std::net",
                    "std::process",
                    "std::env",
                    "std::os::",
                ]);
            }
            violations.extend(scan_crate_sources(&dir, &extra, true));

            let mut files = Vec::new();
            collect_non_test_rs_files(&dir.join("src"), &mut files);
            for file in files {
                let raw =
                    fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
                let cleaned = strip_comments_and_cfg_test(&raw);
                violations.extend(scan_forbidden_ansi_escapes(&file, &cleaned));
                if name == "surco-desktop" {
                    let code_only = strip_strings_preserving_newlines(&cleaned);
                    violations.extend(scan_forbidden_std_imports(&file, &code_only));
                }
            }
        }
    }

    // Check web static assets for ANSI escapes or Yunta vocabulary too.
    for asset in [
        root.join("crates/surco-web/src/page.css"),
        root.join("crates/surco-web/src/copy.js"),
    ] {
        if asset.is_file() {
            let text =
                fs::read_to_string(&asset).unwrap_or_else(|e| panic!("{}: {e}", asset.display()));
            for pat in ["\\x1b", "\\033", "yunta", "YUNTA_", "fragua"] {
                assert!(
                    !text.contains(pat),
                    "{} contains forbidden `{pat}`",
                    asset.display()
                );
            }
        }
    }

    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn dag_edges_flow_strictly_downward_and_runtime_crates_never_depend_on_surco_test() {
    let root = workspace_root();
    let layer_of = |name: &str| -> Option<u8> {
        match name {
            "surco-tokens" => Some(0),
            "surco-core" => Some(1),
            "surco-cli" | "surco-markdown" | "surco-web" | "surco-desktop" => Some(2),
            "surco-tui" => Some(3),
            "surco-test" | "surco-studio" => Some(4),
            _ => None,
        }
    };

    for (name, path) in crate_dirs(&root) {
        let my_layer = layer_of(&name)
            .unwrap_or_else(|| panic!("unclassified workspace crate `{name}` in DAG"));
        let manifest = parse_manifest(&path.join("Cargo.toml"));
        for dep in &manifest.deps {
            if dep.name.starts_with("surco-") {
                if my_layer < 4 {
                    assert_ne!(
                        dep.name, "surco-test",
                        "runtime crate `{name}` (layer {my_layer}) must never depend on surco-test (even in dev-deps)"
                    );
                }
                if dep.kind == DepKind::Normal {
                    if my_layer < 4 {
                        assert_ne!(
                            dep.name, "surco-test",
                            "runtime crate `{name}` must never have normal dependency on surco-test"
                        );
                    }
                    let dep_layer = layer_of(&dep.name).unwrap_or_else(|| {
                        panic!("unclassified internal dep `{}` in `{name}`", dep.name)
                    });
                    assert!(
                        dep_layer < my_layer,
                        "DAG violation: `{name}` (layer {my_layer}) depends on `{}` (layer {dep_layer})",
                        dep.name
                    );
                }
            }
        }
    }

    // Also guard that golden files contain zero Yunta domain vocabulary.
    let goldens_dir = root.join("crates/surco-test/goldens");
    if goldens_dir.is_dir() {
        let mut files = Vec::new();
        collect_all_files(&goldens_dir, &mut files);
        let mut hits = Vec::new();
        for file in files {
            let text =
                fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            for (idx, line) in text.lines().enumerate() {
                for pat in [
                    "yunta",
                    "YUNTA_",
                    "fragua",
                    "Standing",
                    "Furrow",
                    "Ribbon",
                    "NodeTable",
                    "AtAGlance",
                ] {
                    if line.contains(pat) {
                        hits.push(format!("{}:{}: `{pat}`", file.display(), idx + 1));
                    }
                }
            }
        }
        assert!(
            hits.is_empty(),
            "Yunta vocabulary in goldens:\n{}",
            hits.join("\n")
        );
    }
}

#[test]
fn surco_studio_uses_stdlib_http_and_forbids_node_async_or_yunta_vocab() {
    let root = workspace_root();
    let root_manifest = parse_manifest(&root.join("Cargo.toml"));
    let ws_cli = root_manifest
        .workspace_deps
        .iter()
        .find(|d| d.name == "surco-cli")
        .expect("surco-cli in [workspace.dependencies]");
    assert_eq!(
        ws_cli.default_features,
        Some(false),
        "workspace dep `surco-cli` must set `default-features = false`"
    );

    let studio_dir = root.join("crates/surco-studio");
    let manifest = parse_manifest(&studio_dir.join("Cargo.toml"));

    assert!(
        manifest.bin_names.iter().any(|name| name == "surco"),
        "surco-studio must define `[[bin]] name = \"surco\"`, found {:?}",
        manifest.bin_names
    );

    let allowed_normal: BTreeSet<&str> = [
        "surco-tokens",
        "surco-core",
        "surco-cli",
        "surco-tui",
        "surco-markdown",
        "surco-web",
        "clap",
        "serde",
        "serde_json",
    ]
    .into_iter()
    .collect();
    let allowed_dev: BTreeSet<&str> = ["surco-test", "tempfile"].into_iter().collect();

    for dep in &manifest.deps {
        match dep.kind {
            DepKind::Normal => assert!(
                allowed_normal.contains(dep.name.as_str()),
                "unexpected dependency in surco-studio: {dep:?}"
            ),
            DepKind::Dev => assert!(
                allowed_dev.contains(dep.name.as_str()),
                "unexpected dev-dependency in surco-studio: {dep:?}"
            ),
            DepKind::Build => {
                panic!("surco-studio must have zero build-dependencies, found {dep:?}")
            }
        }
    }

    let cli_dep = manifest
        .deps
        .iter()
        .find(|d| d.name == "surco-cli" && d.kind == DepKind::Normal)
        .expect("surco-cli dependency in surco-studio");
    assert_ne!(
        cli_dep.default_features,
        Some(true),
        "surco-studio must not re-enable surco-cli default features"
    );
    assert!(
        !cli_dep.features.iter().any(|f| f == "interact"),
        "surco-studio must not enable surco-cli/interact"
    );

    let tui_dep = manifest
        .deps
        .iter()
        .find(|d| d.name == "surco-tui" && d.kind == DepKind::Normal)
        .expect("surco-tui dependency in surco-studio");
    assert!(
        !tui_dep.features.iter().any(|f| f == "async"),
        "surco-studio must not enable surco-tui/async"
    );

    // Verify transitive normal trees (`default` and `--all-features`) have zero HTTP/async/TLS/test/desktop deps.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let forbidden_tree_crates = [
        "tokio",
        "tokio-macros",
        "futures-core",
        "axum",
        "hyper",
        "reqwest",
        "tower",
        "h2",
        "rustls",
        "native-tls",
        "actix-web",
        "warp",
        "tide",
        "rocket",
        "ureq",
        "surf",
        "tiny_http",
        "rouille",
        "surco-test",
        "surco-desktop",
    ];
    for extra_args in [
        vec![
            "tree",
            "-p",
            "surco-studio",
            "-e",
            "normal",
            "-f",
            "{p} [{f}]",
            "--locked",
            "--offline",
        ],
        vec![
            "tree",
            "-p",
            "surco-studio",
            "-e",
            "normal",
            "--all-features",
            "-f",
            "{p} [{f}]",
            "--locked",
            "--offline",
        ],
    ] {
        let out = Command::new(&cargo)
            .current_dir(&root)
            .args(&extra_args)
            .output()
            .expect("run cargo tree -p surco-studio");
        assert!(
            out.status.success(),
            "cargo {:?} failed: {}",
            extra_args,
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        for forbidden_crate in forbidden_tree_crates {
            assert!(
                !text.lines().any(|line| {
                    line.split_whitespace().any(|tok| tok == forbidden_crate)
                        || contains_ident(line, forbidden_crate)
                }),
                "surco-studio normal tree ({extra_args:?}) resolved forbidden `{forbidden_crate}`:\n{text}"
            );
        }
        for line in text.lines().filter(|l| l.contains("surco-cli ")) {
            assert!(
                !line.contains("interact"),
                "surco-studio enabled `interact` on surco-cli: {line}"
            );
        }
        for line in text.lines().filter(|l| l.contains("surco-tui ")) {
            assert!(
                !line.contains("async"),
                "surco-studio enabled `async` on surco-tui: {line}"
            );
        }
    }

    // Verify zero Node/npm artifacts in workspace root or crates/surco-studio/.
    for base in [&root, &studio_dir] {
        for artifact in [
            "package.json",
            "package-lock.json",
            "yarn.lock",
            "pnpm-lock.yaml",
            "node_modules",
        ] {
            let candidate = base.join(artifact);
            assert!(
                !candidate.exists(),
                "forbidden Node/npm artifact present: {}",
                candidate.display()
            );
        }
    }

    // Verify source & embedded web-asset purity in crates/surco-studio/src/.
    let mut violations = scan_crate_sources(
        &studio_dir,
        &[
            "axum",
            "tokio",
            "hyper",
            "reqwest",
            "futures_core",
            "futures-core",
            "surco_cli::interact",
            "surco_test",
            "surco_desktop",
            "fragua",
        ],
        true,
    );
    let mut files = Vec::new();
    collect_non_test_rs_files(&studio_dir.join("src"), &mut files);
    let mut found_tcp_listener = false;
    let server_rs = studio_dir.join("src/server.rs");
    for file in files {
        let raw = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let cleaned = strip_comments_and_cfg_test(&raw);
        let code_only = strip_strings_preserving_newlines(&cleaned);
        let normalized = collapse_ascii_whitespace(&code_only);
        if normalized.contains("surco_cli::interact")
            || normalized.contains("surco_cli :: interact")
        {
            violations.push(format!(
                "{}: forbidden `surco_cli::interact` usage",
                file.display()
            ));
        }
        if file == server_rs && contains_ident(&code_only, "TcpListener") {
            found_tcp_listener = true;
        }
        for (idx, line) in cleaned.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            for pat in [
                "yunta",
                "fragua",
                "unpkg.com",
                "jsdelivr",
                "cdnjs",
                "googleapis",
            ] {
                if lower.contains(pat) {
                    violations.push(format!(
                        "{}:{}: forbidden `{pat}` reference in surco-studio",
                        file.display(),
                        idx + 1
                    ));
                }
            }
        }
    }
    assert!(
        found_tcp_listener,
        "{} must serve HTTP via stdlib `TcpListener`",
        server_rs.display()
    );
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn guard_parsers_catch_target_subtables_allow_bypasses_brace_std_mod_interact_and_ansi_variants() {
    assert_eq!(
        parse_dep_section("target.'cfg(unix)'.dependencies.tokio"),
        Some((
            DepKind::Normal,
            Some("tokio".to_string()),
            Some("cfg(unix)".to_string())
        ))
    );
    assert_eq!(
        parse_dep_section("target.x86_64-unknown-linux-musl.dev-dependencies.nix"),
        Some((
            DepKind::Dev,
            Some("nix".to_string()),
            Some("x86_64-unknown-linux-musl".to_string())
        ))
    );
    assert_eq!(
        parse_dep_section("target.'cfg(windows)'.build-dependencies.cc"),
        Some((
            DepKind::Build,
            Some("cc".to_string()),
            Some("cfg(windows)".to_string())
        ))
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let sample_toml = tmp.path().join("Cargo.toml");
    fs::write(
        &sample_toml,
        r#"
[[bin]]
name = "surco"
path = "src/main.rs"

[dependencies]
surco-cli = { workspace = true, default-features = false, features = ["clap"] }
tokio.optional = true
tokio.features = ["rt"]

[dependencies.serde]
optional = true
default-features = false
features = ["derive"]

[target.'cfg(unix)'.dependencies]
nix = { workspace = true }
"#,
    )
    .expect("write sample Cargo.toml");
    let parsed = parse_manifest(&sample_toml);
    assert_eq!(parsed.bin_names, vec!["surco".to_string()]);
    let cli = parsed
        .deps
        .iter()
        .find(|d| d.name == "surco-cli")
        .expect("surco-cli dep");
    assert_eq!(cli.default_features, Some(false));
    assert_eq!(cli.features, vec!["clap".to_string()]);
    assert!(cli.target.is_none());

    let tokio = parsed
        .deps
        .iter()
        .find(|d| d.name == "tokio")
        .expect("tokio dep");
    assert!(tokio.optional);
    assert_eq!(tokio.features, vec!["rt".to_string()]);

    let serde = parsed
        .deps
        .iter()
        .find(|d| d.name == "serde")
        .expect("serde dep");
    assert!(serde.optional);
    assert_eq!(serde.default_features, Some(false));
    assert_eq!(serde.features, vec!["derive".to_string()]);

    let nix = parsed
        .deps
        .iter()
        .find(|d| d.name == "nix")
        .expect("nix dep");
    assert_eq!(nix.target.as_deref(), Some("cfg(unix)"));

    let dummy = Path::new("src/lib.rs");
    assert!(!scan_forbidden_allow_attrs(dummy, "#![allow(clippy::unwrap_used)]", false).is_empty());
    assert!(
        !scan_forbidden_allow_attrs(dummy, "#![allow(\n    clippy::expect_used,\n)]", true)
            .is_empty()
    );
    assert!(!scan_forbidden_allow_attrs(dummy, "#[allow(clippy::panic)]", false).is_empty());
    assert!(scan_forbidden_allow_attrs(dummy, "#[allow(clippy::panic)]", true).is_empty());
    assert!(!scan_forbidden_allow_attrs(dummy, "#[allow(clippy::unreachable)]", true).is_empty());
    assert!(
        scan_forbidden_allow_attrs(
            dummy,
            "#![cfg_attr(test, allow(clippy::unreachable))]",
            false
        )
        .is_empty()
    );

    assert!(!scan_forbidden_std_imports(dummy, "use std::{fs, io};").is_empty());
    assert!(
        !scan_forbidden_std_imports(dummy, "use std::{\n    path::Path,\n    os::unix::ffi,\n};")
            .is_empty()
    );
    assert!(scan_forbidden_std_imports(dummy, "use std::{collections::BTreeMap, fmt};").is_empty());

    assert!(contains_ident_phrase(
        &collapse_ascii_whitespace("pub mod\n  interact;"),
        "mod interact"
    ));
    assert!(!contains_ident_phrase(
        &collapse_ascii_whitespace("pub mod interactive;"),
        "mod interact"
    ));

    assert!(!scan_forbidden_ansi_escapes(dummy, r#"let s = "\u{001b}[31m";"#).is_empty());
    assert!(!scan_forbidden_ansi_escapes(dummy, r#"let s = "\u{1B}[0m";"#).is_empty());
    assert!(!scan_forbidden_ansi_escapes(dummy, r#"let s = "\x1B[0m";"#).is_empty());
    assert!(scan_forbidden_ansi_escapes(dummy, r#"let s = "\u{2500}";"#).is_empty());

    let split_denies = "#![deny(clippy::unwrap_used)]#![deny(clippy::expect_used,clippy::panic,clippy::unreachable)]";
    let blocks = extract_deny_blocks(split_denies);
    assert_eq!(blocks.len(), 2);
    for lint in [
        "clippy::unwrap_used",
        "clippy::expect_used",
        "clippy::panic",
        "clippy::unreachable",
    ] {
        assert!(deny_blocks_contain_lint(&blocks, lint));
    }
    assert!(!deny_blocks_contain_lint(
        &extract_deny_blocks("#![deny(clippy::panic_in_result_fn)]"),
        "clippy::panic"
    ));
}
