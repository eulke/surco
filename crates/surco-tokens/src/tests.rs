use std::collections::HashSet;

use super::*;

#[test]
fn oklch_round_trips_representative_srgb_colors_accurately() {
    let samples = [
        Rgb(0, 0, 0),
        Rgb(255, 255, 255),
        Rgb(128, 128, 128),
        Rgb(255, 0, 0),
        Rgb(0, 255, 0),
        Rgb(0, 0, 255),
        Rgb(255, 255, 0),
        Rgb(0, 255, 255),
        Rgb(255, 0, 255),
        Rgb(34, 95, 215),
        Rgb(248, 174, 70),
        Rgb(193, 148, 255),
        Rgb(16, 19, 24),
        Rgb(248, 250, 253),
    ];
    for rgb in samples {
        let lch = Oklch::from_srgb(rgb);
        assert!(lch.in_srgb_gamut(), "sRGB {rgb} must convert inside gamut");
        assert!(
            (0.0..360.0).contains(&lch.h) && !lch.h.is_sign_negative(),
            "hue must stay strictly in [0.0, 360.0) with +0.0: {:?}",
            lch.h
        );
        let back = lch.to_srgb_gamut_mapped();
        assert!(
            rgb.0.abs_diff(back.0) <= 1
                && rgb.1.abs_diff(back.1) <= 1
                && rgb.2.abs_diff(back.2) <= 1,
            "OKLCH round-trip drifted for {rgb}: lch={lch:?} -> {back}"
        );
    }
}

#[test]
fn oklch_gamut_mapping_hue_bounds_and_lerp_edge_cases() {
    // Out-of-gamut high chroma (including huge finite chroma like 1e9 and f32::MAX)
    // maps cleanly onto the sRGB boundary without collapsing to neutral gray.
    let vivid = Oklch::new(0.65, 0.45, 262.0);
    assert!(!vivid.in_srgb_gamut());
    let mapped = vivid.to_srgb_gamut_mapped();
    let mapped_lch = Oklch::from_srgb(mapped);
    assert!(
        (mapped_lch.l - 0.65).abs() < 0.02,
        "gamut mapping should preserve lightness: {mapped_lch:?}"
    );
    assert!(mapped_lch.c > 0.05, "gamut mapping should retain chroma");
    assert_eq!(
        Oklch::new(0.65, 1e9, 262.0).to_srgb_gamut_mapped(),
        mapped,
        "huge finite chroma must converge to the exact same gamut boundary"
    );
    assert_eq!(
        Oklch::new(0.65, f32::MAX, 262.0).to_srgb_gamut_mapped(),
        mapped
    );

    // Hue normalization strictly enforces [0.0, 360.0) and avoids IEEE-754 360.0_f32 / -0.0_f32.
    for raw_h in [-1e-7_f32, -0.0_f32, -360.0_f32, 360.0_f32, 720.0_f32] {
        let h = Oklch::new(0.5, 0.1, raw_h).h;
        assert_eq!(h.to_bits(), 0.0_f32.to_bits(), "raw_h={raw_h} -> {h}");
    }
    let tiny_arc = Oklch::new(0.5, 0.1, 0.0).lerp(Oklch::new(0.5, 0.1, 359.999_97), 1e-4);
    assert!(
        (0.0..360.0).contains(&tiny_arc.h) && !tiny_arc.h.is_sign_negative(),
        "lerp near 360° boundary must stay in [0.0, 360.0): {}",
        tiny_arc.h
    );

    // Boundary lightness, +Inf/-Inf/NaN, and in_srgb_gamut rejection paths.
    assert_eq!(
        Oklch::new(0.0, 0.2, 120.0).to_srgb_gamut_mapped(),
        Rgb(0, 0, 0)
    );
    assert_eq!(
        Oklch::new(1.0, 0.2, 120.0).to_srgb_gamut_mapped(),
        Rgb(255, 255, 255)
    );
    assert_eq!(
        Oklch::new(f32::INFINITY, 0.0, 0.0).to_srgb_gamut_mapped(),
        Rgb(255, 255, 255)
    );
    assert_eq!(
        Oklch::new(f32::NEG_INFINITY, 0.0, 0.0).to_srgb_gamut_mapped(),
        Rgb(0, 0, 0)
    );
    assert_eq!(
        Oklch {
            l: f32::NAN,
            c: f32::INFINITY,
            h: f32::NEG_INFINITY,
        }
        .to_srgb_gamut_mapped(),
        Rgb(0, 0, 0)
    );
    assert!(
        !Oklch {
            l: -0.1,
            c: 0.0,
            h: 0.0
        }
        .in_srgb_gamut()
    );
    assert!(
        !Oklch {
            l: 1.1,
            c: 0.0,
            h: 0.0
        }
        .in_srgb_gamut()
    );
    assert!(
        !Oklch {
            l: 0.5,
            c: -0.05,
            h: 0.0
        }
        .in_srgb_gamut()
    );
    assert!(
        !Oklch {
            l: 0.5,
            c: f32::INFINITY,
            h: 0.0
        }
        .in_srgb_gamut()
    );

    // Builders (`with_lightness`, `with_chroma`) and lerp (forward wrap, reverse wrap,
    // achromatic endpoints, and clamped/NaN/+Inf `t`).
    let base = Oklch::new(0.5, 0.1, 200.0);
    assert_eq!(base.with_lightness(0.75).l, 0.75);
    assert_eq!(base.with_chroma(0.05).c, 0.05);

    let fwd = Oklch::new(0.6, 0.12, 350.0).lerp(Oklch::new(0.6, 0.12, 10.0), 0.5);
    assert!(fwd.h < 1.0 || fwd.h > 359.0);
    let rev = Oklch::new(0.6, 0.12, 10.0).lerp(Oklch::new(0.6, 0.12, 350.0), 0.5);
    assert!(rev.h < 1.0 || rev.h > 359.0);

    let gray = Oklch::new(0.2, 0.0, 0.0);
    let blue = Oklch::new(0.6, 0.15, 250.0);
    assert_eq!(gray.lerp(blue, 0.5).h, 250.0);
    assert_eq!(blue.lerp(gray, 0.5).h, 250.0);
    assert_eq!(gray.lerp(blue, f32::INFINITY).l, 0.6);
    assert_eq!(gray.lerp(blue, f32::NEG_INFINITY).l, 0.2);
    assert_eq!(gray.lerp(blue, f32::NAN).l, 0.2);
}

