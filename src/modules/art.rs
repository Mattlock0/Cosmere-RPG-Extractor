use super::{layout::*, *};
use anyhow::{Result, ensure};
use hayro_syntax::object::stream::ImageDecodeParams;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};
pub struct Asset {
    pub path: String,
    pub pages: Vec<u32>,
    pub kind: &'static str,
    pub id: String,
    pub who: String,
}
fn pixels(s: &Stream) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h) = dims(s);
    ensure!(
        w > 0 && h > 0 && i64::from(w) * i64::from(h) < 100_000_000,
        "Invalid image dimensions"
    );
    let (width, height) = (w as u32, h as u32);
    let data = s
        .decoded_image(&ImageDecodeParams {
            width,
            height,
            is_indexed: false,
            bpc: s.dict().get(b"BitsPerComponent".as_slice()),
            num_components: None,
            target_dimension: None,
        })
        .map_err(|e| anyhow::anyhow!("{e:?}"))?
        .data;
    ensure!(
        matches!(data.len() / (width * height) as usize, 1 | 3)
            && data.len() % (width * height) as usize == 0,
        "Unsupported color data"
    );
    Ok((width, height, data))
}
fn illustration_pixels(img: &Stream, mask: Option<&Stream>) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h, data) = pixels(img)?;
    let Some(mask) = mask else {
        return Ok((w, h, data));
    };
    let (mw, mh, alpha) = pixels(mask)?;
    ensure!(
        alpha.len() == (mw * mh) as usize,
        "Expected a grayscale soft mask"
    );
    let channels = data.len() / (w * h) as usize;
    let mut output = Vec::with_capacity(data.len() + (w * h) as usize);
    for (i, pixel) in data.chunks_exact(channels).enumerate() {
        let x = (i % w as usize) * mw as usize / w as usize;
        let y = (i / w as usize) * mh as usize / h as usize;
        output.extend_from_slice(pixel);
        output.push(alpha[y * mw as usize + x]);
    }
    Ok((w, h, output))
}

