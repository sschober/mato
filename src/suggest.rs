//! what a misspelt word was meant to be, for messages

/// the one of `known` that is nearest to `word`, if it is near enough to be
/// meant: one slip in a short word, up to three in a long one
#[must_use]
pub fn nearest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let w: Vec<char> = word.to_lowercase().chars().collect();
    let slips = (w.len() / 3).min(3);
    if slips == 0 || w.len() > 40 {
        return None;
    }
    known
        .into_iter()
        .map(|k| (distance(&w, &k.chars().collect::<Vec<_>>()), k))
        .filter(|(d, k)| *d > 0 && *d <= slips && *d < k.chars().count())
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

/// ` (is 'toc' meant?)`, or nothing
#[must_use]
pub fn hint<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> String {
    nearest(word, known).map_or_else(String::new, |k| format!(" (is '{k}' meant?)"))
}

/// letters to put in, leave out, change or swap with the next, to make `b` of `a`
fn distance(a: &[char], b: &[char]) -> usize {
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let mut d = (last[j - 1] + usize::from(a[i - 1] != b[j - 1])).min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(before[j - 2] + 1);
            }
            row.push(d);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()]
}

#[cfg(test)]
mod tests {
    use super::nearest;

    #[test]
    fn slips() {
        let known = ["toc", "title", "author", "bibliography", "--style", "color"];
        for (w, k) in [("tocc", "toc"), ("tco", "toc"), ("titel", "title"), ("Autor", "author"), ("bibliografie", "bibliography"), ("--stlye", "--style"), ("colr", "color")] {
            assert_eq!(nearest(w, known), Some(k), "{w}");
        }
        for w in ["h7", "date", "to", "", "toc", "subject", "tags"] {
            assert_eq!(nearest(w, known), None, "{w}");
        }
    }
}
