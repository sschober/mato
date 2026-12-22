//! the first page of a PDF as a Form XObject (`x X pdf: pdfpic`): reads
//! classic cross-reference tables and cross-reference streams with object
//! streams, copies the objects the page's resources reach, renumbered

use std::collections::{HashMap, HashSet};

use super::document::{decompress, Document};

fn ws(d: &[u8], i: usize) -> usize {
    let mut p = i;
    while p < d.len() && matches!(d[p], b' ' | b'\t' | b'\r' | b'\n') {
        p += 1;
    }
    p
}

use super::{find, find_from};

/// an unsigned number after white space: value and end
fn parse_uint(d: &[u8], pos: usize) -> Option<(usize, usize)> {
    let i = ws(d, pos);
    if i >= d.len() || !d[i].is_ascii_digit() {
        return None;
    }
    let mut j = i;
    while j < d.len() && d[j].is_ascii_digit() {
        j += 1;
    }
    let v = std::str::from_utf8(&d[i..j]).ok()?.parse().ok()?;
    Some((v, j))
}

fn parse_signed_float(d: &[u8], pos: usize) -> Option<(f64, usize)> {
    let mut i = ws(d, pos);
    if i >= d.len() {
        return None;
    }
    let start = i;
    if d[i] == b'-' {
        i += 1;
    }
    while i < d.len() && (d[i].is_ascii_digit() || d[i] == b'.') {
        i += 1;
    }
    if i == start {
        return None;
    }
    let s = std::str::from_utf8(&d[start..i]).ok()?;
    if s == "." || s == "-." || s == "-" {
        return None;
    }
    Some((s.parse().ok()?, i))
}

/// the object number of the first `N G R` after `/Key`
fn dict_ref(dict: &[u8], key: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(ki) = find_from(dict, from, key) {
        let ak = ki + key.len();
        if ak >= dict.len() {
            break;
        }
        if !matches!(dict[ak], b' ' | b'\t' | b'\r' | b'\n') {
            from = ki + 1;
            continue;
        }
        let Some((n, e1)) = parse_uint(dict, ak) else {
            from = ki + 1;
            continue;
        };
        let Some((_, e2)) = parse_uint(dict, e1) else {
            from = ki + 1;
            continue;
        };
        let after = ws(dict, e2);
        if after < dict.len() && dict[after] == b'R' {
            return Some(n);
        }
        from = ki + 1;
    }
    None
}

/// the first `N G R` of `/Key [N G R …]`
fn dict_first_array_ref(dict: &[u8], key: &[u8]) -> Option<usize> {
    let ki = find(dict, key)?;
    let mut i = ws(dict, ki + key.len());
    if i >= dict.len() || dict[i] != b'[' {
        return None;
    }
    i += 1;
    let (n, e1) = parse_uint(dict, i)?;
    let (_, e2) = parse_uint(dict, e1)?;
    let after = ws(dict, e2);
    (after < dict.len() && dict[after] == b'R').then_some(n)
}

