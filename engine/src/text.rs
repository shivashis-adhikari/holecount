//! Small things to do with words.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use crate::re;

/// Lower case, single spaces, plain quotes and dashes, nothing at the ends. For comparing, not for showing.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c { '\u{2018}' | '\u{2019}' | '\u{02BC}' | '`' | '´' => '\'', '\u{201C}' | '\u{201D}' | '\u{201E}' | '«' | '»' => '"', '\u{2010}'..='\u{2015}' => '-', '\u{200B}'..='\u{200D}' | '\u{FEFF}' => continue, c if c.is_whitespace() => ' ', c => c };
        if c == ' ' && (out.is_empty() || out.ends_with(' ')) { continue; }
        out.push(c);
    }
    out.truncate(out.trim_end().len());
    out
}

/// Where `part` is in `whole`, in bytes of `whole`, whatever happened to case, quotes and spacing on the way.
pub fn find(whole: &str, part: &str) -> Option<(usize, usize)> {
    let part = plain(part);
    let part = part.trim_matches(|c: char| !c.is_alphanumeric());
    if part.is_empty() { return None; }
    // the same text folded one character at a time, remembering where each came from
    let mut folded = String::new();
    let mut from: Vec<(usize, usize)> = vec![];
    for (at, c) in whole.char_indices() {
        let p = plain(&c.to_string());
        let p = if c.is_whitespace() { if folded.ends_with(' ') || folded.is_empty() { "" } else { " " } } else { p.as_str() };
        for _ in 0..p.len() { from.push((at, at + c.len_utf8())); }
        folded.push_str(p);
    }
    let at = folded.find(part)?;
    Some((from[at].0, from[at + part.len() - 1].1))
}

pub fn words(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

/// The text cut to about `most` characters at a word, with an ellipsis if anything went.
/// Does somebody speak for themselves here? The languages the app is likeliest to meet.
pub fn personal(s: &str) -> bool {
    re!(r"(?i)\b(?:i|i'm|i've|me|my|mine|we|our|us|ich|mir|mich|mein\w*|wir|uns|unser\w*|je|j'\w+|moi|mon|ma|mes|nous|notre|yo|mi|mis|nosotros|nuestr\w*|me|eu|meu|minha|nós|io|mio|mia|miei|noi|ik|mij|mijn|wij|ons|onze|jag|mig|min|vi|ja|mnie|mój|moja|ben|benim|biz)\b|मलाई|मेरो|हामी|मुझे|मेरा|मैं").is_match(s)
}
pub fn short(s: &str, most: usize) -> String {
    if s.chars().count() <= most { return s.to_owned(); }
    let cut: String = s.chars().take(most).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |c| c.0);
    format!("{}…", cut.trim_end_matches([',', ';', ':', '.', ' ']))
}

/// Emails, phone numbers, links and account handles, blanked before anything goes to a model.
pub fn masked(s: &str) -> String {
    let s = crate::re!(r"(?i)\b[\w.+-]+@[\w-]+(?:\.[\w-]+)+").replace_all(s, "[email]");
    let s = crate::re!(r"(?i)\bhttps?://\S+|\bwww\.\S+").replace_all(&s, "[link]");
    let s = crate::re!(r"(^|[\s(])(\+?\d[\d\s().-]{7,}\d)").replace_all(&s, |c: &regex::Captures| {
        let digits = c[2].chars().filter(char::is_ascii_digit).count();
        // 2019-2024 and 10 000 000 aren't phone numbers
        let phone = (9..=15).contains(&digits) && !crate::re!(r"^\d{1,3}(?:[ .]\d{3})+$").is_match(&c[2]);
        if phone { format!("{}[phone]", &c[1]) } else { c[0].to_owned() }
    });
    crate::re!(r"(^|\s)@[A-Za-z0-9_]{3,}").replace_all(&s, "$1[handle]").into_owned()
}

const NEPALI: &str = "एक दुई तीन चार पाँच छ सात आठ नौ दस एघार बाह्र तेह्र चौध पन्ध्र सोह्र सत्र अठार उन्नाइस बीस एक्काइस बाइस तेइस चौबीस पच्चीस \
    छब्बीस सत्ताइस अट्ठाइस उनन्तीस तीस एकतीस बत्तीस तेत्तीस चौंतीस पैंतीस छत्तीस सैंतीस अठतीस उनन्चालीस चालीस एकचालीस बयालीस त्रिचालीस चवालीस पैंतालीस छयालीस सतचालीस अठचालीस उनन्चास पचास \
    एकाउन्न बाउन्न त्रिपन्न चवन्न पचपन्न छपन्न सन्ताउन्न अन्ठाउन्न उनन्साठी साठी एकसट्ठी बयसट्ठी त्रिसट्ठी चौंसट्ठी पैंसट्ठी छयसट्ठी सतसट्ठी अठसट्ठी उनन्सत्तरी सत्तरी एकहत्तर बहत्तर त्रिहत्तर चौहत्तर पचहत्तर \
    छयहत्तर सतहत्तर अठहत्तर उनासी असी एकासी बयासी त्रियासी चौरासी पचासी छयासी सतासी अठासी उनान्नब्बे नब्बे एकान्नब्बे बयानब्बे त्रियानब्बे चौरानब्बे पन्चानब्बे छयानब्बे सन्तानब्बे अन्ठानब्बे उनान्सय";
