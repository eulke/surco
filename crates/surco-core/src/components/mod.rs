//! Domain-agnostic semantic document components that render across terminal,
//! TUI, Markdown, and web surfaces.

mod attention;
mod card;
mod checklist;
mod choice_list;
mod concern;
mod decision;
mod desk;
mod diffstat;
mod document;
mod evidence;
mod feed;
mod fields;
mod finding_list;
mod form;
mod gist;
mod headline;
mod horizon;
mod in_ascii;
mod key_list;
mod labelled;
mod legend;
mod meter;
mod next;
mod noted;
mod overlay;
mod problem;
mod said;
mod screen;
mod scroll;
mod segment_bar;
mod status;
mod survey;
mod table;
mod typed_answer;
mod word_choice;
mod wordmark;

pub use crate::diagram::Diagram;
pub use attention::{Answer, Attention};
pub use card::{Card, CardBadge, CardBody, ChoiceRow, Choices, RoundRow, RoundState, TypedRow};
pub use checklist::{Check, Checklist, ChecklistFold, Fix, Found};
pub use choice_list::ChoiceList;
pub use concern::Concern;
pub use decision::{Chosen, Decision, DecisionOption};
pub use desk::{Desk, DeskFoot, FootRow, Pane, RailGroup, RailRow};
pub use diffstat::{COLUMNS, Diffstat, FileRow, MoreFiles};
pub use document::{Against, Code, Fold, Lead, Marked, Marks, Note, Part, Prose, Section, Title};
pub use evidence::{Evidence, QUOTED, Whole};
pub use feed::{Feed, FeedRow};
pub use fields::{Field, Fields, Reads};
pub use finding_list::{FindingList, FindingNote, FindingRow};
pub use form::{Form, FormFoot, FormRow, FormStep, FormValue};
pub use gist::Gist;
pub use headline::Headline;
pub use horizon::Horizon;
pub use key_list::KeyList;
pub use labelled::{Labelled, LabelledRow};
pub use legend::{Binding, Keys, Legend};
pub use meter::{Meter, Time};
pub use next::{Next, SameAtAShell};
pub use noted::Noted;
pub use overlay::Overlay;
pub use problem::{Place, Problem, Refusal, Severity};
pub use said::{PathNote, Paths, Said};
pub use screen::{Measure, Region, Screen, ScreenLaid, Side, SideAt};
pub use scroll::{Laid, Sight};
pub use segment_bar::{Segment, SegmentBar};
pub use status::{Count, StatusMark, Tally};
pub use survey::{Survey, SurveyList, SurveyRow, SurveyValue, TypedInPlace};
pub use table::{Cell, Column, Holds, Row, Table};
pub use typed_answer::TypedAnswer;
pub use word_choice::WordChoice;
pub use wordmark::Wordmark;

pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}
