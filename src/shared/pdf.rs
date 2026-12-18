use std::mem;
use std::sync::Arc;

use euclid::{Transform2D, vec2};
use hayro_syntax::Pdf;

use pdf_extract::{MediaBox, OutputDev, OutputError, Transform};
#[cfg(feature = "rayon")]
use rayon::iter::ParallelIterator;

struct ExtendedPlainTextOutput<'a> {
    geometry: Option<&'a mut Geometry>,
    writer: &'a mut String,
    lines: Option<&'a mut Vec<crate::modules::Line>>,
    last_end: f64,
    last_y: f64,
    first_char: bool,
    flip_ctm: Transform,
    pending_icons: String,
    fonts: std::vec::IntoIter<String>,
    font: String,
}

impl OutputDev for ExtendedPlainTextOutput<'_> {
    fn begin_page(
        &mut self,
        _page_num: u32,
        media_box: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.flip_ctm = Transform2D::row_major(1., 0., 0., -1., 0., media_box.ury - media_box.lly);
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn output_character(
        &mut self,
        trm: &Transform,
        width: f64,
        _spacing: f64,
        font_size: f64,
        char: &str,
    ) -> Result<(), OutputError> {
        let position = trm.post_transform(&self.flip_ctm);
        let transformed_font_size_vec = trm.transform_vector(vec2(font_size, font_size));
        let transformed_font_size =
            (transformed_font_size_vec.x * transformed_font_size_vec.y).sqrt();
        let (x, y) = (position.m31, position.m32);
        if let Some(ls) = self.lines.as_mut() {
            let size = transformed_font_size;
            if ls.last().is_none_or(|l| {
                l.size < 0. || (l.y - y).abs() > 2.0 || x - l.end > 15.0 || x < l.end - 6.0
            }) {
                ls.push(crate::modules::Line {
                    x,
                    y,
                    size,
                    end: x,
                    text: String::new(),
                    ..Default::default()
                });
            }
            let l = ls.last_mut().unwrap();
            if size == 8.5 {
                l.cells.push((l.text.len(), x));
            }
            if l.fonts.last().is_none_or(|(_, name)| name != &self.font) {
                l.fonts.push((l.text.len(), self.font.clone()));
            }
            if x - l.end > size * 0.15 && !l.text.ends_with(" ") {
                l.text.push(' ');
            }
            l.text.push_str(&mem::take(&mut self.pending_icons));
            l.text.push_str(char);
            l.end = x + width * size;
            return Ok(());
        }
        use std::fmt::Write;
        if self.first_char {
            let y_spacing = (y - self.last_y).abs();
            // if self.writer.lines().last().is_some_and(|l| {
            //     l.ends_with("Graze: 3 (1d6) keen damage. Hit: 8 (1d6 + 5) keen damage.")
            // }) {
            //     eprintln!("{char:?}");
            //     eprintln!("{:?}", self.writer.lines().last());
            //     eprintln!("{y} - {} = {y_spacing} > 15.", self.last_y,);
            //     eprintln!(
            //         "{y} - {} = {y_spacing} > {transformed_font_size} * 1.5",
            //         self.last_y,
            //     );
            //     eprintln!("{x} < {}", self.last_end);
            // }
            if y_spacing > 15. {
                write!(self.writer, "\n\n")?;
            } else if y_spacing > 10. {
                writeln!(self.writer)?;
            } else {
                if y_spacing > transformed_font_size * 1.5 {
                    writeln!(self.writer)?;
                }
                if x < self.last_end && y_spacing > transformed_font_size * 0.5 {
                    writeln!(self.writer)?;
                }
            }
            if !self.writer.ends_with(|c: char| c.is_whitespace())
                && x > self.last_end + transformed_font_size * 0.1
            {
                write!(self.writer, " ")?;
            }
        }
        if !self.pending_icons.is_empty() {
            write!(self.writer, "{}", mem::take(&mut self.pending_icons))?;
        }
        write!(self.writer, "{}", char)?;
        self.first_char = false;
        self.last_y = y;
        self.last_end = x + width * transformed_font_size;
        Ok(())
    }

    fn begin_word(&mut self) -> Result<(), OutputError> {
        self.font = self.fonts.next().unwrap_or_default();
        self.first_char = true;
        Ok(())
    }

    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn stroke(
        &mut self,
        trm: &pdf_extract::Transform,
        colorspace: &pdf_extract::ColorSpace,
        color: &[f64],
        path: &pdf_extract::Path,
    ) -> Result<(), OutputError> {
        self.fill(trm, colorspace, color, path)
    }

    fn fill(
        &mut self,
        _trm: &pdf_extract::Transform,
        _colorspace: &pdf_extract::ColorSpace,
        _color: &[f64],
        path: &pdf_extract::Path,
    ) -> Result<(), OutputError> {
        if let Some(geometry) = self.geometry.as_deref_mut() {
            geometry.record(_trm.post_transform(&self.flip_ctm), path);
        }
        if let Some(icon) = super::symbols::recognize(path, self.lines.is_some()) {
            if let Some(lines) = self.lines.as_mut()
                && !icon.starts_with('#')
            {
                let pos = _trm.post_transform(&self.flip_ctm);
                if let Some(line) = lines.iter_mut().rev().find(|l| {
                    l.text.trim() == "Activation:"
                        && (l.y - pos.m32).abs() < 9.
                        && (pos.m31 - l.end).abs() < 20.
                }) {
                    line.text.push_str(icon);
                    return Ok(());
                }
            }
            if let Some(lines) = self.lines.as_mut()
                && icon.starts_with('#')
            {
                let pos = _trm.post_transform(&self.flip_ctm);
                lines.push(crate::modules::Line {
                    x: pos.m31,
                    y: pos.m32,
                    end: pos.m31,
                    size: -1.,
                    text: icon.into(),
                    ..Default::default()
                });
            } else {
                self.pending_icons.push_str(icon);
            }
        }
        self.first_char = true;
        Ok(())
    }
}

