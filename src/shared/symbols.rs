use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

static ICONS: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    yaml_serde::from_str::<BTreeMap<String, BTreeSet<String>>>(include_str!(
        "../../data/icon_map.yaml"
    ))
    .expect("built-in icon dictionary")
    .into_iter()
    .flat_map(|(name, paths)| paths.into_iter().map(move |path| (path, name.clone())))
    .collect()
});

// InDesign emits the same icon at several point sizes, rounded to thousandths.
// Compare the operator sequence and every coordinate after scaling to unit extent.
fn signature(path: &str) -> (String, Vec<f64>) {
    let ops = path.chars().filter(char::is_ascii_alphabetic).collect();
    let mut points: Vec<f64> = path
        .split(|c: char| !c.is_ascii_digit() && !matches!(c, '-' | '.'))
        .filter_map(|n| n.parse().ok())
        .collect();
    let extent = points.iter().map(|v| v.abs()).fold(0., f64::max);
    if extent > 0. {
        for v in &mut points {
            *v /= extent;
        }
    }
    (ops, points)
}
fn lookup(raw: &str, scaled: bool) -> Option<&'static str> {
    if let Some(icon) = ICONS.get(raw) {
        return Some(icon);
    }
    if !scaled || raw.len() > 2400 {
        return None;
    }
    let (ops, values) = signature(raw);
    static SHAPES: LazyLock<Vec<Shape>> = LazyLock::new(|| {
        ICONS
            .iter()
            .map(|(raw, name)| {
                let (ops, values) = signature(raw);
                Shape { ops, values, name }
            })
            .collect()
    });
    SHAPES
        .iter()
        .find(|shape| {
            shape.ops == ops
                && shape.values.len() == values.len()
                && shape
                    .values
                    .iter()
                    .zip(&values)
                    .all(|(a, b)| (a - b).abs() < 0.003)
        })
        .map(|s| s.name)
}
struct Shape {
    ops: String,
    values: Vec<f64>,
    name: &'static str,
}
pub fn recognize(path: &pdf_extract::Path, scaled: bool) -> Option<&'static str> {
    use pdf_extract::PathOp::*;
    if scaled {
        let ops = &path.ops;
        // The activation legend uses a five-pointed star and an infinity sign.
        if ops.len() == 11
            && matches!(ops[0], MoveTo(0., 0.))
            && matches!(ops[10], Close)
            && ops[1..10]
                .iter()
                .all(|p| matches!(p,LineTo(x,y) if x.abs()<13. && y.abs()<8.))
            && matches!(ops[2],LineTo(x,y) if x< -2. && y>1.)
        {
            return Some("★");
        }
        if ops.len() == 25
            && [0, 13, 19].iter().all(|&i| matches!(ops[i], MoveTo(..)))
            && ops.iter().filter(|op| matches!(op, CurveTo(..))).count() == 16
            && matches!(ops[1],CurveTo(x,_,_,_,_,_) if x< -0.5 && x> -2.)
        {
            return Some("∞");
        }
    }
    lookup(&format!("{path:?}"), scaled)
}

pub fn font_glyph<'a>(font: &str, glyph: &'a str) -> &'a str {
    if font != "CosmereDingbats-Regular" {
        return glyph;
    }
    match glyph {
        "0" => "▷",
        "1" => "▶",
        "2" => "▶▶",
        "3" => "▶▶▶",
        "4" => "▶▶▶▶",
        "5" => "▶▶▶▶▶",
        "↻" => "↩",
        "o" => "#OPPORTUNITY#",
        "C" => "#COMPLICATION#",
        _ => glyph,
    }
}

#[test]
fn dingbat_font_preserves_mechanics_and_ordinary_text() {
    for (glyph, symbol) in [
        ("0", "▷"),
        ("1", "▶"),
        ("2", "▶▶"),
        ("3", "▶▶▶"),
        ("↻", "↩"),
        ("o", "#OPPORTUNITY#"),
        ("C", "#COMPLICATION#"),
    ] {
        assert_eq!(font_glyph("CosmereDingbats-Regular", glyph), symbol);
        assert_eq!(font_glyph("LaskiSans-Regular", glyph), glyph);
    }
}
#[test]
fn proportional_symbols() {
    assert_eq!(
        lookup(
            "Path { ops: [MoveTo(0.0, 0.0), LineTo(11.038, 6.624), LineTo(0.0, 13.248), Close] }",
            true
        ),
        Some("▶")
    );
    assert!(lookup("Path { ops: [MoveTo(0.0, 0.0), Close] }", true).is_none());
}
