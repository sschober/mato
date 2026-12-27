//! PNG, JPEG, WebP and GIF pictures as PDFs, made once and kept in the cache
//! directory (never next to the picture). A JPEG goes in as it is; a
//! photo is turned upright by its EXIF orientation, as browsers do. A
//! style sheet may have them no finer than they need to be (`fit`).
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

/// what the names of these PDFs end with
pub const SUFFIX: &str = ".picture.pdf";

#[must_use]
pub fn is_raster(path: &str) -> bool {
    let p = path.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif"].iter().any(|e| p.ends_with(e))
}

/// the pictures the PDFs of this run were made of, by the PDFs' file names
static SOURCES: Mutex<Option<HashMap<std::ffi::OsString, PathBuf>>> = Mutex::new(None);

/// the PDF of the picture at `path`
pub fn to_pdf(path: &str) -> Result<String, String> {
    let source = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    let out = crate::bincache::dir().unwrap_or_else(std::env::temp_dir).join(name(&source));
    if !newer(&out, &source) {
        let data = std::fs::read(&source).map_err(|e| e.to_string())?;
        if data.starts_with(b"RIFF") {
            let (picture, lossy) = webp(&data)?;
            through_file(&encoded(&picture, lossy, 92)?, 1, &out)?;
        } else {
            save(crate::diagram::svg_to_pdf(&svg(&data, &source, None)?, None)?, &out)?;
        }
    }
    if let (Some(n), Ok(mut all)) = (out.file_name(), SOURCES.lock()) {
        all.get_or_insert_default().insert(n.into(), source);
    }
    Ok(out.to_string_lossy().into_owned())
}

/// the picture that `made`, a PDF, was made of in this run
#[must_use]
pub fn source(made: &Path) -> Option<PathBuf> {
    SOURCES.lock().ok().and_then(|all| all.as_ref()?.get(made.file_name()?).cloned())
}

/// was `made` written after `source`?
pub(crate) fn newer(made: &Path, source: &Path) -> bool {
    let time = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    time(made).zip(time(source)).is_some_and(|(m, s)| m > s)
}

fn save(pdf: Vec<u8>, out: &Path) -> Result<(), String> {
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
    }
    // a name of its own first: another run may be reading
    let tmp = own_name(out, "tmp");
    std::fs::write(&tmp, pdf).and_then(|()| std::fs::rename(&tmp, out)).map_err(|e| format!("cannot write {}: {e}", out.display()))
}

/// a name beside `out` that no other thread or run has
fn own_name(out: &Path, ending: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    out.with_extension(format!("{}-{}.{ending}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)))
}

/// the PDF of a picture that is not in a file yet
fn through_file(picture: &[u8], turn: u16, out: &Path) -> Result<(), String> {
    let tmp = own_name(out, "picture");
    if let Some(d) = tmp.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
    }
    std::fs::write(&tmp, picture).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    let pdf = svg(picture, &tmp, Some(turn)).and_then(|s| crate::diagram::svg_to_pdf(&s, None));
    let _ = std::fs::remove_file(&tmp);
    save(pdf?, out)
}

/// a WebP picture, upright, and whether it is a photo: compressed with
/// losses and without transparent parts
fn webp(data: &[u8]) -> Result<(DynamicImage, bool), String> {
    let mut d = image::codecs::webp::WebPDecoder::new(Cursor::new(data)).map_err(|e| e.to_string())?;
    let turn = d.orientation().map_err(|e| e.to_string())?;
    let mut picture = DynamicImage::from_decoder(d).map_err(|e| e.to_string())?;
    picture.apply_orientation(turn);
    let lossless = memchr::memmem::find(&data[..data.len().min(4096)], b"VP8L").is_some();
    let photo = !lossless && !picture.color().has_alpha();
    Ok((picture, photo))
}

/// as a JPEG (a photo) or a PNG
fn encoded(p: &DynamicImage, photo: bool, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let done = if photo {
        p.write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality))
    } else {
        p.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
    };
    done.map_err(|e| e.to_string())?;
    Ok(out)
}

