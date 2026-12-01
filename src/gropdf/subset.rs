//! Type 1 subsetting: only the glyphs a document uses, and the Subrs they
//! call, renumbered; the rest of the font program stays as it was

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::fonts::{resolve_uni_glyph_name, Type1FontData, STANDARD_ENCODING};

use super::{find, find_from};

fn find_byte_from(h: &[u8], from: usize, b: u8) -> Option<usize> {
    memchr::memchr(b, h.get(from..)?).map(|i| i + from)
}

/// hex digit values; 0xff for white space, 0xfe for anything else
const HEX: [u8; 256] = {
    let mut t = [0xfe; 256];
    let mut c = 0;
    while c < 256 {
        let b = c as u8;
        t[c] = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            b' ' | b'\t' | b'\r' | b'\n' => 0xff,
            _ => 0xfe,
        };
        c += 1;
    }
    t
};

/// is the encrypted part hex (PFA) rather than binary (PFB)?
fn is_hex(data: &[u8]) -> bool {
    for &b in data {
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            continue;
        }
        return b.is_ascii_hexdigit();
    }
    false
}

fn step(r: u16, c: u8) -> u16 {
    ((u32::from(c) + u32::from(r)) * 52845 + 22719) as u16
}

/// the decrypted eexec part, its four seed bytes included
fn decrypt_eexec(cipher: &[u8]) -> Result<Vec<u8>, String> {
    let mut r: u16 = 55665;
    if is_hex(cipher) {
        let mut out = Vec::with_capacity(cipher.len() / 2);
        let mut hi = 0u8;
        let mut have_hi = false;
        for &ch in cipher {
            let v = HEX[ch as usize];
            if v == 0xff {
                continue;
            }
            if v == 0xfe {
                return Err("InvalidType1Font".into());
            }
            if !have_hi {
                hi = v << 4;
                have_hi = true;
                continue;
            }
            have_hi = false;
            let b = hi | v;
            out.push(b ^ (r >> 8) as u8);
            r = step(r, b);
        }
        return Ok(out);
    }
    Ok(cipher
        .iter()
        .map(|&b| {
            let p = b ^ (r >> 8) as u8;
            r = step(r, b);
            p
        })
        .collect())
}

/// encrypted again, after four zero seed bytes, in binary
fn encrypt_eexec(plain: &[u8]) -> Vec<u8> {
    let mut r: u16 = 55665;
    let mut out = Vec::with_capacity(4 + plain.len());
    for &p in [0u8; 4].iter().chain(plain) {
        let c = p ^ (r >> 8) as u8;
        out.push(c);
        r = step(r, c);
    }
    out
}

fn decrypt_charstring(cs: &[u8], len_iv: usize) -> Result<Vec<u8>, String> {
    if cs.len() < len_iv {
        return Err("InvalidCharstring".into());
    }
    let mut r: u16 = 4330;
    let mut out = Vec::with_capacity(cs.len() - len_iv);
    for (i, &c) in cs.iter().enumerate() {
        let p = c ^ (r >> 8) as u8;
        r = step(r, c);
        if i >= len_iv {
            out.push(p);
        }
    }
    Ok(out)
}

/// encrypted after `len_iv` seed bytes "Deri…"
fn encrypt_charstring(plain: &[u8], len_iv: usize) -> Vec<u8> {
    const SEED: [u8; 4] = *b"Deri";
    let mut r: u16 = 4330;
    let mut out = Vec::with_capacity(len_iv + plain.len());
    for p in (0..len_iv).map(|i| SEED[i % 4]).chain(plain.iter().copied()) {
        let c = p ^ (r >> 8) as u8;
        out.push(c);
        r = step(r, c);
    }
    out
}

/// a charstring number at `pos`: value and length
fn parse_int(cs: &[u8], pos: usize) -> (i32, usize) {
    let at = |i: usize| i32::from(cs.get(pos + i).copied().unwrap_or(0));
    let b1 = at(0);
    match b1 {
        32..=246 => (b1 - 139, 1),
        247..=250 => ((b1 - 247) * 256 + at(1) + 108, 2),
        251..=254 => (-(b1 - 251) * 256 - at(1) - 108, 2),
        _ => ((at(1) << 24) | (at(2) << 16) | (at(3) << 8) | at(4), 5),
    }
}

