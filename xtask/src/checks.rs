//! Static architecture, purity, wording, single-device, and catalog checks.
//!
//! Each check is implemented as a pure function over a workspace root so unit
//! tests verify both the real workspace and planted violations.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const PURE_CRATES: &[&str] = &[
    "surco-tokens",
    "surco-core",
    "surco-term",
    "surco-markdown",
    "surco-html",
    "surco-catalog",
];
const HOST_CRATES: &[&str] = &[
    "surco-cli",
    "surco-tui",
    "surco-html",
    "surco-web",
    "surco-desktop",
];
const MULTI_HOST_ALLOWED: &[&str] = &[
    "surco-test",
    "surco-studio",
    "surco-studio-web",
    "surco-desktop-studio",
];
const PURE_ALLOWED_DEPS: &[&str] = &[
    "surco-tokens",
    "surco-core",
    "unicode-width",
    "unicode-segmentation",
    "strsim",
];

const SINGLE_OWNER_DEPS: &[(&str, &str)] = &[
    ("rustix", "surco-tty"),
    ("signal-hook", "surco-tty"),
    ("crossterm", "surco-tty"),
    ("ratatui", "surco-tui"),
    ("ratatui-core", "surco-tui"),
    ("wasm-bindgen", "surco-web"),
    ("wasm-bindgen-futures", "surco-web"),
    ("wasm-bindgen-cli-support", "surco-web"),
    ("web-sys", "surco-web"),
    ("js-sys", "surco-web"),
    ("gpui", "surco-desktop"),
    ("gpui_platform", "surco-desktop"),
    ("tray-icon", "surco-desktop"),
];

const FORBIDDEN_PURE_IMPORTS: &[&str] = &[
    "std::env",
    "std::fs",
    "std::io",
    "std::net",
    "std::process",
    "std::thread",
    "std::time::Instant",
];

const CONSUMER_WORDS: &[&str] = &["yunta", "kndo", "fragua"];

/// Parses direct `[dependencies]` and `[target.*.dependencies]` crate names from a `Cargo.toml`.
pub fn parse_direct_deps(manifest: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    let mut in_deps = false;
    for raw in manifest.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = &line[1..line.len() - 1];
            in_deps = section == "dependencies"
                || (section.starts_with("target.") && section.ends_with(".dependencies"));
            continue;
        }
        if in_deps && let Some((lhs, _)) = line.split_once('=') {
            let key = lhs.trim().trim_matches('"');
            if !key.is_empty() && !key.contains('.') {
                deps.insert(key.to_string());
            }
        }
    }
    deps
}