pub fn page_text(pdf: &Pdf, page_num: u32) -> Result<String, OutputError> {
    let mut s = String::new();
    {
        let mut output = ExtendedPlainTextOutput {
            geometry: None,
            writer: &mut s,
            lines: None,
            fonts: Default::default(),
            font: String::new(),
            last_end: 100000.,
            first_char: false,
            last_y: 0.,
            flip_ctm: Transform2D::identity(),
            pending_icons: String::new(),
        };
        pdf_extract::output_doc_page(pdf, &mut output, page_num)?;
    }
    Ok(s)
}

pub fn extract_pages(
    pdf: Vec<u8>,
    pages: impl Iterator<Item = u32>,
) -> impl Iterator<Item = (u32, String)> {
    pages.map(extractor(pdf))
}

#[cfg(feature = "rayon")]
pub fn extract_pages_rayon(
    pdf: Vec<u8>,
    pages: impl ParallelIterator<Item = u32>,
) -> impl ParallelIterator<Item = (u32, String)> {
    pages.map(extractor(pdf))
}

fn extractor(pdf: Vec<u8>) -> impl Fn(u32) -> (u32, String) {
    let pdf = Pdf::new(Arc::new(pdf)).unwrap();
    move |p| (p, page_text(&pdf, p).unwrap())
}

// OutputDev gives us one begin_word per PDF string, but no font argument.
// Walk the same text operators in drawing order, including nested forms.
fn collect_fonts<'a>(
    content: &[u8],
    resources: &hayro_syntax::page::Resources<'a>,
    depth: usize,
    out: &mut Vec<String>,
) {
    use hayro_syntax::{
        content::UntypedIter,
        object::{Dict, Name, Object, Stream},
        page::Resources,
    };
    if depth > 12 {
        return;
    }
    let mut font = String::new();
    let mut stack = Vec::new();
    for ins in UntypedIter::new(content) {
        match &ins.operator[..] {
            b"q" => stack.push(font.clone()),
            b"Q" => font = stack.pop().unwrap_or_default(),
            b"Tf" => {
                font = ins
                    .operands()
                    .next()
                    .and_then(Object::into_name)
                    .and_then(|v| resources.get_font(Name::new(&v)))
                    .and_then(|d: Dict| d.get::<Name>(b"BaseFont".as_slice()))
                    .map(|n| {
                        String::from_utf8_lossy(&n)
                            .rsplit('+')
                            .next()
                            .unwrap()
                            .to_owned()
                    })
                    .unwrap_or_default();
            }
            b"Tj" => out.push(font.clone()),
            b"TJ" => {
                if let Some(Object::Array(a)) = ins.operands().next() {
                    for entry in a.iter::<Object>() {
                        if matches!(entry, Object::String(_)) {
                            out.push(font.clone());
                        }
                    }
                }
            }
            b"Do" => {
                let Some(x): Option<Stream> = ins
                    .operands()
                    .next()
                    .and_then(Object::into_name)
                    .and_then(|v| resources.get_x_object(Name::new(&v)))
                else {
                    continue;
                };
                if x.dict().get::<Name>(b"Subtype".as_slice()).as_deref() == Some(b"Form")
                    && let Ok(bytes) = x.decoded()
                {
                    let sub = x
                        .dict()
                        .get::<Dict>(b"Resources".as_slice())
                        .map(|d| Resources::from_parent(d, resources.clone()));
                    collect_fonts(&bytes, sub.as_ref().unwrap_or(resources), depth + 1, out);
                }
            }
            _ => {}
        }
    }
}