/// the inside of `/Key << … >>`
fn dict_sub_dict<'a>(dict: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let ki = find(dict, key)?;
    let mut i = ws(dict, ki + key.len());
    if i + 1 >= dict.len() || dict[i] != b'<' || dict[i + 1] != b'<' {
        return None;
    }
    i += 2;
    let start = i;
    let mut depth = 1usize;
    while i + 1 < dict.len() {
        if dict[i] == b'<' && dict[i + 1] == b'<' {
            depth += 1;
            i += 2;
        } else if dict[i] == b'>' && dict[i + 1] == b'>' {
            depth -= 1;
            if depth == 0 {
                return Some(&dict[start..i]);
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    None
}

fn parse_media_box(dict: &[u8]) -> Option<[f64; 4]> {
    let ki = find(dict, b"/MediaBox")?;
    let mut i = ws(dict, ki + 9);
    if i >= dict.len() || dict[i] != b'[' {
        return None;
    }
    i += 1;
    let mut vals = [0.0; 4];
    for v in &mut vals {
        let (f, e) = parse_signed_float(dict, i)?;
        *v = f;
        i = e;
    }
    Some(vals)
}

type Offsets = HashMap<usize, usize>;

/// /Length, direct or `N G R`
fn resolve_length(data: &[u8], dict: &[u8], offsets: &Offsets) -> usize {
    let Some(li) = find(dict, b"/Length") else { return 0 };
    let Some((v1, e1)) = parse_uint(dict, li + 7) else { return 0 };
    let Some((_, e2)) = parse_uint(dict, e1) else { return v1 };
    let after = ws(dict, e2);
    if after < dict.len() && dict[after] == b'R' {
        let Some(&off) = offsets.get(&v1) else { return 0 };
        let Some(kw) = find_from(data, off, b"obj") else { return 0 };
        return parse_uint(data, kw + 3).map_or(0, |r| r.0);
    }
    v1
}

/// `/Length N G R` or `/Length N` as `/Length actual`
fn patch_length(dict: &[u8], actual: usize) -> Vec<u8> {
    let Some(li) = find(dict, b"/Length") else { return dict.to_vec() };
    let ak = li + 7;
    let Some((_, e1)) = parse_uint(dict, ak) else { return dict.to_vec() };
    let rest = match parse_uint(dict, e1) {
        None => &dict[e1..],
        Some((_, e2)) => {
            let after = ws(dict, e2);
            if after < dict.len() && dict[after] == b'R' {
                &dict[after + 1..]
            } else {
                &dict[e1..]
            }
        }
    };
    let mut out = dict[..ak].to_vec();
    out.extend_from_slice(format!(" {actual}").as_bytes());
    out.extend_from_slice(rest);
    out
}

fn ends_ref(text: &[u8], after_r: usize) -> bool {
    after_r >= text.len() || !(text[after_r] == b'_' || text[after_r].is_ascii_alphanumeric())
}

/// the object numbers of all `N 0 R` in text
fn collect_refs(text: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if !text[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let saved = i;
        let Some((n, e1)) = parse_uint(text, i) else {
            i += 1;
            continue;
        };
        let Some((_, e2)) = parse_uint(text, e1) else {
            i = e1;
            continue;
        };
        let after = ws(text, e2);
        if after < text.len() && text[after] == b'R' && ends_ref(text, after + 1) && n > 0 {
            out.push(n);
            i = after + 1;
            continue;
        }
        i = if e1 > saved { e1 } else { saved + 1 };
    }
    out
}

/// the text with its references renumbered
fn remap_refs(text: &[u8], map: &HashMap<usize, usize>) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if !text[i].is_ascii_digit() {
            out.push(text[i]);
            i += 1;
            continue;
        }
        let saved = i;
        let Some((n, e1)) = parse_uint(text, i) else {
            out.push(text[i]);
            i += 1;
            continue;
        };
        let Some((_, e2)) = parse_uint(text, e1) else {
            out.extend_from_slice(&text[saved..e1]);
            i = e1;
            continue;
        };
        let after = ws(text, e2);
        if after < text.len() && text[after] == b'R' && ends_ref(text, after + 1) {
            match map.get(&n) {
                Some(new) => out.extend_from_slice(format!("{new} 0 R").as_bytes()),
                None => out.extend_from_slice(&text[saved..after + 1]),
            }
            i = after + 1;
            continue;
        }
        out.extend_from_slice(&text[saved..e1]);
        i = e1;
    }
    out
}

struct ObjData<'a> {
    dict: &'a [u8],
    stream: Option<&'a [u8]>,
    flate: bool,
    actual_len: usize,
}

