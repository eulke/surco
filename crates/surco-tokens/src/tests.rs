use super::*;

#[test]
fn dark_palette_matches_baseline_rgb_values() {
    let dark = Theme::dark();
    assert_eq!(dark.ground, Ground::Dark);
    assert_eq!(dark.page.ground, Rgb(21, 19, 26));
    assert_eq!(dark.page.panel, Rgb(27, 25, 34));
    assert_eq!(dark.page.ink, Rgb(231, 227, 220));
    assert_eq!(dark.page.rule, Rgb(42, 39, 50));
    assert_eq!(dark.page.wash, Rgb(34, 31, 41));
    assert_eq!(dark.page.focus, Rgb(220, 148, 234));

    assert_eq!(dark.tone_rgb(Tone::Plain), None);
    assert_eq!(dark.tone_rgb(Tone::Command), None);
    assert_eq!(dark.tone_rgb(Tone::Strong), Some(Rgb(255, 255, 255)));
    assert_eq!(dark.tone_rgb(Tone::Muted), Some(Rgb(148, 143, 134)));
    assert_eq!(dark.tone_rgb(Tone::Faint), Some(Rgb(101, 96, 105)));
    assert_eq!(dark.tone_rgb(Tone::Done), Some(Rgb(143, 206, 155)));
    assert_eq!(dark.tone_rgb(Tone::Failed), Some(Rgb(238, 139, 121)));
    assert_eq!(dark.tone_rgb(Tone::Running), Some(Rgb(121, 198, 220)));
    assert_eq!(dark.tone_rgb(Tone::NeedsYou), Some(Rgb(220, 148, 234)));
    assert_eq!(dark.tone_rgb(Tone::Caution), Some(Rgb(232, 192, 99)));
    assert_eq!(dark.tone_rgb(Tone::Added), Some(Rgb(147, 199, 164)));
    assert_eq!(dark.tone_rgb(Tone::Removed), Some(Rgb(214, 156, 140)));

    assert_eq!(dark.syntax_rgb(Syntax::Keyword), Rgb(147, 169, 215));
    assert_eq!(dark.syntax_rgb(Syntax::Type), Rgb(220, 191, 141));
    assert_eq!(dark.syntax_rgb(Syntax::Function), Rgb(159, 212, 202));
    assert_eq!(dark.syntax_rgb(Syntax::Text), Rgb(201, 183, 148));
    assert_eq!(dark.syntax_rgb(Syntax::Number), Rgb(220, 163, 127));
    assert_eq!(dark.syntax_rgb(Syntax::Comment), Rgb(132, 128, 135));
    assert_eq!(dark.syntax_rgb(Syntax::Attribute), Rgb(163, 167, 179));
    assert_eq!(dark.syntax_rgb(Syntax::Macro), Rgb(185, 198, 219));

    assert_eq!(dark.fill_rgb(Fill::Tint), Some(Rgb(36, 26, 43)));
    assert_eq!(dark.fill_rgb(Fill::Selection), Some(Rgb(48, 36, 58)));
    assert_eq!(dark.fill_rgb(Fill::Code), Some(Rgb(26, 24, 31)));
    assert_eq!(dark.fill_rgb(Fill::Added), Some(Rgb(36, 64, 47)));
    assert_eq!(dark.fill_rgb(Fill::Removed), Some(Rgb(70, 40, 43)));
    assert_eq!(dark.fill_rgb(Fill::Pill), None);
    assert_eq!(dark.fills.pill_ink, Rgb(28, 18, 34));
}