/// `made`, a PDF of [`to_pdf`], with a picture that is `width` pixels
/// wide; None: it is not much finer than that, and stays
pub fn fit(made: &str, width: u32) -> Result<Option<String>, String> {
    let made = Path::new(made);
    let (Some(source), true) = (source(made), width > 0) else { return Ok(None) };
    let data = std::fs::read(&source).map_err(|e| e.to_string())?;
    let is_webp = data.starts_with(b"RIFF");
    let (across, turn) = if is_webp {
        let mut d = image::codecs::webp::WebPDecoder::new(Cursor::new(&data)).map_err(|e| e.to_string())?;
        let turned = d.orientation().is_ok_and(|o| o.to_exif() >= 5);
        (if turned { d.dimensions().1 } else { d.dimensions().0 }, 1)
    } else {
        let (w, h, turn) = dimensions(&data)?;
        (if turn >= 5 { h } else { w }, turn)
    };
    // (a little finer does no harm, and a picture gets no better by this)
    if f64::from(across) <= f64::from(width) * 1.25 {
        return Ok(None);
    }
    let stem = made.to_string_lossy();
    let out = PathBuf::from(format!("{}.{width}{SUFFIX}", stem.strip_suffix(SUFFIX).unwrap_or(&stem)));
    if !newer(&out, &source) {
        let (picture, photo) = if is_webp {
            webp(&data)?
        } else {
            let mut r = ImageReader::new(Cursor::new(&data)).with_guessed_format().map_err(|e| e.to_string())?;
            r.no_limits();
            (r.decode().map_err(|e| e.to_string())?, data.starts_with(&[0xFF, 0xD8]))
        };
        let k = f64::from(width) / f64::from(across);
        let size = |n: u32| ((f64::from(n) * k).round() as u32).max(1);
        let small = smaller(&picture, size(picture.width()), size(picture.height()));
        through_file(&encoded(&small, photo, 85)?, turn, &out)?;
    }
    // (a drawing with few colors can be larger with fewer pixels)
    let length = |p: &Path| p.metadata().map_or(u64::MAX, |m| m.len());
    Ok((length(&out) < length(made)).then(|| out.to_string_lossy().into_owned()))
}

/// scaled down, in 8 bits to the color
fn smaller(p: &DynamicImage, w: u32, h: u32) -> DynamicImage {
    use image::imageops::{resize, FilterType::CatmullRom};
    if p.color().has_alpha() {
        // (what cannot be seen has a color, too, which must not shine through)
        let mut p = p.to_rgba8();
        for px in p.pixels_mut() {
            let a = u32::from(px.0[3]);
            px.0[..3].iter_mut().for_each(|c| *c = ((u32::from(*c) * a + 127) / 255) as u8);
        }
        let mut p = resize(&p, w, h, CatmullRom);
        for px in p.pixels_mut() {
            let a = u32::from(px.0[3]).max(1);
            px.0[..3].iter_mut().for_each(|c| *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8);
        }
        p.into()
    } else if p.color().has_color() {
        match p.as_rgb8() {
            Some(p) => resize(p, w, h, CatmullRom).into(),
            None => resize(&p.to_rgb8(), w, h, CatmullRom).into(),
        }
    } else {
        resize(&p.to_luma8(), w, h, CatmullRom).into()
    }
}

/// width and height in pixels of the picture as it is shown, also of an
/// SVG; None: mato cannot tell
#[must_use]
pub fn size(path: &Path) -> Option<(f64, f64)> {
    use std::io::Read;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return crate::diagram::svg_size(path).map(|(w, h)| (w / 0.75, h / 0.75));
    }
    let mut data = Vec::new();
    // (a photo may have a small one in front of its size)
    std::fs::File::open(path).ok()?.take(1 << 20).read_to_end(&mut data).ok()?;
    let (w, h, turn) = if data.starts_with(b"RIFF") {
        let (w, h) = ImageReader::new(Cursor::new(&data)).with_guessed_format().ok()?.into_dimensions().ok()?;
        (w, h, 1)
    } else {
        dimensions(&data).ok()?
    };
    let (w, h) = if turn >= 5 { (h, w) } else { (w, h) };
    Some((f64::from(w), f64::from(h)))
}

fn name(source: &Path) -> PathBuf {
    use std::hash::Hasher;
    let mut h = crate::font::Fnv::default();
    h.write(source.as_os_str().as_encoded_bytes());
    let stem = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    PathBuf::from(format!("{stem}.{:016x}{SUFFIX}", h.finish()))
}

/// width, height and EXIF orientation of a PNG, a GIF or a JPEG
fn dimensions(data: &[u8]) -> Result<(u32, u32, u16), String> {
    let (w, h, turn) = if data.starts_with(b"\x89PNG") {
        let n = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        (n(16).unwrap_or(0), n(20).unwrap_or(0), 1)
    } else if data.starts_with(b"GIF8") {
        let n = |at: usize| data.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        (n(6).into(), n(8).into(), 1)
    } else if data.starts_with(&[0xFF, 0xD8]) {
        jpeg(data).ok_or("not a JPEG mato can read")?
    } else {
        return Err("neither PNG, JPEG, WebP nor GIF".into());
    };
    if w == 0 || h == 0 {
        return Err("a picture without a size".into());
    }
    Ok((w, h, turn))
}