#[test]
fn all_four_builtin_presets_pass_exhaustive_wcag_and_surface_hierarchy() {
    let presets = [
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("high_contrast_dark", Theme::high_contrast_dark()),
        ("high_contrast_light", Theme::high_contrast_light()),
    ];
    for (name, theme) in presets {
        if let Err(err) = assert_wcag_aa_floors(&theme) {
            panic!("preset `{name}` failed WCAG validation: {err}");
        }

        // Surface lightness ladder monotonicity:
        // Dark: canvas < subtle < base < raised < overlay, disabled_bg < base.
        // Light: subtle < canvas < base <= raised <= overlay, disabled_bg < base.
        let l_canvas = Oklch::from_srgb(theme.surfaces.canvas).l;
        let l_subtle = Oklch::from_srgb(theme.surfaces.subtle).l;
        let l_base = Oklch::from_srgb(theme.surfaces.base).l;
        let l_raised = Oklch::from_srgb(theme.surfaces.raised).l;
        let l_overlay = Oklch::from_srgb(theme.surfaces.overlay).l;
        let l_disabled_bg = Oklch::from_srgb(theme.controls.disabled_bg).l;
        if theme.is_dark() {
            assert!(
                l_canvas < l_subtle
                    && l_subtle < l_base
                    && l_base < l_raised
                    && l_raised < l_overlay
                    && l_disabled_bg < l_base,
                "dark preset `{name}` surface ladder out of order: canvas={l_canvas:.3}, subtle={l_subtle:.3}, disabled_bg={l_disabled_bg:.3}, base={l_base:.3}, raised={l_raised:.3}, overlay={l_overlay:.3}"
            );
        } else {
            assert!(
                l_subtle < l_canvas
                    && l_canvas < l_base
                    && l_base <= l_raised
                    && l_raised <= l_overlay
                    && l_disabled_bg < l_base,
                "light preset `{name}` surface ladder out of order: subtle={l_subtle:.3}, disabled_bg={l_disabled_bg:.3}, canvas={l_canvas:.3}, base={l_base:.3}"
            );
        }

        // Selection perceptual OKLCH lightness separation >= 0.045 vs both base and canvas.
        let dl_base = oklch_lightness_delta(theme.controls.selected, theme.surfaces.base);
        let dl_canvas = oklch_lightness_delta(theme.controls.selected, theme.surfaces.canvas);
        assert!(
            dl_base >= MIN_SELECTION_LIGHTNESS_DELTA && dl_canvas >= MIN_SELECTION_LIGHTNESS_DELTA,
            "preset `{name}` selection ΔL too small: base={dl_base:.4}, canvas={dl_canvas:.4}"
        );

        // All 8 SyntaxPalette colors pairwise distinct.
        let syntax_set: HashSet<Rgb> = theme.syntax.all_colors().into_iter().collect();
        assert_eq!(
            syntax_set.len(),
            8,
            "preset `{name}` must have 8 distinct syntax colors"
        );

        // All 8 DataVizPalette series colors pairwise distinct and passing WCAG floors.
        let viz_set: HashSet<Rgb> = theme.dataviz.series.into_iter().collect();
        assert_eq!(
            viz_set.len(),
            8,
            "preset `{name}` must have 8 distinct dataviz series colors"
        );
        let viz_floor = if theme.high_contrast { 4.5 } else { 3.0 };
        for (i, c) in theme.dataviz.series.into_iter().enumerate() {
            assert!(
                contrast(c, theme.surfaces.base) >= viz_floor,
                "preset `{name}` dataviz[{i}] contrast against base below {viz_floor}:1"
            );
        }
    }
}

