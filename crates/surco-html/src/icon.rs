//! Exhaustive 16x16 inline stroke SVG iconography for [`IconKind`].

use core::fmt::Write;

use surco_core::icon::IconKind;

use crate::escape::write_svg_num;

/// Returns the inner SVG stroke primitives on a `0 0 16 16` viewBox for `icon`.
#[must_use]
pub(crate) const fn icon_inner_svg(icon: IconKind) -> &'static str {
    match icon {
        // Navigation & chevrons (14)
        IconKind::ChevronRight => r#"<path d="M6 3.5L10.5 8L6 12.5"/>"#,
        IconKind::ChevronLeft => r#"<path d="M10 3.5L5.5 8L10 12.5"/>"#,
        IconKind::ChevronUp => r#"<path d="M3.5 10L8 5.5L12.5 10"/>"#,
        IconKind::ChevronDown => r#"<path d="M3.5 6L8 10.5L12.5 6"/>"#,
        IconKind::ArrowRight => r#"<path d="M3 8H13M9 4L13 8L9 12"/>"#,
        IconKind::ArrowLeft => r#"<path d="M13 8H3M7 4L3 8L7 12"/>"#,
        IconKind::ArrowUp => r#"<path d="M8 13V3M4 7L8 3L12 7"/>"#,
        IconKind::ArrowDown => r#"<path d="M8 3V13M4 9L8 13L12 9"/>"#,
        IconKind::ArrowUpRight => r#"<path d="M4.5 11.5L11.5 4.5M6 4.5H11.5V10"/>"#,
        IconKind::Home => r#"<path d="M2.5 7.5L8 3L13.5 7.5V13H9.75V9.5H6.25V13H2.5Z"/>"#,
        IconKind::Menu => r#"<path d="M2.5 4.5H13.5M2.5 8H13.5M2.5 11.5H13.5"/>"#,
        IconKind::SidebarLeft => {
            r#"<rect x="2.5" y="3" width="11" height="10" rx="1.5"/><path d="M6 3V13"/>"#
        }
        IconKind::SidebarRight => {
            r#"<rect x="2.5" y="3" width="11" height="10" rx="1.5"/><path d="M10 3V13"/>"#
        }
        IconKind::ExternalLink => r#"<path d="M9.5 3H13V6.5M7 9L13 3M12 9.5V12.5H3.5V4H6.5"/>"#,

        // Actions & editing (20)
        IconKind::Plus => r#"<path d="M8 3V13M3 8H13"/>"#,
        IconKind::Minus => r#"<path d="M3 8H13"/>"#,
        IconKind::Close => r#"<path d="M4 4L12 12M12 4L4 12"/>"#,
        IconKind::Check => r#"<path d="M3.25 8.5L6.5 11.75L12.75 4.5"/>"#,
        IconKind::Copy => {
            r#"<rect x="5.5" y="5.5" width="8" height="8" rx="1.25"/><path d="M3.5 10.5H3A1 1 0 0 1 2 9.5V3A1 1 0 0 1 3 2H9.5A1 1 0 0 1 10.5 3V3.5"/>"#
        }
        IconKind::Paste => {
            r#"<rect x="3.5" y="3.5" width="9" height="10.5" rx="1.25"/><path d="M6 2H10V4.5H6Z"/>"#
        }
        IconKind::Cut => {
            r#"<circle cx="4.5" cy="11.5" r="2"/><circle cx="11.5" cy="11.5" r="2"/><path d="M5.7 9.9L11.5 3M10.3 9.9L4.5 3"/>"#
        }
        IconKind::Edit => r#"<path d="M3 13H6L12.75 6.25A1.4 1.4 0 0 0 10.75 4.25L4 11V13Z"/>"#,
        IconKind::Trash => r#"<path d="M3 4.5H13M6 4.5V3H10V4.5M4.5 4.5L5.25 13H10.75L11.5 4.5"/>"#,
        IconKind::Save => {
            r#"<path d="M3 3H11L13 5V13H3Z"/><path d="M5.5 3V6.5H10V3M5.5 13V9.5H10.5V13"/>"#
        }
        IconKind::Undo => {
            r#"<path d="M5.5 4.5L2.5 7.5L5.5 10.5M3 7.5H9.5A3.25 3.25 0 1 1 9.5 14H7.5"/>"#
        }
        IconKind::Redo => {
            r#"<path d="M10.5 4.5L13.5 7.5L10.5 10.5M13 7.5H6.5A3.25 3.25 0 1 0 6.5 14H8.5"/>"#
        }
        IconKind::Refresh => r#"<path d="M13 4V7.5H9.5M12.6 7A5 5 0 1 0 12.2 10.5"/>"#,
        IconKind::Download => r#"<path d="M8 2.5V10M5 7.5L8 10.5L11 7.5M3 12.5H13"/>"#,
        IconKind::Upload => r#"<path d="M8 10.5V3M5 5.5L8 2.5L11 5.5M3 12.5H13"/>"#,
        IconKind::Share => {
            r#"<circle cx="11.5" cy="3.75" r="1.75"/><circle cx="4.5" cy="8" r="1.75"/><circle cx="11.5" cy="12.25" r="1.75"/><path d="M6.1 7.05L9.9 4.7M6.1 8.95L9.9 11.3"/>"#
        }
        IconKind::Search => r#"<circle cx="7" cy="7" r="4.25"/><path d="M10.2 10.2L13.5 13.5"/>"#,
        IconKind::Filter => r#"<path d="M2.5 3.5H13.5L9.5 8.25V12.5L6.5 11V8.25Z"/>"#,
        IconKind::SortAsc => {
            r#"<path d="M5 12.5V3.5M2.75 5.75L5 3.5L7.25 5.75M9.5 5.5H13.5M9.5 8.5H12.5M9.5 11.5H11.5"/>"#
        }
        IconKind::SortDesc => {
            r#"<path d="M5 3.5V12.5M2.75 10.25L5 12.5L7.25 10.25M9.5 5.5H11.5M9.5 8.5H12.5M9.5 11.5H13.5"/>"#
        }

        // Status & feedback (10)
        IconKind::Info => r#"<circle cx="8" cy="8" r="5.75"/><path d="M8 7.25V11M8 5H8.01"/>"#,
        IconKind::Success => {
            r#"<circle cx="8" cy="8" r="5.75"/><path d="M5.5 8.25L7.25 10L10.75 6.25"/>"#
        }
        IconKind::Warning => {
            r#"<path d="M8 2.5L13.75 13H2.25Z"/><path d="M8 6.5V9.5M8 11.25H8.01"/>"#
        }
        IconKind::Danger => r#"<circle cx="8" cy="8" r="5.75"/><path d="M6 6L10 10M10 6L6 10"/>"#,
        IconKind::Help => {
            r#"<circle cx="8" cy="8" r="5.75"/><path d="M6.25 6.25A1.75 1.75 0 1 1 9 7.7C8.3 8.1 8 8.5 8 9.25M8 11.25H8.01"/>"#
        }
        IconKind::Bell => {
            r#"<path d="M4.5 10.5V7A3.5 3.5 0 0 1 11.5 7V10.5L13 12H3Z"/><path d="M6.75 12A1.25 1.25 0 0 0 9.25 12"/>"#
        }
        IconKind::Clock => r#"<circle cx="8" cy="8" r="5.75"/><path d="M8 4.75V8.25L10.5 9.75"/>"#,
        IconKind::Sparkles => r#"<path d="M8 2L9.2 6.8L14 8L9.2 9.2L8 14L6.8 9.2L2 8L6.8 6.8Z"/>"#,
        IconKind::Lock => {
            r#"<rect x="3.5" y="7" width="9" height="6.5" rx="1.25"/><path d="M5.5 7V5A2.5 2.5 0 0 1 10.5 5V7"/>"#
        }
        IconKind::Unlock => {
            r#"<rect x="3.5" y="7" width="9" height="6.5" rx="1.25"/><path d="M5.5 7V5A2.5 2.5 0 0 1 10.2 3.8"/>"#
        }

        // Media & execution (8)
        IconKind::Play => r#"<path d="M5 3.25L12.5 8L5 12.75Z"/>"#,
        IconKind::Pause => r#"<path d="M5.5 3.5V12.5M10.5 3.5V12.5"/>"#,
        IconKind::Stop => r#"<rect x="4" y="4" width="8" height="8" rx="1"/>"#,
        IconKind::StepForward => r#"<path d="M4 3.5L9.5 8L4 12.5ZM11.5 3.5V12.5"/>"#,
        IconKind::FastForward => r#"<path d="M2.5 4L7.5 8L2.5 12ZM8.5 4L13.5 8L8.5 12Z"/>"#,
        IconKind::Rewind => r#"<path d="M13.5 4L8.5 8L13.5 12ZM7.5 4L2.5 8L7.5 12Z"/>"#,
        IconKind::Maximize => r#"<path d="M3 6V3H6M10 3H13V6M13 10V13H10M6 13H3V10"/>"#,
        IconKind::Minimize => r#"<path d="M6 3V6H3M10 6V3M10 6H13M10 13V10H13M6 10H3M6 10V13"/>"#,

        // Files, code & developer tools (14)
        IconKind::File => r#"<path d="M4 2.5H9.5L12.5 5.5V13.5H4Z"/><path d="M9.5 2.5V5.5H12.5"/>"#,
        IconKind::FileCode => {
            r#"<path d="M4 2.5H9.5L12.5 5.5V13.5H4Z"/><path d="M6.75 8.25L5.5 9.5L6.75 10.75M9.25 8.25L10.5 9.5L9.25 10.75"/>"#
        }
        IconKind::FileDiff => {
            r#"<path d="M4 2.5H9.5L12.5 5.5V13.5H4Z"/><path d="M8 7V10M6.5 8.5H9.5M6.5 11.5H9.5"/>"#
        }
        IconKind::Folder => r#"<path d="M2.5 4H6.5L8 5.5H13.5V12.5H2.5Z"/>"#,
        IconKind::FolderOpen => {
            r#"<path d="M2.5 4H6.5L8 5.5H13V7.5M2.5 12.5L4 7.5H14L12.5 12.5Z"/>"#
        }
        IconKind::Terminal => {
            r#"<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M4.75 6.25L7 8L4.75 9.75M8.5 9.75H11.25"/>"#
        }
        IconKind::Code => {
            r#"<path d="M5.25 4.5L2 8L5.25 11.5M10.75 4.5L14 8L10.75 11.5M9 3.5L7 12.5"/>"#
        }
        IconKind::GitBranch => {
            r#"<circle cx="4.75" cy="4" r="1.5"/><circle cx="4.75" cy="12" r="1.5"/><circle cx="11.25" cy="5.5" r="1.5"/><path d="M4.75 5.5V10.5M11.25 7C11.25 9.5 7 9.5 4.75 10.5"/>"#
        }
        IconKind::GitCommit => {
            r#"<circle cx="8" cy="8" r="2.25"/><path d="M2 8H5.75M10.25 8H14"/>"#
        }
        IconKind::GitMerge => {
            r#"<circle cx="4.75" cy="4" r="1.5"/><circle cx="4.75" cy="12" r="1.5"/><circle cx="11.25" cy="10.5" r="1.5"/><path d="M4.75 5.5V10.5M4.75 5.5C4.75 8.5 8 10.5 9.75 10.5"/>"#
        }
        IconKind::GitPullRequest => {
            r#"<circle cx="4.5" cy="4" r="1.5"/><circle cx="4.5" cy="12" r="1.5"/><circle cx="11.5" cy="12" r="1.5"/><path d="M4.5 5.5V10.5M8.5 4H11.5V10.5M9.75 2.75L8.5 4L9.75 5.25"/>"#
        }
        IconKind::Bug => {
            r#"<ellipse cx="8" cy="9" rx="3" ry="4"/><path d="M6.25 5.25V4A1.75 1.75 0 0 1 9.75 4V5.25M3 7H5M11 7H13M2.5 10H5M11 10H13.5M3.5 13L5.5 11.5M12.5 13L10.5 11.5"/>"#
        }
        IconKind::Database => {
            r#"<ellipse cx="8" cy="4.25" rx="4.75" ry="1.75"/><path d="M3.25 4.25V11.75C3.25 12.7 5.4 13.5 8 13.5S12.75 12.7 12.75 11.75V4.25M3.25 8C3.25 8.95 5.4 9.75 8 9.75S12.75 8.95 12.75 8"/>"#
        }
        IconKind::Server => {
            r#"<rect x="2.5" y="3" width="11" height="4" rx="1"/><rect x="2.5" y="9" width="11" height="4" rx="1"/><path d="M5 5H5.01M5 11H5.01"/>"#
        }

        // Views, appearance & layout (14)
        IconKind::Sun => {
            r#"<circle cx="8" cy="8" r="2.75"/><path d="M8 2V3.25M8 12.75V14M2 8H3.25M12.75 8H14M3.75 3.75L4.65 4.65M11.35 11.35L12.25 12.25M12.25 3.75L11.35 4.65M4.65 11.35L3.75 12.25"/>"#
        }
        IconKind::Moon => {
            r#"<path d="M12.5 9.75A4.75 4.75 0 0 1 6.25 3.5A5.25 5.25 0 1 0 12.5 9.75Z"/>"#
        }
        IconKind::Contrast => {
            r#"<circle cx="8" cy="8" r="5.5"/><path d="M8 2.5A5.5 5.5 0 0 1 8 13.5Z" fill="currentColor" stroke="none"/>"#
        }
        IconKind::Eye => {
            r#"<path d="M2 8C3.5 5 5.5 3.75 8 3.75S12.5 5 14 8C12.5 11 10.5 12.25 8 12.25S3.5 11 2 8Z"/><circle cx="8" cy="8" r="1.75"/>"#
        }
        IconKind::EyeOff => {
            r#"<path d="M2.5 2.5L13.5 13.5M6.5 4A6 6 0 0 1 14 8C13.3 9.4 12.3 10.5 11.1 11.2M4.5 5.1C3.4 5.9 2.6 6.9 2 8C3.5 11 5.5 12.25 8 12.25C8.9 12.25 9.7 12.1 10.4 11.75"/>"#
        }
        IconKind::Settings => {
            r#"<circle cx="8" cy="8" r="2.25"/><path d="M8 2.25V3.75M8 12.25V13.75M2.25 8H3.75M12.25 8H13.75M3.9 3.9L5 5M11 11L12.1 12.1M12.1 3.9L11 5M5 11L3.9 12.1"/>"#
        }
        IconKind::Sliders => {
            r#"<path d="M2.5 4.5H5.5M8.5 4.5H13.5M2.5 8H9.5M12.5 8H13.5M2.5 11.5H4.5M7.5 11.5H13.5"/><circle cx="7" cy="4.5" r="1.25"/><circle cx="11" cy="8" r="1.25"/><circle cx="6" cy="11.5" r="1.25"/>"#
        }
        IconKind::Layers => {
            r#"<path d="M8 2.5L13.5 5.5L8 8.5L2.5 5.5Z"/><path d="M2.5 8.5L8 11.5L13.5 8.5M2.5 11L8 14L13.5 11"/>"#
        }
        IconKind::LayoutGrid => {
            r#"<rect x="2.5" y="2.5" width="4.5" height="4.5" rx="0.75"/><rect x="9" y="2.5" width="4.5" height="4.5" rx="0.75"/><rect x="2.5" y="9" width="4.5" height="4.5" rx="0.75"/><rect x="9" y="9" width="4.5" height="4.5" rx="0.75"/>"#
        }
        IconKind::LayoutList => {
            r#"<rect x="2.5" y="3" width="3" height="3" rx="0.5"/><path d="M7.5 4.5H13.5"/><rect x="2.5" y="10" width="3" height="3" rx="0.5"/><path d="M7.5 11.5H13.5"/>"#
        }
        IconKind::ChartBar => r#"<path d="M2.5 13H13.5M4.5 13V8.5M8 13V4.5M11.5 13V6.5"/>"#,
        IconKind::ChartLine => r#"<path d="M2.5 3V13H13.5M4.5 10.5L7.25 7.5L9.75 9.25L13 5"/>"#,
        IconKind::Workflow => {
            r#"<rect x="2" y="2.5" width="4" height="4" rx="0.75"/><rect x="10" y="2.5" width="4" height="4" rx="0.75"/><rect x="6" y="9.5" width="4" height="4" rx="0.75"/><path d="M6 4.5H10M8 4.5V9.5"/>"#
        }
        IconKind::MoreHorizontal => {
            r#"<circle cx="4" cy="8" r="1" fill="currentColor" stroke="none"/><circle cx="8" cy="8" r="1" fill="currentColor" stroke="none"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/>"#
        }
    }
}

