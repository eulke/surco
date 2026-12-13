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

        let screen = driver.screen_text();
        assert!(
            screen.contains("Release Verification Receipt")
                || driver
                    .captured_text()
                    .contains("Release Verification Receipt"),
            "expected receipt title in PTY output at {cols}x{rows}; screen:\n{screen}"
        );
        assert!(
            driver.captured_text().contains("\x1b["),
            "expected ANSI color styling on interactive truecolor PTY at {cols}x{rows}"
        );

        let max_row_len = driver
            .rows()
            .iter()
            .map(|r| r.trim_end().chars().count())
            .max()
            .unwrap_or(0);
        assert!(
            max_row_len > 0 && max_row_len <= usize::from(cols),
            "PTY row width {max_row_len} exceeded {cols} cols"
        );
    }
}