/// a dictionary object, with its stream if it has one; None for others
fn read_dict_obj<'a>(data: &'a [u8], offset: usize, offsets: &Offsets) -> Option<ObjData<'a>> {
    let kw = find_from(data, offset, b"obj")?;
    let mut i = ws(data, kw + 3);
    if i + 1 >= data.len() || data[i] != b'<' || data[i + 1] != b'<' {
        return None;
    }
    i += 2;
    let start = i;
    let mut depth = 1usize;
    while i + 1 < data.len() {
        if data[i] == b'<' && data[i + 1] == b'<' {
            depth += 1;
            i += 2;
        } else if data[i] == b'>' && data[i + 1] == b'>' {
            depth -= 1;
            if depth == 0 {
                break;
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    let dict = &data[start..i];
    i = ws(data, i + 2);
    if i + 6 <= data.len() && &data[i..i + 6] == b"stream" {
        i += 6;
        if data.get(i) == Some(&b'\r') {
            i += 1;
        }
        if data.get(i) == Some(&b'\n') {
            i += 1;
        }
        let len = resolve_length(data, dict, offsets);
        let end = if len > 0 { i + len } else { find_from(data, i, b"endstream").unwrap_or(data.len()) };
        let flate = find(dict, b"FlateDecode").is_some();
        return Some(ObjData { dict, stream: Some(&data[i.min(data.len())..end.min(data.len())]), flate, actual_len: len });
    }
    Some(ObjData { dict, stream: None, flate: false, actual_len: 0 })
}

/// what a non-dictionary object holds (array, number, name)
fn read_literal_obj(data: &[u8], offset: usize) -> Option<&[u8]> {
    let kw = find_from(data, offset, b"obj")?;
    let start = ws(data, kw + 3);
    if start + 1 < data.len() && data[start] == b'<' && data[start + 1] == b'<' {
        return None;
    }
    let mut e = find_from(data, start, b"endobj")?;
    while e > start && matches!(data[e - 1], b' ' | b'\t' | b'\r' | b'\n') {
        e -= 1;
    }
    Some(&data[start..e])
}

/// a classic cross-reference table: the offsets, and the root's number
fn parse_xref(data: &[u8], xref_offset: usize, offsets: &mut Offsets) -> Result<usize, &'static str> {
    let mut i = xref_offset;
    if let Some(xi) = find_from(data, i, b"xref") {
        i = ws(data, xi + 4);
    }
    while i < data.len() {
        let Some((first, e1)) = parse_uint(data, i) else { break };
        let Some((count, e2)) = parse_uint(data, e1) else { break };
        i = ws(data, e2);
        for k in 0..count {
            if i + 20 > data.len() {
                break;
            }
            let entry = &data[i..i + 20];
            let off = std::str::from_utf8(&entry[..10]).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            if entry[17] == b'n' {
                offsets.insert(first + k, off);
            }
            i += 20;
        }
        i = ws(data, i);
        if i + 7 <= data.len() && &data[i..i + 7] == b"trailer" {
            break;
        }
    }
    let tpos = find_from(data, xref_offset, b"trailer").ok_or("NoTrailer")?;
    let td = find_from(data, tpos, b"<<").ok_or("NoTrailer")?;
    dict_ref(&data[td..], b"/Root").ok_or("NoRoot")
}

fn parse_w_array(dict: &[u8]) -> Option<[usize; 3]> {
    let ki = find(dict, b"/W")?;
    let mut i = ws(dict, ki + 2);
    if i >= dict.len() || dict[i] != b'[' {
        return None;
    }
    i += 1;
    let mut w = [0; 3];
    for v in &mut w {
        let (n, e) = parse_uint(dict, i)?;
        *v = n;
        i = e;
    }
    Some(w)
}

/// an object in an object stream: the stream's number, its index there
type Type2 = HashMap<usize, (usize, usize)>;

/// a cross-reference stream: offsets, entries in object streams, and the
/// root's number
fn parse_xref_stream(data: &[u8], xref_offset: usize, offsets: &mut Offsets, type2: &mut Type2) -> Result<usize, String> {
    let obj = read_dict_obj(data, xref_offset, &HashMap::new()).ok_or("NoTrailer")?;
    let stream = obj.stream.ok_or("NoTrailer")?;
    let root = dict_ref(obj.dict, b"/Root").ok_or("NoRoot")?;
    let w = parse_w_array(obj.dict).ok_or("NoTrailer")?;
    let entry_size = w[0] + w[1] + w[2];
    if entry_size == 0 {
        return Err("NoTrailer".into());
    }
    let size = find(obj.dict, b"/Size").map_or(0, |ki| parse_uint(obj.dict, ki + 5).map_or(0, |r| r.0));
    let raw = if obj.flate { decompress(stream)? } else { stream.to_vec() };
    let num_entries = raw.len() / entry_size;
    let mut obj_numbers = vec![0usize; num_entries];
    let mut mapped = 0;
    if let Some(ki) = find(obj.dict, b"/Index") {
        let mut i = ws(obj.dict, ki + 6);
        if i < obj.dict.len() && obj.dict[i] == b'[' {
            i += 1;
            while mapped < num_entries {
                let Some((first, e1)) = parse_uint(obj.dict, i) else { break };
                let Some((count, e2)) = parse_uint(obj.dict, e1) else { break };
                i = e2;
                for k in 0..count {
                    if mapped >= num_entries {
                        break;
                    }
                    obj_numbers[mapped] = first + k;
                    mapped += 1;
                }
            }
        }
    }
    if mapped == 0 {
        let n = num_entries.min(size);
        for (k, o) in obj_numbers.iter_mut().enumerate().take(n) {
            *o = k;
        }
        mapped = n;
    }
    let mut pos = 0;
    for &num in obj_numbers.iter().take(mapped) {
        if pos + entry_size > raw.len() {
            break;
        }
        let mut field = |n: usize, init: usize| {
            let mut v = init;
            for _ in 0..n {
                v = (v << 8) | raw[pos] as usize;
                pos += 1;
            }
            v
        };
        let t = field(w[0], usize::from(w[0] == 0));
        let f2 = field(w[1], 0);
        let f3 = field(w[2], 0);
        match t {
            1 => {
                offsets.insert(num, f2);
            }
            2 => {
                type2.insert(num, (f2, f3));
            }
            _ => {}
        }
    }
    Ok(root)
}

/// the objects in object streams as `N 0 obj … endobj` blocks, to be
/// appended to the file at `base`, their offsets recorded
fn extract_object_streams(data: &[u8], base: usize, offsets: &mut Offsets, type2: &Type2) -> Result<Vec<u8>, String> {
    let mut extra = Vec::new();
    let streams: HashSet<usize> = type2.values().map(|v| v.0).collect();
    for sn in streams {
        let Some(&off) = offsets.get(&sn) else { continue };
        let Some(obj) = read_dict_obj(data, off, offsets) else { continue };
        let Some(bytes) = obj.stream else { continue };
        let Some(ki) = find(obj.dict, b"/N") else { continue };
        let n = parse_uint(obj.dict, ki + 2).map_or(0, |r| r.0);
        let Some(ki) = find(obj.dict, b"/First") else { continue };
        let first = parse_uint(obj.dict, ki + 6).map_or(0, |r| r.0);
        let raw = if obj.flate { decompress(bytes)? } else { bytes.to_vec() };
        let mut hdr_offsets = vec![0usize; n];
        let mut hp = 0;
        for o in hdr_offsets.iter_mut() {
            let Some((_, e1)) = parse_uint(&raw, hp) else { break };
            let Some((v, e2)) = parse_uint(&raw, e1) else { break };
            *o = first + v;
            hp = e2;
        }
        for (&num, &(s, idx)) in type2 {
            if s != sn || idx >= n {
                continue;
            }
            let start = hdr_offsets[idx];
            let end = if idx + 1 < n { hdr_offsets[idx + 1] } else { raw.len() };
            if start > end || end > raw.len() {
                continue;
            }
            offsets.insert(num, base + extra.len());
            extra.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            extra.extend_from_slice(&raw[start..end]);
            extra.extend_from_slice(b"\nendobj\n");
        }
    }
    Ok(extra)
}

fn find_startxref(data: &[u8]) -> Result<usize, &'static str> {
    let mut i = data.len().saturating_sub(1024);
    while let Some(f) = find_from(data, i, b"startxref") {
        if let Some((v, _)) = parse_uint(data, f + 9) {
            return Ok(v);
        }
        i = f + 1;
    }
    Err("NoStartxref")
}

