use hayro_syntax::{
    Pdf,
    object::{Dict, Name, Stream},
};
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Line {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub end: f64,
    pub text: String,
    pub fonts: Vec<(usize, String)>,
    pub paragraph: bool,
    pub cells: Vec<(usize, f64)>,
    pub block: bool,
}
pub fn images<'a>(d: Dict<'a>, out: &mut Vec<Stream<'a>>, depth: u8) {
    if depth > 6 {
        return;
    }
    if let Some(x) = d.get::<Dict>(b"XObject".as_slice()) {
        for key in x.keys() {
            if let Some(s) = x.get::<Stream>(&*key) {
                if s.dict().get::<Name>(b"Subtype".as_slice()).as_deref() == Some(b"Image") {
                    out.push(s);
                } else if let Some(r) = s.dict().get::<Dict>(b"Resources".as_slice()) {
                    images(r, out, depth + 1)
                }
            }
        }
    }
}
pub fn dims(s: &Stream) -> (i32, i32) {
    (
        s.dict().get(b"Width".as_slice()).unwrap_or(0),
        s.dict().get(b"Height".as_slice()).unwrap_or(0),
    )
}
pub fn assets(pdf: &Pdf, n: u32) -> Vec<Stream<'_>> {
    let mut v = vec![];
    if let Some(r) = pdf.pages()[n as usize - 1]
        .raw()
        .get::<Dict>(b"Resources".as_slice())
    {
        images(r, &mut v, 0)
    }
    v
}
pub mod art;
pub mod config;
pub(crate) mod item;
pub mod layout;
pub mod obsidian;
pub mod validate;