fn append_int(buf: &mut Vec<u8>, n: i32) {
    if (-107..=107).contains(&n) {
        buf.push((n + 139) as u8);
    } else if (108..=1131).contains(&n) {
        let v = n - 108;
        buf.push((v / 256 + 247) as u8);
        buf.push(v.rem_euclid(256) as u8);
    } else if (-1131..=-108).contains(&n) {
        let v = -n - 108;
        buf.push((v / 256 + 251) as u8);
        buf.push(v.rem_euclid(256) as u8);
    } else {
        buf.push(255);
        buf.extend_from_slice(&n.to_be_bytes());
    }
}

struct Tracer<'a> {
    subrs: &'a [Option<&'a [u8]>],
    len_iv: usize,
    needed: BTreeSet<usize>,
}

impl Tracer<'_> {
    fn mark(&mut self, idx: i32) -> Result<(), String> {
        if idx < 0 {
            return Ok(());
        }
        let u = idx as usize;
        if u >= self.subrs.len() || !self.needed.insert(u) {
            return Ok(());
        }
        if let Some(enc) = self.subrs[u] {
            let plain = decrypt_charstring(enc, self.len_iv)?;
            self.trace(&plain)?;
        }
        Ok(())
    }

    /// the Subrs a charstring calls, and `h 4 callsubr`'s hint subr h,
    /// which subr 4 calls through OtherSubrs (as gropdf.pl assumes)
    fn trace(&mut self, cs: &[u8]) -> Result<(), String> {
        let mut pos = 0;
        let (mut last, mut prev): (Option<i32>, Option<i32>) = (None, None);
        while pos < cs.len() {
            let b = cs[pos];
            if b >= 32 {
                prev = last;
                let (v, n) = parse_int(cs, pos);
                last = Some(v);
                pos += n;
                continue;
            }
            if b == 10 {
                if let Some(idx) = last {
                    self.mark(idx)?;
                    if idx == 4 {
                        if let Some(p) = prev {
                            self.mark(p)?;
                        }
                    }
                }
            }
            last = None;
            prev = None;
            pos += if b == 12 { 2 } else { 1 };
        }
        Ok(())
    }
}

/// a charstring with its `callsubr` numbers renumbered
fn rewrite_callsubr(cs: &[u8], map: &HashMap<usize, usize>) -> Vec<u8> {
    let remap = |v: i32| -> i32 {
        if v < 0 {
            v
        } else {
            map.get(&(v as usize)).map_or(v, |&n| n as i32)
        }
    };
    let mut out = Vec::with_capacity(cs.len());
    let mut pos = 0;
    let (mut last, mut prev): (Option<i32>, Option<i32>) = (None, None);
    while pos < cs.len() {
        let b = cs[pos];
        if b >= 32 {
            if let Some(v) = prev {
                append_int(&mut out, v);
            }
            prev = last;
            let (v, n) = parse_int(cs, pos);
            last = Some(v);
            pos += n;
            continue;
        }
        match b {
            10 => {
                if let Some(old) = last {
                    if old == 4 {
                        if let Some(p) = prev {
                            append_int(&mut out, remap(p));
                        }
                    } else if let Some(p) = prev {
                        append_int(&mut out, p);
                    }
                    append_int(&mut out, remap(old));
                } else if let Some(p) = prev {
                    append_int(&mut out, p);
                }
                out.push(10);
                last = None;
                prev = None;
                pos += 1;
            }
            _ => {
                if let Some(p) = prev.take() {
                    append_int(&mut out, p);
                }
                if let Some(l) = last.take() {
                    append_int(&mut out, l);
                }
                out.push(b);
                pos += 1;
                if b == 12 && pos < cs.len() {
                    out.push(cs[pos]);
                    pos += 1;
                }
            }
        }
    }
    if let Some(p) = prev {
        append_int(&mut out, p);
    }
    if let Some(l) = last {
        append_int(&mut out, l);
    }
    out
}

