use crate::{modules::Line, shared::pdf::Geometry};
use std::collections::BTreeSet;

// Follow a printed stroke through the card rectangles. A connection
// is undirected until the written prerequisite establishes direction.
pub(super) fn connections(g: &Geometry, lines: &[Line]) -> BTreeSet<(String, String)> {
    let mut edges = BTreeSet::new();
    for &(a, b) in &g.segments {
        let mut hits = vec![];
        for &(x, y, r, d) in &g.boxes {
            if a.0.min(b.0) > r || a.0.max(b.0) < x || a.1.min(b.1) > d || a.1.max(b.1) < y {
                continue;
            }
            let label = lines
                .iter()
                .filter(|l| {
                    l.size == 10.
                        && l.x >= x - 1.
                        && l.x < r
                        && l.y >= y
                        && l.y < d
                        && l.y < y + 30.
                })
                .map(|l| {
                    l.text
                        .trim_start_matches(|c: char| !c.is_alphabetic() && c != '(')
                })
                .collect::<Vec<_>>()
                .join(" ");
            // An unreadable card still interrupts a stroke.
            hits.push(((x + y) as i32, label.trim().to_owned()));
        }
        hits.sort();
        hits.dedup();
        for pair in hits.windows(2) {
            if pair[0].1.is_empty() || pair[1].1.is_empty() {
                continue;
            }
            // A horizontal crossbar with a stem from above forks to two
            // siblings. It isn't a prerequisite between the siblings.
            let fork = (a.1 - b.1).abs() < 0.1
                && g.segments.iter().any(|&(c, d)| {
                    (c.0 - d.0).abs() < 0.1
                        && c.0 > a.0.min(b.0) + 0.5
                        && c.0 < a.0.max(b.0) - 0.5
                        // Strokes can overlap by a fraction of a point at the join.
                        && (c.1.max(d.1) - a.1).abs() <= 1.
                        && c.1.min(d.1) < a.1 - 1.
                });
            if !fork {
                edges.insert((pair[0].1.clone(), pair[1].1.clone()));
            }
        }
    }
    edges
}

#[test]
fn separated_cards_need_a_stroke() {
    let mut g = Geometry {
        boxes: vec![(0., 0., 100., 50.), (0., 70., 100., 120.)],
        segments: vec![],
    };
    let lines = [
        Line {
            x: 3.,
            y: 12.,
            size: 10.,
            text: "First".into(),
            ..Default::default()
        },
        Line {
            x: 3.,
            y: 82.,
            size: 10.,
            text: "Second".into(),
            ..Default::default()
        },
    ];
    assert!(connections(&g, &lines).is_empty());
    g.segments.push(((50., 20.), (50., 90.)));
    assert!(connections(&g, &lines).contains(&("First".into(), "Second".into())));
}

#[test]
fn a_crossbar_is_not_a_prerequisite_between_siblings() {
    let mut geometry = Geometry {
        boxes: vec![(0., 0., 100., 50.), (120., 0., 220., 50.)],
        segments: vec![((50., 25.), (170., 25.))],
    };
    let labels = [("Left", 4.), ("Right", 124.)].map(|(text, x)| Line {
        x,
        y: 10.,
        size: 10.,
        text: text.into(),
        ..Default::default()
    });
    assert_eq!(connections(&geometry, &labels).len(), 1);
    geometry.segments.push(((110., 25.8), (110., -65.)));
    assert!(connections(&geometry, &labels).is_empty());
}