#[test]
fn wcag_validator_catches_every_planted_violation_class() {
    // 1. Primary ink below 10:1 on overlay, and high-contrast body ink below AAA 7.0:1.
    let mut bad_primary = Theme::dark();
    bad_primary.ink.primary = bad_primary.ink.muted;
    let err = assert_wcag_aa_floors(&bad_primary).expect_err("must reject low primary ink");
    assert!(err.violations.iter().any(|v| v.role == "ink.primary"));
    assert!(format!("{err}").contains("measured"));

    let mut bad_hc_body = Theme::high_contrast_light();
    bad_hc_body.ink.body = Theme::light().ink.muted; // >4.5:1, <7.0:1 AAA
    let err = assert_wcag_aa_floors(&bad_hc_body).expect_err("HC preset must enforce 7.0:1 body");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "ink.body" && (v.floor - 7.0).abs() < f64::EPSILON)
    );

    // 2. ToneTriplet foreground failing on its own bg.
    let mut bad_tone = Theme::light();
    bad_tone.tones.warning.fg = bad_tone.tones.warning.bg;
    let err = assert_wcag_aa_floors(&bad_tone).expect_err("must reject tone fg/bg collapse");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "tones.warning.fg" && v.against == "tones.warning.bg")
    );

    // 3. `ink.inverse` against ToneTriplet solid & `controls.primary_bg`, plus `controls.primary_ink`.
    let mut bad_inverse = Theme::dark();
    bad_inverse.tones.danger.solid = bad_inverse.ink.inverse;
    let err = assert_wcag_aa_floors(&bad_inverse).expect_err("must reject low inverse on solid");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "ink.inverse" && v.against == "tones.danger.solid")
    );

    let mut bad_primary_btn = Theme::light();
    bad_primary_btn.controls.primary_highlight = bad_primary_btn.controls.primary_ink;
    let err =
        assert_wcag_aa_floors(&bad_primary_btn).expect_err("must reject low primary_ink contrast");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "controls.primary_ink" && v.against == "controls.primary_highlight")
    );

    // 4. Focus ring contrast (< 3:1) and semantic/accent border distinctness.
    let mut bad_focus_contrast = Theme::dark();
    bad_focus_contrast.borders.focus = bad_focus_contrast.surfaces.overlay;
    let err =
        assert_wcag_aa_floors(&bad_focus_contrast).expect_err("must reject low focus contrast");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "borders.focus" && v.against == "surfaces.overlay")
    );

    let mut bad_focus_danger = Theme::dark();
    bad_focus_danger.borders.focus = bad_focus_danger.tones.danger.border;
    let err = assert_wcag_aa_floors(&bad_focus_danger)
        .expect_err("must reject focus == tones.danger.border");
    assert!(err.violations.iter().any(|v| {
        v.kind == ViolationKind::Distinctness
            && v.role == "borders.focus"
            && v.against == "tones.danger.border"
    }));
    assert!(format!("{err}").contains("must remain distinct from"));

    let mut bad_focus_selected = Theme::light();
    bad_focus_selected.borders.focus = bad_focus_selected.controls.selected_border;
    let err = assert_wcag_aa_floors(&bad_focus_selected)
        .expect_err("must reject focus == controls.selected_border");
    assert!(err.violations.iter().any(|v| {
        v.kind == ViolationKind::Distinctness
            && v.role == "borders.focus"
            && v.against == "controls.selected_border"
    }));

    // 5. Strong border below 3.0:1 against `surfaces.base`.
    let mut bad_strong_border = Theme::light();
    bad_strong_border.borders.strong = bad_strong_border.surfaces.base;
    let err = assert_wcag_aa_floors(&bad_strong_border).expect_err("must reject weak strong rule");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "borders.strong" && v.against == "surfaces.base")
    );

    // 6. Perceptual OKLCH lightness separation against BOTH `surfaces.base` and `surfaces.canvas`.
    let mut bad_sel = Theme::light();
    bad_sel.controls.selected = Rgb(250, 251, 253);
    let err = assert_wcag_aa_floors(&bad_sel).expect_err("must reject subtle selection ΔL");
    assert!(err.violations.iter().any(|v| {
        v.kind == ViolationKind::LightnessSeparation
            && v.role == "controls.selected"
            && v.against == "surfaces.base"
    }));
    assert!(err.violations.iter().any(|v| {
        v.kind == ViolationKind::LightnessSeparation
            && v.role == "controls.selected"
            && v.against == "surfaces.canvas"
    }));
    assert!(format!("{err}").contains("OKLCH |ΔL|="));

    // 7. SyntaxPalette contrast failure on `surfaces.subtle` AND duplicate syntax roles.
    let mut bad_syn_contrast = Theme::dark();
    bad_syn_contrast.syntax.comment = bad_syn_contrast.surfaces.subtle;
    let err =
        assert_wcag_aa_floors(&bad_syn_contrast).expect_err("must reject low syntax contrast");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Syntax::Comment" && v.against == "surfaces.subtle")
    );

    let mut bad_syn_dup = Theme::light();
    bad_syn_dup.syntax.macro_name = bad_syn_dup.syntax.keyword;
    let err = assert_wcag_aa_floors(&bad_syn_dup).expect_err("must reject duplicate syntax colors");
    assert!(err.violations.iter().any(|v| {
        v.kind == ViolationKind::Distinctness
            && v.role == "Syntax::Keyword"
            && v.against == "Syntax::Macro"
    }));

    // 8. DiffPalette foregrounds against both bg and emphasis fills (added & removed).
    let mut bad_diff = Theme::dark();
    bad_diff.diff.added_bg = bad_diff.diff.added_fg;
    bad_diff.diff.added_emphasis = bad_diff.diff.added_fg;
    bad_diff.diff.removed_bg = bad_diff.diff.removed_fg;
    bad_diff.diff.removed_emphasis = bad_diff.diff.removed_fg;
    let err = assert_wcag_aa_floors(&bad_diff).expect_err("must reject diff fg/bg collapse");
    for (role, against) in [
        ("diff.added_fg", "diff.added_bg"),
        ("diff.added_fg", "diff.added_emphasis"),
        ("diff.removed_fg", "diff.removed_bg"),
        ("diff.removed_fg", "diff.removed_emphasis"),
    ] {
        assert!(
            err.violations
                .iter()
                .any(|v| v.role == role && v.against == against),
            "missing violation for {role} on {against}"
        );
    }

    // 9. DataVizPalette series contrast against `surfaces.base` (3.0:1 standard, 4.5:1 high-contrast).
    let mut bad_viz = Theme::dark();
    bad_viz.dataviz.series[3] = bad_viz.surfaces.base;
    let err = assert_wcag_aa_floors(&bad_viz).expect_err("must reject low dataviz contrast");
    assert!(err.violations.iter().any(|v| {
        v.role == "dataviz.series[3]"
            && v.against == "surfaces.base"
            && (v.floor - 3.0).abs() < f64::EPSILON
    }));

    let mut bad_hc_viz = Theme::high_contrast_light();
    bad_hc_viz.dataviz.series[0] = Rgb(140, 140, 140); // ~3.3:1 on white (< 4.5:1 HC floor)
    let err =
        assert_wcag_aa_floors(&bad_hc_viz).expect_err("HC preset must enforce 4.5:1 dataviz floor");
    assert!(err.violations.iter().any(|v| {
        v.role == "dataviz.series[0]"
            && v.against == "surfaces.base"
            && (v.floor - 4.5).abs() < f64::EPSILON
    }));
}

