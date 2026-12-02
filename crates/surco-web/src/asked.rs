//! Prompt blocks: `TypedAnswer`, `ChoiceList`, `Form` (with `FormStep` + focus), and `Survey`.

use surco_core::Block;
use surco_core::Mark;
use surco_core::components::{
    ChoiceList, Form, FormValue, Segment, SegmentBar, TypedAnswer, TypedRow,
};

use super::GLYPHS;
use super::blocks::{Reader, draw_all, lines};
use super::card::{listed, typed_line};
use super::screen;
use super::text::{esc, line, mark, words};

pub(super) fn asked(reader: &mut Reader, block: &Block, depth: usize) -> String {
    match block {
        Block::TypedAnswer(asked) => typed_answer(asked),
        Block::ChoiceList(list) => choice_list(list),
        Block::Form(asked) => form(asked),
        Block::Survey(survey) => draw_all(reader, &survey.blocks(GLYPHS), depth),
        _ => String::new(),
    }
}

pub(super) fn typed_answer(asked: &TypedAnswer) -> String {
    let row = typed_row(&asked.typed, asked.placeholder.as_deref());
    let hint = muted(asked.hint.as_deref());
    format!("<p>{}</p><p>{row}</p>{hint}", line(&asked.asked))
}

fn typed_row(typed: &TypedRow, placeholder: Option<&str>) -> String {
    match placeholder {
        Some(placeholder) if typed.is_empty() => {
            let sep = if !typed.prompt.is_empty()
                && !typed.prompt.ends_with(char::is_whitespace)
                && !placeholder.is_empty()
            {
                " "
            } else {
                ""
            };
            format!(
                r#"<span class="muted">{}</span>{sep}<span class="faint">{}</span>"#,
                esc(&typed.prompt),
                words(placeholder)
            )
        }
        _ => typed_line(typed),
    }
}

fn muted(text: Option<&str>) -> String {
    text.map(|text| format!(r#"<p class="muted">{}</p>"#, words(text)))
        .unwrap_or_default()
}

pub(super) fn form(form: &Form) -> String {
    let mut drawn: String = form
        .asked
        .iter()
        .map(|asked| format!("<p>{}</p>", line(asked)))
        .collect();
    for (at, row) in form.rows.iter().enumerate() {
        let mut row_html = String::new();
        if let Some(label) = &row.label {
            row_html.push_str(&format!("<p>{}</p>", line(label)));
        }
        row_html.push_str(&match &row.value {
            FormValue::Typed { typed, placeholder } => {
                format!("<p>{}</p>", typed_row(typed, placeholder.as_deref()))
            }
            FormValue::Listed(choices) => format!(r#"<div class="list">{}</div>"#, listed(choices)),
            FormValue::Words(choice) => screen::word_choice(choice),
        });
        if at == 0 {
            row_html.push_str(&muted(form.hint.as_deref()));
        }
        row_html.push_str(&muted(row.description.as_deref()));
        if let Some(refusal) = &row.refusal {
            row_html.push_str(&format!("<p>{} {}</p>", mark(Mark::Failed), words(refusal)));
        }
        let focused = if form.focus == Some(at) {
            " focused"
        } else {
            ""
        };
        drawn.push_str(&format!(
            r#"<div class="form-row{focused}">{row_html}</div>"#
        ));
    }
    if let Some(foot) = &form.foot {
        drawn.push_str(&format!("<p>{}</p>", line(&foot.heading)));
        if !foot.strokes.is_empty() {
            let summary: Vec<String> = foot
                .strokes
                .iter()
                .map(|step| format!("{} ({})", step.name, step.status.label))
                .collect();
            let bar = SegmentBar {
                segments: foot
                    .strokes
                    .iter()
                    .map(|step| Segment::new(step.status.clone(), 1))
                    .collect(),
                label: Some(summary.join(", ")),
                gapped: true,
            };
            drawn.push_str(&screen::segment_bar(&bar));
        }
        drawn.push_str(&lines(&foot.said));
    }
    format!(r#"<div class="form">{drawn}</div>"#)
}

pub(super) fn choice_list(list: &ChoiceList) -> String {
    let filter = list
        .filter
        .as_deref()
        .map(|filter| {
            format!(
                r#"<p><span class="muted">filter</span> <b>{}</b></p>"#,
                words(filter)
            )
        })
        .unwrap_or_default();
    let rows = match &list.choices {
        Some(choices) => listed(choices),
        None => r#"<p class="muted">nothing matches</p>"#.to_string(),
    };
    format!(
        r#"<div class="list">{filter}{rows}{}</div>"#,
        screen::legend(&list.legend)
    )
}
