//! Forward cubic Bezier routes, cycle back-edges, arrowheads, and edge labels.

use surco_core::diagram::layer::{Element, Route};
use surco_core::diagram::nest::Ends;
use surco_core::diagram::{Flowchart, Stroke};

use super::{BACK, Layout, MARGIN, Placed};
use crate::text::esc;

const HEAD: usize = 8;
const HEAD_HALF: usize = 4;
const OFF_CENTER: usize = 4;
const LIFT: usize = 4;

impl Layout {
    fn point(&self, along: usize, across: usize) -> String {
        match self.horizontal {
            true => format!("{along} {across}"),
            false => format!("{across} {along}"),
        }
    }

    fn curve(&self, from: (usize, usize), to: (usize, usize)) -> String {
        let bend = (from.0 + to.0) / 2;
        format!(
            " C {} {} {}",
            self.point(bend, from.1),
            self.point(bend, to.1),
            self.point(to.0, to.1)
        )
    }

    fn leaving(&self, place: Placed) -> usize {
        match self.onward {
            true => place.along + place.long,
            false => place.along,
        }
    }

    fn reaching(&self, place: Placed) -> usize {
        match self.onward {
            true => place.along,
            false => place.along + place.long,
        }
    }

    pub(in crate::diagram) fn route(&self, chart: &Flowchart, route: &Route, ends: Ends) -> String {
        let link = &chart.links[route.link];
        let (from, to) = (self.end(link.from, ends.from), self.end(link.to, ends.to));
        let start = (self.leaving(from), from.middle());
        let mut at = start;
        let mut path = format!("M {}", self.point(at.0, at.1));
        let mut first = None;
        let crossed = route
            .path
            .iter()
            .filter(|element| matches!(element, Element::Through(_)))
            .count();
        for step in 0..crossed {
            let layer = self.layer_of[link.from] + 1 + step;
            let (begin, length) = self.layers[layer];
            let lane = self
                .lanes
                .get(&(layer, route.link))
                .copied()
                .unwrap_or(at.1);
            let (enter, leave) = match self.onward {
                true => (begin, begin + length),
                false => (begin + length, begin),
            };
            path.push_str(&self.curve(at, (enter, lane)));
            first.get_or_insert((enter, lane));
            path.push_str(&format!(" L {}", self.point(leave, lane)));
            at = (leave, lane);
        }
        let tip = (self.reaching(to), to.middle());
        let arrow = !matches!(link.stroke, Stroke::Open);
        let end = match (arrow, self.onward) {
            (true, true) => tip.0.saturating_sub(HEAD),
            (true, false) => tip.0 + HEAD,
            (false, _) => tip.0,
        };
        path.push_str(&self.curve(at, (end, tip.1)));
        let mut out = format!("<path{} d=\"{path}\"/>", stroke(link.stroke));
        if arrow {
            out.push_str(&self.head(tip, end));
        }
        if let Some(label) = &link.label {
            let over = first.unwrap_or((end, tip.1));
            out.push_str(&self.label(label, (start.0 + over.0) / 2, (start.1 + over.1) / 2));
        }
        out
    }

    fn head(&self, tip: (usize, usize), base: usize) -> String {
        format!(
            "<polygon class=\"head\" points=\"{} {} {}\"/>",
            self.point(tip.0, tip.1).replace(' ', ","),
            self.point(base, tip.1.saturating_sub(HEAD_HALF))
                .replace(' ', ","),
            self.point(base, tip.1 + HEAD_HALF).replace(' ', ","),
        )
    }

    fn label(&self, label: &str, along: usize, across: usize) -> String {
        let (x, y) = match self.horizontal {
            true => (along, across.saturating_sub(LIFT)),
            false => (across, along.saturating_sub(LIFT)),
        };
        format!(
            "<text class=\"label\" x=\"{x}\" y=\"{y}\" text-anchor=\"middle\">{}</text>",
            esc(label)
        )
    }

    pub(in crate::diagram) fn back(
        &self,
        chart: &Flowchart,
        at: usize,
        nth: usize,
        ends: Ends,
    ) -> String {
        let link = &chart.links[at];
        let (from, to) = (self.end(link.from, ends.from), self.end(link.to, ends.to));
        let past = MARGIN + self.wide + BACK * (nth + 1);
        let start = (
            from.along + from.long - from.long / OFF_CENTER,
            from.across + from.wide,
        );
        let tip = (to.along + to.long / OFF_CENTER, to.across + to.wide);
        let arrow = !matches!(link.stroke, Stroke::Open);
        let end = tip.1 + if arrow { HEAD } else { 0 };
        let mut out = format!(
            "<path{} d=\"M {} C {} {} {}\"/>",
            stroke(link.stroke),
            self.point(start.0, start.1),
            self.point(start.0, past),
            self.point(tip.0, past),
            self.point(tip.0, end),
        );
        if arrow {
            out.push_str(&format!(
                "<polygon class=\"head\" points=\"{} {} {}\"/>",
                self.point(tip.0, tip.1).replace(' ', ","),
                self.point(tip.0.saturating_sub(HEAD_HALF), end)
                    .replace(' ', ","),
                self.point(tip.0 + HEAD_HALF, end).replace(' ', ","),
            ));
        }
        if let Some(label) = &link.label {
            let across = (start.1 + end + 6 * past) / 8;
            out.push_str(&self.label(label, (start.0 + tip.0) / 2, across));
        }
        out
    }
}

fn stroke(stroke: Stroke) -> &'static str {
    match stroke {
        Stroke::Dotted => " class=\"dotted\"",
        Stroke::Thick => " class=\"thick\"",
        Stroke::Arrow | Stroke::Open => "",
    }
}