#[test]
fn unitless_scales_and_copy_eq_hash_semantics_hold() {
    // Compile-time assertion that Theme and scales remain Copy + Eq + Hash.
    fn assert_value_traits<T: Copy + Eq + std::hash::Hash>(_: T) {}
    assert_value_traits(Theme::dark());
    assert_value_traits(MotionScale::DEFAULT);
    assert_value_traits(ShadowScale::DARK);

    // TypeScale ratios match 14px studio body base (0.875rem @ 16px root).
    let ts = TypeScale::DEFAULT;
    assert_eq!(ts.style(TypeRole::Body).ratio_milli, 1000);
    assert_eq!(ts.style(TypeRole::Title1).tracking_milli, -25);
    assert_eq!(ts.style(TypeRole::Title2).ratio_milli, 1286);
    assert_eq!(ts.style(TypeRole::Title3).ratio_milli, 1071);
    assert_eq!(ts.style(TypeRole::Caption).tracking_milli, 5);
    assert_eq!(ts.style(TypeRole::Code).face, Face::Mono);
    assert!((ts.style(TypeRole::Title1).size_from(14.0) - 21.994).abs() < 0.05);
    assert!((ts.style(TypeRole::Title2).size_from(14.0) - 18.004).abs() < 0.05);
    assert!((ts.style(TypeRole::Title3).size_from(14.0) - 14.994).abs() < 0.05);
    assert!((ts.style(TypeRole::Label).size_from(14.0) - 13.006).abs() < 0.05);
    assert!((ts.style(TypeRole::Caption).size_from(14.0) - 11.998).abs() < 0.05);
    assert!((ts.style(TypeRole::Body).line_height() - 1.50).abs() < 1e-4);
    assert!((ts.style(TypeRole::Title1).tracking_em() + 0.025).abs() < 1e-4);

    // 2px / 0.125rem atomic Spacing grid.
    let sp = Spacing::DEFAULT;
    assert_eq!(sp.units(Space::None), 0);
    assert_eq!(sp.units(Space::Xxs), 1);
    assert_eq!(sp.units(Space::Xs), 2);
    assert_eq!(sp.units(Space::Sm), 4);
    assert_eq!(sp.units(Space::Md), 6);
    assert_eq!(sp.units(Space::Lg), 8);
    assert_eq!(sp.units(Space::Xl), 12);
    assert_eq!(sp.units(Space::Xxl), 16);
    assert!((sp.resolve(Space::Xxs, 2.0) - 2.0).abs() < 1e-4);
    assert!((sp.resolve(Space::Lg, 0.125) - 1.0).abs() < 1e-4);

    // Density factors.
    assert_eq!(Density::Compact.factor_milli(), 750);
    assert_eq!(Density::Default.factor_milli(), 1000);
    assert_eq!(Density::Comfortable.factor_milli(), 1250);
    assert!((Density::Compact.factor() - 0.75).abs() < 1e-4);
    assert!((Density::Comfortable.factor() - 1.25).abs() < 1e-4);

    // Radius steps (`Full` stays unscaled).
    let rad = Radius::DEFAULT;
    assert_eq!(rad.resolve(RadiusStep::Xs, 1.0), 3.0);
    assert_eq!(rad.resolve(RadiusStep::Sm, 1.0), 6.0);
    assert_eq!(rad.resolve(RadiusStep::Full, 0.0625), 9999.0);

    // MotionScale durations and milli-unit CubicBezier curves.
    let motion = MotionScale::DEFAULT;
    assert_eq!(motion.duration_ms(MotionToken::Instant), 0);
    assert_eq!(motion.duration_ms(MotionToken::Fast), 120);
    assert_eq!(motion.duration_ms(MotionToken::Normal), 180);
    assert_eq!(motion.duration_ms(MotionToken::Slow), 260);
    assert_eq!(motion.standard.as_f32s(), [0.2, 0.0, 0.0, 1.0]);
    assert_eq!(motion.enter.as_f32s(), [0.0, 0.0, 0.2, 1.0]);
    assert_eq!(motion.exit.as_f32s(), [0.4, 0.0, 1.0, 1.0]);

    // Rgba constructors, tuple conversions, and Display.
    let scrim = Theme::dark().surfaces.scrim;
    assert_eq!(scrim, Rgba::new(0, 0, 0, 143));
    assert_eq!(scrim, Rgba::from_rgb(Rgb(0, 0, 0), 143));
    assert_eq!(Rgba::from((1, 2, 3, 4)), Rgba(1, 2, 3, 4));
    assert_eq!(<(u8, u8, u8, u8)>::from(Rgba(1, 2, 3, 4)), (1, 2, 3, 4));
    assert_eq!(scrim.rgb(), Rgb(0, 0, 0));
    assert!((scrim.alpha_f32() - (143.0 / 255.0)).abs() < 1e-4);
    assert_eq!(format!("{scrim}"), "#0000008f");

    // Theme & DataVizPalette lookup helpers.
    let dark = Theme::default();
    assert_eq!(dark, Theme::dark());
    assert!(dark.is_dark());
    assert!(!Theme::light().is_dark());
    assert_eq!(Theme::for_ground(Ground::Dark), Theme::dark());
    assert_eq!(Theme::for_ground(Ground::Light), Theme::light());
    assert_eq!(
        Theme::high_contrast_for_ground(Ground::Dark),
        Theme::high_contrast_dark()
    );
    assert_eq!(
        Theme::high_contrast_for_ground(Ground::Light),
        Theme::high_contrast_light()
    );
    assert!(dark.tone_triplet(Tone::Default).is_none());
    assert_eq!(dark.tone_triplet(Tone::Accent), Some(dark.tones.accent));
    assert_eq!(dark.tone_fg(Tone::Strong), dark.ink.primary);
    assert_eq!(dark.syntax_rgb(Syntax::Keyword), dark.syntax.keyword);
    assert_eq!(dark.dataviz.at(0), dark.dataviz.at(8));
    assert_eq!(dark.dataviz.at(3), dark.dataviz.series[3]);
}

#[test]
fn the_parts_of_a_bar_stand_apart_from_its_track_and_from_each_other() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast_dark(),
        Theme::high_contrast_light(),
    ] {
        for tone in [
            Tone::Accent,
            Tone::Success,
            Tone::Warning,
            Tone::Danger,
            Tone::Info,
        ] {
            let (ink, soft, track) = (theme.tone_fg(tone), theme.tone_soft(tone), theme.track());
            let against_track = contrast(soft, track);
            assert!(
                contrast(ink, track) > against_track && against_track >= 3.0,
                "{tone:?} on {:?}: the lighter part has {against_track:.2}:1 against the track",
                theme.ground
            );
            let between = contrast(ink, soft);
            assert!(
                between >= 1.4,
                "{tone:?} on {:?}: the two parts have {between:.2}:1 between them",
                theme.ground
            );
        }
    }
}