#[test]
fn light_palette_matches_baseline_rgb_values() {
    let light = Theme::light();
    assert_eq!(light.ground, Ground::Light);
    assert_eq!(light.page.ground, Rgb(251, 250, 246));
    assert_eq!(light.page.panel, Rgb(255, 255, 255));
    assert_eq!(light.page.ink, Rgb(36, 33, 43));
    assert_eq!(light.page.rule, Rgb(228, 224, 232));
    assert_eq!(light.page.wash, Rgb(239, 237, 242));
    assert_eq!(light.page.focus, Rgb(158, 47, 155));

    assert_eq!(light.tone_rgb(Tone::Plain), None);
    assert_eq!(light.tone_rgb(Tone::Command), None);
    assert_eq!(light.tone_rgb(Tone::Strong), Some(Rgb(14, 12, 18)));
    assert_eq!(light.tone_rgb(Tone::Muted), Some(Rgb(104, 98, 94)));
    assert_eq!(light.tone_rgb(Tone::Faint), Some(Rgb(149, 145, 139)));
    assert_eq!(light.tone_rgb(Tone::Done), Some(Rgb(38, 113, 62)));
    assert_eq!(light.tone_rgb(Tone::Failed), Some(Rgb(176, 59, 43)));
    assert_eq!(light.tone_rgb(Tone::Running), Some(Rgb(25, 107, 131)));
    assert_eq!(light.tone_rgb(Tone::NeedsYou), Some(Rgb(158, 47, 155)));
    assert_eq!(light.tone_rgb(Tone::Caution), Some(Rgb(133, 91, 0)));
    assert_eq!(light.tone_rgb(Tone::Added), Some(Rgb(38, 113, 62)));
    assert_eq!(light.tone_rgb(Tone::Removed), Some(Rgb(176, 59, 43)));

    assert_eq!(light.syntax_rgb(Syntax::Keyword), Rgb(61, 90, 166));
    assert_eq!(light.syntax_rgb(Syntax::Type), Rgb(138, 89, 17));
    assert_eq!(light.syntax_rgb(Syntax::Function), Rgb(29, 120, 106));
    assert_eq!(light.syntax_rgb(Syntax::Text), Rgb(118, 102, 58));
    assert_eq!(light.syntax_rgb(Syntax::Number), Rgb(163, 87, 42));
    assert_eq!(light.syntax_rgb(Syntax::Comment), Rgb(114, 110, 105));
    assert_eq!(light.syntax_rgb(Syntax::Attribute), Rgb(61, 90, 166));
    assert_eq!(light.syntax_rgb(Syntax::Macro), Rgb(29, 120, 106));

    assert_eq!(light.fill_rgb(Fill::Tint), Some(Rgb(246, 233, 243)));
    assert_eq!(light.fill_rgb(Fill::Selection), Some(Rgb(236, 218, 238)));
    assert_eq!(light.fill_rgb(Fill::Code), Some(Rgb(244, 242, 238)));
    assert_eq!(light.fill_rgb(Fill::Added), Some(Rgb(223, 240, 227)));
    assert_eq!(light.fill_rgb(Fill::Removed), Some(Rgb(246, 222, 219)));
    assert_eq!(light.fill_rgb(Fill::Pill), None);
    assert_eq!(light.fills.pill_ink, Rgb(255, 255, 255));
}

#[test]
fn rgb_conversions_and_hex_formatting() {
    let rgb = Rgb::new(21, 19, 26);
    assert_eq!(rgb.to_string(), "#15131a");
    assert_eq!(&rgb.to_hex_bytes(), b"#15131a");
    assert_eq!(Rgb::from((251, 250, 246)).to_string(), "#fbfaf6");
    let tuple: (u8, u8, u8) = rgb.into();
    assert_eq!(tuple, (21, 19, 26));
    let color = Color::from(rgb);
    assert_eq!(color, Color::Rgb(21, 19, 26));
    assert_eq!(color.as_rgb(), Some(rgb));
    assert_eq!(Color::Ansi(Ansi::Cyan).as_rgb(), None);
}

#[test]
fn luminance_and_contrast_identities() {
    let black = Rgb(0, 0, 0);
    let white = Rgb(255, 255, 255);
    assert!((luminance(black) - 0.0).abs() < 1e-9);
    assert!((luminance(white) - 1.0).abs() < 1e-9);
    assert!((contrast(black, white) - 21.0).abs() < 1e-9);
    assert!((contrast(white, white) - 1.0).abs() < 1e-9);
}

#[test]
fn builtin_dark_and_light_themes_pass_baseline_floors() {
    assert_eq!(Theme::default(), Theme::dark());
    assert_eq!(Theme::for_ground(Ground::Dark), Theme::dark());
    assert_eq!(Theme::for_ground(Ground::Light), Theme::light());
    assert_eq!(Ground::default(), Ground::Dark);

    assert_eq!(assert_wcag_floors(&Theme::dark()), Ok(()));
    assert_eq!(assert_wcag_floors(&Theme::light()), Ok(()));

    for theme in [Theme::dark(), Theme::light()] {
        assert!(
            contrast(theme.fills.selection, theme.page.ground) >= 1.20,
            "{:?} selection must be clearly visible on ground",
            theme.ground
        );
        assert!(
            contrast(theme.fills.selection, theme.page.panel) >= 1.15,
            "{:?} selection must be clearly visible on panel",
            theme.ground
        );
    }
}

