//! Pure semantic document, glyph, line, layout, and formatting primitives for Surco.
//!
//! `surco-core` is the pure presentation core of the `surco` design system:
//! it carries zero IO, platform, ANSI escape, HTML, or TUI dependencies,
//! building strictly on [`surco_tokens`].

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub use surco_tokens;
pub use surco_tokens::{Ansi, Color, Fill, Ground, Layer, Page, Rgb, Style, Syntax, Theme, Tone};

pub mod bars;
pub mod code;
pub mod components;
pub mod diagram;
pub mod doc;
pub mod element;
pub mod figures;
pub mod glyphs;
pub mod line;
pub mod look;
pub mod motion;
pub mod paths;
pub mod prompt;
pub mod prose;
pub mod text;
pub mod width;

pub use code::{Against, Language, Marks, Part};
pub use components::{
    Code, Count, Desk, Horizon, Laid, Measure, Overlay, Region, Screen, ScreenLaid, Side, SideAt,
    Sight, StatusMark, Tally, Wordmark,
};
pub use diagram::Diagram;
pub use doc::{Block, Depth, Doc, Prompt, Surface};
pub use element::{
    Align, BarKind, Component, Element, PanelBorder, PanelStyle, RenderContext, SplitRatio,
    TreeNode, badge, bar, divider, grid, hstack, panel, panel_stack, pill, spacer, spacer_flex,
    sparkline, split, tree, vdivider, vstack,
};
pub use glyphs::{GlyphEnv, Glyphs, InAscii, Mark, Plow, Shape, Stroke as GlyphStroke, in_ascii};
pub use line::{Hidden, Line, Span, tone_of};
pub use look::{Look, Paint, Width};
pub use motion::Motion;
pub use prompt::{Answerable, Edit, Press, Stroke, Typed, TypedLine};

#[cfg(test)]
mod tests {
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
    use crate::figures::{Bytes, Ratio, Tokens};
    use crate::surco_tokens::{Theme, assert_wcag_floors};

    #[test]
    fn reexported_tokens_satisfy_wcag_floors() {
        assert!(assert_wcag_floors(&Theme::dark()).is_ok());
        assert!(assert_wcag_floors(&Theme::light()).is_ok());
    }

    #[test]
    fn crate_root_exports_prompt_stroke_and_glyph_stroke() {
        struct EchoPrompt {
            line: TypedLine,
        }

        impl Answerable for EchoPrompt {
            type Answer = Typed;

            fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
                match self.line.apply(stroke) {
                    Edit::Editing => Press::Stay,
                    Edit::Answered(answer) => Press::Answer(answer),
                    Edit::Declined => Press::Decline,
                    Edit::Interrupted => Press::Interrupt,
                }
            }

            fn typing(&self) -> bool {
                true
            }

            fn block(&self, _look: &Look) -> Block {
                Block::Lines(vec![Line::new().plain(self.line.drawn())])
            }
        }

        let mut prompt = EchoPrompt {
            line: TypedLine::default(),
        };
        assert!(prompt.typing());
        assert_eq!(prompt.press(Stroke::Insert('o')), Press::Stay);
        assert_eq!(prompt.press(Stroke::Insert('k')), Press::Stay);
        assert_eq!(
            prompt.block(&Look::plain()),
            Block::Lines(vec![Line::new().plain("ok")])
        );
        let Press::Answer(answer) = prompt.press(Stroke::Enter) else {
            panic!("expected answer on Enter");
        };
        assert_eq!(answer.value, "ok");