/// Appends an inline `<svg class="s-icon ...">` for `icon`.
pub(crate) fn write_icon_svg(out: &mut String, icon: IconKind, extra_class: &str) {
    write_svg(out, icon_inner_svg(icon), extra_class);
}

/// Appends the octagon of a limit that is reached: the shape of a stop sign, which
/// no [`IconKind`] has.
pub(crate) fn write_octagon_svg(out: &mut String) {
    write_svg(
        out,
        r#"<path d="M5.5 1.75H10.5L14.25 5.5V10.5L10.5 14.25H5.5L1.75 10.5V5.5Z"/><path d="M8 5V8.5M8 11H8.01"/>"#,
        "",
    );
}

fn write_svg(out: &mut String, inner: &str, extra_class: &str) {
    out.push_str(r#"<svg class="s-icon"#);
    if !extra_class.is_empty() {
        out.push(' ');
        out.push_str(extra_class);
    }
    out.push_str(
        r#"" viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">"#,
    );
    out.push_str(inner);
    out.push_str("</svg>");
}

/// Appends an inline SVG `<g>` placing `icon` inside another `<svg>` coordinate space.
pub(crate) fn write_icon_group(
    out: &mut String,
    icon: IconKind,
    x: f64,
    y: f64,
    size: f64,
    stroke: &str,
) {
    let scale = size / 16.0;
    out.push_str(r#"<g transform="translate("#);
    write_svg_num(out, x);
    out.push(',');
    write_svg_num(out, y);
    out.push_str(") scale(");
    write_svg_num(out, scale);
    let _ = write!(
        out,
        r#")" fill="none" stroke="{stroke}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">"#,
    );
    out.push_str(icon_inner_svg(icon));
    out.push_str("</g>");
}