pub fn lines(pdf: &Pdf, n: u32) -> Result<Vec<crate::modules::Line>, OutputError> {
    positioned(pdf, n, None)
}
#[derive(Default)]
pub struct Geometry {
    pub boxes: Vec<(f64, f64, f64, f64)>,
    pub segments: Vec<((f64, f64), (f64, f64))>,
}
impl Geometry {
    fn record(&mut self, t: Transform, path: &pdf_extract::Path) {
        use pdf_extract::PathOp::*;
        let point = |x, y| {
            let p = t.transform_point(euclid::point2(x, y));
            (p.x, p.y)
        };
        let mut prev = None;
        for op in &path.ops {
            match *op {
                Rect(x, y, w, h) if (80.0..180.0).contains(&w) && h > 22. => {
                    let (x1, y1) = point(x, y);
                    let (x2, y2) = point(x + w, y + h);
                    self.boxes
                        .push((x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)));
                }
                MoveTo(x, y) => prev = Some(point(x, y)),
                LineTo(x, y) => {
                    let b = point(x, y);
                    if let Some(a) = prev
                        && ((a.0 - b.0).abs() < 0.1 || (a.1 - b.1).abs() < 0.1)
                    {
                        self.segments.push((a, b));
                    }
                    prev = Some(b);
                }
                _ => prev = None,
            }
        }
    }
}
pub fn positioned(
    pdf: &Pdf,
    n: u32,
    geometry: Option<&mut Geometry>,
) -> Result<Vec<crate::modules::Line>, OutputError> {
    let mut fonts = vec![];
    if let Some(page) = pdf.pages().get(n.wrapping_sub(1) as usize)
        && let Some(content) = page.page_stream()
    {
        collect_fonts(content, page.resources(), 0, &mut fonts);
    }
    let mut ls = vec![];
    let mut s = String::new();
    let mut out = ExtendedPlainTextOutput {
        geometry,
        writer: &mut s,
        lines: Some(&mut ls),
        fonts: fonts.into_iter(),
        font: String::new(),
        last_end: 0.,
        last_y: 0.,
        first_char: false,
        flip_ctm: Transform2D::identity(),
        pending_icons: String::new(),
    };
    pdf_extract::output_doc_page(pdf, &mut out, n)?;

    // If the page used unsupported drawing operators, avoid guessing its styles.
    if !out.fonts.as_slice().is_empty() {
        for line in &mut ls {
            line.fonts.clear();
        }
    }
    // Table result icons are drawn independently of the text, sometimes after the whole table.
    let icons: Vec<_> = ls.iter().filter(|l| l.size < 0.).cloned().collect();
    ls.retain(|l| l.size >= 0.);
    for mut icon in icons {
        let near = ls
            .iter_mut()
            .filter(|l| l.size == 8.5 && (l.y - icon.y).abs() < 8. && (l.x - icon.x).abs() < 40.)
            .min_by_key(|l| ((l.y - icon.y).abs() * 100.) as i32);
        if let Some(l) = near {
            if l.text == "O" || l.text == "C" {
                l.text = icon.text
            } else {
                l.text = format!("{} | {}", icon.text, l.text)
            }
        } else {
            icon.size = 9.5;
            ls.push(icon)
        }
    }
    Ok(ls)
}