/// Checks all workspace crate dependency rules against `root/crates/*/Cargo.toml`.
pub fn check_deps(root: &Path) -> Result<(), String> {
    let crates_dir = root.join("crates");
    if !crates_dir.is_dir() {
        return Err(format!("missing crates dir at {}", crates_dir.display()));
    }
    let mut manifests: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let entries = fs::read_dir(&crates_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let manifest_path = entry.path().join("Cargo.toml");
        if manifest_path.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let text = fs::read_to_string(&manifest_path)
                .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
            manifests.insert(name, parse_direct_deps(&text));
        }
    }

    let mut errors = Vec::new();
    for (crate_name, deps) in &manifests {
        // Rule 1: surco-tokens has zero dependencies.
        if crate_name == "surco-tokens" && !deps.is_empty() {
            errors.push(format!(
                "surco-tokens must depend on no crate, found: {:?}",
                deps
            ));
        }

        // Rule 2 & 6: pure crates only depend on PURE_ALLOWED_DEPS (and never serde or clap).
        if PURE_CRATES.contains(&crate_name.as_str()) {
            for dep in deps {
                if dep == "serde" || dep == "clap" {
                    errors.push(format!(
                        "pure crate `{crate_name}` must not depend on `{dep}`"
                    ));
                } else if !PURE_ALLOWED_DEPS.contains(&dep.as_str()) {
                    errors.push(format!(
                        "pure crate `{crate_name}` has disallowed dependency `{dep}`"
                    ));
                }
            }
        }

        // Rule 3: no host crate depends on another host crate.
        if HOST_CRATES.contains(&crate_name.as_str()) {
            for dep in deps {
                if HOST_CRATES.contains(&dep.as_str()) {
                    errors.push(format!(
                        "host crate `{crate_name}` must not depend on sibling host `{dep}`"
                    ));
                }
            }
        }

        // Rule 4: single-owner platform/framework dependencies.
        for &(dep_name, owner) in SINGLE_OWNER_DEPS {
            if deps.contains(dep_name) && crate_name != owner {
                errors.push(format!(
                    "dependency `{dep_name}` is owned exclusively by `{owner}`, not `{crate_name}`"
                ));
            }
        }

        // Rule 5: only leaf crates in MULTI_HOST_ALLOWED depend on more than one host,
        // and no crate depends on a leaf crate.
        let host_count = deps
            .iter()
            .filter(|d| HOST_CRATES.contains(&d.as_str()))
            .count();
        if host_count > 1 && !MULTI_HOST_ALLOWED.contains(&crate_name.as_str()) {
            errors.push(format!(
                "`{crate_name}` depends on {host_count} host crates; only leaf crates in MULTI_HOST_ALLOWED may"
            ));
        }
        for &leaf in MULTI_HOST_ALLOWED {
            if deps.contains(leaf) {
                errors.push(format!(
                    "`{crate_name}` must not depend on leaf crate `{leaf}`"
                ));
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            collect_rs_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs")
            && p.file_name().is_none_or(|n| n != "tests.rs")
        {
            out.push(p);
        }
    }
}

fn non_test_prefix(src: &str) -> &str {
    src.find("\n#[cfg(test)]").map_or(src, |idx| &src[..idx])
}

/// Checks that pure crates never reference IO, environment, process, thread, or `Instant`.
pub fn check_pure_core(root: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    for &crate_name in PURE_CRATES {
        let src_dir = root.join("crates").join(crate_name).join("src");
        if !src_dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        collect_rs_files(&src_dir, &mut files);
        for file in files {
            let content = fs::read_to_string(&file).map_err(|e| e.to_string())?;
            let prod = non_test_prefix(&content);
            for (lineno, line) in prod.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                for &forbidden in FORBIDDEN_PURE_IMPORTS {
                    if code.contains(forbidden) {
                        errors.push(format!(
                            "{}:{}: pure crate `{crate_name}` references `{forbidden}`",
                            file.display(),
                            lineno + 1
                        ));
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Checks that only `surco-tty` emits raw ANSI control sequences or enters raw mode,
/// and only `surco-web`'s WASM entry module may allow `unsafe_code`.
pub fn check_one_device(root: &Path) -> Result<(), String> {
    let crates_dir = root.join("crates");
    let mut errors = Vec::new();
    let entries = fs::read_dir(&crates_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let crate_name = entry.file_name().to_string_lossy().into_owned();
        let src_dir = entry.path().join("src");
        if !src_dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        collect_rs_files(&src_dir, &mut files);
        for file in files {
            let content = fs::read_to_string(&file).map_err(|e| e.to_string())?;
            let prod = non_test_prefix(&content);
            let rel = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            let is_tty = crate_name == "surco-tty";
            let is_web_entry = rel == "crates/surco-web/src/wasm_entry.rs";

            for (lineno, line) in prod.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if !is_tty
                    && (code.contains("\\x1b[")
                        || code.contains("\\u{1b}[")
                        || code.contains("enable_raw_mode"))
                {
                    errors.push(format!(
                        "{}:{}: terminal control/raw mode belongs exclusively in `surco-tty`",
                        rel,
                        lineno + 1
                    ));
                }
                if !is_web_entry
                    && (code.contains("allow(unsafe_code)") || code.contains("unsafe {"))
                {
                    errors.push(format!(
                        "{}:{}: `unsafe` is allowed only in `crates/surco-web/src/wasm_entry.rs`",
                        rel,
                        lineno + 1
                    ));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Checks that no consumer product name leaks into Surco source or docs.
pub fn check_words(root: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    let crates_dir = root.join("crates");
    let entries = fs::read_dir(&crates_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let crate_name = entry.file_name().to_string_lossy().into_owned();
        let src_dir = entry.path().join("src");
        if !src_dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        collect_rs_files(&src_dir, &mut files);
        for file in files {
            let content = fs::read_to_string(&file).map_err(|e| e.to_string())?;
            let prod = non_test_prefix(&content);
            let lower = prod.to_ascii_lowercase();
            for &banned in CONSUMER_WORDS {
                if lower.contains(banned) {
                    errors.push(format!(
                        "{}: crate `{crate_name}` mentions consumer word `{banned}`",
                        file.display()
                    ));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Checks catalog completeness: every stock `Piece` in `surco-core` is covered
/// by at least one story in `surco-catalog`, every story owns goldens under
/// `crates/surco-test/goldens/catalog/`, and no orphan catalog golden exists.
pub fn check_catalog(root: &Path) -> Result<(), String> {
    let catalog_src = root.join("crates/surco-catalog/src");
    if !catalog_src.is_dir() {
        return Err("missing crates/surco-catalog/src".to_string());
    }

    // 1. Collect every public `impl Piece for <Type>` in `surco-core/src/`.
    let mut stock_pieces = BTreeSet::new();
    let core_src = root.join("crates/surco-core/src");
    if core_src.is_dir() {
        let mut core_files = Vec::new();
        collect_rs_files(&core_src, &mut core_files);
        for file in core_files {
            let content = fs::read_to_string(&file).map_err(|e| e.to_string())?;
            let prod = non_test_prefix(&content);
            for line in prod.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("impl Piece for ") {
                    let name = rest
                        .split(|c: char| !c.is_alphanumeric() && c != '_')
                        .next()
                        .unwrap_or("");
                    if !name.is_empty() && name != "MemoPiece" && name != "NamedPiece" {
                        stock_pieces.insert(name.to_string());
                    }
                }
            }
        }
    }

    // 2. Collect every story `id` and `pieces` declared in `surco-catalog/src/`.
    let mut cat_files = Vec::new();
    collect_rs_files(&catalog_src, &mut cat_files);
    let mut covered_pieces = BTreeSet::new();
    let mut story_ids = BTreeSet::new();
    for file in cat_files {
        let content = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let prod = non_test_prefix(&content);
        let mut in_pieces = false;
        for line in prod.lines() {
            let trimmed = line.trim();
            if let Some(pos) = trimmed.find("id:")
                && let Some(id) = extract_first_quoted(&trimmed[pos + 3..])
                && id.contains('/')
            {
                story_ids.insert(id);
            }
            if let Some(pos) = trimmed.find("pieces:") {
                in_pieces = true;
                let rest = &trimmed[pos + 7..];
                for quoted in extract_all_quoted(rest) {
                    covered_pieces.insert(quoted);
                }
                if rest.contains(']') {
                    in_pieces = false;
                }
            } else if in_pieces {
                for quoted in extract_all_quoted(trimmed) {
                    covered_pieces.insert(quoted);
                }
                if trimmed.contains(']') {
                    in_pieces = false;
                }
            }
        }
    }

    let mut errors = Vec::new();
    for piece in &stock_pieces {
        if !covered_pieces.contains(piece) {
            errors.push(format!(
                "stock piece `{piece}` has no story in `surco-catalog`"
            ));
        }
    }

    // 3. Verify every story owns goldens and no orphan catalog golden exists.
    let goldens_dir = root.join("crates/surco-test/goldens/catalog");
    if goldens_dir.is_dir() && !story_ids.is_empty() {
        let mut golden_files = Vec::new();
        collect_all_files(&goldens_dir, &mut golden_files);
        let mut seen_stories = BTreeSet::new();
        for gf in golden_files {
            let rel = gf
                .strip_prefix(&goldens_dir)
                .unwrap_or(&gf)
                .to_string_lossy()
                .replace('\\', "/");
            // Strip suffix after the first `.` in the filename (e.g. `facts/headline.ascii-80.txt` -> `facts/headline`).
            let stem = match rel.find('.') {
                Some(dot) => &rel[..dot],
                None => rel.as_str(),
            };
            if story_ids.contains(stem) {
                seen_stories.insert(stem.to_string());
            } else {
                errors.push(format!(
                    "orphan catalog golden `{rel}` has no owning story `{stem}`"
                ));
            }
        }
        for id in &story_ids {
            if !seen_stories.contains(id) {
                errors.push(format!(
                    "catalog story `{id}` has no golden files under crates/surco-test/goldens/catalog/"
                ));
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn collect_all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_all_files(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

fn extract_first_quoted(s: &str) -> Option<String> {
    let start = s.find('"')? + 1;
    let end = s[start..].find('"')?;
    Some(s[start..start + end].to_string())
}

fn extract_all_quoted(mut s: &str) -> Vec<String> {
    let mut out = Vec::new();
    while let Some(start) = s.find('"') {
        let rest = &s[start + 1..];
        if let Some(end) = rest.find('"') {
            out.push(rest[..end].to_string());
            s = &rest[end + 1..];
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_workspace(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("surco-xtask-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("crates")).unwrap();
        dir
    }

    #[test]
    fn deps_rejects_planted_violations() {
        let root = temp_workspace("deps");
        fs::create_dir_all(root.join("crates/surco-tokens")).unwrap();
        fs::write(
            root.join("crates/surco-tokens/Cargo.toml"),
            "[package]\nname = \"surco-tokens\"\n[dependencies]\nserde = \"1\"\n",
        )
        .unwrap();
        let err = check_deps(&root).unwrap_err();
        assert!(err.contains("surco-tokens must depend on no crate"));

        fs::write(
            root.join("crates/surco-tokens/Cargo.toml"),
            "[package]\nname = \"surco-tokens\"\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/surco-tui")).unwrap();
        fs::write(
            root.join("crates/surco-tui/Cargo.toml"),
            "[package]\nname = \"surco-tui\"\n[dependencies]\nsurco-cli = \"0.1\"\ncrossterm = \"0.29\"\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/surco-catalog")).unwrap();
        fs::write(
            root.join("crates/surco-catalog/Cargo.toml"),
            "[package]\nname = \"surco-catalog\"\n[dependencies]\nsurco-term = \"0.1\"\n",
        )
        .unwrap();
        let err = check_deps(&root).unwrap_err();
        assert!(err.contains("sibling host `surco-cli`"));
        assert!(err.contains("owned exclusively by `surco-tty`"));
        assert!(err.contains("pure crate `surco-catalog` has disallowed dependency `surco-term`"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn pure_core_rejects_planted_io() {
        let root = temp_workspace("pure");
        fs::create_dir_all(root.join("crates/surco-core/src")).unwrap();
        fs::write(
            root.join("crates/surco-core/src/lib.rs"),
            "pub fn bad() { let _ = std::env::var(\"X\"); }\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/surco-term/src")).unwrap();
        fs::write(
            root.join("crates/surco-term/src/lib.rs"),
            "pub fn bad_io() { let _ = std::io::stdout(); }\n",
        )
        .unwrap();
        let err = check_pure_core(&root).unwrap_err();
        assert!(err.contains("std::env"));
        assert!(err.contains("std::io"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn one_device_rejects_planted_escape_and_unsafe() {
        let root = temp_workspace("device");
        fs::create_dir_all(root.join("crates/surco-cli/src")).unwrap();
        fs::write(
            root.join("crates/surco-cli/src/lib.rs"),
            "pub const SEQ: &str = \"\\x1b[31m\";\npub fn f() { unsafe {} }\n",
        )
        .unwrap();
        let err = check_one_device(&root).unwrap_err();
        assert!(err.contains("surco-tty"));
        assert!(err.contains("wasm_entry.rs"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn words_rejects_planted_consumer_name() {
        let root = temp_workspace("words");
        fs::create_dir_all(root.join("crates/surco-core/src")).unwrap();
        fs::write(
            root.join("crates/surco-core/src/lib.rs"),
            "pub const BAD: &str = \"yunta\";\n",
        )
        .unwrap();
        let err = check_words(&root).unwrap_err();
        assert!(err.contains("yunta"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn catalog_rejects_uncovered_piece_and_orphan_golden() {
        let root = temp_workspace("catalog");
        fs::create_dir_all(root.join("crates/surco-core/src")).unwrap();
        fs::write(
            root.join("crates/surco-core/src/lib.rs"),
            "impl Piece for MissingPiece {}\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/surco-catalog/src")).unwrap();
        fs::write(
            root.join("crates/surco-catalog/src/lib.rs"),
            "Story { id: \"facts/one\", pieces: &[\"Other\"] }\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/surco-test/goldens/catalog/facts")).unwrap();
        fs::write(
            root.join("crates/surco-test/goldens/catalog/facts/orphan.md"),
            "orphan",
        )
        .unwrap();
        let err = check_catalog(&root).unwrap_err();
        assert!(err.contains("MissingPiece"), "{err}");
        assert!(err.contains("orphan"), "{err}");
        assert!(err.contains("facts/one"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }
}