#[test]
fn wcag_floors_reject_low_contrast_page_ink_and_focus() {
    let mut bad_page = Theme::dark().page;
    bad_page.ink = bad_page.ground;
    bad_page.focus = bad_page.ground;
    let theme = Theme::dark().with_page(bad_page);
    let err = assert_wcag_floors(&theme).expect_err("ink/focus == ground must fail");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Page::ink" && v.against == "Page::ground")
    );
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Page::focus" && v.against == "Page::ground")
    );
    assert!(!err.to_string().is_empty());
}

#[test]
fn wcag_floors_reject_low_contrast_tone_on_ground_and_fills() {
    let theme = Theme::dark().with_tone(ColoredTone::Done, Rgb(25, 25, 30));
    let err = assert_wcag_floors(&theme).expect_err("dark grey Done on dark ground must fail");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Tone::Done" && v.against == "Page::ground")
    );
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Tone::Done" && v.against == "Fill::Tint")
    );
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Tone::Done" && v.against == "Fill::Selection")
    );
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Tone::Done" && v.against == "Fill::Code")
    );
}

#[test]
fn wcag_floors_reject_low_contrast_diff_fills() {
    let theme = Theme::light()
        .with_fill(ColoredFill::Added, Rgb(45, 134, 73))
        .with_fill(ColoredFill::Removed, Rgb(194, 65, 47));
    let err = assert_wcag_floors(&theme).expect_err("matching diff bg and fg must fail");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Tone::Added" && v.against == "Fill::Added")
    );
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Tone::Removed" && v.against == "Fill::Removed")
    );
}

#[test]
fn wcag_floors_reject_low_contrast_pill_ink() {
    let theme = Theme::dark().with_pill_ink(Rgb(140, 140, 140));
    let err = assert_wcag_floors(&theme).expect_err("mid-grey pill_ink must fail");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "FillColors::pill_ink")
    );
}

#[test]
fn wcag_floors_reject_low_contrast_syntax_comment_and_keyword() {
    let theme = Theme::dark()
        .with_syntax(Syntax::Comment, Theme::dark().page.ground)
        .with_syntax(Syntax::Keyword, Rgb(40, 40, 50));
    let err = assert_wcag_floors(&theme).expect_err("low-contrast syntax must fail");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Syntax::Comment" && v.against == "Page::ground")
    );
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Syntax::Comment" && v.against == "Fill::Code")
    );
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Syntax::Keyword" && v.against == "Page::ground")
    );
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Syntax::Keyword" && v.against == "Fill::Code")
    );
}

#[test]
fn wcag_floors_reject_invisible_or_too_bright_faint() {
    let invisible_faint = Theme::dark().with_tone(ColoredTone::Faint, Theme::dark().page.ground);
    let err1 = assert_wcag_floors(&invisible_faint).expect_err("invisible faint must fail");
    assert!(
        err1.violations
            .iter()
            .any(|v| v.role == "Tone::Faint" && v.against == "Page::ground")
    );

    let bright_faint = Theme::dark().with_tone(ColoredTone::Faint, Rgb(255, 255, 255));
    let err2 =
        assert_wcag_floors(&bright_faint).expect_err("faint brighter than colored tones must fail");
    assert!(
        err2.violations
            .iter()
            .any(|v| v.against == "Page::ground (> Tone::Faint)")
    );
}