fn save(path: &Path, w: u32, h: u32, data: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(fs::File::create(path)?), w, h);
    e.set_color(match data.len() / (w * h) as usize {
        1 => png::ColorType::Grayscale,
        2 => png::ColorType::GrayscaleAlpha,
        3 => png::ColorType::Rgb,
        4 => png::ColorType::Rgba,
        _ => anyhow::bail!("Invalid channel count"),
    });
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    let mut writer = e.write_header()?;
    writer.write_image_data(data)?;
    writer.finish()?;
    crate::progress::written(path);
    Ok(())
}
pub struct Catalog<'a> {
    pdf: &'a Pdf,
    freq: HashMap<String, usize>,
}
pub fn candidates(pdf: &Pdf) -> Catalog<'_> {
    let mut freq = HashMap::new();
    for p in crate::progress::track("Cataloging PDF artwork", 1..=pdf.pages().len() as u32) {
        for a in assets(pdf, p) {
            *freq.entry(format!("{:?}", a.obj_id())).or_default() += 1
        }
    }
    Catalog { pdf, freq }
}
pub fn export(
    catalog: &Catalog,
    pages: &[(u32, Vec<Line>)],
    notes: &mut [Note],
    s: &config::Settings,
    out: &Path,
    selected: &[bool],
    warnings: &mut Vec<String>,
) -> Result<Vec<Asset>> {
    let root = module_dir(&notes[0].name, s);
    let mut result: Vec<Asset> = vec![];
    let mut seen = BTreeMap::<u64, usize>::new();
    for (p, lines) in crate::progress::track("Exporting artwork by page", pages) {
        let cap = lines.iter().find_map(|l| CAPTION.captures(&l.text));
        let extra = s.images.get(p).and_then(|t| t.split_once(':'));
        let mut imgs = assets(catalog.pdf, *p);
        imgs.sort_by_key(|a| format!("{:?}", a.obj_id()));
        imgs.dedup_by_key(|a| a.obj_id());
        let pinned = s.illustrations.get(p);
        let maps = s.map_objects.get(p);
        let handouts = s.handout_objects.get(p);
        if pinned.is_none() && maps.is_none() && handouts.is_none() {
            imgs.retain(|a| {
                let (w, h) = dims(a);
                w > 100 && h > 100 && catalog.freq[&format!("{:?}", a.obj_id())] < 4
            });
            imgs.sort_by_key(|a| {
                let (w, h) = dims(a);
                std::cmp::Reverse(i64::from(w) * i64::from(h))
            });
        }
        let mut picks = vec![];
        // Equipment plates have several independent figures, often narrower
        // than 100px. Never substitute a background for a missing figure.
        if let Some(figures) = maps {
            for (&object, [id, name]) in figures {
                let obj = hayro_syntax::object::ObjectIdentifier::new(object, 0);
                if let Some(i) = imgs.iter().position(|img| img.obj_id() == obj) {
                    picks.push(("Maps", id.clone(), format!("Map {id} - {name}"), i));
                } else {
                    warnings.push(format!(
                        "PDF {p}: missing native map {id} {name} ({object})"
                    ));
                }
            }
        } else if let Some(figures) = handouts {
            for (&object, name) in figures {
                let obj = hayro_syntax::object::ObjectIdentifier::new(object, 0);
                if let Some(i) = imgs.iter().position(|img| img.obj_id() == obj) {
                    picks.push(("Handouts", name.clone(), name.clone(), i));
                } else {
                    warnings.push(format!("PDF {p}: missing native handout {name} ({object})"));
                }
            }
        }
        if let Some(figures) = pinned {
            for (&object, [name, target]) in figures {
                let id = hayro_syntax::object::ObjectIdentifier::new(object, 0);
                if let Some(i) = imgs.iter().position(|img| img.obj_id() == id) {
                    picks.push(("Illustrations", target.clone(), name.clone(), i));
                } else {
                    warnings.push(format!("PDF {p}: missing illustration {name} ({object})"));
                }
            }
        } else if maps.is_some() || handouts.is_some() {
            // Explicit objects replace automatic selection.
        } else if let Some((id, name)) = cap
            .as_ref()
            .map(|c| (c[1].replace(' ', ""), c[2].to_owned()))
            .or_else(|| {
                extra
                    .filter(|v| v.0 == "map")
                    .map(|v| (v.1.to_owned(), String::new()))
            })
        {
            let name = if name.is_empty() {
                format!("Map {id}")
            } else {
                format!("Map {id} - {name}")
            };
            picks.push(("Maps", id, name, *s.image_index.get(p).unwrap_or(&0)));
        } else if let Some(names) = s.portraits.get(p) {
            imgs.retain(|a| {
                let (w, h) = dims(a);
                w <= 500 && h > w
            });
            for (i, name) in names.iter().enumerate() {
                picks.push(("Illustrations", String::new(), name.clone(), i))
            }
        } else if let Some((k, name)) = extra {
            picks.push((
                if k == "handout" {
                    "Handouts"
                } else {
                    "Illustrations"
                },
                String::new(),
                name.into(),
                *s.image_index.get(p).unwrap_or(&0),
            ));
        } else if !s.images.contains_key(p)
            && s.adversaries.len() == 2
            && (s.adversaries[0]..=s.adversaries[1]).contains(p)
        {
            imgs.retain(|a| {
                let (w, h) = dims(a);
                h > w && w >= 300 && a.dict().contains_key(b"SMask".as_slice())
            });
            if !imgs.is_empty() {
                picks.push((
                    "Illustrations",
                    String::new(),
                    format!("Portrait {p:03}"),
                    0,
                ))
            }
        } else if !s.images.contains_key(p)
            && !s.source_page_notes.contains_key(p)
            && lines
                .iter()
                .any(|l| l.text.to_lowercase().starts_with("handout "))
        {
            picks.push(("Handouts", String::new(), format!("Handout {p:03}"), 0))
        }
        for (kind, id, name, i) in picks {
            let mut referenced = false;
            let mut need = false;
            for (j, n) in notes.iter_mut().enumerate() {
                let hit = if kind == "Maps" {
                    s.maps.get(&id).map_or_else(
                        || {
                            MAP.captures_iter(&n.body).any(|c| c[1] == id)
                                || n.start <= *p && *p <= n.end && n.kind == "scene"
                        },
                        |v| v.contains(&n.name),
                    )
                } else {
                    matches!(kind, "Illustrations" | "Handouts")
                        && matches!(n.kind, "character" | "item" | "handout")
                        && (n.name.starts_with(&name) || !id.is_empty() && n.name == id)
                };
                if hit {
                    referenced = true;
                    need |= selected[j];
                    if kind == "Maps" {
                        n.maps.insert(id.clone());
                    }
                }
            }
            if !referenced && kind == "Maps" {
                warnings.push(format!("PDF {p} unassigned map {id}"))
            }
            if !need && !selected.iter().all(|v| *v) {
                continue;
            }
            let Some(img) = imgs.get(i) else {
                warnings.push(format!("PDF {p} no native image for {name}"));
                continue;
            };
            let mask = if matches!(kind, "Illustrations" | "Handouts") {
                img.dict().get::<Stream>(b"SMask".as_slice())
            } else {
                None
            };
            let jpeg = kind == "Illustrations"
                && mask.is_none()
                && matches!(img.filters(), [hayro_syntax::Filter::DctDecode]);
            let (w, h, data) = if jpeg {
                let (w, h) = dims(img);
                (w as u32, h as u32, img.raw_data().into_owned())
            } else {
                match illustration_pixels(img, mask.as_ref()) {
                    Ok(v) => v,
                    Err(e) => {
                        warnings.push(format!("PDF {p} {name} image failed: {e}"));
                        continue;
                    }
                }
            };
            let mut hash = DefaultHasher::new();
            (jpeg, w, h, &data).hash(&mut hash);
            let key = hash.finish();
            let path = if let Some(old) = seen.get(&key) {
                result[*old].pages.push(*p);
                result[*old].path.clone()
            } else {
                let ext = if jpeg { "jpg" } else { "png" };
                let path = format!("{root}/Assets/{kind}/{}.{ext}", safe(&name));
                if jpeg {
                    let file = out.join(&path);
                    fs::create_dir_all(file.parent().unwrap())?;
                    crate::progress::write(file, &data)?;
                } else {
                    save(&out.join(&path), w, h, &data)?;
                }
                seen.insert(key, result.len());
                path
            };
            if matches!(kind, "Illustrations" | "Handouts") {
                for n in notes.iter_mut().filter(|n| {
                    matches!(n.kind, "character" | "item" | "handout")
                        && (n.name.starts_with(&name) || !id.is_empty() && n.name == id)
                }) {
                    n.pics.push(path.clone())
                }
            }
            if !result.iter().any(|a| a.path == path && a.id == id) {
                result.push(Asset {
                    path,
                    pages: vec![*p],
                    kind,
                    id,
                    who: name,
                })
            }
        }
    }
    Ok(result)
}
