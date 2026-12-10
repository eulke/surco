//! State and Keys family stories.

use surco_core::components::{
    Attention, Feed, FeedRow, Furrow, FurrowStep, KeyList, Legend, Meter, Noted, SegmentBar,
    StatusMark, Time,
};
use surco_core::{Doc, Line, Mark, Stroke, Tone};

use crate::story::{Family, Story, StoryKind};

pub fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "state/furrow",
            title: "Furrow",
            family: Family::State,
            source: "Furrow::new([FurrowStep::plowed(Mark::Done), FurrowStep::plowed(Mark::Running), FurrowStep::ahead()])",
            pieces: &["Furrow"],
            exempt_facts: &["plowed", "ooooooooooooooooooooooo"],
            kind: StoryKind::Document(furrow_doc),
        },
        Story {
            id: "state/segment-bar",
            title: "SegmentBar",
            family: Family::State,
            source: "SegmentBar::new([Segment::new(StatusMark::new(Mark::Done, \"ok\"), 3)])",
            pieces: &["SegmentBar"],
            exempt_facts: &[],
            kind: StoryKind::Document(segment_bar_doc),
        },
        Story {
            id: "state/meter",
            title: "Meter",
            family: Family::State,
            source: "Meter::new(\"6/9 checks\").bars([1.0, 3.0, 2.0, 5.0])",
            pieces: &["Meter"],
            exempt_facts: &[],
            kind: StoryKind::Document(meter_doc),
        },
        Story {
            id: "state/feed",
            title: "Feed (Stream)",
            family: Family::State,
            source: "Feed::new().row(FeedRow::about(\"build\", Line::new().plain(\"compiling\")))",
            pieces: &["Feed"],
            exempt_facts: &[],
            kind: StoryKind::Document(feed_doc),
        },
        Story {
            id: "state/attention-and-noted",
            title: "Attention and Noted",
            family: Family::State,
            source: "Attention::new(...) and Noted::new(Mark::Done, \"copied\")",
            pieces: &["Attention", "Noted"],
            exempt_facts: &[],
            kind: StoryKind::Document(attention_noted_doc),
        },
        Story {
            id: "keys/legend-and-key-list",
            title: "Legend and KeyList",
            family: Family::Keys,
            source: "Legend::new().arrows(\"move\").key(Stroke::Enter, \"open\")",
            pieces: &["Legend", "KeyList"],
            exempt_facts: &[],
            kind: StoryKind::Document(keys_doc),
        },
    ]
}

fn furrow_doc() -> Doc {
    Doc::new().with(Furrow::new([
        FurrowStep::plowed(Mark::Done),
        FurrowStep::plowed(Mark::Done),
        FurrowStep::plowed(Mark::Running),
        FurrowStep::ahead(),
        FurrowStep::skipped(),
    ]))
}

fn segment_bar_doc() -> Doc {
    Doc::new().with(
        SegmentBar::new([
            StatusMark::new(Mark::Done, "passed"),
            StatusMark::new(Mark::Done, "passed"),
            StatusMark::new(Mark::Running, "active"),
            StatusMark::new(Mark::Failed, "failed"),
        ])
        .label("4 checks"),
    )
}

fn meter_doc() -> Doc {
    Doc::new().with(
        Meter::new("6/9 checks")
            .bars(vec![1.0, 3.0, 2.0, 5.0, 4.0, 6.0])
            .time(Time::new("12s", "run"))
            .time(Time::new("3s", "wait").by_person(true)),
    )
}

fn feed_doc() -> Doc {
    Doc::new().with(
        Feed::new()
            .row(FeedRow::about(
                "build",
                Line::new().plain("compiling surco-tokens"),
            ))
            .row(FeedRow::about(
                "build",
                Line::new().plain("compiling surco-core"),
            ))
            .row(FeedRow::about(
                "test",
                Line::new().push(Tone::Done, "248 unit tests passed"),
            )),
    )
}

fn attention_noted_doc() -> Doc {
    Doc::new()
        .with(Attention::command(
            "review decision waiting",
            "surco decide approve",
        ))
        .with(Noted::new(Mark::Done, "copied command to clipboard"))
}

fn keys_doc() -> Doc {
    let legend = Legend::new()
        .arrows("move")
        .key(Stroke::Enter, "open")
        .key(Stroke::Decline, "back")
        .key(Stroke::Char('q'), "quit");
    Doc::new()
        .with(legend.clone())
        .with(KeyList::with_legend(legend).said("Navigation"))
}