#[test]
fn style_erase_page_and_ansi_resolution() {
    assert_eq!(ansi_style(Tone::Plain), (false, false, None));
    assert_eq!(ansi_style(Tone::Strong), (true, false, None));
    assert_eq!(ansi_style(Tone::Command), (true, false, None));
    assert_eq!(ansi_style(Tone::Muted), (false, true, None));
    assert_eq!(ansi_style(Tone::Faint), (false, true, None));
    assert_eq!(ansi_style(Tone::Done), (false, false, Some(Ansi::Green)));
    assert_eq!(ansi_style(Tone::Failed), (false, false, Some(Ansi::Red)));
    assert_eq!(ansi_style(Tone::Running), (false, false, Some(Ansi::Cyan)));
    assert_eq!(
        ansi_style(Tone::NeedsYou),
        (true, false, Some(Ansi::Magenta))
    );
    assert_eq!(
        ansi_style(Tone::Caution),
        (false, false, Some(Ansi::Yellow))
    );
    assert_eq!(ansi_style(Tone::Added), (false, false, Some(Ansi::Green)));
    assert_eq!(ansi_style(Tone::Removed), (false, false, Some(Ansi::Red)));
    assert_eq!(
        ansi_style(Tone::Code(Syntax::Keyword)),
        (false, false, None)
    );

    let ansi_needs = style(Layer::Ansi16, Tone::NeedsYou, Some(Fill::Tint), None);
    assert_eq!(
        ansi_needs,
        Style {
            bold: true,
            dim: false,
            fg: Some(Color::Ansi(Ansi::Magenta)),
            bg: None,
        }
    );

    let true_done = style(
        Layer::Truecolor(Ground::Light),
        Tone::Done,
        None,
        Some(Fill::Tint),
    );
    assert_eq!(
        true_done,
        Style {
            bold: false,
            dim: false,
            fg: Some(Color::Rgb(38, 113, 62)),
            bg: Some(Color::Rgb(246, 233, 243)),
        }
    );

    let pill = style(
        Layer::Truecolor(Ground::Dark),
        Tone::Done,
        Some(Fill::Pill),
        Some(Fill::Tint),
    );
    assert_eq!(
        pill,
        Style {
            bold: true,
            dim: false,
            fg: Some(Color::Rgb(28, 18, 34)),
            bg: Some(Color::Rgb(143, 206, 155)),
        }
    );

    assert_eq!(erase(Layer::Ansi16, Some(Fill::Tint)), None);
    assert_eq!(
        erase(Layer::Truecolor(Ground::Dark), Some(Fill::Pill)),
        None
    );
    assert_eq!(
        erase(Layer::Truecolor(Ground::Dark), Some(Fill::Tint)),
        Some(Color::Rgb(36, 26, 43))
    );

    let light_page = page(Ground::Light);
    assert_eq!(light_page[0], ("ground", Color::Rgb(251, 250, 246)));
    assert_eq!(light_page[4], ("wash", Color::Rgb(239, 237, 242)));
    assert_eq!(light_page[5], ("focus", Color::Rgb(158, 47, 155)));
}

#[test]
fn unitless_scales_typography_and_custom_theme_builders() {
    let spacing = Spacing::default();
    assert_eq!(spacing.units(Space::None), 0);
    assert_eq!(spacing.units(Space::Xs), 1);
    assert_eq!(spacing.units(Space::Sm), 2);
    assert_eq!(spacing.units(Space::Md), 3);
    assert_eq!(spacing.units(Space::Lg), 4);
    assert_eq!(spacing.units(Space::Xl), 6);
    assert_eq!(spacing.units(Space::Xxl), 8);
    assert!((spacing.resolve(Space::Lg, 4.0) - 16.0).abs() < 1e-6);

    let radius = Radius::default();
    assert_eq!(radius.units(RadiusStep::None), 0);
    assert_eq!(radius.units(RadiusStep::Xs), 1);
    assert_eq!(radius.units(RadiusStep::Sm), 2);
    assert_eq!(radius.units(RadiusStep::Md), 3);
    assert_eq!(radius.units(RadiusStep::Lg), 4);
    assert_eq!(radius.units(RadiusStep::Full), 9999);
    assert!((radius.resolve(RadiusStep::Xs, 4.0) - 2.0).abs() < 1e-6);

    let typo = TypeScale::default();
    assert_eq!(typo.style(TypeRole::Body).face, Face::Sans);
    assert_eq!(typo.style(TypeRole::Code).face, Face::Mono);
    assert_eq!(typo.style(TypeRole::Title1).weight.numeric(), 600);
    assert!((typo.style(TypeRole::Body).size_from(14.0) - 14.0).abs() < 1e-6);

    let motion = MotionScale::default();
    assert_eq!(motion.duration_ms(MotionToken::Instant), 0);
    assert_eq!(motion.duration_ms(MotionToken::Fast), 120);
    assert_eq!(motion.duration_ms(MotionToken::Normal), 200);
    assert_eq!(motion.duration_ms(MotionToken::Slow), 320);

    let custom = Theme::dark()
        .with_tone(ColoredTone::Running, Rgb(100, 210, 240))
        .with_fill(ColoredFill::Tint, Rgb(30, 22, 38))
        .with_spacing(Spacing {
            xs: 2,
            ..Spacing::DEFAULT
        })
        .with_radius(Radius {
            lg: 6,
            ..Radius::DEFAULT
        })
        .with_motion(MotionScale {
            fast_ms: 90,
            ..MotionScale::DEFAULT
        });

    assert_eq!(
        custom
            .style(Layer::Truecolor(Ground::Dark), Tone::Running, None, None)
            .fg,
        Some(Color::Rgb(100, 210, 240))
    );
    assert_eq!(
        custom.erase(Layer::Truecolor(Ground::Dark), Some(Fill::Tint)),
        Some(Color::Rgb(30, 22, 38))
    );
    assert_eq!(custom.spacing.xs, 2);
    assert_eq!(custom.radius.lg, 6);
    assert_eq!(custom.motion.duration_ms(MotionToken::Fast), 90);
}