const ENGLISH: &str = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty";
const TENS: &str = "thirty forty fifty sixty seventy eighty ninety";

/// Numbers in a text, written in digits or in English or Nepali words. One is left out: "one" and "एक" are mostly not a count.
// ponytail: other languages only in digits, add their words when somebody interviews in them
pub fn amounts(s: &str) -> BTreeSet<u64> {
    // long and short vowels and nasal marks get mixed up in writing and in transcripts
    fn loose(w: &str) -> String { w.chars().filter(|c| !matches!(c, 'ँ' | 'ं')).map(|c| match c { 'ी' => 'ि', 'ई' => 'इ', c => c }).collect() }
    static KNOWN: LazyLock<HashMap<String, u64>> = LazyLock::new(|| {
        let mut m: HashMap<String, u64> = NEPALI.split_whitespace().zip(1..).chain(ENGLISH.split(' ').zip(1..)).map(|(w, n)| (loose(w), n)).collect();
        m.extend(TENS.split(' ').zip(3..).map(|(w, n)| (w.to_owned(), n * 10)));
        m.extend([("दश", 10), ("सय", 100), ("hundred", 100), ("हजार", 1000), ("thousand", 1000), ("लाख", 100_000), ("lakh", 100_000), ("million", 1_000_000), ("करोड", 10_000_000), ("crore", 10_000_000)].map(|(w, n)| (w.to_owned(), n)));
        m
    });
    let s: String = s.to_lowercase().chars().map(|c| match c { '०'..='९' => char::from(b'0' + (c as u32 - '०' as u32) as u8), c => c }).collect();
    let s = re!(r"(\d),(\d)").replace_all(&s, "$1$2").replace("covid-19", "covid");
    let (mut out, mut sum, mut now) = (BTreeSet::new(), 0u64, 0u64);
    for m in re!(r"\d+|[\p{L}\p{M}]+|[^\s\p{L}\p{M}\d-]").find_iter(&s) {
        let w = loose(m.as_str());
        let n = w.parse().ok().or_else(|| [w.as_str(), w.trim_end_matches('ै'), w.trim_end_matches("वटा"), w.trim_end_matches("जना")].iter().find_map(|w| KNOWN.get(*w).copied()));
        // छ is six, and also "is", which ends the sentence
        let n = n.filter(|_| w != "छ" || re!(r"^\s+\p{L}").is_match(&s[m.end()..]));
        match n {
            Some(100) if m.as_str() != "100" => now = now.max(1).saturating_mul(100),
            Some(k) if k >= 1000 && !m.as_str().starts_with(|c: char| c.is_ascii_digit()) => { sum = now.max(1).saturating_mul(k).saturating_add(sum); now = 0; }
            Some(k) if k < 100 && (now % 100 == 0 || k < 10 && now % 10 == 0 && now % 100 >= 20) => now += k,
            _ => { out.insert(sum + now); (sum, now) = (0, n.unwrap_or(0)); }
        }
    }
    out.insert(sum + now);
    out.retain(|n| *n > 1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_in_digits_and_words() {
        let n = |s: &str| amounts(s).into_iter().collect::<Vec<_>>();
        assert_eq!(n("It costs 8,000 rupees and takes twenty-four hours, one way"), [24, 8000]);
        assert_eq!(n("आठ हजार रुपैयाँ लाग्छ, चौबीसै घण्टा"), [24, 8000]);
        assert_eq!(n("दुई तीन घण्टा, २०७५ साल, एक लाख पचास हजार"), [2, 3, 2075, 150_000]);
        assert_eq!((n("बयालिस घर छन्। पानी छ।"), n("छ महिना भयो")), (vec![42], vec![6]));
        assert_eq!((n("three hundred and five"), n("nothing about COVID-19 here")), (vec![5, 300], vec![]));
    }
    #[test]
    fn finds_a_quotation_through_small_changes() {
        let s = "Well,  I\u{2019}d say the PRICE is “too high”. Really.";
        let (a, b) = find(s, "i'd say the price is \"too high\"").unwrap();
        assert_eq!(&s[a..b], "I\u{2019}d say the PRICE is “too high");
        assert_eq!(find(s, "the price is too low"), None);
        assert_eq!(find("mehr Hülsenfrüchte essen", "HÜLSENFRÜCHTE").map(|r| r.0), Some(5));
    }
    #[test]
    fn masks_contacts_only() {
        assert_eq!(masked("mail me: a.b@c.co.uk or +44 7700 900 123, since 2019"), "mail me: [email] or [phone], since 2019");
        assert_eq!(masked("I paid 10 000 000 in 2019-2024"), "I paid 10 000 000 in 2019-2024");
    }
    #[test]
    fn shortens_at_a_word() { assert_eq!(short("one two, three", 9), "one two…"); }
}
