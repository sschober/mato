//! PNG and JPEG pictures as PDFs, made once and kept in the cache
//! directory (never next to the picture). A JPEG goes in as it is; a
//! photo is turned upright by its EXIF orientation, as browsers do.
use std::path::{Path, PathBuf};

/// what the names of these PDFs end with
pub const SUFFIX: &str = ".picture.pdf";

#[must_use]
pub fn is_raster(path: &str) -> bool {
    let p = path.to_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|e| p.ends_with(e))
}

/// the PDF of the picture at `path`
pub fn to_pdf(path: &str) -> Result<String, String> {
    let source = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    let out = crate::bincache::dir().unwrap_or_else(std::env::temp_dir).join(name(&source));
    let time = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    if time(&out).is_none_or(|t| time(&source).is_none_or(|s| s >= t)) {
        let data = std::fs::read(&source).map_err(|e| e.to_string())?;
        let pdf = crate::diagram::svg_to_pdf(&svg(&data, &source)?, None)?;
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
        }
        // a name of its own first: another run may be reading
        let tmp = out.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&tmp, pdf).and_then(|()| std::fs::rename(&tmp, &out)).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    }
    Ok(out.to_string_lossy().into_owned())
}

fn name(source: &Path) -> PathBuf {
    use std::hash::Hasher;
    let mut h = crate::font::Fnv::default();
    h.write(source.as_os_str().as_encoded_bytes());
    let stem = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    PathBuf::from(format!("{stem}.{:016x}{SUFFIX}", h.finish()))
}

/// the picture, upright, as the only thing in an SVG
fn svg(data: &[u8], source: &Path) -> Result<String, String> {
    let (w, h, turn) = if data.starts_with(b"\x89PNG") {
        let n = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        (n(16).unwrap_or(0), n(20).unwrap_or(0), 1)
    } else if data.starts_with(&[0xFF, 0xD8]) {
        jpeg(data).ok_or("not a JPEG mato can read")?
    } else {
        return Err("neither PNG nor JPEG".into());
    };
    if w == 0 || h == 0 {
        return Err("a picture without a size".into());
    }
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
        let s = svg(&d, Path::new("/a&b.jpg")).unwrap();
        assert!(s.contains("width=\"30\" height=\"40\"><image") && s.contains("matrix(0 1 -1 0 30 0)") && s.contains("/a&amp;b.jpg"), "{s}");
        // cut off anywhere: an error, no panic
        for n in 0..d.len() {
            let _ = svg(&d[..n], Path::new("x"));
        }
    }
}
