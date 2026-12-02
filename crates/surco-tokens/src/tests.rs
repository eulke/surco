use super::*;

#[test]
fn dark_palette_matches_verified_rgb_values() {
    let dark = Theme::dark();
    assert_eq!(dark.ground, Ground::Dark);
    assert_eq!(dark.page.ground, Rgb(21, 19, 26));
    assert_eq!(dark.page.panel, Rgb(27, 25, 34));
    assert_eq!(dark.page.ink, Rgb(231, 227, 220));
    assert_eq!(dark.page.rule, Rgb(42, 39, 50));
    assert_eq!(dark.page.wash, Rgb(34, 31, 41));

    assert_eq!(dark.tone_rgb(Tone::Plain), None);
    assert_eq!(dark.tone_rgb(Tone::Command), None);
    assert_eq!(dark.tone_rgb(Tone::Strong), Some(Rgb(255, 255, 255)));
    assert_eq!(dark.tone_rgb(Tone::Muted), Some(Rgb(142, 136, 127)));
    assert_eq!(dark.tone_rgb(Tone::Faint), Some(Rgb(75, 70, 80)));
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
    assert_eq!(dark.syntax_rgb(Syntax::Comment), Rgb(111, 106, 115));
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
fn light_palette_matches_verified_rgb_values() {
    let light = Theme::light();
    assert_eq!(light.ground, Ground::Light);
    assert_eq!(light.page.ground, Rgb(251, 250, 246));
    assert_eq!(light.page.panel, Rgb(255, 255, 255));
    assert_eq!(light.page.ink, Rgb(36, 33, 43));
    assert_eq!(light.page.rule, Rgb(228, 224, 232));
    assert_eq!(light.page.wash, Rgb(239, 237, 242));

    assert_eq!(light.tone_rgb(Tone::Plain), None);
    assert_eq!(light.tone_rgb(Tone::Command), None);
    assert_eq!(light.tone_rgb(Tone::Strong), Some(Rgb(14, 12, 18)));
    assert_eq!(light.tone_rgb(Tone::Muted), Some(Rgb(123, 117, 111)));
    assert_eq!(light.tone_rgb(Tone::Faint), Some(Rgb(200, 194, 187)));
    assert_eq!(light.tone_rgb(Tone::Done), Some(Rgb(45, 134, 73)));
    assert_eq!(light.tone_rgb(Tone::Failed), Some(Rgb(194, 65, 47)));
    assert_eq!(light.tone_rgb(Tone::Running), Some(Rgb(29, 124, 151)));
    assert_eq!(light.tone_rgb(Tone::NeedsYou), Some(Rgb(158, 47, 155)));
    assert_eq!(light.tone_rgb(Tone::Caution), Some(Rgb(148, 101, 0)));
    assert_eq!(light.tone_rgb(Tone::Added), Some(Rgb(45, 134, 73)));
    assert_eq!(light.tone_rgb(Tone::Removed), Some(Rgb(194, 65, 47)));

    assert_eq!(light.syntax_rgb(Syntax::Keyword), Rgb(61, 90, 166));
    assert_eq!(light.syntax_rgb(Syntax::Type), Rgb(138, 89, 17));
    assert_eq!(light.syntax_rgb(Syntax::Function), Rgb(29, 120, 106));
    assert_eq!(light.syntax_rgb(Syntax::Text), Rgb(118, 102, 58));
    assert_eq!(light.syntax_rgb(Syntax::Number), Rgb(163, 87, 42));
    assert_eq!(light.syntax_rgb(Syntax::Comment), Rgb(155, 150, 143));
    assert_eq!(light.syntax_rgb(Syntax::Attribute), Rgb(61, 90, 166));
    assert_eq!(light.syntax_rgb(Syntax::Macro), Rgb(29, 120, 106));

    assert_eq!(light.fill_rgb(Fill::Tint), Some(Rgb(246, 233, 243)));
    assert_eq!(light.fill_rgb(Fill::Selection), Some(Rgb(252, 245, 250)));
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
fn builtin_dark_and_light_themes_pass_wcag_floors() {
    assert_eq!(Theme::default(), Theme::dark());
    assert_eq!(Theme::for_ground(Ground::Dark), Theme::dark());
    assert_eq!(Theme::for_ground(Ground::Light), Theme::light());
    assert_eq!(Ground::default(), Ground::Dark);

    assert_eq!(assert_wcag_floors(&Theme::dark()), Ok(()));
    assert_eq!(assert_wcag_floors(&Theme::light()), Ok(()));
}

#[test]
fn wcag_floors_reject_low_contrast_page_ink() {
    let mut bad_page = Theme::dark().page;
    bad_page.ink = bad_page.ground;
    let theme = Theme::dark().with_page(bad_page);
    let err = assert_wcag_floors(&theme).expect_err("ink == ground must fail");
    assert!(
        err.violations
            .iter()
            .any(|v| v.role == "Page::ink" && v.against == "Page::ground")
    );
    assert!(!err.to_string().is_empty());
}

#[test]
fn wcag_floors_reject_low_contrast_tone_on_ground_and_fills() {
    let theme = Theme::dark().with_tone(Tone::Done, Rgb(25, 25, 30));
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
        .with_fill(Fill::Added, Rgb(45, 134, 73))
        .with_fill(Fill::Removed, Rgb(194, 65, 47));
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
    let invisible_faint = Theme::dark().with_tone(Tone::Faint, Theme::dark().page.ground);
    let err1 = assert_wcag_floors(&invisible_faint).expect_err("invisible faint must fail");
    assert!(
        err1.violations
            .iter()
            .any(|v| v.role == "Tone::Faint" && v.against == "Page::ground")
    );

    let bright_faint = Theme::dark().with_tone(Tone::Faint, Rgb(255, 255, 255));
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
            fg: Some(Color::Rgb(45, 134, 73)),
            bg: Some(Color::Rgb(246, 233, 243)),
        }
    );

    let own_wins = style(
        Layer::Truecolor(Ground::Dark),
        Tone::Code(Syntax::Keyword),
        Some(Fill::Code),
        Some(Fill::Tint),
    );
    assert_eq!(own_wins.fg, Some(Color::Rgb(147, 169, 215)));
    assert_eq!(own_wins.bg, Some(Color::Rgb(26, 24, 31)));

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

    let plain_pill = style(
        Layer::Truecolor(Ground::Dark),
        Tone::Plain,
        Some(Fill::Pill),
        Some(Fill::Tint),
    );
    assert_eq!(
        plain_pill,
        Style {
            bold: false,
            dim: false,
            fg: None,
            bg: Some(Color::Rgb(36, 26, 43)),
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
}

#[test]
fn scales_and_custom_theme_builders() {
    let spacing = Spacing::default();
    assert_eq!(spacing.indent_cells, 2);
    assert_eq!(spacing.apart_cells, 2);
    assert_eq!(spacing.gap_cells, 3);
    assert_eq!(spacing.xs_px, 4);
    assert_eq!(spacing.sm_px, 8);
    assert_eq!(spacing.md_px, 12);
    assert_eq!(spacing.lg_px, 16);
    assert_eq!(spacing.xl_px, 24);
    assert_eq!(spacing.xxl_px, 32);

    let radius = Radius::default();
    assert_eq!(radius.none_px, 0);
    assert_eq!(radius.xs_px, 2);
    assert_eq!(radius.sm_px, 4);
    assert_eq!(radius.md_px, 6);
    assert_eq!(radius.lg_px, 8);
    assert_eq!(radius.full_px, 9999);

    let motion = MotionScale::default();
    assert_eq!(motion.duration_ms(MotionToken::Instant), 0);
    assert_eq!(motion.duration_ms(MotionToken::Fast), 120);
    assert_eq!(motion.duration_ms(MotionToken::Normal), 200);
    assert_eq!(motion.duration_ms(MotionToken::Slow), 320);

    let custom_spacing = Spacing {
        xs_px: 6,
        ..Spacing::DEFAULT
    };
    let custom_radius = Radius {
        lg_px: 12,
        ..Radius::DEFAULT
    };
    let custom_motion = MotionScale {
        fast_ms: 90,
        ..MotionScale::DEFAULT
    };
    let custom = Theme::dark()
        .with_tone(Tone::Running, Rgb(100, 210, 240))
        .with_fill(Fill::Tint, Rgb(30, 22, 38))
        .with_spacing(custom_spacing)
        .with_radius(custom_radius)
        .with_motion(custom_motion);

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
    assert_eq!(custom.spacing.xs_px, 6);
    assert_eq!(custom.radius.lg_px, 12);
    assert_eq!(custom.motion.duration_ms(MotionToken::Fast), 90);
}

#[cfg(feature = "serde")]
mod serde_roundtrip {
    use core::fmt;

    use serde::de::{
        self, DeserializeSeed, Deserializer, EnumAccess, MapAccess, SeqAccess, VariantAccess,
        Visitor,
    };
    use serde::ser::{
        self, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant, SerializeTuple,
        SerializeTupleStruct, SerializeTupleVariant, Serializer,
    };
    use serde::{Deserialize, Serialize};

    use super::*;

    #[derive(Debug)]
    struct SerdeTestError(String);

    impl fmt::Display for SerdeTestError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&self.0)
        }
    }

    impl std::error::Error for SerdeTestError {}

    impl ser::Error for SerdeTestError {
        fn custom<T: fmt::Display>(msg: T) -> Self {
            Self(msg.to_string())
        }
    }

    impl de::Error for SerdeTestError {
        fn custom<T: fmt::Display>(msg: T) -> Self {
            Self(msg.to_string())
        }
    }

    struct JsonWriter {
        out: String,
    }

    impl JsonWriter {
        fn new() -> Self {
            Self { out: String::new() }
        }

        fn push_escaped_str(&mut self, value: &str) {
            self.out.push('"');
            for ch in value.chars() {
                match ch {
                    '"' => self.out.push_str("\\\""),
                    '\\' => self.out.push_str("\\\\"),
                    '\n' => self.out.push_str("\\n"),
                    '\r' => self.out.push_str("\\r"),
                    '\t' => self.out.push_str("\\t"),
                    c => self.out.push(c),
                }
            }
            self.out.push('"');
        }
    }

    struct SeqWriter<'a> {
        writer: &'a mut JsonWriter,
        first: bool,
        close: char,
    }

    impl<'a> SeqWriter<'a> {
        fn open(writer: &'a mut JsonWriter, open: char, close: char) -> Self {
            writer.out.push(open);
            Self {
                writer,
                first: true,
                close,
            }
        }

        fn next_sep(&mut self) {
            if !self.first {
                self.writer.out.push(',');
            }
            self.first = false;
        }
    }

    impl SerializeSeq for SeqWriter<'_> {
        type Ok = ();
        type Error = SerdeTestError;

        fn serialize_element<T: ?Sized + Serialize>(
            &mut self,
            value: &T,
        ) -> Result<(), Self::Error> {
            self.next_sep();
            value.serialize(&mut *self.writer)
        }

        fn end(self) -> Result<(), Self::Error> {
            self.writer.out.push(self.close);
            Ok(())
        }
    }

    impl SerializeTuple for SeqWriter<'_> {
        type Ok = ();
        type Error = SerdeTestError;

        fn serialize_element<T: ?Sized + Serialize>(
            &mut self,
            value: &T,
        ) -> Result<(), Self::Error> {
            self.next_sep();
            value.serialize(&mut *self.writer)
        }

        fn end(self) -> Result<(), Self::Error> {
            self.writer.out.push(self.close);
            Ok(())
        }
    }

    impl SerializeTupleStruct for SeqWriter<'_> {
        type Ok = ();
        type Error = SerdeTestError;

        fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
            self.next_sep();
            value.serialize(&mut *self.writer)
        }

        fn end(self) -> Result<(), Self::Error> {
            self.writer.out.push(self.close);
            Ok(())
        }
    }

    impl SerializeTupleVariant for SeqWriter<'_> {
        type Ok = ();
        type Error = SerdeTestError;

        fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
            self.next_sep();
            value.serialize(&mut *self.writer)
        }

        fn end(self) -> Result<(), Self::Error> {
            self.writer.out.push(self.close);
            self.writer.out.push('}');
            Ok(())
        }
    }

    impl SerializeMap for SeqWriter<'_> {
        type Ok = ();
        type Error = SerdeTestError;

        fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Self::Error> {
            self.next_sep();
            key.serialize(&mut *self.writer)
        }

        fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
            self.writer.out.push(':');
            value.serialize(&mut *self.writer)
        }

        fn end(self) -> Result<(), Self::Error> {
            self.writer.out.push(self.close);
            Ok(())
        }
    }

    impl SerializeStruct for SeqWriter<'_> {
        type Ok = ();
        type Error = SerdeTestError;

        fn serialize_field<T: ?Sized + Serialize>(
            &mut self,
            key: &'static str,
            value: &T,
        ) -> Result<(), Self::Error> {
            self.next_sep();
            self.writer.push_escaped_str(key);
            self.writer.out.push(':');
            value.serialize(&mut *self.writer)
        }

        fn end(self) -> Result<(), Self::Error> {
            self.writer.out.push(self.close);
            Ok(())
        }
    }

    struct StructVariantWriter<'a> {
        inner: SeqWriter<'a>,
    }

    impl SerializeStructVariant for StructVariantWriter<'_> {
        type Ok = ();
        type Error = SerdeTestError;

        fn serialize_field<T: ?Sized + Serialize>(
            &mut self,
            key: &'static str,
            value: &T,
        ) -> Result<(), Self::Error> {
            SerializeStruct::serialize_field(&mut self.inner, key, value)
        }

        fn end(self) -> Result<(), Self::Error> {
            self.inner.writer.out.push('}');
            self.inner.writer.out.push('}');
            Ok(())
        }
    }

    impl<'a> Serializer for &'a mut JsonWriter {
        type Ok = ();
        type Error = SerdeTestError;
        type SerializeSeq = SeqWriter<'a>;
        type SerializeTuple = SeqWriter<'a>;
        type SerializeTupleStruct = SeqWriter<'a>;
        type SerializeTupleVariant = SeqWriter<'a>;
        type SerializeMap = SeqWriter<'a>;
        type SerializeStruct = SeqWriter<'a>;
        type SerializeStructVariant = StructVariantWriter<'a>;

        fn serialize_bool(self, v: bool) -> Result<(), Self::Error> {
            self.out.push_str(if v { "true" } else { "false" });
            Ok(())
        }

        fn serialize_i8(self, v: i8) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_i16(self, v: i16) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_i32(self, v: i32) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_i64(self, v: i64) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_u8(self, v: u8) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_u16(self, v: u16) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_u32(self, v: u32) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_u64(self, v: u64) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_f32(self, v: f32) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_f64(self, v: f64) -> Result<(), Self::Error> {
            self.out.push_str(&v.to_string());
            Ok(())
        }

        fn serialize_char(self, v: char) -> Result<(), Self::Error> {
            let mut buf = [0u8; 4];
            self.push_escaped_str(v.encode_utf8(&mut buf));
            Ok(())
        }

        fn serialize_str(self, v: &str) -> Result<(), Self::Error> {
            self.push_escaped_str(v);
            Ok(())
        }

        fn serialize_bytes(self, _v: &[u8]) -> Result<(), Self::Error> {
            Err(SerdeTestError("bytes unsupported".into()))
        }

        fn serialize_none(self) -> Result<(), Self::Error> {
            self.out.push_str("null");
            Ok(())
        }

        fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), Self::Error> {
            value.serialize(self)
        }

        fn serialize_unit(self) -> Result<(), Self::Error> {
            self.out.push_str("null");
            Ok(())
        }

        fn serialize_unit_struct(self, _name: &'static str) -> Result<(), Self::Error> {
            self.serialize_unit()
        }

        fn serialize_unit_variant(
            self,
            _name: &'static str,
            _variant_index: u32,
            variant: &'static str,
        ) -> Result<(), Self::Error> {
            self.push_escaped_str(variant);
            Ok(())
        }

        fn serialize_newtype_struct<T: ?Sized + Serialize>(
            self,
            _name: &'static str,
            value: &T,
        ) -> Result<(), Self::Error> {
            value.serialize(self)
        }

        fn serialize_newtype_variant<T: ?Sized + Serialize>(
            self,
            _name: &'static str,
            _variant_index: u32,
            variant: &'static str,
            value: &T,
        ) -> Result<(), Self::Error> {
            self.out.push('{');
            self.push_escaped_str(variant);
            self.out.push(':');
            value.serialize(&mut *self)?;
            self.out.push('}');
            Ok(())
        }

        fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
            Ok(SeqWriter::open(self, '[', ']'))
        }

        fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, Self::Error> {
            Ok(SeqWriter::open(self, '[', ']'))
        }

        fn serialize_tuple_struct(
            self,
            _name: &'static str,
            _len: usize,
        ) -> Result<Self::SerializeTupleStruct, Self::Error> {
            Ok(SeqWriter::open(self, '[', ']'))
        }

        fn serialize_tuple_variant(
            self,
            _name: &'static str,
            _variant_index: u32,
            variant: &'static str,
            _len: usize,
        ) -> Result<Self::SerializeTupleVariant, Self::Error> {
            self.out.push('{');
            self.push_escaped_str(variant);
            self.out.push(':');
            Ok(SeqWriter::open(self, '[', ']'))
        }

        fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
            Ok(SeqWriter::open(self, '{', '}'))
        }

        fn serialize_struct(
            self,
            _name: &'static str,
            _len: usize,
        ) -> Result<Self::SerializeStruct, Self::Error> {
            Ok(SeqWriter::open(self, '{', '}'))
        }

        fn serialize_struct_variant(
            self,
            _name: &'static str,
            _variant_index: u32,
            variant: &'static str,
            _len: usize,
        ) -> Result<Self::SerializeStructVariant, Self::Error> {
            self.out.push('{');
            self.push_escaped_str(variant);
            self.out.push(':');
            Ok(StructVariantWriter {
                inner: SeqWriter::open(self, '{', '}'),
            })
        }
    }

    struct JsonReader<'de> {
        input: &'de str,
    }

    impl<'de> JsonReader<'de> {
        fn new(input: &'de str) -> Self {
            Self { input }
        }

        fn skip_ws(&mut self) {
            self.input = self.input.trim_start();
        }

        fn peek(&mut self) -> Result<char, SerdeTestError> {
            self.skip_ws();
            self.input
                .chars()
                .next()
                .ok_or_else(|| SerdeTestError("unexpected EOF".into()))
        }

        fn next_char(&mut self) -> Result<char, SerdeTestError> {
            let ch = self.peek()?;
            self.input = &self.input[ch.len_utf8()..];
            Ok(ch)
        }

        fn expect_char(&mut self, expected: char) -> Result<(), SerdeTestError> {
            let ch = self.next_char()?;
            if ch == expected {
                Ok(())
            } else {
                Err(SerdeTestError(format!("expected '{expected}', got '{ch}'")))
            }
        }

        fn parse_string(&mut self) -> Result<String, SerdeTestError> {
            self.expect_char('"')?;
            let mut out = String::new();
            while let Some(ch) = self.input.chars().next() {
                self.input = &self.input[ch.len_utf8()..];
                match ch {
                    '"' => return Ok(out),
                    '\\' => {
                        let esc = self
                            .input
                            .chars()
                            .next()
                            .ok_or_else(|| SerdeTestError("unterminated escape".into()))?;
                        self.input = &self.input[esc.len_utf8()..];
                        match esc {
                            '"' => out.push('"'),
                            '\\' => out.push('\\'),
                            'n' => out.push('\n'),
                            'r' => out.push('\r'),
                            't' => out.push('\t'),
                            other => out.push(other),
                        }
                    }
                    other => out.push(other),
                }
            }
            Err(SerdeTestError("unterminated string".into()))
        }

        fn parse_u64(&mut self) -> Result<u64, SerdeTestError> {
            self.skip_ws();
            let end = self
                .input
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(self.input.len());
            if end == 0 {
                return Err(SerdeTestError("expected integer".into()));
            }
            let (digits, rest) = self.input.split_at(end);
            self.input = rest;
            digits
                .parse::<u64>()
                .map_err(|e| SerdeTestError(e.to_string()))
        }
    }

    struct CommaReader<'a, 'de> {
        de: &'a mut JsonReader<'de>,
        first: bool,
    }

    impl<'de> SeqAccess<'de> for CommaReader<'_, 'de> {
        type Error = SerdeTestError;

        fn next_element_seed<T: DeserializeSeed<'de>>(
            &mut self,
            seed: T,
        ) -> Result<Option<T::Value>, Self::Error> {
            if self.de.peek()? == ']' {
                return Ok(None);
            }
            if !self.first {
                self.de.expect_char(',')?;
            }
            self.first = false;
            seed.deserialize(&mut *self.de).map(Some)
        }
    }

    impl<'de> MapAccess<'de> for CommaReader<'_, 'de> {
        type Error = SerdeTestError;

        fn next_key_seed<K: DeserializeSeed<'de>>(
            &mut self,
            seed: K,
        ) -> Result<Option<K::Value>, Self::Error> {
            if self.de.peek()? == '}' {
                return Ok(None);
            }
            if !self.first {
                self.de.expect_char(',')?;
            }
            self.first = false;
            seed.deserialize(&mut *self.de).map(Some)
        }

        fn next_value_seed<V: DeserializeSeed<'de>>(
            &mut self,
            seed: V,
        ) -> Result<V::Value, Self::Error> {
            self.de.expect_char(':')?;
            seed.deserialize(&mut *self.de)
        }
    }

    impl<'de> EnumAccess<'de> for &mut JsonReader<'de> {
        type Error = SerdeTestError;
        type Variant = Self;

        fn variant_seed<V: DeserializeSeed<'de>>(
            self,
            seed: V,
        ) -> Result<(V::Value, Self::Variant), Self::Error> {
            let val = seed.deserialize(&mut *self)?;
            Ok((val, self))
        }
    }

    impl<'de> VariantAccess<'de> for &mut JsonReader<'de> {
        type Error = SerdeTestError;

        fn unit_variant(self) -> Result<(), Self::Error> {
            Ok(())
        }

        fn newtype_variant_seed<T: DeserializeSeed<'de>>(
            self,
            seed: T,
        ) -> Result<T::Value, Self::Error> {
            self.expect_char(':')?;
            let val = seed.deserialize(&mut *self)?;
            self.expect_char('}')?;
            Ok(val)
        }

        fn tuple_variant<V: Visitor<'de>>(
            self,
            _len: usize,
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            self.expect_char(':')?;
            let val = self.deserialize_seq(visitor)?;
            self.expect_char('}')?;
            Ok(val)
        }

        fn struct_variant<V: Visitor<'de>>(
            self,
            _fields: &'static [&'static str],
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            self.expect_char(':')?;
            let val = self.deserialize_map(visitor)?;
            self.expect_char('}')?;
            Ok(val)
        }
    }

    impl<'de> Deserializer<'de> for &mut JsonReader<'de> {
        type Error = SerdeTestError;

        fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("deserialize_any unsupported".into()))
        }

        fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            self.skip_ws();
            if let Some(rest) = self.input.strip_prefix("true") {
                self.input = rest;
                visitor.visit_bool(true)
            } else if let Some(rest) = self.input.strip_prefix("false") {
                self.input = rest;
                visitor.visit_bool(false)
            } else {
                Err(SerdeTestError("expected bool".into()))
            }
        }

        fn deserialize_i8<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("i8 unsupported".into()))
        }
        fn deserialize_i16<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("i16 unsupported".into()))
        }
        fn deserialize_i32<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("i32 unsupported".into()))
        }
        fn deserialize_i64<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("i64 unsupported".into()))
        }

        fn deserialize_u8<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            let v = self.parse_u64()?;
            let v = u8::try_from(v).map_err(|e| SerdeTestError(e.to_string()))?;
            visitor.visit_u8(v)
        }

        fn deserialize_u16<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            let v = self.parse_u64()?;
            let v = u16::try_from(v).map_err(|e| SerdeTestError(e.to_string()))?;
            visitor.visit_u16(v)
        }

        fn deserialize_u32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            let v = self.parse_u64()?;
            let v = u32::try_from(v).map_err(|e| SerdeTestError(e.to_string()))?;
            visitor.visit_u32(v)
        }

        fn deserialize_u64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            let v = self.parse_u64()?;
            visitor.visit_u64(v)
        }

        fn deserialize_f32<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("f32 unsupported".into()))
        }
        fn deserialize_f64<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("f64 unsupported".into()))
        }
        fn deserialize_char<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("char unsupported".into()))
        }

        fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            let s = self.parse_string()?;
            visitor.visit_string(s)
        }

        fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            let s = self.parse_string()?;
            visitor.visit_string(s)
        }

        fn deserialize_bytes<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("bytes unsupported".into()))
        }
        fn deserialize_byte_buf<V: Visitor<'de>>(
            self,
            _visitor: V,
        ) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("byte_buf unsupported".into()))
        }

        fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            self.skip_ws();
            if let Some(rest) = self.input.strip_prefix("null") {
                self.input = rest;
                visitor.visit_none()
            } else {
                visitor.visit_some(self)
            }
        }

        fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            self.skip_ws();
            if let Some(rest) = self.input.strip_prefix("null") {
                self.input = rest;
                visitor.visit_unit()
            } else {
                Err(SerdeTestError("expected null".into()))
            }
        }

        fn deserialize_unit_struct<V: Visitor<'de>>(
            self,
            _name: &'static str,
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            self.deserialize_unit(visitor)
        }

        fn deserialize_newtype_struct<V: Visitor<'de>>(
            self,
            _name: &'static str,
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            visitor.visit_newtype_struct(self)
        }

        fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            self.expect_char('[')?;
            let val = visitor.visit_seq(CommaReader {
                de: self,
                first: true,
            })?;
            self.expect_char(']')?;
            Ok(val)
        }

        fn deserialize_tuple<V: Visitor<'de>>(
            self,
            _len: usize,
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            self.deserialize_seq(visitor)
        }

        fn deserialize_tuple_struct<V: Visitor<'de>>(
            self,
            _name: &'static str,
            _len: usize,
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            self.deserialize_seq(visitor)
        }

        fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            self.expect_char('{')?;
            let val = visitor.visit_map(CommaReader {
                de: self,
                first: true,
            })?;
            self.expect_char('}')?;
            Ok(val)
        }

        fn deserialize_struct<V: Visitor<'de>>(
            self,
            _name: &'static str,
            _fields: &'static [&'static str],
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            self.deserialize_map(visitor)
        }

        fn deserialize_enum<V: Visitor<'de>>(
            self,
            _name: &'static str,
            _variants: &'static [&'static str],
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            if self.peek()? == '{' {
                self.expect_char('{')?;
                visitor.visit_enum(self)
            } else {
                visitor.visit_enum(self)
            }
        }

        fn deserialize_identifier<V: Visitor<'de>>(
            self,
            visitor: V,
        ) -> Result<V::Value, Self::Error> {
            self.deserialize_str(visitor)
        }

        fn deserialize_ignored_any<V: Visitor<'de>>(
            self,
            _visitor: V,
        ) -> Result<V::Value, Self::Error> {
            Err(SerdeTestError("ignored_any unsupported".into()))
        }
    }

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de> + PartialEq + fmt::Debug>(value: &T) {
        let mut writer = JsonWriter::new();
        value.serialize(&mut writer).expect("serialize");
        let mut reader = JsonReader::new(&writer.out);
        let decoded = T::deserialize(&mut reader).expect("deserialize");
        assert!(
            reader.input.trim().is_empty(),
            "trailing input: {}",
            reader.input
        );
        assert_eq!(&decoded, value);
    }

    #[test]
    fn all_token_types_roundtrip_via_serde() {
        roundtrip(&Theme::dark());
        roundtrip(&Theme::light());
        roundtrip(&Rgb(21, 19, 26));
        roundtrip(&Ansi::Magenta);
        roundtrip(&Color::Ansi(Ansi::Cyan));
        roundtrip(&Color::Rgb(143, 206, 155));
        roundtrip(&Ground::Light);
        roundtrip(&Layer::Ansi16);
        roundtrip(&Layer::Truecolor(Ground::Dark));
        roundtrip(&style(
            Layer::Truecolor(Ground::Dark),
            Tone::Done,
            Some(Fill::Pill),
            None,
        ));
        roundtrip(&style(Layer::Ansi16, Tone::Muted, None, None));
        roundtrip(&Tone::Code(Syntax::Attribute));
        roundtrip(&Tone::NeedsYou);
        roundtrip(&Fill::Selection);
        roundtrip(&MotionToken::Fast);
        roundtrip(&Spacing::DEFAULT);
        roundtrip(&Radius::DEFAULT);
        roundtrip(&MotionScale::DEFAULT);
    }
}
