//! Snap clip geometry to project frames without changing source offsets.
use super::Arrangement;

pub fn snap_frame(
    document: &Arrangement,
    excluded: &str,
    candidate: u64,
    moving_duration: u64,
    bounds: std::ops::RangeInclusive<u64>,
    playhead: Option<u64>,
    tolerance: u64,
) -> u64 {
    let mut best: Option<(u64, bool, u64)> = None;
    let edges = document
        .lanes
        .iter()
        .flat_map(|lane| &lane.clips)
        .filter(|clip| clip.id != excluded)
        .flat_map(|clip| [clip.start_frame, clip.end_frame]);
    for (target, other) in playhead
        .into_iter()
        .map(|at| (at, false))
        .chain(edges.map(|at| (at, true)))
    {
        for start in [Some(target), target.checked_sub(moving_duration)]
            .into_iter()
            .flatten()
        {
            let distance = candidate.abs_diff(start);
            let key = (distance, other, start);
            if bounds.contains(&start) && distance <= tolerance && best.is_none_or(|old| key < old)
            {
                best = Some(key);
            }
        }
    }
    best.map_or(candidate, |(_, _, frame)| frame)
}
