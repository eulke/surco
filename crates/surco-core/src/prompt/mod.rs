//! Pure, IO-free prompt state machines and interaction contracts.
//!
//! Prompts live apart from any terminal or TUI loop: a surface maps its
//! own input events to [`Stroke`]s, feeds them into an [`Answerable`],
//! and interprets the resulting [`Press`] (`Stay`, `Moved`, `Answer`,
//! `Decline`, `Interrupt`).

mod answerable;
mod press;
mod stroke;
mod typed_line;

pub use answerable::{Answerable, Laid};
pub use press::Press;
pub use stroke::Stroke;
pub use typed_line::{Edit, Typed, TypedLine};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Block, Prompt};
    use crate::line::Line;
    use crate::look::Look;

    struct EchoPrompt {
        line: TypedLine,
        laid: Laid,
    }

    impl EchoPrompt {
        fn new() -> Self {
            Self {
                line: TypedLine::default(),
                laid: Laid::default(),
            }
        }
    }

    impl Prompt for EchoPrompt {
        fn kind(&self) -> &'static str {
            "typed-answer"
        }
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

        fn laid(&mut self, laid: Laid) {
            self.laid = laid;
        }
    }

    #[test]
    fn stroke_types_only_for_text_inserts_and_pasted_breaks() {
        assert!(Stroke::Insert('a').types());
        assert!(Stroke::PastedBreak.types());
        for non_typing in [
            Stroke::Enter,
            Stroke::Backspace,
            Stroke::Delete,
            Stroke::Left,
            Stroke::Right,
            Stroke::Home,
            Stroke::End,
            Stroke::PageUp,
            Stroke::PageDown,
            Stroke::Decline,
            Stroke::Interrupt,
            Stroke::Up,
            Stroke::Down,
            Stroke::Tab,
            Stroke::BackTab,
            Stroke::Ignored,
        ] {
            assert!(!non_typing.types(), "{non_typing:?} should not type");
        }
    }

    #[test]
    fn laid_scrolls_only_when_most_is_nonzero() {
        assert!(!Laid::default().scrolls());
        assert!(
            !Laid {
                top: 0,
                page: 10,
                most: 0,
            }
            .scrolls()
        );
        assert!(
            Laid {
                top: 2,
                page: 10,
                most: 5,
            }
            .scrolls()
        );
    }

    #[test]
    fn answerable_and_prompt_contracts_work_without_io() {
        let mut prompt = EchoPrompt::new();
        assert_eq!(prompt.kind(), "typed-answer");
        assert!(prompt.is_interactive());
        assert!(prompt.typing());

        assert_eq!(prompt.press(Stroke::Insert('h')), Press::Stay);
        assert_eq!(prompt.press(Stroke::Insert('i')), Press::Stay);
        assert_eq!(
            prompt.block(&Look::plain()),
            Block::Lines(vec![Line::new().plain("hi")])
        );

        let laid = Laid {
            top: 1,
            page: 5,
            most: 3,
        };
        prompt.laid(laid);
        assert_eq!(prompt.laid, laid);

        let Press::Answer(typed) = prompt.press(Stroke::Enter) else {
            panic!("expected answer on enter");
        };
        assert_eq!(typed.value, "hi");
        assert_eq!(typed.line, "hi");
        assert!(!typed.folded);

        assert_eq!(prompt.press(Stroke::Decline), Press::Decline);
        assert_eq!(prompt.press(Stroke::Interrupt), Press::Interrupt);
        assert_ne!(Press::<String>::Moved, Press::<String>::Stay);
    }
}
