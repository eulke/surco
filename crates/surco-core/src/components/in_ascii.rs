//! Exhaustive [`InAscii`] implementations across all components and [`Block`].

use super::*;
use crate::doc::Block;
use crate::glyphs::InAscii;

macro_rules! as_it_was {
    ($($kind:ty),* $(,)?) => {
        $(impl InAscii for $kind {
            fn in_ascii(&self) -> Self {
                *self
            }
        })*
    };
}

as_it_was!(
    u8, Found, Holds, Lead, Measure, Reads, ScreenLaid, Severity, SideAt, Sight,
);

macro_rules! field_by_field {
    ($($kind:ident { $($field:ident),* $(,)? }),* $(,)?) => {
        $(impl InAscii for $kind {
            fn in_ascii(&self) -> Self {
                let $kind { $($field),* } = self;
                $kind { $($field: $field.in_ascii()),* }
            }
        })*
    };
}

field_by_field! {
    Attention { subject, asks, answer, status },
    Binding { keys, does },
    Card { question, edge, about, blocks, badge, body, legend },
    CardBadge { mark, label, detail },
    Check { found, subject, said, so, fix, brief, details },
    Checklist { checks, aligned, folded, pointed, close_under_its_fold, on_their_rows },
    ChoiceList { choices, filter, legend },
    ChoiceRow { name, said, cost, key },
    Choices { rows, at },
    Code { at, within, what, lines, whole, rest, against, start_line },
    Column { title, holds, min_width },
    Concern { fact, so, fix },
    Count { status, count },
    Decision { chosen, options, otherwise },
    DecisionOption { id, label, tradeoff, asks },
    Desk { title, edge, gist, asked, rail, pane, foot },
    DeskFoot { question, row, legend },
    Diffstat { files, more },
    Evidence { tail, whole, kept },
    Feed { rows, before, after },
    FeedRow { subject, line },
    Field { label, mark, value, reads },
    Fields { rows },
    FileRow { path, added, removed, note },
    FindingList { rows, pointed, more },
    FindingNote { mark, text },
    FindingRow { severity_mark, severity, title, answer, note },
    Fix { said, paste },
    Form { asked, hint, rows, focus, foot },
    FormFoot { heading, strokes, said },
    FormRow { label, value, description, refusal },
    FormStep { name, status },
    Gist { said, on_one_row },
    Headline { mark, subject, said, facts, fact_tones, edge, edge_said_elsewhere },
    Horizon { tone },
    KeyList { said, keys },
    Labelled { rows },
    LabelledRow { label, value },
    Marked { mark, items },
    Meter { count, bars, times },
    MoreFiles { files, added, removed },
    Next { steps },
    Noted { mark, said },
    Overlay { title, doc, legend, sight, confirms },
    Pane { title, edge, place, doc, sight },
    PathNote { path, reason },
    Paths { heading, paths },
    Problem { severity, code, said, at, so, fix, help },
    RailGroup { title, rows },
    Refusal { said, detail },
    Region { title, edge, doc, abridged, sight, measure, lists_items },
    RoundRow { asked, note, status, state },
    Row { mark, cells },
    Screen { trail, tally, about, main, side, meter, attention, noted, legend, anywhere, typed, overlay, title },
    Section { lead, title, blocks },
    Segment { status, weight },
    SegmentBar { segments, label, gapped },
    Side { region, at, focused, instead },
    StatusMark { mark, label, plural, plow, urgency },
    Survey { said, lists, foot },
    SurveyList { heading, rows },
    SurveyRow { mark, label, value, pointed, typed },
    Table { columns, rows },
    Time { figure, label, by_person },
    Title { name, facts },
    TypedAnswer { asked, typed, placeholder, hint },
    TypedInPlace { label, typed, cells, hint, focused },
    TypedRow { prompt, before, after },
    WordChoice { words, chosen, focused },
    Wordmark { rows, ascii, version, tagline, centered },
}

macro_rules! of_one_field {
    ($($kind:ident),* $(,)?) => {
        $(impl InAscii for $kind {
            fn in_ascii(&self) -> Self {
                let $kind(field) = self;
                $kind(field.in_ascii())
            }
        })*
    };
}

of_one_field!(Fold, Legend, Note, Prose, Said, SameAtAShell);

impl InAscii for Tally {
    fn in_ascii(&self) -> Self {
        match self {
            Tally::Uncounted => Tally::Uncounted,
            Tally::Counted(counts) => Tally::Counted(counts.in_ascii()),
        }
    }
}

impl InAscii for Cell {
    fn in_ascii(&self) -> Self {
        let Cell { text, tone, id } = self;
        let parts = id.as_ref().and_then(|id| {
            let parts = [
                text.get(..id.start)?,
                text.get(id.clone())?,
                text.get(id.end..)?,
            ];
            Some(parts.map(|part| part.to_string().in_ascii()))
        });
        let Some([before, marked, after]) = parts else {
            return Cell {
                text: text.in_ascii(),
                tone: *tone,
                id: None,
            };
        };
        Cell {
            id: Some(before.len()..before.len() + marked.len()),
            text: format!("{before}{marked}{after}"),
            tone: *tone,
        }
    }
}

impl InAscii for Whole {
    fn in_ascii(&self) -> Self {
        match self {
            Whole::File { shown, path } => Whole::File {
                shown: shown.in_ascii(),
                path: path.clone(),
            },
            Whole::Command(command) => Whole::Command(command.in_ascii()),
        }
    }
}