/// the picture, upright, as the only thing in an SVG; `turn`: its
/// orientation, if it does not say so itself
fn svg(data: &[u8], source: &Path, turn: Option<u16>) -> Result<String, String> {
    let (w, h, own) = dimensions(data)?;
    let turn = turn.unwrap_or(own);
    let matrix = match turn {
        2 => format!("-1 0 0 1 {w} 0"),
        3 => format!("-1 0 0 -1 {w} {h}"),
        4 => format!("1 0 0 -1 0 {h}"),
        5 => "0 1 1 0 0 0".into(),
        6 => format!("0 1 -1 0 {h} 0"),
        7 => format!("0 -1 -1 0 {h} {w}"),
        8 => format!("0 -1 1 0 0 {w}"),
        _ => "1 0 0 1 0 0".into(),
    };
    let (pw, ph) = if turn >= 5 { (h, w) } else { (w, h) };
    let href = source.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{pw}\" height=\"{ph}\"><image transform=\"matrix({matrix})\" width=\"{w}\" height=\"{h}\" href=\"{href}\"/></svg>"
    ))
}

/// width, height and EXIF orientation (1 to 8, 1: upright)
fn jpeg(d: &[u8]) -> Option<(u32, u32, u16)> {
    let be = |at: usize| Some(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]));
    let mut turn = 1;
    let mut at = 2;
    loop {
        if *d.get(at)? != 0xFF {
            return None;
        }
        let kind = *d.get(at + 1)?;
        if kind == 0xFF {
            at += 1;
            continue;
        }
        let len = usize::from(be(at + 2)?);
        match kind {
            0xE1 => turn = orientation(d.get(at + 4..at + 2 + len)?).unwrap_or(turn),
            0xC0..=0xCF if !matches!(kind, 0xC4 | 0xC8 | 0xCC) => {
                return Some((be(at + 7)?.into(), be(at + 5)?.into(), turn));
            }
            _ => {}
        }
        at += 2 + len;
    }
}

fn orientation(app1: &[u8]) -> Option<u16> {
    let t = app1.strip_prefix(b"Exif\0\0")?;
    let little = t.starts_with(b"II");
    let n = |at: usize, len: usize| {
        let b = t.get(at..at.checked_add(len)?)?;
        let add = |v: usize, c: &u8| v << 8 | usize::from(*c);
        Some(if little { b.iter().rev().fold(0, add) } else { b.iter().fold(0, add) })
    };
    let ifd = n(4, 4)?;
    (0..n(ifd, 2)?).find_map(|i| {
        let e = ifd + 2 + 12 * i;
        (n(e, 2)? == 0x0112).then(|| n(e + 8, 2)).flatten()
    }).and_then(|v| u16::try_from(v).ok()).filter(|v| (1..=8).contains(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_photo() {
        // SOI, an EXIF segment saying 6 (turn right), a frame of 40 x 30
        let mut exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0".to_vec();
        let mut d = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, exif.len() as u8 + 2];
        d.append(&mut exif);
        d.extend([0xFF, 0xC0, 0, 11, 8, 0, 30, 0, 40, 3, 0, 0, 0]);
        assert_eq!(jpeg(&d), Some((40, 30, 6)));
        let s = svg(&d, Path::new("/a&b.jpg"), None).unwrap();
        assert!(s.contains("width=\"30\" height=\"40\"><image") && s.contains("matrix(0 1 -1 0 30 0)") && s.contains("/a&amp;b.jpg"), "{s}");
        assert_eq!(dimensions(b"GIF89a\x2c\x01\xc8\0").unwrap(), (300, 200, 1));
        // cut off anywhere: an error, no panic
        for n in 0..d.len() {
            let _ = svg(&d[..n], Path::new("x"), None);
        }
    }

    #[test]
    fn webp_and_smaller_pictures() {
        let dir = std::env::temp_dir().join(format!("mato-raster-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // left half red, right half to be seen through (and green, if it could be seen)
        let p = image::RgbaImage::from_fn(400, 200, |x, _| if x < 200 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 255, 0, 0]) });
        let small = smaller(&p.clone().into(), 101, 50).to_rgba8();
        assert!(small.pixels().all(|p| p.0[1] == 0), "green shines through");
        for ending in ["webp", "png", "gif"] {
            let file = dir.join(format!("a.{ending}"));
            p.save(&file).unwrap();
            assert_eq!(size(&file), Some((400.0, 200.0)), "{ending}");
            let made = to_pdf(file.to_str().unwrap()).unwrap();
            assert_eq!(crate::pdf::picture_size(&made).map(|(w, h)| (w.round(), h.round())), Some((400.0, 200.0)), "{ending}");
            // (fine enough is left alone)
            assert_eq!(fit(&made, 350), Ok(None));
            let _ = std::fs::remove_file(made);
        }
        let photo = image::RgbImage::from_fn(800, 400, |x, y| image::Rgb([(x * y) as u8, (x * 7) as u8, (y * 3) as u8]));
        let file = dir.join("b.jpg");
        photo.save(&file).unwrap();
        let made = to_pdf(file.to_str().unwrap()).unwrap();
        let fitted = fit(&made, 200).unwrap().unwrap();
        assert_eq!(crate::pdf::picture_size(&fitted).map(|(w, h)| (w.round(), h.round())), Some((200.0, 100.0)));
        for f in [made, fitted] {
            let _ = std::fs::remove_file(f);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
