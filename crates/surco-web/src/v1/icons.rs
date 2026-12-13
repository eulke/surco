//! Vector SVG icon geometry for all 80 [`surco_core::v1::IconKind`] variants.
//!
//! Every icon uses a uniform `16x16` stroke grid (`stroke="currentColor"`,
//! `stroke-width="1.5"`, `stroke-linecap="round"`, `stroke-linejoin="round"`),
//! requiring zero icon fonts and zero `data:` URIs.

use surco_core::v1::IconKind;

/// Returns the SVG `<path d="...">` command list for `icon` on a `16x16` viewBox.
#[must_use]
pub const fn icon_paths(icon: IconKind) -> &'static [&'static str] {
    match icon {
        // Navigation & chevrons (14)
        IconKind::ChevronRight => &["M6 3.5L10.5 8L6 12.5"],
        IconKind::ChevronLeft => &["M10 3.5L5.5 8L10 12.5"],
        IconKind::ChevronUp => &["M3.5 10L8 5.5L12.5 10"],
        IconKind::ChevronDown => &["M3.5 6L8 10.5L12.5 6"],
        IconKind::ArrowRight => &["M3 8H13", "M9 4L13 8L9 12"],
        IconKind::ArrowLeft => &["M13 8H3", "M7 4L3 8L7 12"],
        IconKind::ArrowUp => &["M8 13V3", "M4 7L8 3L12 7"],
        IconKind::ArrowDown => &["M8 3V13", "M4 9L8 13L12 9"],
        IconKind::ArrowUpRight => &["M4.5 11.5L11.5 4.5", "M6 4.5H11.5V10"],
        IconKind::Home => &[
            "M2.5 7.5L8 2.5L13.5 7.5",
            "M4 6.5V13.5H12V6.5",
            "M6.5 13.5V9.5H9.5V13.5",
        ],
        IconKind::Menu => &["M2.5 4.5H13.5", "M2.5 8H13.5", "M2.5 11.5H13.5"],
        IconKind::SidebarLeft => &["M2.5 3H13.5V13H2.5Z", "M6 3V13"],
        IconKind::SidebarRight => &["M2.5 3H13.5V13H2.5Z", "M10 3V13"],
        IconKind::ExternalLink => &[
            "M9.5 2.5H13.5V6.5",
            "M7.5 8.5L13.5 2.5",
            "M12 9.5V13.5H2.5V4H6.5",
        ],

        // Actions & editing (20)
        IconKind::Plus => &["M8 3V13", "M3 8H13"],
        IconKind::Minus => &["M3 8H13"],
        IconKind::Close => &["M4 4L12 12", "M12 4L4 12"],
        IconKind::Check => &["M3 8.5L6.5 12L13 4.5"],
        IconKind::Copy => &["M5.5 5.5H13V13H5.5Z", "M3 10.5V3H10.5"],
        IconKind::Paste => &["M5.5 3.5H4V13.5H12V3.5H10.5", "M5.5 2.5H10.5V5H5.5Z"],
        IconKind::Cut => &[
            "M4.5 4.5M4.5 6A1.5 1.5 0 1 0 4.5 3A1.5 1.5 0 1 0 4.5 6",
            "M4.5 13A1.5 1.5 0 1 0 4.5 10A1.5 1.5 0 1 0 4.5 13",
            "M5.7 5.5L13 11.5",
            "M5.7 10.5L13 4.5",
        ],
        IconKind::Edit => &["M11 2.5L13.5 5L6 12.5H3.5V10L11 2.5Z"],
        IconKind::Trash => &[
            "M2.5 4.5H13.5",
            "M6 4.5V2.5H10V4.5",
            "M4 4.5L4.8 13.5H11.2L12 4.5",
            "M6.5 7.5V11",
            "M9.5 7.5V11",
        ],
        IconKind::Save => &[
            "M3 2.5H11L13.5 5V13.5H3V2.5Z",
            "M5.5 2.5V6H10.5V2.5",
            "M5.5 13.5V9.5H10.5V13.5",
        ],
        IconKind::Undo => &["M5.5 4L2.5 7L5.5 10", "M3 7H9.5A3.5 3.5 0 0 1 9.5 14H6.5"],
        IconKind::Redo => &[
            "M10.5 4L13.5 7L10.5 10",
            "M13 7H6.5A3.5 3.5 0 0 0 6.5 14H9.5",
        ],
        IconKind::Refresh => &["M13 8A5 5 0 1 1 11.5 4.5", "M13 2.5V5.5H10"],
        IconKind::Download => &["M8 2.5V10", "M5 7L8 10L11 7", "M3 13H13"],
        IconKind::Upload => &["M8 10.5V3", "M5 6L8 3L11 6", "M3 13H13"],
        IconKind::Share => &[
            "M12 4.5A1.5 1.5 0 1 0 12 1.5A1.5 1.5 0 1 0 12 4.5",
            "M4 9.5A1.5 1.5 0 1 0 4 6.5A1.5 1.5 0 1 0 4 9.5",
            "M12 14.5A1.5 1.5 0 1 0 12 11.5A1.5 1.5 0 1 0 12 14.5",
            "M5.3 7.2L10.7 3.8",
            "M5.3 8.8L10.7 12.2",
        ],
        IconKind::Search => &[
            "M7 11.5A4.5 4.5 0 1 0 7 2.5A4.5 4.5 0 1 0 7 11.5",
            "M10.5 10.5L13.5 13.5",
        ],
        IconKind::Filter => &["M2.5 3.5H13.5L9.5 8.2V12.5L6.5 11V8.2L2.5 3.5Z"],
        IconKind::SortAsc => &[
            "M5 12V4",
            "M2.5 6.5L5 4L7.5 6.5",
            "M9.5 6H13.5",
            "M9.5 9H12.5",
            "M9.5 12H11.5",
        ],
        IconKind::SortDesc => &[
            "M5 4V12",
            "M2.5 9.5L5 12L7.5 9.5",
            "M9.5 6H13.5",
            "M9.5 9H12.5",
            "M9.5 12H11.5",
        ],

        // Status & feedback (10)
        IconKind::Info => &[
            "M8 13.5A5.5 5.5 0 1 0 8 2.5A5.5 5.5 0 1 0 8 13.5",
            "M8 7.5V11",
            "M8 5.2H8.01",
        ],
        IconKind::Success => &[
            "M8 13.5A5.5 5.5 0 1 0 8 2.5A5.5 5.5 0 1 0 8 13.5",
            "M5.5 8.2L7.2 10L10.8 6",
        ],
        IconKind::Warning => &["M8 2.5L14 13H2L8 2.5Z", "M8 6.5V9.5", "M8 11.3H8.01"],
        IconKind::Danger => &[
            "M8 13.5A5.5 5.5 0 1 0 8 2.5A5.5 5.5 0 1 0 8 13.5",
            "M6 6L10 10",
            "M10 6L6 10",
        ],
        IconKind::Help => &[
            "M8 13.5A5.5 5.5 0 1 0 8 2.5A5.5 5.5 0 1 0 8 13.5",
            "M6.4 6.3A1.7 1.7 0 0 1 9.6 7.1C9.6 8.2 8 8.4 8 9.4",
            "M8 11.4H8.01",
        ],
        IconKind::Bell => &[
            "M4 11H12L11 9.5V6.5A3 3 0 0 0 5 6.5V9.5L4 11Z",
            "M6.5 13A1.5 1.5 0 0 0 9.5 13",
        ],
        IconKind::Clock => &[
            "M8 13.5A5.5 5.5 0 1 0 8 2.5A5.5 5.5 0 1 0 8 13.5",
            "M8 5V8L10.5 9.5",
        ],
        IconKind::Sparkles => &[
            "M8 2L9.3 6.2L13.5 7.5L9.3 8.8L8 13L6.7 8.8L2.5 7.5L6.7 6.2L8 2Z",
            "M12.5 2.5V4.5",
            "M11.5 3.5H13.5",
        ],
        IconKind::Lock => &[
            "M4 7.5H12V13.5H4V7.5Z",
            "M5.5 7.5V5.2A2.5 2.5 0 0 1 10.5 5.2V7.5",
        ],
        IconKind::Unlock => &["M4 7.5H12V13.5H4V7.5Z", "M5.5 7.5V5.2A2.5 2.5 0 0 1 10.2 4"],

        // Media & execution (8)
        IconKind::Play => &["M5 3.5L13 8L5 12.5V3.5Z"],
        IconKind::Pause => &["M5 3.5V12.5", "M11 3.5V12.5"],
        IconKind::Stop => &["M4 4H12V12H4V4Z"],
        IconKind::StepForward => &["M4 4L9.5 8L4 12V4Z", "M12 4V12"],
        IconKind::FastForward => &["M2.5 4L8 8L2.5 12V4Z", "M8.5 4L14 8L8.5 12V4Z"],
        IconKind::Rewind => &["M13.5 4L8 8L13.5 12V4Z", "M7.5 4L2 8L7.5 12V4Z"],
        IconKind::Maximize => &[
            "M3 6.5V3H6.5",
            "M9.5 3H13V6.5",
            "M13 9.5V13H9.5",
            "M6.5 13H3V9.5",
        ],
        IconKind::Minimize => &["M6 3V6H3", "M10 3V6H13", "M10 13V10H13", "M6 13V10H3"],

        // Files, code & developer tools (14)
        IconKind::File => &["M4 2.5H9.5L12.5 5.5V13.5H4V2.5Z", "M9.5 2.5V5.5H12.5"],
        IconKind::FileCode => &[
            "M4 2.5H9.5L12.5 5.5V13.5H4V2.5Z",
            "M7 8.5L5.8 9.7L7 11",
            "M9.5 8.5L10.7 9.7L9.5 11",
        ],
        IconKind::FileDiff => &[
            "M4 2.5H9.5L12.5 5.5V13.5H4V2.5Z",
            "M8 7V10",
            "M6.5 8.5H9.5",
            "M6.5 11.5H9.5",
        ],
        IconKind::Folder => &["M2.5 4H6.5L8 5.8H13.5V12.5H2.5V4Z"],
        IconKind::FolderOpen => &["M2.5 4H6.5L8 5.8H13V7.5", "M2.5 7.5H14L12.5 12.5H2.5V4Z"],
        IconKind::Terminal => &["M3 4.5L6.5 8L3 11.5", "M8 11.5H13"],
        IconKind::Code => &[
            "M5.5 4.5L2 8L5.5 11.5",
            "M10.5 4.5L14 8L10.5 11.5",
            "M9 3.5L7 12.5",
        ],
        IconKind::GitBranch => &[
            "M4.5 5A1.5 1.5 0 1 0 4.5 2A1.5 1.5 0 1 0 4.5 5",
            "M4.5 14A1.5 1.5 0 1 0 4.5 11A1.5 1.5 0 1 0 4.5 14",
            "M11.5 7A1.5 1.5 0 1 0 11.5 4A1.5 1.5 0 1 0 11.5 7",
            "M4.5 5V11",
            "M11.5 7C11.5 9.5 4.5 9 4.5 11",
        ],
        IconKind::GitCommit => &[
            "M8 10.5A2.5 2.5 0 1 0 8 5.5A2.5 2.5 0 1 0 8 10.5",
            "M2 8H5.5",
            "M10.5 8H14",
        ],
        IconKind::GitMerge => &[
            "M4.5 5A1.5 1.5 0 1 0 4.5 2A1.5 1.5 0 1 0 4.5 5",
            "M4.5 14A1.5 1.5 0 1 0 4.5 11A1.5 1.5 0 1 0 4.5 14",
            "M11.5 11A1.5 1.5 0 1 0 11.5 8A1.5 1.5 0 1 0 11.5 11",
            "M4.5 5V11",
            "M4.5 5C4.5 8 7.5 9.5 10 9.5",
        ],
        IconKind::GitPullRequest => &[
            "M4.5 5A1.5 1.5 0 1 0 4.5 2A1.5 1.5 0 1 0 4.5 5",
            "M4.5 14A1.5 1.5 0 1 0 4.5 11A1.5 1.5 0 1 0 4.5 14",
            "M11.5 14A1.5 1.5 0 1 0 11.5 11A1.5 1.5 0 1 0 11.5 14",
            "M4.5 5V11",
            "M11.5 11V6A2 2 0 0 0 9.5 4H8",
            "M9.5 2.5L8 4L9.5 5.5",
        ],
        IconKind::Bug => &[
            "M5.5 6.5H10.5V10.5A2.5 2.5 0 0 1 5.5 10.5V6.5Z",
            "M6.5 6.5V5A1.5 1.5 0 0 1 9.5 5V6.5",
            "M3 7.5H5.5",
            "M10.5 7.5H13",
            "M3.5 10.5H5.5",
            "M10.5 10.5H12.5",
            "M5 4L6.2 5",
            "M11 4L9.8 5",
        ],
        IconKind::Database => &[
            "M3.5 4.5C3.5 3.4 5.5 2.5 8 2.5C10.5 2.5 12.5 3.4 12.5 4.5C12.5 5.6 10.5 6.5 8 6.5C5.5 6.5 3.5 5.6 3.5 4.5Z",
            "M3.5 4.5V11.5C3.5 12.6 5.5 13.5 8 13.5C10.5 13.5 12.5 12.6 12.5 11.5V4.5",
            "M3.5 8C3.5 9.1 5.5 10 8 10C10.5 10 12.5 9.1 12.5 8",
        ],
        IconKind::Server => &[
            "M2.5 3H13.5V7H2.5Z",
            "M2.5 9H13.5V13H2.5Z",
            "M5 5H5.01",
            "M5 11H5.01",
        ],

        // Views, appearance & layout (14)
        IconKind::Sun => &[
            "M8 10.5A2.5 2.5 0 1 0 8 5.5A2.5 2.5 0 1 0 8 10.5",
            "M8 2V3.5",
            "M8 12.5V14",
            "M2 8H3.5",
            "M12.5 8H14",
            "M3.8 3.8L4.9 4.9",
            "M11.1 11.1L12.2 12.2",
            "M12.2 3.8L11.1 4.9",
            "M4.9 11.1L3.8 12.2",
        ],
        IconKind::Moon => &["M12.8 9.8A5 5 0 0 1 6.2 3.2A5.2 5.2 0 1 0 12.8 9.8Z"],
        IconKind::Contrast => &[
            "M8 13.5A5.5 5.5 0 1 0 8 2.5A5.5 5.5 0 1 0 8 13.5",
            "M8 2.5V13.5",
            "M8 5.5H12.5",
            "M8 8H13.5",
            "M8 10.5H12.5",
        ],
        IconKind::Eye => &[
            "M2 8C3.5 5 5.7 3.8 8 3.8C10.3 3.8 12.5 5 14 8C12.5 11 10.3 12.2 8 12.2C5.7 12.2 3.5 11 2 8Z",
            "M8 9.8A1.8 1.8 0 1 0 8 6.2A1.8 1.8 0 1 0 8 9.8",
        ],
        IconKind::EyeOff => &[
            "M2.5 2.5L13.5 13.5",
            "M6.5 4.2A6.5 6.5 0 0 1 14 8C13.3 9.4 12.3 10.4 11.2 11.1",
            "M4.8 4.9C3.7 5.6 2.7 6.6 2 8C3.5 11 5.7 12.2 8 12.2C8.7 12.2 9.4 12.1 10 11.8",
        ],
        IconKind::Settings => &[
            "M8 10A2 2 0 1 0 8 6A2 2 0 1 0 8 10",
            "M8 2.2V3.8",
            "M8 12.2V13.8",
            "M2.2 8H3.8",
            "M12.2 8H13.8",
            "M3.9 3.9L5 5",
            "M11 11L12.1 12.1",
            "M12.1 3.9L11 5",
            "M5 11L3.9 12.1",
        ],
        IconKind::Sliders => &[
            "M3 4.5H13",
            "M3 8H13",
            "M3 11.5H13",
            "M6 3V6",
            "M10.5 6.5V9.5",
            "M5 10V13",
        ],
        IconKind::Layers => &[
            "M8 2.5L13.5 5.5L8 8.5L2.5 5.5L8 2.5Z",
            "M2.5 8.5L8 11.5L13.5 8.5",
            "M2.5 11.2L8 14L13.5 11.2",
        ],
        IconKind::LayoutGrid => &[
            "M2.5 2.5H6.8V6.8H2.5Z",
            "M9.2 2.5H13.5V6.8H9.2Z",
            "M2.5 9.2H6.8V13.5H2.5Z",
            "M9.2 9.2H13.5V13.5H9.2Z",
        ],
        IconKind::LayoutList => &[
            "M2.5 3.5H5V6H2.5Z",
            "M7.5 4.8H13.5",
            "M2.5 10H5V12.5H2.5Z",
            "M7.5 11.2H13.5",
        ],
        IconKind::ChartBar => &["M3 13H13.5", "M4.5 13V8.5", "M8 13V5", "M11.5 13V3"],
        IconKind::ChartLine => &["M2.5 3V13H13.5", "M4.5 10.5L7.5 7.5L10 9.5L13 5"],
        IconKind::Workflow => &[
            "M2.5 3H6.5V6.5H2.5Z",
            "M9.5 9.5H13.5V13H9.5Z",
            "M6.5 4.8H11.5V9.5",
        ],
        IconKind::MoreHorizontal => &["M4 8H4.01", "M8 8H8.01", "M12 8H12.01"],
    }
}
