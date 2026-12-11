//! Release automation (`cargo xtask release <version> [--dry-run]`).
//!
//! Verifies that `main` has a green `ok` check, updates the workspace and desktop
//! crate versions, writes the new `CHANGELOG.md` section from commit titles since
//! the previous tag (breaking changes first), commits to `release/v<version>`,
//! and opens a release pull request against `main`.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Parsed `X.Y.Z` semantic version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    /// Parses `X.Y.Z` (accepting an optional leading `v`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() != 3 {
            return Err(format!(
                "invalid version `{raw}`: expected major.minor.patch (e.g. 0.2.0)"
            ));
        }
        let major = parts[0]
            .parse::<u64>()
            .map_err(|_| format!("invalid major version in `{raw}`"))?;
        let minor = parts[1]
            .parse::<u64>()
            .map_err(|_| format!("invalid minor version in `{raw}`"))?;
        let patch = parts[2]
            .parse::<u64>()
            .map_err(|_| format!("invalid patch version in `{raw}`"))?;
        Ok(Self {
            major,
            minor,
            patch,
        })
    }

    /// Formats as `X.Y.Z`.
    #[must_use]
    pub fn bare(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }

    /// Formats as `vX.Y.Z`.
    #[must_use]
    pub fn tag(&self) -> String {
        format!("v{}", self.bare())
    }
}

/// Executes `cargo xtask release <version> [--dry-run]`.
pub fn run_release(root: &Path, raw_version: &str, dry_run: bool) -> Result<(), String> {
    let version = SemVer::parse(raw_version)?;
    let bare = version.bare();
    let tag = version.tag();

    if !dry_run {
        ensure_clean_worktree(root)?;
        ensure_main_ci_green(root)?;
        if tag_exists(root, &tag)? {
            return Err(format!("tag `{tag}` already exists; tags never move"));
        }
    }

    let prev_tag = latest_version_tag(root)?;
    let commits = commit_subjects_since(root, prev_tag.as_deref())?;
    let date = today_iso(root)?;
    let section = render_changelog_section(&bare, &date, &commits);

    if dry_run {
        println!("{section}");
        return Ok(());
    }

    let branch = format!("release/{tag}");
    run_git(root, &["fetch", "origin", "main", "--tags"])?;
    run_git(root, &["checkout", "-B", &branch, "origin/main"])?;

    update_workspace_versions(root, &bare)?;
    update_changelog(root, &bare, &section)?;

    // Refresh Cargo.lock for both the root workspace and isolated desktop sub-workspace.
    run_cargo(root, &["update", "--workspace"])?;
    run_cargo(
        root,
        &[
            "update",
            "--manifest-path",
            "crates/surco-desktop/Cargo.toml",
            "--workspace",
        ],
    )?;

    run_git(
        root,
        &[
            "add",
            "Cargo.toml",
            "Cargo.lock",
            "crates/surco-desktop/Cargo.toml",
            "crates/surco-desktop/Cargo.lock",
            "CHANGELOG.md",
        ],
    )?;
    let commit_msg = format!("chore(release): {tag}");
    run_git(root, &["commit", "-m", &commit_msg])?;
    run_git(root, &["push", "-u", "origin", &branch])?;

    let pr_body = format!(
        "## Release {tag}\n\nMerging this pull request triggers `.github/workflows/release.yml` to tag the merge commit `{tag}`, create the GitHub Release, run CI on the tag, and publish the Studio catalog export.\n\n{section}"
    );
    let out = Command::new("gh")
        .args([
            "pr",
            "create",
            "--base",
            "main",
            "--head",
            &branch,
            "--title",
            &commit_msg,
            "--body",
            &pr_body,
        ])
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to run `gh pr create`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`gh pr create` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    println!("{}", String::from_utf8_lossy(&out.stdout).trim());
    Ok(())
}

fn ensure_clean_worktree(root: &Path) -> Result<(), String> {
    let out = git_stdout(root, &["status", "--porcelain"])?;
    if !out.trim().is_empty() {
        return Err(
            "working tree is not clean; commit or stash changes before release".to_string(),
        );
    }
    Ok(())
}

