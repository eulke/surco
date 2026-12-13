//! Live pseudo-terminal end-to-end tests driving the compiled `surco` binary
//! through `surco_test::PtyDriver` at narrow (45) and wide (160) unclamped widths.

use std::time::Duration;

use portable_pty::CommandBuilder;
use surco_test::PtyDriver;

#[test]
fn surco_show_runs_in_real_pty_at_45_and_160_cols_without_width_clamping() {
    let bin = env!("CARGO_BIN_EXE_surco");

    for &(cols, rows) in &[(45u16, 40u16), (160u16, 40u16)] {
        let mut cmd = CommandBuilder::new(bin);
        cmd.args(["show", "documents/receipt", "--format", "ansi"]);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");

        let mut driver = PtyDriver::spawn(cmd, cols, rows).expect("spawn pty");
        let status = driver
            .wait_exit(Duration::from_secs(8))
            .expect("wait for surco show exit");
        assert!(
            status.success(),
            "surco show failed at {cols}x{rows}: {status:?}"
        );

        let raw = driver.captured_text();
        let screen = driver.screen_text();
        assert!(
            screen.contains("Release Verification Receipt")
                || raw.contains("Release Verification Receipt"),
            "expected receipt title in PTY output at {cols}x{rows}; screen:\n{screen}"
        );
        assert!(
            raw.contains("\x1b["),
            "expected ANSI color styling on interactive truecolor PTY at {cols}x{rows}"
        );

        // On Unix PTYs the kernel forwards newlines verbatim, so measuring
        // `strip_sgr(&raw).lines()` verifies exact unwrapped row widths without
        // vt100 soft-wrapping masking any clamp.
        #[cfg(unix)]
        {
            let plain = surco_cli::strip_sgr(&raw);
            let raw_max_len = plain
                .lines()
                .map(|l| l.trim_end_matches('\r').trim_end().chars().count())
                .max()
                .unwrap_or(0);
            if cols == 160 {
                assert!(
                    raw_max_len > 120 && raw_max_len <= 160,
                    "160-col PTY must render past 120 columns without clamping (measured raw_max_len={raw_max_len})"
                );
            } else {
                assert!(
                    raw_max_len > 0 && raw_max_len <= usize::from(cols),
                    "45-col PTY must stay strictly within 45 columns without clamping up to 60 (measured raw_max_len={raw_max_len})"
                );
            }
        }

        // On Windows ConPTY, output is repainted via CSI cursor positioning
        // rather than verbatim `\n`, so inspect the rendered `vt100` rows.
        #[cfg(not(unix))]
        {
            let rendered_rows = driver.rows();
            let max_row_len = rendered_rows
                .iter()
                .map(|r| r.trim_end().chars().count())
                .max()
                .unwrap_or(0);
            if cols == 160 {
                assert!(
                    max_row_len > 120 && max_row_len <= 160,
                    "160-col ConPTY must paint past 120 columns without clamping (measured max_row_len={max_row_len})"
                );
            } else {
                assert!(
                    max_row_len > 0 && max_row_len <= usize::from(cols),
                    "45-col ConPTY must render cleanly within 45 columns (measured max_row_len={max_row_len})"
                );
                // If 45 cols were clamped up to 60 cols, the 60-col heading rule
                // on row 1 would spill onto row 2.
                assert!(
                    rendered_rows
                        .get(2)
                        .is_some_and(|r| !r.trim_start().starts_with('─')),
                    "45-col ConPTY must not wrap a 60-col rule onto row 2: {rendered_rows:?}"
                );
            }
        }
    }
}
