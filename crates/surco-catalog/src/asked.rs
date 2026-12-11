//! Asked family stories (static views of every prompt/control piece).

use surco_core::components::{
    Card, CardBadge, ChoiceList, ChoiceRow, Choices, Form, FormFoot, FormRow, FormStep, FormValue,
    Prose, Section, Select, SelectStyle, StatusMark, Survey, SurveyList, SurveyRow, SurveyValue,
    TextArea, Toggle, TypedAnswer, TypedRow, WordChoice,
};
use surco_core::{Doc, Line, Mark, Selection, Tone};

use crate::story::{Family, Story, StoryKind};

pub fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "asked/controls",
            title: "TextArea, Select, and Toggle",
            family: Family::Asked,
            source: "TextArea::new(...), Select::new(...), Toggle::new(...)",
            pieces: &["TextArea", "Select", "Toggle"],
            exempt_facts: &[],
            kind: StoryKind::Document(controls_doc),
        },
        Story {
            id: "asked/word-and-typed",
            title: "WordChoice and TypedAnswer",
            family: Family::Asked,
            source: "WordChoice::new(...), TypedAnswer::new(...)",
            pieces: &["WordChoice", "TypedAnswer"],
            exempt_facts: &[],
            kind: StoryKind::Document(word_typed_doc),
        },
        Story {
            id: "asked/choice-list-and-card",
            title: "ChoiceList and Card",
            family: Family::Asked,
            source: "ChoiceList::new(...), Card::decide(...)",
            pieces: &["ChoiceList", "Card"],
            exempt_facts: &["type", "filter"],
            kind: StoryKind::Document(list_card_doc),
        },
        Story {
            id: "asked/form-and-survey",
            title: "Form and Survey",
            family: Family::Asked,
            source: "Form::new(...), Survey::new(...)",
            pieces: &["Form", "Survey"],
            exempt_facts: &[],
            kind: StoryKind::Document(form_survey_doc),
        },
        Story {
            id: "asked/select-and-toggle",
            title: "Select styles and Toggle hints",
            family: Family::Asked,
            source: "Select::new(...).style(SelectStyle::Chips), Select::new(...).unselected().placeholder(...), Toggle::new(...)",
            pieces: &["Select", "Toggle"],
            exempt_facts: &[],
            kind: StoryKind::Document(select_toggle_doc),
        },
        Story {
            id: "asked/interactive-form",
            title: "Multi-control form with stable PartIds",
            family: Family::Asked,
            source: "Doc::with_named(...), Section::with_named(...), FormValue::{Select, Toggle}, TypedAnswer::focused",
            pieces: &["Form", "Select", "Toggle", "TypedAnswer", "Section"],
            exempt_facts: &[],
            kind: StoryKind::Document(interactive_form_doc),
        },
    ]
}

fn controls_doc() -> Doc {
    Doc::new()
        .with(
            TextArea::new("Commit notes")
                .value("Initial draft\nSecond line")
                .selection(Selection { anchor: 0, head: 7 })
                .focused(true),
        )
        .with(
            Select::new(
                "Target",
                vec![
                    ("dev", "Development"),
                    ("staging", "Staging"),
                    ("prod", "Production"),
                ],
            )
            .selected("staging"),
        )
        .with(Toggle::new("Enable verbose logs", true).hint("writes structured trace rows"))
}

fn word_typed_doc() -> Doc {
    Doc::new()
        .with(WordChoice::new(["yes".to_string(), "no".to_string()]).chosen(0))
        .with(
            TypedAnswer::new(
                Line::new().push(Tone::Strong, "Release tag"),
                TypedRow::new("> ").before("v0.2.0"),
            )
            .placeholder("v0.0.0")
            .hint("semantic version tag"),
        )
}

fn list_card_doc() -> Doc {
    let list = ChoiceList::new(
        Choices::new([
            ChoiceRow::new("fmt").said("Format workspace"),
            ChoiceRow::new("clippy").said("Lint all targets"),
            ChoiceRow::new("test").said("Run unit tests"),
        ])
        .at(0),
    );

    let card = Card::decide("Approve release candidate")
        .badge(CardBadge::new(Mark::NeedsYou, "review"))
        .with_context(Doc::new().with(Prose::new("All automated checks passed on 3 platforms.")))
        .unfolded(true)
        .choice_row(ChoiceRow::new("approve").said("merge to main").key("a"))
        .choice_row(ChoiceRow::new("hold").said("keep branch open").key("h"));

    Doc::new().with(list).with(card)
}