fn ensure_main_ci_green(root: &Path) -> Result<(), String> {
    run_git(root, &["fetch", "origin", "main"])?;
    let main_sha = git_stdout(root, &["rev-parse", "origin/main"])?
        .trim()
        .to_string();
    let out = Command::new("gh")
        .args([
            "api",
            &format!("repos/eulke/surco/commits/{main_sha}/check-runs"),
            "--jq",
            "[.check_runs[] | select(.name == \"ok\" and .status == \"completed\" and .conclusion == \"success\")] | length",
        ])
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to query GitHub check-runs via `gh`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`gh api` failed checking `ok` on main ({main_sha}): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let count: usize = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .unwrap_or(0);
    if count == 0 {
        return Err(format!(
            "refusing release: head of `origin/main` ({main_sha}) does not have a green `ok` check"
        ));
    }
    Ok(())
}

fn tag_exists(root: &Path, tag: &str) -> Result<bool, String> {
    let out = git_stdout(root, &["tag", "-l", tag])?;
    Ok(!out.trim().is_empty())
}

fn latest_version_tag(root: &Path) -> Result<Option<String>, String> {
    let out = Command::new("git")
        .args(["describe", "--tags", "--abbrev=0", "--match", "v*"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git describe failed: {e}"))?;
    if !out.status.success() {
        return Ok(None);
    }
    let tag = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok((!tag.is_empty()).then_some(tag))
}

fn commit_subjects_since(root: &Path, prev_tag: Option<&str>) -> Result<Vec<String>, String> {
    let range = prev_tag.map_or_else(|| "HEAD".to_string(), |t| format!("{t}..HEAD"));
    let out = git_stdout(
        root,
        &["log", &range, "--no-merges", "--format=%s%x1f%b%x1e"],
    )?;
    Ok(out
        .split('\x1e')
        .filter_map(|rec| {
            let (subj, body) = rec.split_once('\x1f')?;
            let subj = subj.trim();
            if subj.is_empty() || subj.starts_with("chore(release):") {
                return None;
            }
            if body.contains("BREAKING CHANGE") && !is_breaking_title(subj) {
                Some(format!("{subj} (BREAKING CHANGE)"))
            } else {
                Some(subj.to_string())
            }
        })
        .collect())
}

fn today_iso(root: &Path) -> Result<String, String> {
    let out = Command::new("date")
        .args(["-u", "+%Y-%m-%d"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to run `date`: {e}"))?;
    if !out.status.success() {
        return Err("`date -u +%Y-%m-%d` failed".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Formats a `CHANGELOG.md` section for `version` with breaking changes first.
#[must_use]
pub fn render_changelog_section(version: &str, date: &str, commits: &[String]) -> String {
    let mut breaking = Vec::new();
    let mut added = Vec::new();
    let mut fixed = Vec::new();
    let mut changed = Vec::new();

    for title in commits {
        let lower = title.to_ascii_lowercase();
        if is_breaking_title(title) {
            breaking.push(title.as_str());
        } else if lower.starts_with("feat") {
            added.push(title.as_str());
        } else if lower.starts_with("fix") {
            fixed.push(title.as_str());
        } else {
            changed.push(title.as_str());
        }
    }

    let mut out = format!("## [{version}] - {date}\n");
    append_group(&mut out, "Breaking Changes", &breaking);
    append_group(&mut out, "Added", &added);
    append_group(&mut out, "Fixed", &fixed);
    append_group(&mut out, "Changed", &changed);
    if breaking.is_empty() && added.is_empty() && fixed.is_empty() && changed.is_empty() {
        out.push_str("\n- Maintenance release.\n");
    }
    out
}

fn is_breaking_title(title: &str) -> bool {
    if title.contains("BREAKING CHANGE") {
        return true;
    }
    if let Some((prefix, _)) = title.split_once(':') {
        return prefix.ends_with('!');
    }
    false
}

fn append_group(out: &mut String, heading: &str, items: &[&str]) {
    if items.is_empty() {
        return;
    }
    out.push_str("\n### ");
    out.push_str(heading);
    out.push('\n');
    for item in items {
        out.push_str("- ");
        out.push_str(item);
        out.push('\n');
    }
}

/// Inserts or replaces the `## [<version>]` section in `CHANGELOG.md` text.
#[must_use]
pub fn splice_changelog(existing: &str, version: &str, section: &str) -> String {
    let header_needle = format!("## [{version}]");
    let trimmed_section = section.trim_end();

    if existing.trim().is_empty() {
        return format!(
            "# Changelog\n\nAll notable changes to Surco are documented in this file.\n\n{trimmed_section}\n"
        );
    }

    // If a section for this version already exists, replace it in place.
    if let Some(start) = existing.find(&header_needle) {
        let after_start = &existing[start + header_needle.len()..];
        let end = after_start
            .find("\n## [")
            .map_or(existing.len(), |rel| start + header_needle.len() + rel + 1);
        let mut out = String::with_capacity(existing.len() + section.len());
        out.push_str(&existing[..start]);
        out.push_str(trimmed_section);
        out.push('\n');
        if end < existing.len() {
            out.push('\n');
            out.push_str(&existing[end..]);
        }
        return out;
    }

    // Otherwise insert before the first existing `## [` section.
    if let Some(first_section) = existing.find("\n## [") {
        let insert_at = first_section + 1;
        let mut out = String::with_capacity(existing.len() + section.len() + 2);
        out.push_str(&existing[..insert_at]);
        out.push_str(trimmed_section);
        out.push_str("\n\n");
        out.push_str(&existing[insert_at..]);
        return out;
    }

    format!("{}\n\n{trimmed_section}\n", existing.trim_end())
}

/// Replaces `version = "..."` in the `[workspace.package]` or `[package]` section.
pub fn replace_manifest_version(
    manifest: &str,
    section_header: &str,
    new_ver: &str,
) -> Result<String, String> {
    let mut out = String::with_capacity(manifest.len());
    let mut in_section = false;
    let mut replaced = false;

    for line in manifest.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_section = trimmed == section_header;
        }
        if in_section && !replaced && trimmed.starts_with("version = \"") {
            let indent = &line[..line.len() - line.trim_start().len()];
            out.push_str(indent);
            out.push_str("version = \"");
            out.push_str(new_ver);
            out.push_str("\"\n");
            replaced = true;
            continue;
        }
        out.push_str(line);
    }

    if !replaced {
        return Err(format!(
            "could not find `version = \"...\"` under {section_header}"
        ));
    }
    Ok(out)
}

/// Updates `version = "..."` on internal path dependencies (`path = "crates/..."`)
/// inside `[workspace.dependencies]` so minor/major bumps keep intra-workspace
/// version requirements aligned with `[workspace.package].version`.
#[must_use]
pub fn replace_workspace_dep_versions(manifest: &str, new_ver: &str) -> String {
    let mut out = String::with_capacity(manifest.len());
    let mut in_workspace_deps = false;

    for line in manifest.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_workspace_deps = trimmed == "[workspace.dependencies]";
        }
        if in_workspace_deps
            && line.contains("path = \"crates/")
            && let Some(ver_pos) = line.find("version = \"")
        {
            let value_start = ver_pos + "version = \"".len();
            if let Some(rel_end) = line[value_start..].find('"') {
                let value_end = value_start + rel_end;
                out.push_str(&line[..value_start]);
                out.push_str(new_ver);
                out.push_str(&line[value_end..]);
                continue;
            }
        }
        out.push_str(line);
    }

    out
}

fn update_workspace_versions(root: &Path, bare_version: &str) -> Result<(), String> {
    let root_toml_path = root.join("Cargo.toml");
    let root_toml =
        fs::read_to_string(&root_toml_path).map_err(|e| format!("read Cargo.toml: {e}"))?;
    let updated_root = replace_manifest_version(&root_toml, "[workspace.package]", bare_version)?;
    let updated_root = replace_workspace_dep_versions(&updated_root, bare_version);
    fs::write(&root_toml_path, updated_root).map_err(|e| format!("write Cargo.toml: {e}"))?;

    let desktop_toml_path = root.join("crates/surco-desktop/Cargo.toml");
    if desktop_toml_path.is_file() {
        let desktop_toml = fs::read_to_string(&desktop_toml_path)
            .map_err(|e| format!("read surco-desktop/Cargo.toml: {e}"))?;
        let updated_desktop = replace_manifest_version(&desktop_toml, "[package]", bare_version)?;
        fs::write(&desktop_toml_path, updated_desktop)
            .map_err(|e| format!("write surco-desktop/Cargo.toml: {e}"))?;
    }
    Ok(())
}

fn update_changelog(root: &Path, bare_version: &str, section: &str) -> Result<(), String> {
    let path = root.join("CHANGELOG.md");
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let updated = splice_changelog(&existing, bare_version, section);
    fs::write(&path, updated).map_err(|e| format!("write CHANGELOG.md: {e}"))
}

fn git_stdout(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to run `git {}`: {e}", args.join(" ")))?;
    if !out.status.success() {
        return Err(format!(
            "`git {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run_git(root: &Path, args: &[&str]) -> Result<(), String> {
    let _ = git_stdout(root, args)?;
    Ok(())
}

fn run_cargo(root: &Path, args: &[&str]) -> Result<(), String> {
    let status = Command::new("cargo")
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|e| format!("failed to run `cargo {}`: {e}", args.join(" ")))?;
    if !status.success() {
        return Err(format!("`cargo {}` exited with {status}", args.join(" ")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_semver_with_or_without_v() {
        let v = SemVer::parse("0.2.0").expect("valid");
        assert_eq!(v.bare(), "0.2.0");
        assert_eq!(v.tag(), "v0.2.0");
        assert_eq!(SemVer::parse("v1.2.3").expect("valid").bare(), "1.2.3");
        assert!(SemVer::parse("0.2").is_err());
        assert!(SemVer::parse("abc").is_err());
    }

    #[test]
    fn changelog_places_breaking_changes_first() {
        let commits = vec![
            "fix(tty): answer DSR cursor probe on Windows".to_string(),
            "feat(core)!: open Piece trait and unified App contract".to_string(),
            "feat(hosts): browser WASM and GPUI desktop hosts".to_string(),
            "docs(hosts): document host matrix".to_string(),
        ];
        let sec = render_changelog_section("0.2.0", "2026-12-10", &commits);
        let brk = sec.find("### Breaking Changes").expect("breaking heading");
        let add = sec.find("### Added").expect("added heading");
        let fix = sec.find("### Fixed").expect("fixed heading");
        let chg = sec.find("### Changed").expect("changed heading");
        assert!(brk < add && add < fix && fix < chg, "wrong order:\n{sec}");
    }

    #[test]
    fn splice_inserts_and_replaces_idempotently() {
        let base = "# Changelog\n\n## [0.1.1] - 2026-12-05\n\n- Old\n";
        let sec = "## [0.2.0] - 2026-12-10\n\n### Added\n- New\n";
        let once = splice_changelog(base, "0.2.0", sec);
        assert!(once.find("## [0.2.0]").expect("0.2.0") < once.find("## [0.1.1]").expect("0.1.1"));
        let twice = splice_changelog(&once, "0.2.0", sec);
        assert_eq!(once, twice);
    }

    #[test]
    fn replaces_manifest_version_only_in_target_section() {
        let sample = "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.1.1\"\n\n[dependencies]\nfoo = { version = \"1.0\" }\n";
        let out =
            replace_manifest_version(sample, "[workspace.package]", "0.2.0").expect("replace");
        assert!(out.contains("version = \"0.2.0\""));
        assert!(out.contains("foo = { version = \"1.0\" }"));
    }

    #[test]
    fn replaces_internal_workspace_dep_versions_only() {
        let sample = "[workspace.dependencies]\nsurco-tokens = { path = \"crates/surco-tokens\", version = \"0.2.0\" }\nclap = { version = \"4\", default-features = false }\n";
        let out = replace_workspace_dep_versions(sample, "0.3.0");
        assert!(
            out.contains("surco-tokens = { path = \"crates/surco-tokens\", version = \"0.3.0\" }")
        );
        assert!(out.contains("clap = { version = \"4\", default-features = false }"));
    }
}
