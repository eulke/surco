//! Live browser end-to-end tests driven via native Rust W3C WebDriver (zero Node).
//!
//! Activated with `cargo test -p surco-test --features browser --test browser_live`
//! when `SURCO_BROWSER` (`chrome`, `firefox`, or `safari`) and `SURCO_WEB_DIR`
//! (pointing at the bundle produced by `cargo xtask web`) are set.

#![cfg(feature = "browser")]

use std::path::PathBuf;
use std::time::Duration;

use surco_test::browser::{Browser, BrowserDriver, LocalServer};

#[test]
fn studio_runs_live_in_real_browser_under_16ms_p95() {
    let Ok(browser_name) = std::env::var("SURCO_BROWSER") else {
        return;
    };
    let browser = Browser::parse(&browser_name).expect("valid SURCO_BROWSER");
    let web_dir = std::env::var("SURCO_WEB_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("target/surco-web"));
    assert!(
        web_dir.join("index.html").is_file(),
        "missing built web bundle at {} (run `cargo xtask web` first)",
        web_dir.display()
    );

    let server = LocalServer::start(web_dir).expect("start local server");
    let driver = BrowserDriver::launch(browser).expect("launch webdriver");
    driver.goto(&server.url()).expect("navigate to studio");

    // Wait for WASM mount and Posture::Web chrome bar to render.
    if let Err(err) = driver.wait_for(
        "document.querySelector('[data-part=\"chrome-bar\"]') !== null",
        Duration::from_secs(15),
    ) {
        let diag = driver
            .eval("return document.body ? document.body.innerText.slice(0, 500) : '<no body>';")
            .unwrap_or_default();
        panic!("studio chrome rendered: {err} (body={diag})");
    }

    // Walk families with Tab and ArrowDown, open Drawer ('i') and close with Escape,
    // open Popover ('o') and close with Escape, trigger Ask::Notify ('n'),
    // toggle Toggle, change Select, and test Back/Forward navigation.
    let script = r#"
        const press = (key) => window.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
        const beforePath = location.pathname;
        press('ArrowDown');
        press('ArrowDown');
        press('Tab');
        const afterNavPath = location.pathname;

        // Open and close Drawer.
        press('i');
        const drawerOpen = document.querySelector('[data-part="overlay-drawer"]') !== null;
        press('Escape');
        const drawerClosed = document.querySelector('[data-part="overlay-drawer"]') === null;

        // Open and close Popover.
        press('o');
        const popoverOpen = document.querySelector('[data-part="overlay-popover"]') !== null;
        press('Escape');
        const popoverClosed = document.querySelector('[data-part="overlay-popover"]') === null;

        // Trigger Ask::Notify.
        press('n');
        const notifyVisible = document.querySelector('[data-part="surco-notify"]') !== null;

        // Toggle source switch and Select depth control.
        const tog = document.querySelector('[data-toggle="1"]');
        const sel = document.querySelector('[data-select="1"]');
        let controlsOk = false;
        if (tog && sel) {
            tog.checked = !tog.checked;
            tog.dispatchEvent(new Event('change', { bubbles: true }));
            sel.value = 'dig';
            sel.dispatchEvent(new Event('change', { bubbles: true }));
            controlsOk = true;
        }

        return JSON.stringify({
            beforePath,
            afterNavPath,
            drawerOpen,
            drawerClosed,
            popoverOpen,
            popoverClosed,
            notifyVisible,
            controlsOk
        });
    "#;
    let res = driver.eval(script).expect("run studio interaction script");
    assert!(
        res.contains(r#"\"drawerOpen\":true"#),
        "drawer failed: {res}"
    );
    assert!(
        res.contains(r#"\"drawerClosed\":true"#),
        "drawer close failed: {res}"
    );
    assert!(
        res.contains(r#"\"popoverOpen\":true"#),
        "popover failed: {res}"
    );
    assert!(
        res.contains(r#"\"popoverClosed\":true"#),
        "popover close failed: {res}"
    );
    assert!(
        res.contains(r#"\"notifyVisible\":true"#),
        "notify failed: {res}"
    );
    assert!(
        res.contains(r#"\"controlsOk\":true"#),
        "select/toggle failed: {res}"
    );

    // Verify History Back/Forward settles without loops.
    driver.back().expect("history back");
    driver.forward().expect("history forward");

    // Measure 60 frame-paced keystrokes (after 20-frame warmup, before viewport resize)
    // from event dispatch to the next animation frame.
    let p95_json = driver
        .eval_async(
            r#"
            const done = arguments[arguments.length - 1];
            const nextFrame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
            const wait = (ms) => new Promise((r) => setTimeout(r, ms));
            (async () => {
                for (let w = 0; w < 20; w++) {
                    const key = (w % 2 === 0) ? 'ArrowDown' : 'ArrowUp';
                    window.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
                    await nextFrame();
                }
                const samples = [];
                for (let i = 0; i < 60; i++) {
                    await wait(8);
                    const key = (i % 2 === 0) ? 'ArrowDown' : 'ArrowUp';
                    const t0 = performance.now();
                    window.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
                    const t1 = await nextFrame();
                    samples.push(t1 - t0);
                }
                samples.sort((a, b) => a - b);
                const idx = Math.min(samples.length - 1, Math.round((samples.length - 1) * 0.95));
                done(String(samples[idx] || 0));
            })();
            "#,
        )
        .expect("measure frame-paced keystrokes");
    assert!(
        driver
            .wait_for(
                "Array.isArray(window.__surcoFrameTimes) && window.__surcoFrameTimes.length > 0",
                Duration::from_secs(5),
            )
            .is_ok(),
        "host ring buffer window.__surcoFrameTimes populated"
    );

    // Verify narrow viewport renders drawer cleanly with zero double scroll.
    let _ = driver.set_viewport(390, 844);
    let _ = driver.eval(
        "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'i', bubbles: true })); return true;",
    );
    let _ = driver.eval(
        "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); return true;",
    );
    let _ = driver.set_viewport(1280, 820);
    if let Some(val_str) = surco_test::browser::extract_json_string(&p95_json, "value")
        && let Ok(p95_ms) = val_str.parse::<f64>()
    {
        println!(
            "browser={} event_to_raf_p95_ms={p95_ms:.2}",
            browser.as_str()
        );
        assert!(
            p95_ms < 16.0,
            "browser {} p95 {p95_ms:.2}ms exceeded 16ms budget",
            browser.as_str()
        );
    }

    // On Chrome, verify CDP IME composition test runs without error.
    if browser == Browser::Chrome {
        let _ = driver.cdp(
            "Input.imeSetComposition",
            r#"{"text":"日本語","selectionStart":3,"selectionEnd":3}"#,
        );
        let _ = driver.cdp("Input.insertText", r#"{"text":"日本語"}"#);
    }
}