impl InAscii for Place {
    fn in_ascii(&self) -> Self {
        let marked = self.fault().map(|(line, before, len)| {
            let at = before.chars().count();
            let fault: String = line.chars().skip(at).take(len).collect();
            let folded = |text: &str| text.to_string().in_ascii().chars().count();
            (folded(&before), folded(&fault).max(1))
        });
        let Place {
            path,
            line,
            col,
            source,
            len,
            marked: _,
            note,
            wash,
        } = self;
        Place {
            path: path.in_ascii(),
            line: *line,
            col: *col,
            source: source.in_ascii(),
            len: *len,
            marked,
            note: note.in_ascii(),
            wash: *wash,
        }
    }
}

impl InAscii for Answer {
    fn in_ascii(&self) -> Self {
        match self {
            Answer::Command(command) => Answer::Command(command.in_ascii()),
            Answer::Key(binding) => Answer::Key(binding.in_ascii()),
            Answer::Elsewhere => Answer::Elsewhere,
            Answer::Unkeyed => Answer::Unkeyed,
        }
    }
}

impl InAscii for Keys {
    fn in_ascii(&self) -> Self {
        match self {
            Keys::UpDown => Keys::UpDown,
            Keys::LeftRight => Keys::LeftRight,
            Keys::Typed(keys) => Keys::Typed(keys.in_ascii()),
            Keys::Typing => Keys::Typing,
        }
    }
}

impl InAscii for Chosen {
    fn in_ascii(&self) -> Self {
        match self {
            Chosen::Here { commands } => Chosen::Here {
                commands: commands.in_ascii(),
            },
            Chosen::OnTheForge { forge, elsewhere } => Chosen::OnTheForge {
                forge: forge.in_ascii(),
                elsewhere: elsewhere.in_ascii(),
            },
        }
    }
}

impl InAscii for CardBody {
    fn in_ascii(&self) -> Self {
        match self {
            CardBody::Choosing { choices, then } => CardBody::Choosing {
                choices: choices.in_ascii(),
                then: then.in_ascii(),
            },
            CardBody::Saying {
                choices,
                asks,
                typed,
                refused,
            } => CardBody::Saying {
                choices: choices.in_ascii(),
                asks: asks.in_ascii(),
                typed: typed.in_ascii(),
                refused: refused.in_ascii(),
            },
            CardBody::Round(rows) => CardBody::Round(rows.in_ascii()),
        }
    }
}

impl InAscii for RoundState {
    fn in_ascii(&self) -> Self {
        match self {
            RoundState::Answered(answer) => RoundState::Answered(answer.in_ascii()),
            RoundState::Typing { typed, refused } => RoundState::Typing {
                typed: typed.in_ascii(),
                refused: refused.in_ascii(),
            },
            RoundState::Picking {
                choices,
                filter,
                refused,
            } => RoundState::Picking {
                choices: choices.in_ascii(),
                filter: filter.in_ascii(),
                refused: refused.in_ascii(),
            },
            RoundState::Ahead => RoundState::Ahead,
        }
    }
}

impl InAscii for FormValue {
    fn in_ascii(&self) -> Self {
        match self {
            FormValue::Typed { typed, placeholder } => FormValue::Typed {
                typed: typed.in_ascii(),
                placeholder: placeholder.in_ascii(),
            },
            FormValue::Listed(choices) => FormValue::Listed(choices.in_ascii()),
            FormValue::Words(words) => FormValue::Words(words.in_ascii()),
        }
    }
}

impl InAscii for SurveyValue {
    fn in_ascii(&self) -> Self {
        match self {
            SurveyValue::Found(found) => SurveyValue::Found(found.in_ascii()),
            SurveyValue::Composed(line) => SurveyValue::Composed(line.in_ascii()),
            SurveyValue::Chosen(words) => SurveyValue::Chosen(words.in_ascii()),
        }
    }
}

impl InAscii for RailRow {
    fn in_ascii(&self) -> Self {
        match self {
            RailRow::Stop {
                lead,
                name,
                pointed,
            } => RailRow::Stop {
                lead: lead.in_ascii(),
                name: name.in_ascii(),
                pointed: *pointed,
            },
            RailRow::Tally { what, count, key } => RailRow::Tally {
                what: what.in_ascii(),
                count: *count,
                key: key.in_ascii(),
            },
            RailRow::Weighs(text) => RailRow::Weighs(text.in_ascii()),
        }
    }
}

impl InAscii for FootRow {
    fn in_ascii(&self) -> Self {
        match self {
            FootRow::Options { named, more } => FootRow::Options {
                named: named.in_ascii(),
                more: *more,
            },
            FootRow::Confirming(row) => FootRow::Confirming(row.in_ascii()),
            FootRow::Saying {
                chosen,
                asks,
                typed,
                refused,
            } => FootRow::Saying {
                chosen: chosen.in_ascii(),
                asks: asks.in_ascii(),
                typed: typed.in_ascii(),
                refused: refused.in_ascii(),
            },
        }
    }
}

macro_rules! block_by_block {
    ($($variant:ident),* $(,)?) => {
        impl InAscii for Block {
            fn in_ascii(&self) -> Self {
                match self {
                    $(Block::$variant(block) => Block::$variant(block.in_ascii()),)*
                }
            }
        }
    };
}

block_by_block!(
    Headline,
    SegmentBar,
    Gist,
    Fields,
    Labelled,
    Table,
    Evidence,
    Said,
    Paths,
    Diffstat,
    Title,
    Heading,
    Section,
    Fold,
    Prose,
    Note,
    Markdown,
    Marked,
    Findings,
    Problem,
    Refusal,
    Concern,
    Checklist,
    Lines,
    Rows,
    Decision,
    Card,
    Desk,
    TypedAnswer,
    ChoiceList,
    WordChoice,
    Form,
    Survey,
    Attention,
    Noted,
    Next,
    SameAtAShell,
    Legend,
    KeyList,
    Diagram,
    Code,
    Feed,
    Meter,
    Wordmark,
    Horizon,
    Element,
);
