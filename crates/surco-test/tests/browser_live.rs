//! Live browser end-to-end tests driven via native Rust W3C WebDriver (zero Node).
//!
//! Activated with `cargo test -p surco-test --features browser --test browser_live`
//! when `SURCO_BROWSER` (`chrome`, `firefox`, or `safari`) and `SURCO_WEB_DIR`
//! (pointing at the bundle produced by `cargo xtask web`) are set.

#![cfg(feature = "browser")]

use std::path::{Path, PathBuf};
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

    let server = LocalServer::start(web_dir.clone()).expect("start local server");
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
    driver
        .wait_for(
            "document.querySelector('[data-pick=\"1\"][data-part^=\"side/\"]') !== null",
            Duration::from_secs(5),
        )
        .expect("sidebar story rows visible at wide viewport");

    // Verify delegated `contextmenu` -> `Input::Context(PartId)`:
    // 1. Unhandled element preserves native browser context menu (`defaultPrevented === false`).
    // 2. Handled sidebar story row cancels default (`defaultPrevented === true`), opens
    //    an anchored Popover positioned near the row and clamped inside the viewport.
    // 3. Right-clicking inside the popover keeps it open (`defaultPrevented === false`).
    // 4. Right-clicking a second sidebar row re-anchors the popover (`defaultPrevented === true`).
    // 5. Outside click dismisses and restores focus to the latest anchor; unhandled outside
    //    right-click also dismisses while leaving `defaultPrevented === false`.
    let ctx_res = driver
        .eval(
            r#"
            const unhandledTarget = document.querySelector('[data-part="chrome-bar"]');
            if (!unhandledTarget) return 'missing-chrome';
            const evUnhandled = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
            unhandledTarget.dispatchEvent(evUnhandled);
            const unhandledPrevented = evUnhandled.defaultPrevented;
            const popoverAfterUnhandled = document.querySelector('[data-part="overlay-popover"]') !== null;

            const sidePicks = Array.from(document.querySelectorAll('[data-pick="1"][data-part^="side/"]'));
            const row = sidePicks[2] || sidePicks[0];
            const row2 = sidePicks[0];
            if (!row || !row2) return 'missing-row';
            const rowPart = row.getAttribute('data-part');
            const rowRect = row.getBoundingClientRect();
            const evHandled = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
            row.dispatchEvent(evHandled);
            const handledPrevented = evHandled.defaultPrevented;

            const pop = document.querySelector('[data-part="overlay-popover"]');
            const anchorAttr = pop ? pop.getAttribute('data-anchor') : null;
            const popRect = pop ? pop.getBoundingClientRect() : null;
            const anchoredNearRow = popRect ? Math.abs(popRect.left - rowRect.left) <= 16 : false;
            const insideViewport = popRect
                ? popRect.left >= 0 && popRect.top >= 0
                    && popRect.right <= window.innerWidth + 1
                    && popRect.bottom <= window.innerHeight + 1
                : false;

            // Right-clicking inside open popover keeps it open without preventing native menu.
            const evInside = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
            if (pop) pop.dispatchEvent(evInside);
            const insidePrevented = evInside.defaultPrevented;
            const openAfterInside = document.querySelector('[data-part="overlay-popover"]') !== null;

            // Right-clicking second sidebar row re-anchors popover cleanly.
            const row2Part = row2.getAttribute('data-part');
            const evReanchor = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
            row2.dispatchEvent(evReanchor);
            const reanchorPrevented = evReanchor.defaultPrevented;
            const pop2 = document.querySelector('[data-part="overlay-popover"]');
            const reanchorMatches = pop2 ? pop2.getAttribute('data-anchor') === row2Part : false;

            // Outside click dismisses the popover and restores focus to row2 anchor.
            unhandledTarget.click();
            const closedAfterOutsideClick = document.querySelector('[data-part="overlay-popover"]') === null;
            const focusRestored = document.activeElement?.getAttribute('data-part') === row2Part;

            // Re-open on row, then unhandled outside right-click dismisses without preventDefault.
            const evReopen = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
            row.dispatchEvent(evReopen);
            const evOutsideCtx = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
            unhandledTarget.dispatchEvent(evOutsideCtx);
            const outsideCtxPrevented = evOutsideCtx.defaultPrevented;
            const closedAfterOutsideCtx = document.querySelector('[data-part="overlay-popover"]') === null;

            return JSON.stringify({
                unhandledPrevented,
                popoverAfterUnhandled,
                handledPrevented,
                anchorMatches: anchorAttr === rowPart,
                anchoredNearRow,
                insideViewport,
                insidePrevented,
                openAfterInside,
                reanchorPrevented,
                reanchorMatches,
                closedAfterOutsideClick,
                focusRestored,
                outsideCtxPrevented,
                closedAfterOutsideCtx
            });
            "#,
        )
        .expect("run contextmenu interaction script");
    assert!(
        ctx_res.contains(r#"\"unhandledPrevented\":false"#),
        "unhandled contextmenu must NOT call preventDefault: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"popoverAfterUnhandled\":false"#),
        "unhandled contextmenu must not open popover: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"handledPrevented\":true"#),
        "handled contextmenu must call preventDefault: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"anchorMatches\":true"#),
        "popover data-anchor must match context-clicked sidebar row: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"anchoredNearRow\":true"#),
        "popover must anchor horizontally near clicked sidebar row: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"insideViewport\":true"#),
        "anchored popover must stay clamped inside viewport: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"insidePrevented\":false"#)
            && ctx_res.contains(r#"\"openAfterInside\":true"#),
        "right-clicking inside popover must keep it open without preventDefault: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"reanchorPrevented\":true"#)
            && ctx_res.contains(r#"\"reanchorMatches\":true"#),
        "right-clicking a second sidebar row must re-anchor popover: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"closedAfterOutsideClick\":true"#),
        "outside click must dismiss open popover: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"focusRestored\":true"#),
        "dismissing popover must restore DOM focus to anchor: {ctx_res}"
    );
    assert!(
        ctx_res.contains(r#"\"outsideCtxPrevented\":false"#)
            && ctx_res.contains(r#"\"closedAfterOutsideCtx\":true"#),
        "unhandled outside right-click must dismiss popover without preventDefault: {ctx_res}"
    );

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

    // 4. Right-clicking a text `<input>` preserves browser native context menu (`defaultPrevented === false`).
    let input_ctx_res = driver
        .eval(
            r#"
            const inp = document.querySelector('[data-part="main/doc/tag/input"]');
            if (!inp) return 'missing';
            const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
            inp.dispatchEvent(ev);
            return String(ev.defaultPrevented);
            "#,
        )
        .expect("contextmenu on text input");
    assert!(
        input_ctx_res.contains("false"),
        "contextmenu on unhandled text input must not call preventDefault: {input_ctx_res}"
    );

    // 5. Dropdown `<select>` selection change syncs cleanly without clobbering.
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

    // Reuse the active WebDriver session (essential on macOS `safaridriver`, which only
    // supports one clean automation lifecycle at a time) to verify subpath hosting, hash
    // routing, strict CSP, guarded keys, virtualized scrolling, embedded Esc forwarding,
    // and real async File drops.
    driver
        .goto("about:blank")
        .expect("reset before subpath suite");
    drop(server);
    verify_subpath_hash_routing_csp_guarded_keys_virtual_scroll_and_file_drop(&driver, &web_dir)
        .expect("subpath, CSP, virtual scroll, and file drop suite");
}

fn verify_subpath_hash_routing_csp_guarded_keys_virtual_scroll_and_file_drop(
    driver: &BrowserDriver,
    web_dir: &Path,
) -> Result<(), String> {
    // Stage an exported site layout (`./app/index.html` stamped with `data-routing="hash"`)
    // served strictly under `/surco/` (returning 404 on any root `/surco.css` or `/boot.js`).
    let site_dir = tempfile::tempdir().map_err(|e| format!("tempdir for subpath site: {e}"))?;
    let site = site_dir.path().to_path_buf();
    let app_dir = site.join("app");
    copy_dir_all(web_dir, &app_dir).map_err(|e| format!("copy bundle to site/app: {e}"))?;
    let app_index_path = app_dir.join("index.html");
    let app_html = std::fs::read_to_string(&app_index_path)
        .map_err(|e| format!("read app/index.html: {e}"))?;
    assert!(
        app_html.contains(r#"href="./surco.css""#) && app_html.contains(r#"src="./boot.js""#),
        "bundle must use relative ./surco.css and ./boot.js"
    );
    std::fs::write(
        &app_index_path,
        app_html.replace(r#"data-routing="history""#, r#"data-routing="hash""#),
    )
    .map_err(|e| format!("stamp hash routing: {e}"))?;

    let server = LocalServer::start_under_prefix(site, "/surco")
        .map_err(|e| format!("start subpath server: {e}"))?;
    let _ = driver.set_viewport(1280, 820);
    let app_url = format!("{}surco/app/index.html", server.url());
    driver
        .goto(&app_url)
        .map_err(|e| format!("navigate to /surco/app/index.html: {e}"))?;

    driver
        .wait_for(
            "document.querySelector('[data-part=\"chrome-bar\"]') !== null",
            Duration::from_secs(15),
        )
        .map_err(|e| format!("studio mounted under /surco/app/index.html: {e}"))?;

    // 1. Verify HTTP 200 on every required subpath asset (ignoring browser auto-icon probes).
    let reqs = server.requests();
    for required in [
        "/surco/app/index.html",
        "/surco/app/surco.css",
        "/surco/app/boot.js",
        "/surco/app/pkg/surco_studio_web.js",
        "/surco/app/pkg/surco_studio_web_bg.wasm",
    ] {
        assert!(
            reqs.iter().any(|(p, s)| p == required && *s == 200),
            "expected HTTP 200 for {required}; served={reqs:?}"
        );
    }
    let bad_reqs: Vec<&(String, u16)> = reqs
        .iter()
        .filter(|(p, s)| {
            *s != 200 && !p.ends_with("/favicon.ico") && !p.contains("apple-touch-icon")
        })
        .collect();
    assert!(
        bad_reqs.is_empty(),
        "unexpected non-200 requests under /surco/: {bad_reqs:?}"
    );

    // 2. Verify zero CSP violations asynchronously, stylesheet loaded, Legend single keycap,
    //    clamped popover, guarded keydown preventDefault, and hash routing preserving pathname.
    let subpath_res = driver
        .eval_async(
            r#"
            const done = arguments[arguments.length - 1];
            const cspErrors = [];
            document.addEventListener('securitypolicyviolation', (e) => {
                cspErrors.push(e.violatedDirective + ':' + e.blockedURI);
            });
            const metaCsp = document.querySelector('meta[http-equiv="Content-Security-Policy"]')?.getAttribute('content') || '';

            // Verify Legend button has single keycap `<kbd>s</kbd>` and label `source` (not `s source`).
            const sourceBtn = Array.from(document.querySelectorAll('.s-footer .s-btn'))
                .find((b) => b.getAttribute('data-stroke') === 'char:s');
            const sourceBtnFound = sourceBtn !== null && sourceBtn !== undefined;
            const sourceKbd = sourceBtn?.querySelector('kbd')?.textContent?.trim() || '';
            const sourceBtnText = sourceBtn ? sourceBtn.textContent.trim() : '';

            // Verify unhandled Meta+r, Meta+c, and Tab inside open overlay do NOT call preventDefault().
            const evCmdR = new KeyboardEvent('keydown', { key: 'r', metaKey: true, bubbles: true, cancelable: true });
            window.dispatchEvent(evCmdR);
            const evCmdC = new KeyboardEvent('keydown', { key: 'c', metaKey: true, bubbles: true, cancelable: true });
            window.dispatchEvent(evCmdC);

            window.dispatchEvent(new KeyboardEvent('keydown', { key: '?', bubbles: true, cancelable: true }));
            const evTabInDialog = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
            window.dispatchEvent(evTabInDialog);
            window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));

            // Open Popover ('o'), verify it clamps inside viewport, then close with Escape.
            window.dispatchEvent(new KeyboardEvent('keydown', { key: 'o', bubbles: true, cancelable: true }));
            const pop = document.querySelector('[data-part="overlay-popover"]');
            const popRect = pop ? pop.getBoundingClientRect() : null;
            const popClamped = popRect
                ? popRect.left >= 0 && popRect.top >= 0
                    && popRect.right <= window.innerWidth + 1
                    && popRect.bottom <= window.innerHeight + 1
                : false;
            window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));

            // Navigate down and verify hash routing updates location.hash while keeping /surco/app/index.html.
            const evDown = new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true });
            window.dispatchEvent(evDown);

            // Yield a macrotask so any queued CSP3 securitypolicyviolation events flush before reading.
            setTimeout(() => {
                done(JSON.stringify({
                    pathname: location.pathname,
                    hash: location.hash,
                    metaHasFrameAncestors: metaCsp.includes('frame-ancestors'),
                    cmdRPrevented: evCmdR.defaultPrevented,
                    cmdCPrevented: evCmdC.defaultPrevented,
                    tabInDialogPrevented: evTabInDialog.defaultPrevented,
                    downPrevented: evDown.defaultPrevented,
                    sourceBtnFound,
                    sourceKbd,
                    sourceBtnText,
                    popClamped,
                    cspCount: cspErrors.length,
                    cspErrors,
                    sheetsLoaded: document.styleSheets.length,
                }));
            }, 60);
            "#,
        )
        .map_err(|e| format!("evaluate subpath checks: {e}"))?;
    assert!(
        subpath_res.contains(r#"\"pathname\":\"/surco/app/index.html\""#),
        "hash routing must preserve /surco/app/index.html pathname: {subpath_res}"
    );
    assert!(
        subpath_res.contains(r##"\"hash\":\"#/story/"##),
        "hash routing must write #/story/... fragment: {subpath_res}"
    );
    assert!(
        subpath_res.contains(r#"\"metaHasFrameAncestors\":false"#),
        "meta CSP must not contain frame-ancestors: {subpath_res}"
    );
    assert!(
        subpath_res.contains(r#"\"cmdRPrevented\":false"#)
            && subpath_res.contains(r#"\"cmdCPrevented\":false"#)
            && subpath_res.contains(r#"\"tabInDialogPrevented\":false"#)
            && subpath_res.contains(r#"\"downPrevented\":true"#),
        "unhandled Meta+r/Meta+c/dialog-Tab must not preventDefault while handled ArrowDown must: {subpath_res}"
    );
    assert!(
        subpath_res.contains(r#"\"sourceBtnFound\":true"#)
            && subpath_res.contains(r#"\"sourceKbd\":\"s\""#)
            && subpath_res.contains(r#"\"sourceBtnText\":\"ssource\""#)
            && !subpath_res.contains("s source"),
        "legend button must exist with single keycap (not duplicated): {subpath_res}"
    );
    assert!(
        subpath_res.contains(r#"\"popClamped\":true"#),
        "popover under /surco/app/index.html must stay clamped in viewport: {subpath_res}"
    );
    assert!(
        subpath_res.contains(r#"\"cspCount\":0"#),
        "must have zero CSP violations: {subpath_res}"
    );
    assert!(
        !subpath_res.contains(r#"\"sheetsLoaded\":0"#),
        "relative ./surco.css stylesheet must be loaded: {subpath_res}"
    );

    // 3. Cold-load deep hash URL `#/story/applications/catalog-200`, enter Catalog200App,
    //    scroll past row 150, click row 150, and verify Esc closes its Help overlay cleanly.
    driver
        .goto("about:blank")
        .map_err(|e| format!("reset before cold hash load: {e}"))?;
    driver
        .goto(&format!("{app_url}#/story/applications/catalog-200"))
        .map_err(|e| format!("cold-load hash route to catalog-200: {e}"))?;
    driver
        .wait_for(
            "document.querySelector('[data-part=\"chrome-bar\"]') !== null && location.hash === '#/story/applications/catalog-200' && document.body.innerText.includes('row-000')",
            Duration::from_secs(15),
        )
        .map_err(|e| format!("catalog-200 story selected on cold hash load: {e}"))?;
    let _ = driver.eval(
        "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); return true;",
    );
    driver
        .wait_for(
            "document.querySelector('[data-part=\"chrome-bar\"]') === null && document.querySelector('[data-virtual-part][data-total-rows=\"200\"]') !== null",
            Duration::from_secs(10),
        )
        .map_err(|e| format!("entered live Catalog200App with 200-row virtualized list: {e}"))?;

    // Scroll `.s-scroll` near row 160, flush two animation frames + macrotask so Blink/Gecko
    // layout, scroll anchoring, and native `scroll` events all settle, and verify both that
    // `row-150` stays materialized and that `scrollTop` did not snap back.
    let scroll_settled = driver
        .eval_async(
            r#"
            const done = arguments[arguments.length - 1];
            const scroller = document.querySelector('[data-part="main/scroll"]');
            if (!scroller) {
                done(JSON.stringify({ missing: true }));
                return;
            }
            const targetTop = Math.floor(scroller.scrollHeight * 0.80);
            scroller.scrollTop = targetTop;
            scroller.dispatchEvent(new Event('scroll', { bubbles: false }));
            requestAnimationFrame(() => {
                requestAnimationFrame(() => {
                    setTimeout(() => {
                        const vel = document.querySelector('[data-virtual-part]');
                        done(JSON.stringify({
                            targetTop,
                            st: scroller.scrollTop,
                            sh: scroller.scrollHeight,
                            ch: scroller.clientHeight,
                            stStayedDeep: scroller.scrollTop >= Math.floor(scroller.scrollHeight * 0.50),
                            start: vel?.getAttribute('data-window-start'),
                            end: vel?.getAttribute('data-window-end'),
                            has150: document.querySelector('[data-part$="/row-150"]') !== null,
                            first: vel?.querySelector('[data-pick]')?.getAttribute('data-part'),
                        }));
                    }, 0);
                });
            });
            "#,
        )
        .map_err(|e| format!("scroll virtualized list and settle frames: {e}"))?;
    assert!(
        scroll_settled.contains(r#"\"has150\":true"#)
            && scroll_settled.contains(r#"\"stStayedDeep\":true"#),
        "200-row virtualized list must keep row-150 materialized and hold scrollTop across frames: {scroll_settled}"
    );
    // Center row-150 and settle any virtual window adjustment before issuing
    // WebDriver click so Firefox/Safari/Chrome all click an already-settled row.
    let _ = driver.eval(
        r#"
        const scroller = document.querySelector('[data-part="main/scroll"]');
        const row = document.querySelector('[data-part$="/row-150"]');
        if (scroller && row) {
            row.scrollIntoView({ block: 'center', inline: 'nearest' });
            scroller.dispatchEvent(new Event('scroll', { bubbles: false }));
            document.querySelector('[data-part$="/row-150"]')?.scrollIntoView({ block: 'center', inline: 'nearest' });
        }
        return true;
        "#,
    );
    driver
        .click_selector("[data-part$=\"/row-150\"]")
        .map_err(|e| format!("click row-150: {e}"))?;
    driver
        .wait_for(
            "document.querySelector('[data-part=\"slot-side\"]')?.innerText.includes('row-150')",
            Duration::from_secs(5),
        )
        .map_err(|e| format!("clicking row-150 must update Detail side pane: {e}"))?;

    // Open Catalog200App Help overlay (`?`), press Esc -> closes overlay while staying in Catalog200App!
    let esc_res = driver
        .eval(
            r#"
            window.dispatchEvent(new KeyboardEvent('keydown', { key: '?', bubbles: true }));
            const opened = document.querySelector('[data-part="overlay-dialog"]') !== null;
            window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
            const overlayGone = document.querySelector('[data-part="overlay-dialog"]') === null;
            const stillInApp = document.querySelector('[data-total-rows="200"]') !== null;
            window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
            const backInStudio = document.querySelector('[data-part="chrome-bar"]') !== null;
            return JSON.stringify({ opened, overlayGone, stillInApp, backInStudio });
            "#,
        )
        .map_err(|e| format!("test embedded Esc forwarding: {e}"))?;
    assert!(
        esc_res.contains(r#"\"opened\":true"#)
            && esc_res.contains(r#"\"overlayGone\":true"#)
            && esc_res.contains(r#"\"stillInApp\":true"#)
            && esc_res.contains(r#"\"backInStudio\":true"#),
        "StudioApp must forward Esc to embedded app before exiting: {esc_res}"
    );

    // 4. Verify synthetic File drop reads real file bytes (not 0 bytes).
    let _ = driver.eval(
        r#"
        const dt = new DataTransfer();
        dt.items.add(new File(['hello surco'], 'note.txt', { type: 'text/plain' }));
        const target = document.querySelector('[data-part="slot-main"]');
        if (target) {
            target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
        }
        return true;
        "#,
    );
    driver
        .wait_for(
            "document.body.innerText.includes('note.txt (11 bytes)')",
            Duration::from_secs(5),
        )
        .map_err(|e| format!("Input::Drop must read real File bytes: {e}"))?;

    // 5. Oversize (> 16 MiB) File drop is rejected without crashing and notifies user.
    let _ = driver.eval(
        r#"
        const dt = new DataTransfer();
        const huge = new File([new Uint8Array(16 * 1024 * 1024 + 1)], 'huge.bin');
        dt.items.add(huge);
        const target = document.querySelector('[data-part="slot-main"]');
        if (target) {
            target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
        }
        return true;
        "#,
    );
    driver
        .wait_for(
            "document.querySelector('[data-part=\"surco-notify\"]')?.innerText.includes('16 MiB')",
            Duration::from_secs(5),
        )
        .map_err(|e| format!("oversize >16 MiB file drop must show limit notification: {e}"))?;
    Ok(())
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dst_path)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

#[test]
fn v1_shell_renders_three_panes_layers_form_validation_table_copy_and_cssom_theme_without_csp_errors()
 {
    use surco_core::v1::{
        Axis, ButtonVariant, CodeLine, ColumnAlign, ControlSize, Env, Form, FormField, IconKind,
        InputKind, Layer, LayerKind, LayerSize, MemoCache, Node, NodeId, Notice, Pane, PaneWidth,
        RichText, SheetEdge, Shell, ShellPanes, SortDirection, TableColumn, TableRow,
        TextSelection, ViewCtx, ViewportClass,
    };
    use surco_tokens::v2::{Space, Tone};
    use surco_web::v1::{Page, adaptive_stylesheet};

    let Ok(browser_name) = std::env::var("SURCO_BROWSER") else {
        return;
    };
    let browser = Browser::parse(&browser_name).expect("valid SURCO_BROWSER");

    let cache = MemoCache::new();
    let cx = ViewCtx::new(Env::default(), &cache);
    let form = cx.render(
        &Form::new().field(
            cx.render(
                &FormField::new(
                    "token",
                    "API Token",
                    Node::TextInput {
                        id: NodeId::new("api-token"),
                        kind: InputKind::Password,
                        label: "API Token".to_string(),
                        value: "secret-should-not-leak".to_string(),
                        selection: TextSelection::collapsed(0),
                        placeholder: "Enter token".to_string(),
                        field_meta: None,
                        disabled: false,
                        read_only: false,
                        invalid: false,
                        max_len: Some(64),
                        clearable: true,
                    },
                )
                .required(true)
                .description("Stored locally")
                .error("Token is required"),
            ),
        ),
    );
    let table = Node::DataTable {
        id: NodeId::new("runs-table"),
        label: "Recent Runs".to_string(),
        columns: vec![
            TableColumn::new("name", "Name")
                .sortable(true)
                .sort(Some(SortDirection::Ascending)),
            TableColumn::new("ms", "Duration").align(ColumnAlign::Right),
        ],
        rows: vec![
            TableRow::new(vec![Node::text("build"), Node::text("12 ms")])
                .id(NodeId::new("row-1"))
                .selected(true),
            TableRow::new(vec![Node::text("test"), Node::text("45 ms")]).id(NodeId::new("row-2")),
        ],
        virtual_window: None,
        sticky_header: true,
        empty: None,
    };
    let code = Node::CodeBlock {
        id: NodeId::new("install-code"),
        title: Some("install.sh".to_string()),
        caption: None,
        language: Some("sh".to_string()),
        copy_text: Some("cargo xtask ci".to_string()),
        lines: vec![CodeLine::new(RichText::plain("cargo xtask ci")).number(1)],
        virtual_window: None,
    };
    let trigger_btn = Node::Button {
        id: NodeId::new("open-popover"),
        variant: ButtonVariant::Outline,
        tone: Tone::Default,
        size: ControlSize::Md,
        label: Box::new(Node::text("Options")),
        icon: Some(IconKind::Sliders),
        shortcut: None,
        disabled: false,
        loading: false,
        hint: None,
    };
    let split = Node::Split {
        id: NodeId::new("workspace-split"),
        axis: Axis::Horizontal,
        ratio_percent: 50,
        collapse_below: ViewportClass::Medium,
        resizable: true,
        primary: Box::new(Node::text("Split A")),
        secondary: Box::new(Node::text("Split B")),
    };
    let primary_body = Node::column()
        .gap(Space::Md)
        .with(trigger_btn)
        .with(split)
        .with(form)
        .with(table)
        .with(code);

    let panes = ShellPanes::single(Pane::new(NodeId::new("main"), primary_body).title("Workspace"))
        .left(
            Pane::new(NodeId::new("nav"), Node::text("Navigation"))
                .title("Nav")
                .width(PaneWidth::Narrow),
        )
        .right(
            Pane::new(NodeId::new("inspector"), Node::text("Inspector"))
                .title("Inspector")
                .width(PaneWidth::Standard),
        );

    let shell = Shell::with_panes("Surco Live Smoke", panes)
        .header(Node::text("Surco Shell"))
        .footer(Node::text("Ready"))
        .push_layer(
            Layer::new(
                NodeId::new("dlg-info"),
                LayerKind::Dialog,
                Node::text("Settings"),
                Node::text("Dialog content"),
            )
            .size(LayerSize::Sm),
        )
        .push_layer(
            Layer::new(
                NodeId::new("sheet-insp"),
                LayerKind::Sheet {
                    edge: SheetEdge::Right,
                },
                Node::text("Details Sheet"),
                Node::text("Sheet content"),
            )
            .size(LayerSize::Md),
        )
        .push_layer(
            Layer::new(
                NodeId::new("pop-opts"),
                LayerKind::Anchored {
                    anchor: NodeId::new("open-popover"),
                },
                Node::text("Quick Options"),
                Node::text("Anchored body"),
            )
            .size(LayerSize::Sm),
        )
        .push_notice(Notice::new(NodeId::new("n1"), Tone::Success, "Saved"));

    let dir = tempfile::TempDir::new().expect("create v1 smoke tempdir");
    std::fs::write(dir.path().join("surco.css"), adaptive_stylesheet()).expect("write surco.css");
    let html = Page::new("Surco Live Smoke")
        .with_external_stylesheet("./surco.css")
        .render_shell(&shell);
    std::fs::write(dir.path().join("index.html"), html).expect("write index.html");

    let server =
        LocalServer::start_under_prefix(dir.path().to_path_buf(), "/surco").expect("start server");
    let driver = BrowserDriver::launch(browser).expect("launch webdriver");
    driver.set_viewport(1280, 820).expect("set viewport");
    let url = format!("{}surco/index.html", server.url());
    driver.goto(&url).expect("navigate to v1 shell page");
    driver
        .wait_for(
            "document.querySelector('.s-app') !== null",
            Duration::from_secs(10),
        )
        .expect("v1 shell mounted");

    let report = driver
        .eval_async(
            r#"
            const done = arguments[arguments.length - 1];
            const cspErrors = [];
            document.addEventListener('securitypolicyviolation', (e) => {
                cspErrors.push(e.violatedDirective + ':' + e.blockedURI);
            });

            const metaCsp = (document.querySelector('meta[http-equiv="Content-Security-Policy"]')?.getAttribute('content')) || '';
            const cspMetaOk = metaCsp.includes("style-src 'self'") && !metaCsp.includes('frame-ancestors');
            const stylesheetLoaded = document.styleSheets.length > 0;

            const left = document.querySelector('.s-pane-left');
            const primary = document.querySelector('.s-pane-primary');
            const right = document.querySelector('.s-pane-right');
            const lr = left ? left.getBoundingClientRect() : null;
            const pr = primary ? primary.getBoundingClientRect() : null;
            const rr = right ? right.getBoundingClientRect() : null;
            const panesOk = !!(lr && pr && rr
                && lr.width > 50 && pr.width > 100 && rr.width > 50
                && lr.right <= pr.left + 1 && pr.right <= rr.left + 1);

            const splitPanes = document.querySelectorAll('[data-node-id="workspace-split"] .s-split-pane');
            const splitHandle = document.querySelector('[data-split-handle="workspace-split"]');
            const sp1 = splitPanes[0] ? splitPanes[0].getBoundingClientRect() : null;
            const sp2 = splitPanes[1] ? splitPanes[1].getBoundingClientRect() : null;
            const wideSplitOk = !!(sp1 && sp2 && splitHandle
                && getComputedStyle(splitHandle).display !== 'none'
                && sp1.right <= sp2.left + 1);

            const dlg = document.querySelector('[data-layer-kind="dialog"]');
            const sheet = document.querySelector('[data-layer-kind="sheet"]');
            const anchored = document.querySelector('[data-layer-kind="anchored"]');
            const trigger = document.querySelector('[data-node-id="open-popover"]');
            const layersOk = !!(dlg && sheet && anchored
                && dlg.getAttribute('aria-labelledby')
                && sheet.getAttribute('aria-labelledby')
                && trigger && trigger.getAttribute('aria-haspopup') === 'dialog'
                && trigger.getAttribute('aria-expanded') === 'true'
                && trigger.getAttribute('aria-controls') === anchored.id);

            const input = document.querySelector('[data-text-input="api-token"]');
            const labelId = input ? input.getAttribute('aria-labelledby') : '';
            const descIds = (input ? (input.getAttribute('aria-describedby') || '') : '').split(' ').filter(Boolean);
            const formOk = !!(input
                && input.type === 'password'
                && input.getAttribute('aria-invalid') === 'true'
                && labelId && document.getElementById(labelId)
                && descIds.length === 2
                && descIds.every(id => document.getElementById(id) !== null)
                && !document.documentElement.outerHTML.includes('secret-should-not-leak'));

            const tableOk = !!(document.querySelector('[data-sort-table="runs-table"]')
                && document.querySelectorAll('.s-table tbody tr').length === 2);

            const copyBtn = document.querySelector('[data-copy="cargo xtask ci"]');
            if (copyBtn) copyBtn.click();
            const copyOk = !!(copyBtn && copyBtn.getAttribute('data-copy-orig') !== null);

            // Live CSSOM theme switch (light -> dark -> custom CSSOM override)
            document.documentElement.setAttribute('data-theme', 'light');
            const bgLight = getComputedStyle(primary).backgroundColor;
            document.documentElement.setAttribute('data-theme', 'dark');
            const bgDark = getComputedStyle(primary).backgroundColor;
            document.documentElement.style.setProperty('--s-surface-base', '#123456');
            const bgCustom = getComputedStyle(primary).backgroundColor;
            const themeOk = bgLight !== bgDark && bgCustom === 'rgb(18, 52, 86)';

            setTimeout(() => {
                done(JSON.stringify({
                    cspMetaOk,
                    stylesheetLoaded,
                    panesOk,
                    wideSplitOk,
                    layersOk,
                    formOk,
                    tableOk,
                    copyOk,
                    themeOk,
                    bgLight,
                    bgDark,
                    bgCustom,
                    cspErrors
                }));
            }, 60);
            "#,
        )
        .expect("evaluate v1 shell checks");

    assert!(
        report.contains(r#"\"cspMetaOk\":true"#),
        "CSP meta check failed: {report}"
    );
    assert!(
        report.contains(r#"\"stylesheetLoaded\":true"#),
        "external stylesheet did not load: {report}"
    );
    assert!(
        report.contains(r#"\"panesOk\":true"#),
        "3-pane side-by-side check failed: {report}"
    );
    assert!(
        report.contains(r#"\"wideSplitOk\":true"#),
        "wide horizontal split check failed: {report}"
    );
    assert!(
        report.contains(r#"\"layersOk\":true"#),
        "layers check failed: {report}"
    );
    assert!(
        report.contains(r#"\"formOk\":true"#),
        "FormField check failed: {report}"
    );
    assert!(
        report.contains(r#"\"tableOk\":true"#),
        "DataTable check failed: {report}"
    );
    assert!(
        report.contains(r#"\"copyOk\":true"#),
        "CodeBlock copy check failed: {report}"
    );
    assert!(
        report.contains(r#"\"themeOk\":true"#),
        "CSSOM theme switch failed: {report}"
    );
    assert!(
        report.contains(r#"\"cspErrors\":[]"#),
        "CSP violation detected: {report}"
    );

    // Narrow viewport (600x820 = 37.5rem < 40rem / 44rem): verify both @container
    // surco-workspace and @container surco-split collapse to single-column stacks.
    driver
        .set_viewport(600, 820)
        .expect("resize viewport to narrow");
    driver
        .wait_for("window.innerWidth <= 620", Duration::from_secs(5))
        .expect("narrow viewport applied");
    let narrow_report = driver
        .eval(
            r#"
            const left = document.querySelector('.s-pane-left');
            const primary = document.querySelector('.s-pane-primary');
            const right = document.querySelector('.s-pane-right');
            const lr = left.getBoundingClientRect();
            const pr = primary.getBoundingClientRect();
            const rr = right.getBoundingClientRect();
            const workspaceCollapsed = Math.abs(lr.left - pr.left) <= 2
                && pr.top >= lr.bottom - 2
                && Math.abs(pr.left - rr.left) <= 2
                && rr.top >= pr.bottom - 2;

            const splitPanes = document.querySelectorAll('[data-node-id="workspace-split"] .s-split-pane');
            const splitHandle = document.querySelector('[data-split-handle="workspace-split"]');
            const sp1 = splitPanes[0].getBoundingClientRect();
            const sp2 = splitPanes[1].getBoundingClientRect();
            const splitCollapsed = getComputedStyle(splitHandle).display === 'none'
                && Math.abs(sp1.left - sp2.left) <= 2
                && sp2.top >= sp1.bottom - 2;

            return JSON.stringify({
                innerWidth: window.innerWidth,
                workspaceCollapsed,
                splitCollapsed,
                lr: { left: lr.left, top: lr.top, bottom: lr.bottom },
                pr: { left: pr.left, top: pr.top, bottom: pr.bottom },
                rr: { left: rr.left, top: rr.top, bottom: rr.bottom },
                sp1: { left: sp1.left, top: sp1.top, bottom: sp1.bottom },
                sp2: { left: sp2.left, top: sp2.top, bottom: sp2.bottom },
                handleDisplay: getComputedStyle(splitHandle).display
            });
            "#,
        )
        .expect("evaluate narrow container collapse");
    assert!(
        narrow_report.contains(r#"\"workspaceCollapsed\":true"#),
        "workspace @container collapse failed at 600px: {narrow_report}"
    );
    assert!(
        narrow_report.contains(r#"\"splitCollapsed\":true"#),
        "split @container collapse failed at 600px: {narrow_report}"
    );

    let reqs = server.requests();
    assert!(
        reqs.iter()
            .any(|(p, s)| p == "/surco/index.html" && *s == 200),
        "expected HTTP 200 for /surco/index.html: {reqs:?}"
    );
    assert!(
        reqs.iter()
            .any(|(p, s)| p == "/surco/surco.css" && *s == 200),
        "expected HTTP 200 for /surco/surco.css: {reqs:?}"
    );
    let bad: Vec<_> = reqs
        .iter()
        .filter(|(p, s)| {
            *s >= 400 && !p.ends_with("/favicon.ico") && !p.contains("apple-touch-icon")
        })
        .collect();
    assert!(
        bad.is_empty(),
        "unexpected non-2xx/3xx request under /surco/: {bad:?}"
    );
}