/// the version in a PDF's header, `%PDF-1.7`
fn header_version(data: &[u8]) -> Option<(u8, u8)> {
    let i = find(&data[..data.len().min(1024)], b"%PDF-")?;
    let v = data.get(i + 5..i + 8)?;
    (v[0].is_ascii_digit() && v[1] == b'.' && v[2].is_ascii_digit()).then(|| (v[0] - b'0', v[2] - b'0'))
}

/// the form's object number and its box
pub fn embed_first_page(doc: &mut Document, path: &str) -> Result<(usize, [f64; 4]), String> {
    let file = std::fs::read(path).map_err(|e| e.to_string())?;
    if file.len() > 64 * 1024 * 1024 {
        return Err("StreamTooLong".into());
    }
    // its objects may use anything of its version
    if let Some(v) = header_version(&file) {
        doc.require_version(v);
    }
    let mut offsets = Offsets::new();
    let mut type2 = Type2::new();
    let xref = find_startxref(&file)?;
    let root = match parse_xref(&file, xref, &mut offsets) {
        Ok(r) => r,
        Err(_) => {
            offsets.clear();
            parse_xref_stream(&file, xref, &mut offsets, &mut type2)?
        }
    };
    let extra = extract_object_streams(&file, file.len(), &mut offsets, &type2)?;
    let data: Vec<u8> = if extra.is_empty() { file } else { [file, extra].concat() };
    let data = &data[..];
    let bad = || "BadPdf".to_string();
    let get = |n: usize| offsets.get(&n).copied().ok_or_else(bad);

    let cat = read_dict_obj(data, get(root)?, &offsets).ok_or_else(bad)?;
    let pages_num = dict_ref(cat.dict, b"/Pages").ok_or_else(bad)?;
    let pages = read_dict_obj(data, get(pages_num)?, &offsets).ok_or_else(bad)?;
    let page_num = dict_first_array_ref(pages.dict, b"/Kids").or_else(|| dict_ref(pages.dict, b"/Kids")).ok_or_else(bad)?;
    let page = read_dict_obj(data, get(page_num)?, &offsets).ok_or_else(bad)?;
    let bbox = parse_media_box(page.dict).ok_or_else(bad)?;
    let cont_num = dict_ref(page.dict, b"/Contents").or_else(|| dict_first_array_ref(page.dict, b"/Contents")).ok_or_else(bad)?;
    let cont = read_dict_obj(data, get(cont_num)?, &offsets).ok_or_else(bad)?;
    let cont_bytes = cont.stream.ok_or_else(bad)?;
    let res_dict: &[u8] = dict_sub_dict(page.dict, b"/Resources")
        .or_else(|| {
            let rn = dict_ref(page.dict, b"/Resources")?;
            Some(read_dict_obj(data, *offsets.get(&rn)?, &offsets)?.dict)
        })
        .unwrap_or_default();

    // the objects the resources reach, breadth first
    let mut needed: Vec<usize> = Vec::new();
    let mut seen = HashSet::new();
    for n in collect_refs(res_dict) {
        if seen.insert(n) {
            needed.push(n);
        }
    }
    let mut qi = 0;
    while qi < needed.len() {
        let src = needed[qi];
        qi += 1;
        let Some(&off) = offsets.get(&src) else { continue };
        let text = match read_dict_obj(data, off, &offsets) {
            Some(o) => o.dict,
            None => match read_literal_obj(data, off) {
                Some(t) => t,
                None => continue,
            },
        };
        for n in collect_refs(text) {
            if seen.insert(n) {
                needed.push(n);
            }
        }
    }

    let mut map = HashMap::new();
    let mut next = doc.next_obj_num();
    for &src in &needed {
        let Some(&off) = offsets.get(&src) else { continue };
        if read_dict_obj(data, off, &offsets).is_some() || read_literal_obj(data, off).is_some() {
            map.insert(src, next);
            next += 1;
        }
    }
    for &src in &needed {
        let Some(&off) = offsets.get(&src) else { continue };
        if let Some(o) = read_dict_obj(data, off, &offsets) {
            let patched = if o.stream.is_some() { patch_length(o.dict, o.actual_len) } else { o.dict.to_vec() };
            doc.add_raw(remap_refs(&patched, &map), o.stream.map(<[u8]>::to_vec));
        } else if let Some(lit) = read_literal_obj(data, off) {
            doc.add_literal(remap_refs(lit, &map));
        }
    }

    let new_res = remap_refs(res_dict, &map);
    let len = if cont.actual_len > 0 { cont.actual_len } else { cont_bytes.len() };
    let mut form = format!("/Type /XObject\n/Subtype /Form\n/BBox [{:.3} {:.3} {:.3} {:.3}]\n/Resources <<\n", bbox[0], bbox[1], bbox[2], bbox[3]).into_bytes();
    form.extend_from_slice(&new_res);
    form.extend_from_slice(b"\n>>");
    if cont.flate {
        form.extend_from_slice(b"\n/Filter /FlateDecode");
    }
    form.extend_from_slice(format!("\n/Length {len}").as_bytes());
    let num = doc.add_raw(form, Some(cont_bytes.to_vec()));
    Ok((num, bbox))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_found_and_renumbered() {
        let t = b"/Font << /F1 5 0 R /F2 12 0 R >> /Name 3 0 Rx";
        assert_eq!(collect_refs(t), vec![5, 12]);
        let map: HashMap<usize, usize> = [(5, 40), (12, 41)].into_iter().collect();
        assert_eq!(remap_refs(t, &map), b"/Font << /F1 40 0 R /F2 41 0 R >> /Name 3 0 Rx".to_vec());
        assert_eq!(patch_length(b"/Length 7 0 R /Filter /FlateDecode", 99), b"/Length 99 /Filter /FlateDecode".to_vec());
    }
}