fn form_survey_doc() -> Doc {
    let form = Form::new()
        .asked(Line::new().push(Tone::Strong, "Release settings"))
        .hint("tab to move between fields")
        .row(
            FormRow::new(FormValue::Typed {
                typed: TypedRow::new("> ").before("0.2.0"),
                placeholder: Some("0.0.0".to_string()),
            })
            .label(Line::new().plain("version")),
        )
        .row(
            FormRow::new(FormValue::Words(
                WordChoice::new(["stable".to_string(), "beta".to_string()]).chosen(0),
            ))
            .label(Line::new().plain("channel")),
        )
        .focus(0)
        .foot(
            FormFoot::new(Line::new().push(Tone::Muted, "Steps"))
                .stroke(FormStep::new("version", StatusMark::new(Mark::Done, "ok"))),
        );

    let survey = Survey::new(Line::new().push(Tone::Muted, "enter confirm"))
        .said(Line::new().push(Tone::Strong, "Pre-flight review"))
        .list(
            SurveyList::new("Checks")
                .row(SurveyRow::new(
                    Mark::Done,
                    "changelog updated",
                    SurveyValue::Found("yes".to_string()),
                ))
                .row(
                    SurveyRow::new(
                        Mark::Running,
                        "tag verified",
                        SurveyValue::Chosen(
                            WordChoice::new(["yes".to_string(), "no".to_string()]).chosen(0),
                        ),
                    )
                    .pointed(true),
                ),
        );

    Doc::new().with(form).with(survey)
}

fn select_toggle_doc() -> Doc {
    Doc::new()
        .with_named(
            "channel",
            Select::new(
                "Channel",
                [
                    ("stable", "Stable"),
                    ("beta", "Beta"),
                    ("nightly", "Nightly"),
                ],
            )
            .style(SelectStyle::Chips)
            .selected("beta")
            .hint("Choose the release cadence")
            .part("picker"),
        )
        .with_named(
            "region",
            Select::new(
                "Region",
                [
                    ("us-east", "US East"),
                    ("eu-west", "EU West"),
                    ("ap-south", "AP South"),
                ],
            )
            .style(SelectStyle::Dropdown)
            .unselected()
            .placeholder("Choose a deployment region")
            .hint("Required before publishing"),
        )
        .with_named(
            "dry-run",
            Toggle::new("Dry run", true)
                .hint("preview changes without modifying remote state")
                .part("switch"),
        )
        .with_named(
            "verbose",
            Toggle::new("Verbose diagnostics", false).hint("include full timing trace"),
        )
}

fn interactive_form_doc() -> Doc {
    let section = Section::new(Line::new().push(Tone::Strong, "Release configuration"))
        .with_named(
            "tag",
            TypedAnswer::new(
                Line::new().push(Tone::Strong, "Release tag"),
                TypedRow::new("> ").before("v0.3.0"),
            )
            .placeholder("v0.0.0")
            .hint("semantic version tag")
            .focused(false)
            .part("input"),
        )
        .with_named(
            "summary",
            TypedAnswer::new(
                Line::new().push(Tone::Strong, "Release summary"),
                TypedRow::new("> "),
            )
            .placeholder("short summary")
            .focused(false)
            .part("input"),
        );

    let form = Form::new()
        .asked(Line::new().push(Tone::Strong, "Deployment controls"))
        .row(FormRow::new(FormValue::Select(
            Select::new(
                "Track",
                [
                    ("stable", "Stable"),
                    ("beta", "Beta"),
                    ("nightly", "Nightly"),
                ],
            )
            .style(SelectStyle::Chips)
            .selected("stable")
            .hint("distribution track"),
        )))
        .row(FormRow::new(FormValue::Select(
            Select::new(
                "Environment",
                [
                    ("dev", "Development"),
                    ("staging", "Staging"),
                    ("prod", "Production"),
                ],
            )
            .unselected()
            .placeholder("Select environment"),
        )))
        .row(FormRow::new(FormValue::Toggle(
            Toggle::new("Confirm before deploy", true).hint("prompt on final step"),
        )));

    Doc::new()
        .with_named("details", section)
        .with_named("controls", form)
}