        assert_eq!(
            std::any::TypeId::of::<Stroke>(),
            std::any::TypeId::of::<prompt::Stroke>()
        );
        assert_eq!(
            std::any::TypeId::of::<GlyphStroke>(),
            std::any::TypeId::of::<glyphs::Stroke>()
        );
        assert!(GlyphStroke::Arrow.points());
        assert!(!GlyphStroke::Open.points());
    }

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

        fn parse_f64(&mut self) -> Result<f64, SerdeTestError> {
            self.skip_ws();
            let end = self
                .input
                .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')))
                .unwrap_or(self.input.len());
            if end == 0 {
                return Err(SerdeTestError("expected float".into()));
            }
            let (num, rest) = self.input.split_at(end);
            self.input = rest;
            num.parse::<f64>()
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

        fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            let v = self.parse_f64()?;
            visitor.visit_f64(v)
        }

        fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            let s = self.parse_string()?;
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) => visitor.visit_char(ch),
                _ => Err(SerdeTestError("expected single char".into())),
            }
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
    fn all_core_types_roundtrip_via_serde() {
        roundtrip(&Depth::Glance);
        roundtrip(&Depth::Full);
        roundtrip(&Depth::Dig);
        roundtrip(&Glyphs::Unicode);
        roundtrip(&Glyphs::Ascii);
        roundtrip(&Mark::NeedsYou);
        roundtrip(&Plow::Ahead);
        roundtrip(&Shape::Round);
        roundtrip(&GlyphStroke::Dotted);
        roundtrip(&Hidden::Above);
        roundtrip(&Motion::Moves);
        roundtrip(&Motion::Still);
        roundtrip(&Paint::Plain);
        roundtrip(&Paint::LINKED);
        roundtrip(&Paint::Color {
            layer: Layer::Truecolor(Ground::Light),
            links: false,
        });
        roundtrip(&Width::exact(72).lending(1).in_a_pane(100));
        roundtrip(&Look::plain());
        roundtrip(&GlyphEnv {
            explicit: Some("unicode".into()),
            locale: Some("en_US.UTF-8".into()),
            term: Some("xterm-256color".into()),
        });
        roundtrip(&Tokens(20_213));
        roundtrip(&Bytes(9_400_000));
        roundtrip(&Ratio(1.5));

        let doc = Doc::new()
            .with(Block::Heading("Title".into()))
            .with(Block::Markdown("**Ready**".into()))
            .with(Block::Lines(vec![
                Line::new()
                    .filled(Fill::Tint)
                    .push(Tone::Done, "ok")
                    .path("lib.rs", std::path::Path::new("/repo/src/lib.rs")),
            ]))
            .with(Block::Rows(vec![
                Line::pointed(true, Glyphs::Unicode).plain("item"),
            ]));
        roundtrip(&doc);

        roundtrip(&Language::Rust);
        roundtrip(&Language::Css);
        roundtrip(&Language::Html);
        roundtrip(&Against::New);
        roundtrip(&Against::Unchanged);
        roundtrip(&Against::Modified(None));
        roundtrip(&Against::Uncompared);
        roundtrip(&Against::Modified(Some(Marks {
            lines: vec![vec![
                Part::Kept("let x = ".into()),
                Part::Added("2".into()),
                Part::Removed("1".into()),
            ]],
        })));

        let chart = diagram::Flowchart::new(diagram::Direction::Right)
            .with_node(diagram::Node::new("a", "Start").with_shape(Shape::Round))
            .with_node(diagram::Node::new("b", "Check").with_shape(Shape::Decision))
            .with_node(diagram::Node::new("g", "Group"))
            .with_group(diagram::Group::new(2, vec![1]))
            .with_link(
                diagram::Link::new(0, 1)
                    .with_stroke(GlyphStroke::Dotted)
                    .with_label("type-only edge"),
            );
        roundtrip(&chart);
        roundtrip(&Diagram::from_flowchart(chart));

        roundtrip(&Stroke::Insert('a'));
        roundtrip(&Stroke::PastedBreak);
        roundtrip(&Press::<String>::Stay);
        roundtrip(&Press::<String>::Moved);
        roundtrip(&Press::<String>::Answer("ok".into()));
        roundtrip(&Press::<String>::Decline);
        roundtrip(&Press::<String>::Interrupt);
        let typed_line = TypedLine::holding("one\ntwo");
        roundtrip(&typed_line);
        roundtrip(&Edit::Editing);
        roundtrip(&Edit::Answered(typed_line.answer()));
        roundtrip(&prompt::Laid {
            top: 1,
            page: 10,
            most: 5,
        });
        assert_eq!(
            std::any::TypeId::of::<components::Laid>(),
            std::any::TypeId::of::<prompt::Laid>()
        );

        use components::*;
        use std::path::PathBuf;

        let status_done = StatusMark::new(Mark::Done, "done");
        let status_needs = StatusMark::new(Mark::NeedsYou, "needs you")
            .with_plural("need you")
            .with_urgency(13);
        let status_ahead = StatusMark::new(Mark::Absent, "pending");
        roundtrip(&status_done);
        roundtrip(&status_needs);
        let count = Count::new(status_needs.clone(), 3);
        roundtrip(&count);
        roundtrip(&Tally::Uncounted);
        let tally = Tally::counted([count]).with_count(status_done.clone(), 2);
        roundtrip(&tally);

        roundtrip(&Sight::from_line(4));
        roundtrip(&Sight::following_pointer());

        let headline = Headline::new(Mark::Caution, "acme/web", "needs review")
            .fact("184 files")
            .fact_toned(Tone::Failed, "2 errors")
            .edge_said_elsewhere("MAIN");
        roundtrip(&headline);

        let gist = Gist::new("Check summary").on_one_row();
        roundtrip(&gist);

        let seg_steps = SegmentBar::new([status_done.clone(), status_ahead.clone()]).label("steps");
        let seg_ratio = SegmentBar::ratio(0.924).label("92.4% resolved");
        roundtrip(&seg_steps);
        roundtrip(&seg_ratio);

        roundtrip(&Reads::Words);
        roundtrip(&Reads::Literal);
        roundtrip(&Reads::Command);
        let fields = Fields::new()
            .push_if("tokens", "20.2k")
            .push_literal("path", "src/lib.rs")
            .push_command("run", "cargo test")
            .push_marked("state", Mark::Done, "clean");
        roundtrip(&fields);

        let labelled = Labelled::new()
            .row(Line::new().plain("limit"), Some("100"))
            .row(Line::new().plain("note"), None::<&str>);
        roundtrip(&labelled);

        roundtrip(&Holds::State);
        roundtrip(&Holds::Prose);
        let table = Table::new(vec![
            Column::new("state", Holds::State).with_min_width(9),
            Column::new("id", Holds::Id),
        ])
        .row(Row::marked(
            Mark::Done,
            vec![
                Cell::toned(Tone::Done, "done"),
                Cell::around("pre-", "id123", "-post"),
            ],
        ));
        roundtrip(&table);

        let evidence = Evidence::new(vec!["err line 1".into(), "err line 2".into()])
            .kept(1)
            .whole(Whole::File {
                shown: "out.log".into(),
                path: PathBuf::from("/repo/out.log"),
            });
        roundtrip(&evidence);
        roundtrip(&Whole::Command("cargo test".into()));

        let said = Said::new(vec!["line 1".into(), "line 2".into()]);
        let paths = Paths::new(
            "Changed",
            vec![
                PathNote::new(PathBuf::from("src/a.rs")),
                PathNote::new(PathBuf::from("src/b.rs")).with_reason("updated"),
            ],
        );
        roundtrip(&said);
        roundtrip(&paths);

        let diffstat = Diffstat::new()
            .file(FileRow::new("src/auth.rs", 12, 4).with_note("removed LegacyClaims"))
            .more(MoreFiles::new(3, 40, 10));
        roundtrip(&diffstat);

        let title = Title::named(Line::new().plain("Report")).fact("10 checks");
        roundtrip(&title);
        roundtrip(&Lead::Mark(Mark::Done));
        roundtrip(&Lead::Ordinal(1));
        roundtrip(&Lead::Pointer { on: true });

        let prose = Prose::new("All checks completed.");
        let note = Note::new("Cached run.");
        let marked = Marked::new(Mark::Caution, ["risk one".into()]).item("risk two");
        let section = Section::new(Line::new().plain("Details"))
            .lead(Lead::Ordinal(1))
            .with(prose.clone())
            .with(note.clone());
        let fold = Fold::new(section.clone());
        roundtrip(&prose);
        roundtrip(&note);
        roundtrip(&marked);
        roundtrip(&section);
        roundtrip(&fold);

        let findings = FindingList::new(vec![
            FindingRow::new(Mark::Caution, "major", "unused import").noted("safe"),
            FindingRow::new(Mark::Failed, "error", "cycle")
                .badged(Mark::Done, "fixed")
                .answered("resolved"),
        ])
        .pointing_at(0)
        .more("5 more");
        roundtrip(&findings);

        roundtrip(&Severity::Error);
        roundtrip(&Severity::Warning);
        let place_min = Place::new("src/lib.rs", 1, 1);
        let place_full = Place::new("src/tax.ts", 14, 9)
            .with_source("import { x } from './y';", 6)
            .with_note("cycle root")
            .washed();
        roundtrip(&place_min);
        roundtrip(&place_full);

        let fix_min = Fix::said("remove unused import");
        let fix_full = Fix::said("run formatter").with_paste(["cargo fmt".into()]);
        roundtrip(&fix_min);
        roundtrip(&fix_full);

        let problem_min = Problem::warning("unused variable");
        let problem_full = Problem::tagged(Severity::Error, "cycle", "import cycle")
            .at(place_full)
            .so("blocks tree shaking")
            .fix(fix_full.clone())
            .help_item("run trace");
        roundtrip(&problem_min);
        roundtrip(&problem_full);

        roundtrip(&Refusal::new("cannot open"));
        roundtrip(&Refusal::new("cannot open").detail("permission denied"));

        let concern = Concern::new("no lockfile", "builds drift", fix_full.clone());
        roundtrip(&concern);

        for found in [
            Found::Holds,
            Found::Caution,
            Found::Problem,
            Found::NotApplicable,
        ] {
            roundtrip(&found);
        }
        let check_min = Check::new(Found::Holds, "fmt", "clean");
        let check_full = Check::new(Found::Problem, "tests", "1 failed")
            .so("blocks merge")
            .fix(fix_full)
            .brief("unit")
            .details(vec!["auth::expired".into()]);
        roundtrip(&check_min);
        roundtrip(&check_full);

        let checklist = {
            let mut checklist = Checklist::aligned(vec!["fmt".into(), "tests".into()])
                .folded("healthy")
                .pointing_at("tests")
                .close_under_its_fold()
                .on_their_rows();
            checklist.push_check(check_min);
            checklist.push_check(check_full);
            checklist
        };
        roundtrip(&checklist);

        // M1.4.2 components (minimal & populated)
        roundtrip(&Keys::UpDown);
        roundtrip(&Keys::LeftRight);
        roundtrip(&Keys::Typed("enter".into()));
        roundtrip(&Keys::Typing);
        let legend_empty = Legend::new();
        let legend_full = Legend::new()
            .arrows("choose")
            .left_right("mode")
            .key("enter", "confirm")
            .typing("to filter");
        roundtrip(&legend_empty);
        roundtrip(&legend_full);

        let opt_min = DecisionOption::new("apply");
        let opt_full = DecisionOption::new("skip")
            .label("leave untouched")
            .tradeoff("keeps export")
            .asks("reason");
        roundtrip(&opt_min);
        roundtrip(&opt_full);
        let mut cmds = std::collections::BTreeMap::new();
        cmds.insert("apply".into(), "kndo fix --only unused".into());
        let decision_here = Decision::here(cmds)
            .option(opt_min)
            .option(opt_full)
            .otherwise("kndo baseline", "snapshot findings");
        let decision_forge = Decision::on_the_forge("GitHub", "review on PR #12");
        roundtrip(&decision_here);
        roundtrip(&decision_forge);

        let badge = CardBadge::verified("tree-sitter-typescript: 0 errors");
        roundtrip(&badge);
        let typed_empty = TypedRow::new("> ");
        let typed_filled = TypedRow::new("> ").before("src/").after("lib.rs");
        roundtrip(&typed_empty);
        roundtrip(&typed_filled);
        let choices = Choices::new([
            ChoiceRow::new("apply")
                .said("write edit")
                .cost("safe")
                .key("y"),
            ChoiceRow::new("skip"),
        ])
        .at(0);
        roundtrip(&choices);

        let card_choosing = Card::decide("Remove unused export?")
            .edge("fix 1 of 4")
            .about_line("src/orders/calc.ts:19")
            .with_block(problem_min.clone())
            .badge(badge)
            .choice("apply", "write edit")
            .then("next fix")
            .legend(legend_full.clone());
        let card_saying = Card::new(
            "Provide reason?",
            CardBody::Saying {
                choices: choices.clone(),
                asks: "reason".into(),
                typed: typed_filled.clone(),
                refused: Some("cannot be empty".into()),
            },
        );
        let card_round = Card::new(
            "Setup",
            CardBody::Round(vec![
                RoundRow::answered("Name", "acme"),
                RoundRow::typing("Branch", typed_filled.clone()).note("optional"),
                RoundRow::picking("Target", Some(choices.clone()))
                    .with_status(status_needs.clone()),
                RoundRow::ahead("Confirm"),
            ]),
        );
        roundtrip(&card_choosing);
        roundtrip(&card_saying);
        roundtrip(&card_round);

        let typed_answer_min = TypedAnswer::new(Line::new().plain("Name"), typed_empty.clone());
        let typed_answer_full = TypedAnswer::new(Line::new().plain("Path"), typed_filled.clone())
            .placeholder("src/lib.rs")
            .hint("Press enter");
        roundtrip(&typed_answer_min);
        roundtrip(&typed_answer_full);

        let choice_list_empty = ChoiceList::empty();
        let choice_list_full = ChoiceList::new(choices.clone())
            .filter("app")
            .legend(legend_full.clone());
        roundtrip(&choice_list_empty);
        roundtrip(&choice_list_full);

        let word_choice_empty = WordChoice::default();
        let word_choice_full = WordChoice::new(["text".into(), "json".into()])
            .chosen(1)
            .focused(true);
        roundtrip(&word_choice_empty);
        roundtrip(&word_choice_full);

        let form_empty = Form::new();
        let form_full = Form::new()
            .asked(Line::new().plain("Configure"))
            .hint("Choose mode")
            .row(
                FormRow::new(FormValue::Typed {
                    typed: typed_filled.clone(),
                    placeholder: Some("src/main.rs".into()),
                })
                .description("entry file")
                .refusal("missing"),
            )
            .row(
                FormRow::new(FormValue::Listed(choices.clone())).label(Line::new().plain("action")),
            )
            .row(
                FormRow::new(FormValue::Words(word_choice_full.clone()))
                    .label(Line::new().plain("format")),
            )
            .focus(0)
            .foot(
                FormFoot::new(Line::new().plain("steps"))
                    .stroke(FormStep::new("check", status_done.clone()))
                    .said(Line::new().plain("ready")),
            );
        roundtrip(&form_empty);
        roundtrip(&form_full);

        let survey_empty = Survey::new(Line::new().plain("enter save"));
        let survey_full = Survey::new(Line::new().plain("enter save"))
            .said(Line::new().plain("Detected presets"))
            .list(
                SurveyList::new("presets")
                    .row(
                        SurveyRow::new(Mark::Done, "nextjs", SurveyValue::Found("app/".into()))
                            .pointed(true),
                    )
                    .row(SurveyRow::new(
                        Mark::Absent,
                        "format",
                        SurveyValue::Chosen(word_choice_full.clone()),
                    ))
                    .row(
                        SurveyRow::new(
                            Mark::Caution,
                            "cache",
                            SurveyValue::Composed(Line::new().plain("custom")),
                        )
                        .typed(
                            TypedInPlace::new("dir", typed_filled.clone(), 20)
                                .hint("relative path")
                                .focused(true),
                        ),
                    ),
            );
        roundtrip(&survey_empty);
        roundtrip(&survey_full);

        let attention_cmd = Attention::command("fix 1 of 4", "kndo fix -i")
            .of("src/auth.ts")
            .with_status(status_needs.clone());
        let attention_key = Attention::key("apply?", "y", "apply");
        let attention_elsewhere = Attention::elsewhere("wait");
        let attention_unkeyed = Attention::unkeyed("typing");
        roundtrip(&attention_cmd);
        roundtrip(&attention_key);
        roundtrip(&attention_elsewhere);
        roundtrip(&attention_unkeyed);

        let noted = Noted::new(Mark::Done, "Applied 4 fixes.");
        roundtrip(&noted);

        let next_empty = Next::new();
        let next_full = Next::one("kndo fix --dry-run", "preview safe edits")
            .step("kndo check --dig", "inspect IDs");
        roundtrip(&next_empty);
        roundtrip(&next_full);

        roundtrip(&SameAtAShell::default());
        roundtrip(&SameAtAShell::new(["cargo test".into()]));

        let key_list_empty = KeyList::new();
        let key_list_full = KeyList::with_legend(legend_full.clone()).said("diagnose");
        roundtrip(&key_list_empty);
        roundtrip(&key_list_full);

        let diagram_chain = Diagram::chain(["invoice", "tax", "pricing"]).cyclic();
        roundtrip(&diagram_chain);

        let code_min = Code::whole("src/lib.rs", None, "pub fn ok() {}");
        let code_full = Code::whole(
            "src/calc.ts",
            Some("rounding helper".into()),
            "export function roundCents() {}\n",
        )
        .within(["calc"])
        .start_line(18)
        .against(Some("function roundCents() {}\n"))
        .cut(1, "src/calc.ts");
        roundtrip(&code_min);
        roundtrip(&code_full);

        let meter_empty = Meter::new("0 tokens");
        let meter_full = Meter::new("967k tokens")
            .bars([0.2, 0.8, 0.4])
            .timed("142 ms", "analysis")
            .waiting("12s", "waiting");
        roundtrip(&meter_empty);
        roundtrip(&meter_full);

        let feed_empty = Feed::new();
        let feed_full = Feed::new()
            .before(3)
            .row(FeedRow::of(Line::new().plain("parsed 184 files")))
            .row(FeedRow::about("auth.ts", Line::new().plain("1 warning")))
            .after(1);
        roundtrip(&feed_empty);
        roundtrip(&feed_full);

        // M1.4.3 layout, shell, and wordmark components
        let wordmark_min = Wordmark::new(["█▄▀", "█ █"], "kndo");
        let wordmark_full = Wordmark::centered(["█▄▀ █▄ █", "█ █ █ ▀█"], "kndo")
            .version("0.1.0")
            .tagline("deterministic code graph");
        roundtrip(&wordmark_min);
        roundtrip(&wordmark_full);

        let horizon_default = Horizon::default();
        let horizon_done = Horizon::done();
        roundtrip(&horizon_default);
        roundtrip(&horizon_done);

        roundtrip(&Measure::default());
        roundtrip(&Measure::of(72));
        roundtrip(&Measure::of(80).from_the_left().lowered());

        roundtrip(&SideAt::Left);
        roundtrip(&SideAt::Right);

        let screen_laid_min = ScreenLaid::default();
        let screen_laid_full = ScreenLaid {
            main: Laid {
                top: 1,
                page: 24,
                most: 12,
            },
            side: Some(Laid {
                top: 0,
                page: 24,
                most: 0,
            }),
            overlay: Some(Laid {
                top: 2,
                page: 10,
                most: 4,
            }),
        };
        roundtrip(&screen_laid_min);
        roundtrip(&screen_laid_full);

        let overlay_min = Overlay::new("help", Doc::new());
        let overlay_full = Overlay::new("Confirm", Doc::new().with(prose.clone()))
            .confirming()
            .in_sight(Sight::from_line(2))
            .legend(legend_full.clone());
        roundtrip(&overlay_min);
        roundtrip(&overlay_full);

        let region_min = Region::new(Doc::new());
        let region_full = Region::new(Doc::new().with(prose.clone()))
            .titled(["findings", "list"])
            .edge("184 files")
            .abridged(vec![vec![Block::Prose(Prose::new("short"))]])
            .in_sight(Sight::following_pointer())
            .measured(Measure::of(72))
            .listing_items();
        roundtrip(&region_min);
        roundtrip(&region_full);

        let side_left = Side::left(region_full.clone())
            .focused(true)
            .instead([Block::Heading("items".into())]);
        let side_right = Side::right(region_min.clone());
        roundtrip(&side_left);
        roundtrip(&side_right);

        let screen_min = Screen::new(region_min);
        let screen_empty_tally =
            Screen::new(Region::new(Doc::new())).with_tally(Tally::Counted(Vec::new()));
        let screen_full = Screen::new(region_full)
            .trail(["kndo", "src/auth.ts", "findings"])
            .tally(status_needs, 3)
            .tally(status_done, 1)
            .about(Doc::new().with(wordmark_full.clone()))
            .side(side_left)
            .meter(meter_full.clone())
            .attention(attention_cmd.clone())
            .noted(noted.clone())
            .legend(legend_full.clone())
            .anywhere(Legend::new().key("?", "help"))
            .typed(true)
            .overlay(overlay_full)
            .title("kndo explore");
        roundtrip(&screen_min);
        roundtrip(&screen_empty_tally);
        roundtrip(&screen_full);

        let rail_stop = RailRow::stop("1", "check", true);
        let rail_tally = RailRow::tally("warnings", 2, Some('w'));
        let rail_weighs = RailRow::weighs("red baseline");
        roundtrip(&rail_stop);
        roundtrip(&rail_tally);
        roundtrip(&rail_weighs);

        let rail_group_empty = RailGroup::default();
        let rail_group_full = RailGroup::new([rail_stop, rail_tally, rail_weighs]).title("steps");
        roundtrip(&rail_group_empty);
        roundtrip(&rail_group_full);

        let pane_min = Pane::new("main", Doc::new());
        let pane_full = Pane::new("proof", Doc::new().with(prose.clone()))
            .edge("step 1")
            .place("T001")
            .in_sight(Sight::from_line(1));
        roundtrip(&pane_min);
        roundtrip(&pane_full);

        let foot_options = FootRow::Options {
            named: vec!["apply".into(), "skip".into()],
            more: 1,
        };
        let foot_confirming = FootRow::Confirming(ChoiceRow::new("apply").said("write edit"));
        let foot_saying = FootRow::Saying {
            chosen: ChoiceRow::new("adjust").said("revise"),
            asks: "reason?".into(),
            typed: typed_filled,
            refused: Some("required".into()),
        };
        roundtrip(&foot_options);
        roundtrip(&foot_confirming);
        roundtrip(&foot_saying);

        let desk_foot_min = DeskFoot::new("Approve?", foot_options);
        let desk_foot_full = DeskFoot::new("Reason?", foot_saying).legend(legend_full.clone());
        roundtrip(&desk_foot_min);
        roundtrip(&desk_foot_full);

        let desk_min = Desk::new(pane_min, desk_foot_min);
        let desk_full = Desk::new(pane_full, desk_foot_full)
            .title(["workspace", "2 tasks"])
            .edge("needs you")
            .gist("Review fixes")
            .asked("target file")
            .rail_group(rail_group_full);
        roundtrip(&desk_min);
        roundtrip(&desk_full);

        let full_doc = Doc::new()
            .with(headline)
            .with(seg_ratio)
            .with(gist)
            .with(fields)
            .with(labelled)
            .with(table)
            .with(evidence)
            .with(said)
            .with(paths)
            .with(diffstat)
            .with(title)
            .with(Block::Heading("Sub".into()))
            .with_at(Depth::Full, section)
            .with_at(Depth::Dig, fold)
            .with(prose)
            .with(note)
            .with(Block::Markdown("**ok**".into()))
            .with(marked)
            .with(findings)
            .with(problem_full)
            .with(Refusal::new("nope"))
            .with(concern)
            .with(checklist)
            .with(Block::Lines(vec![Line::new().plain("line")]))
            .with(Block::Rows(vec![Line::new().plain("row")]))
            .with(decision_here)
            .with(card_choosing)
            .with(desk_full)
            .with(typed_answer_full)
            .with(choice_list_full)
            .with(word_choice_full)
            .with(form_full)
            .with(survey_full)
            .with(attention_cmd)
            .with(noted)
            .with(next_full)
            .with(SameAtAShell::new(["cargo test".into()]))
            .with(legend_full)
            .with(key_list_full)
            .with(diagram_chain)
            .with(code_full)
            .with(feed_full)
            .with(meter_full)
            .with(wordmark_full)
            .with(horizon_done)
            .with_element(
                panel(vstack([
                    element::text("nested").align(Align::Center).wrap(true),
                    hstack([
                        element::badge(Tone::Done, "pass").mark(Mark::Done),
                        spacer_flex(),
                        pill(Tone::NeedsYou, "review"),
                    ])
                    .gap(1),
                    divider().label("metrics").toned(Tone::Muted),
                    grid(
                        2,
                        [
                            bar(75.0, 100.0).label("75%").cells(12),
                            sparkline([1.0, 4.0, 2.0, 8.0]).label("trend").cells(8),
                        ],
                    )
                    .row_gap(1)
                    .col_gap(2),
                    split(
                        tree([TreeNode::new("root")
                            .badge(Tone::Caution, "(direct)")
                            .child(TreeNode::new("leaf"))]),
                        Element::bar_ratio(0.6).label("60%"),
                    )
                    .ratio(SplitRatio::percent(60))
                    .rule(true),
                    vdivider(),
                    spacer(1),
                    Element::Empty,
                ]))
                .title("Overview")
                .subtitle("M1.5")
                .style(PanelStyle::accent(Tone::NeedsYou)),
            );
        assert_eq!(full_doc.len(), 46);
        roundtrip(&full_doc);

        roundtrip(&Align::Center);
        roundtrip(&PanelBorder::AccentEdge);
        roundtrip(&PanelStyle::rounded());
        roundtrip(&SplitRatio::FixedLeft(24));
        roundtrip(&BarKind::Fine {
            value: 3.5,
            scale: 10.0,
            tone: Tone::Done,
        });
        roundtrip(&RenderContext::with_depth(Look::plain(), Depth::Full));
        roundtrip(&TreeNode::new("a").annotation(Line::new().push(Tone::Muted, "b")));
    }
}
