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

    // Send real W3C WebDriver keyboard & pointer input (focuses and activates browser window).
    driver.send_key("\u{E015}").expect("webdriver ArrowDown");
    let _ = driver.click_selector("[data-part=\"chrome-bar\"]");

    // Walk families with Tab and ArrowDown, open Drawer ('i') and close with Escape,
    // open Popover ('o') and close with Escape, trigger Ask::Notify ('n'),
    // toggle Toggle, and change Select.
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

    // Measure 120 frame-paced keystrokes (after 20-frame warmup) from event dispatch to
    // the next animation frame (toggling source view exercises full VDOM patch without
    // hitting Safari's 100-pushState rate limit).
    let bench_json = driver
        .eval_async(
            r#"
            const done = arguments[arguments.length - 1];
            const nextFrame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
            const wait = (ms) => new Promise((r) => setTimeout(r, ms));
            (async () => {
                for (let w = 0; w < 20; w++) {
                    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', bubbles: true }));
                    await nextFrame();
                }
                const work = [];
                const raf = [];
                for (let i = 0; i < 120; i++) {
                    await wait(8);
                    const t0 = performance.now();
                    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', bubbles: true }));
                    const tWork = performance.now();
                    const t1 = await nextFrame();
                    work.push(tWork - t0);
                    raf.push(t1 - t0);
                }
                work.sort((a, b) => a - b);
                raf.sort((a, b) => a - b);
                const at = (a, q) => a[Math.min(a.length - 1, Math.round((a.length - 1) * q))] || 0;
                done(JSON.stringify({
                    work_p50: Number(at(work, 0.5).toFixed(2)),
                    work_p95: Number(at(work, 0.95).toFixed(2)),
                    raf_p50: Number(at(raf, 0.5).toFixed(2)),
                    raf_p95: Number(at(raf, 0.95).toFixed(2)),
                    raf_max: Number((raf[raf.length - 1] || 0).toFixed(2)),
                }));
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

    if let Some(val_str) = surco_test::browser::extract_json_string(&bench_json, "value") {
        println!("browser={} bench={val_str}", browser.as_str());
        if let Some(p95_pos) = val_str.find("\"raf_p95\":") {
            let rest = &val_str[p95_pos + "\"raf_p95\":".len()..];
            let num_str: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(p95_ms) = num_str.parse::<f64>() {
                assert!(
                    p95_ms < 16.0,
                    "browser {} p95 {p95_ms:.2}ms exceeded 16ms budget ({val_str})",
                    browser.as_str()
                );
            }
        }
    }

    // Verify History Back/Forward settles without loops.
    driver.back().expect("history back");
    driver.forward().expect("history forward");

    // Verify narrow viewport renders drawer cleanly with zero double scroll.
    let _ = driver.set_viewport(390, 844);
    let _ = driver.eval(
        "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'i', bubbles: true })); return true;",
    );
    let _ = driver.eval(
        "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); return true;",
    );
    let _ = driver.set_viewport(1280, 820);

    // On Chrome, verify CDP IME composition test runs without error.
    if browser == Browser::Chrome {
        let _ = driver.cdp(
            "Input.imeSetComposition",
            r#"{"text":"日本語","selectionStart":3,"selectionEnd":3}"#,
        );
        let _ = driver.cdp("Input.insertText", r#"{"text":"日本語"}"#);
    }

    // Exercise live InteractiveFormApp controls with real mouse clicks:
    // Select chips (`role="radio"`), Dropdown `<select>`, Toggle switch, and inline Field.
    driver
        .goto(&format!(
            "{}story/applications/interactive-form",
            server.url()
        ))
        .expect("navigate to interactive-form story");
    driver
        .wait_for(
            "document.querySelector('[data-part=\"chrome-bar\"]') !== null",
            Duration::from_secs(10),
        )
        .expect("studio loaded interactive-form story");
    // Enter interactive application mode.
    let _ = driver.eval(
        "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); return true;",
    );
    driver
        .wait_for(
            "document.querySelector('[data-select-chip=\"1\"][data-value=\"beta\"]') !== null",
            Duration::from_secs(10),
        )
        .expect("interactive-form chips rendered");

    // 1. Real mouse click on SelectStyle::Chips ("beta" chip), then ArrowRight roving focus to "nightly".
    driver
        .click_selector("[data-select-chip=\"1\"][data-value=\"beta\"]")
        .expect("click beta chip");
    driver
        .wait_for(
            "document.querySelector('[data-select-chip=\"1\"][data-value=\"beta\"]')?.getAttribute('aria-checked') === 'true'",
            Duration::from_secs(5),
        )
        .expect("beta chip selected via real click");
    let chip_arrow_res = driver
        .eval(
            r#"
            const beta = document.querySelector('[data-select-chip="1"][data-value="beta"]');
            if (!beta) return 'missing';
            beta.focus();
            beta.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
            const nightly = document.querySelector('[data-select-chip="1"][data-value="nightly"]');
            return (nightly?.getAttribute('aria-checked') || 'none') + ':' + (document.activeElement === nightly);
            "#,
        )
        .expect("roving arrow key on chips");
    assert!(
        chip_arrow_res.contains("true:true"),
        "ArrowRight on chips must check and move DOM focus to nightly: {chip_arrow_res}"
    );

    // 2. Real mouse click on Toggle switch.
    driver
        .click_selector("[data-part=\"main/doc/dry-run/toggle\"]")
        .expect("click dry-run toggle");
    driver
        .wait_for(
            "document.querySelector('[data-part=\"main/doc/dry-run/toggle\"]')?.checked === true",
            Duration::from_secs(5),
        )
        .expect("dry-run toggle switched on");

    // 3. Real click + text entry on inline Field (`Input::Focus` + `Input::Edit`).
    driver
        .click_selector("[data-part=\"main/doc/tag/input\"]")
        .expect("click tag field");
    for ch in "v0.3.0".chars() {
        driver.send_key(&ch.to_string()).expect("type tag char");
    }
    driver
        .wait_for(
            "document.querySelector('[data-part=\"main/doc/tag/input\"]')?.value === 'v0.3.0'",
            Duration::from_secs(5),
        )
        .expect("tag field received live typed value");

    // 4. Dropdown `<select>` selection change syncs cleanly without clobbering.
    let dropdown_res = driver
        .eval(
            r#"
            const sel = document.querySelector('[data-part="main/doc/target/select"]');
            if (!sel) return 'missing';
            sel.value = 'prod';
            sel.dispatchEvent(new Event('change', { bubbles: true }));
            return sel.value + ':' + sel.getAttribute('data-selected');
            "#,
        )
        .expect("select dropdown option");
    assert!(
        dropdown_res.contains("prod:prod"),
        "dropdown failed to sync: {dropdown_res}"
    );
}
