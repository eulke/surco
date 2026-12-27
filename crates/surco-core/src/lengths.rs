//! Where each part of a bar ends: the arithmetic [`crate::meter`] and
//! [`crate::bars`] share.
//!
//! A bar rounds the running sum of its parts, never each part alone, so the
//! parts always add up to the total and every surface of one length draws the
//! same picture. A length counts steps, and a cell is made of one or more of
//! them: a terminal that draws eighths asks for eight.

/// Shortest bar, in cells, that can show something without looking full.
pub(crate) const SHORTEST_BAR: u16 = 2;

/// One amount measured on a bar.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Portion {
    pub(crate) amount: u64,
    /// Whether this amount counts for the one cell a bar always shows.
    pub(crate) always_seen: bool,
}

/// Step at which each portion ends, in a bar of `cells` cells that measures
/// `limit`, or the sum of the portions once it is past the limit.
///
/// The portions that are always seen take one cell between them at least, and a
/// sum below the limit stops one step short of the end. A bar under
/// [`SHORTEST_BAR`] cannot keep both promises and stays empty.
pub(crate) fn portion_ends(portions: &[Portion], limit: u64, cells: u16, steps: u16) -> Vec<u32> {
    let total: u128 = portions.iter().map(|p| u128::from(p.amount)).sum();
    let scale = total.max(u128::from(limit));
    if cells < SHORTEST_BAR || steps == 0 || scale == 0 {
        return vec![0; portions.len()];
    }
    let cell = u32::from(steps);
    let length = u32::from(cells) * cell;
    let last = if total < u128::from(limit) {
        length - 1
    } else {
        length
    };

    let mut sum = 0u128;
    let mut ends: Vec<u32> = portions
        .iter()
        .map(|portion| {
            sum += u128::from(portion.amount);
            let rounded = (sum * u128::from(length) * 2 + scale) / (scale * 2);
            u32::try_from(rounded).map_or(last, |end| end.min(last))
        })
        .collect();

    let first_seen = portions.iter().position(|p| p.always_seen && p.amount > 0);
    if let Some(first) = first_seen
        && seen_length(portions, &ends) < cell
    {
        let start = first
            .checked_sub(1)
            .and_then(|before| ends.get(before).copied())
            .unwrap_or(0)
            .min(last - cell);
        for (index, end) in ends.iter_mut().enumerate() {
            *end = if index < first {
                (*end).min(start)
            } else {
                (*end).max(start + cell)
            };
        }
    }
    ends
}

/// Steps taken by the portions that are always seen.
fn seen_length(portions: &[Portion], ends: &[u32]) -> u32 {
    let mut start = 0;
    let mut seen = 0;
    for (portion, end) in portions.iter().zip(ends) {
        if portion.always_seen {
            seen += end - start;
        }
        start = *end;
    }
    seen
}

/// Step where the limit stands in a bar whose `total` is past it.
pub(crate) fn limit_step(total: u128, limit: u64, cells: u16, steps: u16) -> Option<u32> {
    if cells < SHORTEST_BAR || steps == 0 || total <= u128::from(limit) {
        return None;
    }
    let length = u32::from(cells) * u32::from(steps);
    let step = u128::from(limit) * u128::from(length) / total;
    Some(u32::try_from(step).map_or(length - 1, |step| step.min(length - 1)))
}
