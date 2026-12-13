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
const RENDERER_CRATES: &[&str] = &["surco-cli", "surco-markdown", "surco-html"];
const MULTI_RENDERER_ALLOWED: &[&str] = &["surco-test", "surco-studio"];
const PURE_ALLOWED_DEPS: &[&str] = &[
    "surco-tokens",
    "surco-core",
    "unicode-width",
    "unicode-segmentation",
];

const SINGLE_OWNER_DEPS: &[(&str, &str)] = &[
    ("rustix", "surco-tty"),
    ("signal-hook", "surco-tty"),
    ("crossterm", "surco-tty"),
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

const BANNED_WORDS: &[&str] = &[
    "yunta",
    "kndo",
    "fragua",
    "furrow",
    "horizon",
    "plow",
    "needs you",
];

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

        // Rule 2: pure crates only depend on PURE_ALLOWED_DEPS (and never serde or clap).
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

        // Rule 3: no renderer crate depends on another renderer crate.
        if RENDERER_CRATES.contains(&crate_name.as_str()) {
            for dep in deps {
                if RENDERER_CRATES.contains(&dep.as_str()) {
                    errors.push(format!(
                        "renderer crate `{crate_name}` must not depend on sibling renderer `{dep}`"
                    ));
                }
            }
        }

        // Rule 4: single-owner platform dependencies.
        for &(dep_name, owner) in SINGLE_OWNER_DEPS {
            if deps.contains(dep_name) && crate_name != owner {
                errors.push(format!(
                    "dependency `{dep_name}` is owned exclusively by `{owner}`, not `{crate_name}`"
                ));
            }
        }

        // Rule 5: only leaf crates in MULTI_RENDERER_ALLOWED depend on more than one renderer,
        // and no crate depends on a leaf crate.
        let renderer_count = deps
            .iter()
            .filter(|d| RENDERER_CRATES.contains(&d.as_str()))
            .count();
        if renderer_count > 1 && !MULTI_RENDERER_ALLOWED.contains(&crate_name.as_str()) {
            errors.push(format!(
                "`{crate_name}` depends on {renderer_count} renderer crates; only leaf crates in MULTI_RENDERER_ALLOWED may"
            ));
        }
        for &leaf in MULTI_RENDERER_ALLOWED {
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

/// Checks that only `surco-tty` emits raw ANSI control sequences or enters raw
/// mode, and zero `unsafe` blocks or `allow(unsafe_code)` overrides exist
/// anywhere under `crates/`.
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
                if code.contains("allow(unsafe_code)") || code.contains("unsafe {") {
                    errors.push(format!(
                        "{}:{}: `unsafe` is forbidden across all workspace crates",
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

fn contains_banned_word(lower_text: &str, banned: &str) -> bool {
    let bytes = lower_text.as_bytes();
    let needle = banned.as_bytes();
    let mut start = 0;
    while let Some(rel) = lower_text[start..].find(banned) {
        let pos = start + rel;
        let end = pos + needle.len();
        let left_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

/// Checks that no consumer product names or retired domain jargon leak into
/// `crates/*/src`, `docs/`, or `README.md`.
pub fn check_words(root: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    let mut targets: Vec<(String, PathBuf, bool)> = Vec::new();

    let crates_dir = root.join("crates");
    if crates_dir.is_dir() {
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
                targets.push((format!("crate `{crate_name}`"), file, true));
            }
        }
    }

    let docs_dir = root.join("docs");
    if docs_dir.is_dir() {
        let mut doc_files = Vec::new();
        collect_all_files(&docs_dir, &mut doc_files);
        for file in doc_files {
            if file.extension().is_some_and(|e| e == "md") {
                targets.push(("docs".to_string(), file, false));
            }
        }
    }

    let readme = root.join("README.md");
    if readme.is_file() {
        targets.push(("README.md".to_string(), readme, false));
    }

    for (label, file, strip_tests) in targets {
        let content = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let text = if strip_tests {
            non_test_prefix(&content)
        } else {
            content.as_str()
        };
        let lower = text.to_ascii_lowercase();
        for &banned in BANNED_WORDS {
            if contains_banned_word(&lower, banned) {
                errors.push(format!(
                    "{}: {label} mentions banned word `{banned}`",
                    file.display()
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

/// Checks catalog completeness: every `Block` variant in `surco-core/src/doc.rs`
/// is covered by at least one specimen in `surco-catalog`, every specimen owns
/// goldens under `crates/surco-test/goldens/catalog/`, and no orphan catalog
/// golden exists.
pub fn check_catalog(root: &Path) -> Result<(), String> {
    let catalog_src = root.join("crates/surco-catalog/src");
    if !catalog_src.is_dir() {
        return Err("missing crates/surco-catalog/src".to_string());
    }

    // 1. Collect every variant declared inside `pub enum Block { ... }` in `surco-core/src/doc.rs`.
    let mut block_variants = BTreeSet::new();
    let doc_rs = root.join("crates/surco-core/src/doc.rs");
    if !doc_rs.is_file() {
        return Err(format!("missing {}", doc_rs.display()));
    }
    {
        let content = fs::read_to_string(&doc_rs).map_err(|e| e.to_string())?;
        let prod = non_test_prefix(&content);
        let mut in_block_enum = false;
        let mut brace_depth = 0usize;
        for line in prod.lines() {
            let trimmed = line.trim();
            if !in_block_enum {
                if trimmed.starts_with("pub enum Block") && trimmed.contains('{') {
                    in_block_enum = true;
                    brace_depth = 1;
                }
                continue;
            }
            if brace_depth == 1
                && !trimmed.is_empty()
                && !trimmed.starts_with("//")
                && !trimmed.starts_with('#')
                && !trimmed.starts_with('}')
            {
                let ident = trimmed
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                if !ident.is_empty() && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                {
                    block_variants.insert(ident.to_string());
                }
            }
            for ch in trimmed.chars() {
                match ch {
                    '{' => brace_depth += 1,
                    '}' => {
                        brace_depth = brace_depth.saturating_sub(1);
                        if brace_depth == 0 {
                            in_block_enum = false;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // 2. Collect every specimen `id` and `blocks` declared in `surco-catalog/src/`.
    let mut cat_files = Vec::new();
    collect_rs_files(&catalog_src, &mut cat_files);
    let mut covered_blocks = BTreeSet::new();
    let mut specimen_ids = BTreeSet::new();
    for file in cat_files {
        let content = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let prod = non_test_prefix(&content);
        let mut in_blocks = false;
        for line in prod.lines() {
            let trimmed = line.trim();
            if let Some(pos) = trimmed.find("id:")
                && let Some(id) = extract_first_quoted(&trimmed[pos + 3..])
                && id.contains('/')
            {
                specimen_ids.insert(id);
            }
            if let Some(pos) = trimmed.find("blocks:") {
                in_blocks = true;
                let rest = &trimmed[pos + 7..];
                for quoted in extract_all_quoted(rest) {
                    covered_blocks.insert(quoted);
                }
                if rest.contains(']') {
                    in_blocks = false;
                }
            } else if in_blocks {
                for quoted in extract_all_quoted(trimmed) {
                    covered_blocks.insert(quoted);
                }
                if trimmed.contains(']') {
                    in_blocks = false;
                }
            }
        }
    }

    let mut errors = Vec::new();
    if block_variants.is_empty() {
        errors.push(
            "parsed zero variants from `pub enum Block` in crates/surco-core/src/doc.rs"
                .to_string(),
        );
    }
    if specimen_ids.is_empty() {
        errors.push("parsed zero specimens from crates/surco-catalog/src".to_string());
    }
    for variant in &block_variants {
        if !covered_blocks.contains(variant) {
            errors.push(format!(
                "Block variant `{variant}` has no covering specimen in `surco-catalog`"
            ));
        }
    }

    // 3. Verify every specimen owns goldens and no orphan catalog golden exists.
    let goldens_dir = root.join("crates/surco-test/goldens/catalog");
    if !goldens_dir.is_dir() {
        errors.push(format!(
            "missing catalog goldens directory at {}",
            goldens_dir.display()
        ));
    } else if !specimen_ids.is_empty() {
        let mut golden_files = Vec::new();
        collect_all_files(&goldens_dir, &mut golden_files);
        let mut seen_specimens = BTreeSet::new();
        for gf in golden_files {
            let rel = gf
                .strip_prefix(&goldens_dir)
                .unwrap_or(&gf)
                .to_string_lossy()
                .replace('\\', "/");
            let stem = match rel.find('.') {
                Some(dot) => &rel[..dot],
                None => rel.as_str(),
            };
            if specimen_ids.contains(stem) {
                seen_specimens.insert(stem.to_string());
            } else {
                errors.push(format!(
                    "orphan catalog golden `{rel}` has no owning specimen `{stem}`"
                ));
            }
        }
        for id in &specimen_ids {
            if !seen_specimens.contains(id) {
                errors.push(format!(
                    "catalog specimen `{id}` has no golden files under crates/surco-test/goldens/catalog/"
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
        fs::create_dir_all(root.join("crates/surco-html")).unwrap();
        fs::write(
            root.join("crates/surco-html/Cargo.toml"),
            "[package]\nname = \"surco-html\"\n[dependencies]\nsurco-markdown = \"0.1\"\ncrossterm = \"0.29\"\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/surco-core")).unwrap();
        fs::write(
            root.join("crates/surco-core/Cargo.toml"),
            "[package]\nname = \"surco-core\"\n[dependencies]\nstrsim = \"0.11\"\n",
        )
        .unwrap();
        let err = check_deps(&root).unwrap_err();
        assert!(err.contains("sibling renderer `surco-markdown`"));
        assert!(err.contains("owned exclusively by `surco-tty`"));
        assert!(err.contains("pure crate `surco-core` has disallowed dependency `strsim`"));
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
        fs::create_dir_all(root.join("crates/surco-html/src")).unwrap();
        fs::write(
            root.join("crates/surco-html/src/lib.rs"),
            "pub fn bad_io() { let _ = std::io::stdout(); }\n",
        )
        .unwrap();
        let err = check_pure_core(&root).unwrap_err();
        assert!(err.contains("std::env"));
        assert!(err.contains("std::io"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn one_device_rejects_planted_escape_and_unsafe_without_exceptions() {
        let root = temp_workspace("device");
        fs::create_dir_all(root.join("crates/surco-cli/src")).unwrap();
        fs::write(
            root.join("crates/surco-cli/src/lib.rs"),
            "pub const SEQ: &str = \"\\x1b[31m\";\npub fn f() { unsafe {} }\n",
        )
        .unwrap();
        let err = check_one_device(&root).unwrap_err();
        assert!(err.contains("surco-tty"));
        assert!(err.contains("forbidden across all workspace crates"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn words_rejects_planted_jargon_in_crates_and_docs_while_allowing_horizontal() {
        let root = temp_workspace("words");
        fs::create_dir_all(root.join("crates/surco-core/src")).unwrap();
        fs::write(
            root.join("crates/surco-core/src/lib.rs"),
            "pub const OK: &str = \"Horizontal\";\npub const BAD: &str = \"yunta\";\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(root.join("docs/guide.md"), "Do not use Horizon here.\n").unwrap();
        let err = check_words(&root).unwrap_err();
        assert!(err.contains("yunta"), "{err}");
        assert!(err.contains("horizon"), "{err}");

        fs::write(
            root.join("crates/surco-core/src/lib.rs"),
            "pub const OK: &str = \"Horizontal\";\n",
        )
        .unwrap();
        fs::write(
            root.join("docs/guide.md"),
            "Horizontal bars render cleanly.\n",
        )
        .unwrap();
        assert_eq!(check_words(&root), Ok(()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn catalog_rejects_uncovered_block_variant_and_orphan_golden() {
        let root = temp_workspace("catalog");
        fs::create_dir_all(root.join("crates/surco-core/src")).unwrap();
        fs::write(
            root.join("crates/surco-core/src/doc.rs"),
            "pub enum Block {\n    Empty,\n    MissingVariant,\n}\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/surco-catalog/src")).unwrap();
        fs::write(
            root.join("crates/surco-catalog/src/lib.rs"),
            "Specimen { id: \"documents/one\", blocks: &[\"Empty\"] }\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/surco-test/goldens/catalog/documents")).unwrap();
        fs::write(
            root.join("crates/surco-test/goldens/catalog/documents/orphan.md"),
            "orphan",
        )
        .unwrap();
        let err = check_catalog(&root).unwrap_err();
        assert!(err.contains("MissingVariant"), "{err}");
        assert!(err.contains("orphan"), "{err}");
        assert!(err.contains("documents/one"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }
}
