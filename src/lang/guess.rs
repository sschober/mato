//! what language a text is in, for one that does not say: by its short,
//! common words, which make up a third of any text and are others in every
//! language.

use super::Lang;
use std::collections::HashMap;

/// the common words of the languages of `Lang::ALL`, in this order, and of some
/// others that would be taken for one of them
const WORDS: [&str; 11] = [
    "the of and to in is that it for was on are as with be at this have from or by not but they you we his her which \
     what there their if would will can all an when who your more do has my so been than them its use i he she me our were had just one a",
    "der die das und ist in den von zu mit sich auf für nicht im dem des ein eine als auch es an wir ich er sie war bei \
     nach aus wie dass hat oder um am noch nur aber so wenn einen einer eines einem zum zur wird werden sind mir mich dann bis vor über wieder schon habe haben kann sehr ihr mein",
    "le la les de des du et est en un une que qui dans pour pas ne sur au aux avec ce cette il elle nous vous je on se \
     son sa ses par plus sont mais ou où été être a à comme tout leur ont fait si d l qu c n s j",
    "el la los las de del y que en un una es se no por con para su al lo como más pero sus le ya o este esta sí porque \
     muy sin sobre también me hasta hay donde quien desde todo nos son fue ha está cuando a e",
    "il lo la i gli le di del della dei delle dello degli e è che un una uno in non per con si da dal dalla al alla sono come più ma \
     anche nel nella ha ho o se ci questo questa suo sua loro era essere perché su sul quando mi dove tutto a l",
    "de het een en van in is dat die op te zijn met voor niet aan er om ook als dan maar bij of uit nog naar heeft hij ze \
     wordt door over ik je we was wat zo deze dit geen moet kan worden werd tot haar hun wel al",
    // Portuguese, Catalan, Swedish, Danish and Norwegian, Latin
    "o a os as de do da dos das em no na nos nas um uma e é que não para por com se mais como mas foi ao ele ela são seu sua ou ser quando muito já está eu também só pelo pela até isso",
    "el la els les de del dels i a en un una que és no per amb es com més però al als seva seu aquest aquesta són ha o si hi va ho tot molt també quan perquè on",
    "och att det i en jag hon som han på den med var sig för så till är men ett om hade de av icke mig du henne då sin nu har inte hans honom skulle hennes där min ej vid kunde något från ut när",
    "og i jeg det at en den til er som på de med han av af for ikke var mig sig men et har om vi min havde ham hun nu over da fra du ud sin dem os op man hans hvor eller hva vil skal seg meg",
    "et in est non ad ut cum qui quod ex sed si quae de a ab per aut esse sunt atque quam nec hoc enim ac eius autem ipsum dolor sit amet",
];

/// enough to be sure, and little to read
const ENOUGH: usize = 2000;

/// the language of a text, None if that is not clear, as when there are only a
/// few words, or when it is one mato does not know
#[must_use]
pub fn guess(text: &str) -> Option<Lang> {
    let mut common: HashMap<&str, u16> = HashMap::with_capacity(512);
    for (i, words) in WORDS.iter().enumerate() {
        for w in words.split_ascii_whitespace() {
            *common.entry(w).or_default() |= 1 << i;
        }
    }
    let mut found = [0usize; WORDS.len()];
    let (mut all, mut lower) = (0, String::new());
    for_words(text, |w| {
        lower.clear();
        lower.extend(w.chars().flat_map(char::to_lowercase));
        if let Some(langs) = common.get(lower.as_str()) {
            for (i, n) in found.iter_mut().enumerate() {
                *n += usize::from(langs >> i & 1 == 1);
            }
        }
        all += 1;
        all < ENOUGH
    });
    let best = (0..found.len()).max_by_key(|&i| found[i])?;
    let next = (0..found.len()).filter(|&i| i != best).map(|i| found[i]).max()?;
    // a sixth of the words, and clearly more than of any other language
    let clear = found[best] >= 5 && found[best] * 6 >= all && found[best] * 3 >= next * 4;
    Lang::ALL.get(best).copied().filter(|_| clear)
}

/// the words of the text, without code, meta data, addresses and HTML, until
/// `f` has enough
fn for_words(text: &str, mut f: impl FnMut(&str) -> bool) {
    let mut fence: Option<&str> = None;
    let mut meta = text.starts_with("---\n");
    for (i, line) in text.lines().enumerate() {
        let start = line.trim_start();
        if meta {
            meta = i == 0 || !line.starts_with("---");
            continue;
        }
        let mark = ["```", "~~~"].into_iter().find(|m| start.starts_with(m));
        match (fence, mark) {
            (None, Some(m)) => {
                fence = Some(m);
                continue;
            }
            (Some(open), m) => {
                if m == Some(open) {
                    fence = None;
                }
                continue;
            }
            // indented code and commands
            _ if line.starts_with("    ") || start.starts_with("//") || start.starts_with("<!--") => continue,
            _ => {}
        }
        let mut code = false;
        for piece in line.split_whitespace() {
            let marks = piece.bytes().filter(|&b| b == b'`').count();
            let was = code;
            code ^= marks % 2 == 1;
            if was || marks > 0 || piece.contains("://") || piece.contains(['<', '>', '=', '_', '\\', '{', '@']) {
                continue;
            }
            // `l'eau` are two words, `don't` is none of the common ones
            for w in piece.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
                if !f(w) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_by_their_words() {
        for (text, want) in [
            ("The cat is on the mat, and it is not going to leave.", Some(Lang::En)),
            ("Zum Geburtstag wünsche ich mir ein Buch und eine Lampe für den Schreibtisch.", Some(Lang::De)),
            ("Le chat est sur la table et il ne veut pas de poisson.", Some(Lang::Fr)),
            ("El gato está en la mesa y no quiere que lo muevan de su sitio.", Some(Lang::Es)),
            ("Il gatto è sul tavolo e non vuole che lo si tocchi, perché è la sua casa.", Some(Lang::It)),
            ("De kat zit op de tafel en wil niet dat het eten van hem wordt afgenomen.", Some(Lang::Nl)),
            // others
            ("O gato está na mesa e não quer que o tirem de lá, porque é a sua casa.", None),
            ("Katten sitter på bordet och vill inte att någon ska ta bort den från sin plats.", None),
            ("Katten sidder på bordet og vil ikke have, at nogen skal flytte den til en stol.", None),
            ("Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.", None),
            ("Kot siedzi na stole i nie chce, żeby ktoś go stamtąd zabrał.", None),
            // too little to say
            ("Milch\n\nEier", None),
            ("", None),
        ] {
            assert_eq!(guess(text), want, "{text}");
        }
    }

    #[test]
    fn code_and_meta_data_are_no_text() {
        let german = "Das ist die Datei, die wir mit dem Programm lesen und in der wir suchen.\n";
        let code = "```\nif the file is not there and it was on the disk, for all of this\n```\n";
        assert_eq!(guess(&format!("---\ntitle: the end of the world as we know it\n---\n{}{german}", code.repeat(9))), Some(Lang::De));
        assert_eq!(guess(&code.repeat(9)), None);
    }
}