/// the glyphs a seac composite needs: its base and accent
fn seac_components(cs: &[u8], out: &mut Vec<&'static str>) {
    let mut stack = [0i32; 32];
    let mut sp = 0usize;
    let mut i = 0;
    let add = |stack: &[i32; 32], sp: usize, out: &mut Vec<&'static str>| {
        if sp >= 2 {
            let (achar, bchar) = (stack[(sp - 1).min(31)], stack[(sp - 2).min(31)]);
            for c in [achar, bchar] {
                if (0..=255).contains(&c) {
                    if let Some(n) = STANDARD_ENCODING[c as usize] {
                        out.push(n);
                    }
                }
            }
        }
    };
    while i < cs.len() {
        let b = cs[i];
        if b >= 32 {
            let (v, n) = parse_int(cs, i);
            if sp < 32 {
                stack[sp] = v;
            }
            sp += 1;
            i += n;
        } else if b == 12 && i + 1 < cs.len() {
            if cs[i + 1] == 6 {
                add(&stack, sp, out);
            }
            i += 2;
            sp = 0;
        } else if b == 15 {
            add(&stack, sp, out);
            i += 1;
            sp = 0;
        } else {
            sp = 0;
            i += 1;
        }
    }
}

fn is_blank(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

/// the font with only the glyphs in `wanted` (and .notdef, and the parts
/// of seac composites)
pub fn subset(font: &Type1FontData, wanted: &HashSet<String>) -> Result<Type1FontData, String> {
    let mut needed: HashSet<String> = wanted.clone();
    let enc = &font.data[font.length1..font.length1 + font.length2];
    let full = decrypt_eexec(enc)?;
    if full.len() < 4 {
        return Err("InvalidType1Font".into());
    }
    let plain = &full[4..];

    let len_iv = find(plain, b"/lenIV ")
        .map(|p| {
            let after = p + 7;
            let eol = find_byte_from(plain, after, b'\n').unwrap_or(plain.len());
            let tok = trim(&plain[after..eol], b" \r");
            let sp = tok.iter().position(|&c| c == b' ').unwrap_or(tok.len());
            super::fonts::parse_uint(&tok[..sp]).map_or(4, |v| v as usize)
        })
        .unwrap_or(4);

    let cs_kw = find(plain, b"/CharStrings ").ok_or("NoCharStrings")?;
    let private = &plain[..cs_kw];
    let has = |s: &[u8]| find(private, s).is_some();
    let rd: &[u8] = if has(b" RD ") || has(b"\nRD ") { b"RD" } else { b"-|" };
    let nd: &[u8] = if has(b" ND\n") || has(b"\nND\n") { b"ND" } else { b"|-" };
    let np: &[u8] = if has(b" NP\n") || has(b"\nNP\n") { b"NP" } else { b"|" };

    // the Subrs: `dup i n RD <n bytes> NP`
    let mut raws: Vec<(usize, &[u8])> = Vec::new();
    let mut subrs_line_start: Option<usize> = None;
    let mut after_subrs = 0;
    let mut closer: &[u8] = b"def";
    if let Some(kw) = find(private, b"/Subrs ") {
        let mut sls = kw;
        while sls > 0 && plain[sls - 1] != b'\n' {
            sls -= 1;
        }
        subrs_line_start = Some(sls);
        let array = find_from(plain, kw, b"array").ok_or("InvalidSubrs")?;
        let mut p = array + 5;
        while p < plain.len() && matches!(plain[p], b' ' | b'\r' | b'\n') {
            p += 1;
        }
        loop {
            while p < plain.len() && is_blank(plain[p]) {
                p += 1;
            }
            if p >= plain.len() || !plain[p..].starts_with(b"dup ") {
                break;
            }
            p += 4;
            let Some(e) = find_byte_from(plain, p, b' ') else { break };
            let Some(idx) = super::fonts::parse_uint(&plain[p..e]) else { break };
            p = e + 1;
            let Some(e) = find_byte_from(plain, p, b' ') else { break };
            let Some(cnt) = super::fonts::parse_uint(&plain[p..e]) else { break };
            let cnt = cnt as usize;
            p = e + 1;
            p += rd.len() + 1;
            if p + cnt > plain.len() {
                break;
            }
            let s = &plain[p..p + cnt];
            p += cnt;
            while p < plain.len() && plain[p] == b' ' {
                p += 1;
            }
            p += np.len();
            while p < plain.len() && matches!(plain[p], b'\r' | b'\n') {
                p += 1;
            }
            raws.push((idx as usize, s));
        }
        let start = p.min(plain.len());
        while p < plain.len() && !matches!(plain[p], b'\n' | b'\r' | b' ') {
            p += 1;
        }
        closer = &plain[start..p.max(start)];
        while p < plain.len() && matches!(plain[p], b'\r' | b'\n') {
            p += 1;
        }
        after_subrs = p;
    }
    let max = raws.iter().map(|r| r.0).max().unwrap_or(0);
    let mut subrs: Vec<Option<&[u8]>> = vec![None; if raws.is_empty() { 0 } else { max + 1 }];
    for (i, s) in &raws {
        subrs[*i] = Some(s);
    }

    // the CharStrings: `/name n RD <n bytes> ND`
    let mut cs_line_start = cs_kw;
    while cs_line_start > 0 && plain[cs_line_start - 1] != b'\n' {
        cs_line_start -= 1;
    }
    let begin = find_from(plain, cs_kw, b"begin").ok_or("NoCharStrings")?;
    let mut p = begin + 5;
    while p < plain.len() && matches!(plain[p], b'\n' | b'\r' | b' ') {
        p += 1;
    }
    let mut glyphs: Vec<(&[u8], &[u8])> = Vec::new();
    while p < plain.len() {
        while p < plain.len() && plain[p] != b'/' {
            if plain[p] == b'e' {
                break;
            }
            p += 1;
        }
        if p >= plain.len() || plain[p] != b'/' {
            break;
        }
        p += 1;
        let Some(e) = find_byte_from(plain, p, b' ') else { break };
        let name = &plain[p..e];
        p = e + 1;
        let Some(e) = find_byte_from(plain, p, b' ') else { break };
        let Some(cnt) = super::fonts::parse_uint(&plain[p..e]) else { break };
        let cnt = cnt as usize;
        p = e + 1;
        p += rd.len() + 1;
        if p + cnt > plain.len() {
            break;
        }
        let cs = &plain[p..p + cnt];
        p += cnt;
        p += nd.len();
        while p < plain.len() && matches!(plain[p], b'\n' | b'\r') {
            p += 1;
        }
        glyphs.push((name, cs));
    }
    let mut after_cs = p.min(plain.len());
    if plain[after_cs..].starts_with(b"end") {
        after_cs += 3;
        while after_cs < plain.len() && matches!(plain[after_cs], b'\n' | b'\r') {
            after_cs += 1;
        }
    }
    let name_of = |n: &[u8]| String::from_utf8_lossy(n).into_owned();

    // the parts of seac composites
    let mut extra = Vec::new();
    for (name, cs) in &glyphs {
        if needed.contains(&name_of(name)) {
            seac_components(&decrypt_charstring(cs, len_iv)?, &mut extra);
        }
    }
    for n in extra {
        needed.insert(n.to_string());
    }

    let mut tracer = Tracer { subrs: &subrs, len_iv, needed: BTreeSet::new() };
    if !subrs.is_empty() {
        for (name, cs) in &glyphs {
            if needed.contains(&name_of(name)) {
                tracer.trace(&decrypt_charstring(cs, len_iv)?)?;
            }
        }
    }
    let kept: Vec<usize> = tracer.needed.into_iter().collect();
    let old_to_new: HashMap<usize, usize> = kept.iter().enumerate().map(|(n, &o)| (o, n)).collect();
    let rewrite = !subrs.is_empty();

    let mut new_subrs = Vec::new();
    if subrs_line_start.is_some() {
        new_subrs.extend_from_slice(format!("/Subrs {} array\n", kept.len()).as_bytes());
        for &old in &kept {
            let plain_s = decrypt_charstring(subrs[old].expect("traced subr"), len_iv)?;
            let enc_s = encrypt_charstring(&rewrite_callsubr(&plain_s, &old_to_new), len_iv);
            new_subrs.extend_from_slice(format!("dup {} {} ", old_to_new[&old], enc_s.len()).as_bytes());
            new_subrs.extend_from_slice(rd);
            new_subrs.push(b' ');
            new_subrs.extend_from_slice(&enc_s);
            new_subrs.extend_from_slice(np);
            new_subrs.push(b'\n');
        }
        new_subrs.extend_from_slice(closer);
        new_subrs.push(b'\n');
    }

    // a glyph stays if it is needed, or a uniXXXX whose standard name is
    let out_name = |name: &[u8]| -> Option<String> {
        let n = name_of(name);
        if needed.contains(&n) {
            return Some(n);
        }
        let std = resolve_uni_glyph_name(&n)?;
        needed.contains(std).then(|| std.to_string())
    };
    let kept_glyphs = glyphs.iter().filter(|(n, _)| out_name(n).is_some()).count();
    let mut new_cs = format!("/CharStrings {kept_glyphs} dict dup begin\n").into_bytes();
    for (name, cs) in &glyphs {
        let Some(out) = out_name(name) else { continue };
        let enc_out = if rewrite {
            encrypt_charstring(&rewrite_callsubr(&decrypt_charstring(cs, len_iv)?, &old_to_new), len_iv)
        } else {
            cs.to_vec()
        };
        new_cs.extend_from_slice(format!("/{out} {} ", enc_out.len()).as_bytes());
        new_cs.extend_from_slice(rd);
        new_cs.push(b' ');
        new_cs.extend_from_slice(&enc_out);
        new_cs.extend_from_slice(nd);
        new_cs.push(b'\n');
    }
    new_cs.extend_from_slice(b"end\n");

    let mut new_plain = Vec::with_capacity(plain.len());
    if let Some(sls) = subrs_line_start {
        new_plain.extend_from_slice(&plain[..sls]);
        new_plain.extend_from_slice(&new_subrs);
        new_plain.extend_from_slice(&plain[after_subrs.min(cs_line_start)..cs_line_start]);
    } else {
        new_plain.extend_from_slice(&plain[..cs_line_start]);
    }
    // what precedes /CharStrings on its line ("2 index ")
    new_plain.extend_from_slice(&plain[cs_line_start..cs_kw]);
    new_plain.extend_from_slice(&new_cs);
    new_plain.extend_from_slice(&plain[after_cs..]);

    let new_enc = encrypt_eexec(&new_plain);
    let mut data = Vec::with_capacity(font.length1 + new_enc.len() + font.length3);
    data.extend_from_slice(&font.data[..font.length1]);
    data.extend_from_slice(&new_enc);
    data.extend_from_slice(&font.data[font.length1 + font.length2..]);
    Ok(Type1FontData { data: Rc::new(data), length2: new_enc.len(), ..font.clone() })
}

fn trim<'a>(s: &'a [u8], chars: &[u8]) -> &'a [u8] {
    let start = s.iter().position(|c| !chars.contains(c)).unwrap_or(s.len());
    let end = s.iter().rposition(|c| !chars.contains(c)).map_or(start, |e| e + 1);
    &s[start..end.max(start)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_trip() {
        for n in [-2_000_000, -1131, -108, -107, 0, 107, 108, 1131, 1132, 70000] {
            let mut b = Vec::new();
            append_int(&mut b, n);
            assert_eq!(parse_int(&b, 0), (n, b.len()), "{n}");
        }
    }

    #[test]
    fn encryption_round_trips() {
        let plain = b"dup 5 23 RD abc";
        let e = encrypt_charstring(plain, 4);
        assert_eq!(decrypt_charstring(&e, 4).unwrap(), plain);
        let e = encrypt_eexec(plain);
        assert_eq!(&decrypt_eexec(&e).unwrap()[4..], plain);
    }

    #[test]
    fn hint_subrs_are_renumbered_with_subr_4() {
        // 7 4 callsubr: both 7 and 4 are subr numbers
        let mut cs = Vec::new();
        append_int(&mut cs, 7);
        append_int(&mut cs, 4);
        cs.push(10);
        let map: HashMap<usize, usize> = [(7, 2), (4, 1)].into_iter().collect();
        let mut want = Vec::new();
        append_int(&mut want, 2);
        append_int(&mut want, 1);
        want.push(10);
        assert_eq!(rewrite_callsubr(&cs, &map), want);
    }
}
