//! Word, PDF, subtitles and plain text: reading them, and telling who is speaking.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use quick_xml::Reader;
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};

use crate::text::words;
use crate::{Problem, re, sheet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub speaker: String,
    pub text: String,
    /// The researcher asking, not a participant answering.
    pub asks: bool,
}

pub const KINDS: [&str; 9] = ["docx", "odt", "pdf", "txt", "md", "vtt", "srt", "rtf", "text"];

/// The paragraphs of a document.
pub fn paragraphs(name: &str, b: &[u8]) -> Result<Vec<String>, Problem> {
    let kind = name.rsplit('.').next().unwrap_or("").to_lowercase();
    let text = match kind.as_str() {
        "docx" => zipped(b, "word/document.xml")?,
        "odt" => zipped(b, "content.xml")?,
        "pdf" => pdf(b)?,
        "rtf" => rtf(b),
        "vtt" | "srt" => subtitles(&sheet::decode(b)),
        _ => sheet::decode(b),
    };
    let list: Vec<String> = text.lines().map(|l| re!(r"[ \t\u{a0}]+").replace_all(l.trim(), " ").into_owned()).filter(|l| !l.is_empty()).collect();
    if list.is_empty() { return Err(Problem(if kind == "pdf" { "scan" } else { "empty" })); }
    Ok(list)
}

fn zipped(b: &[u8], part: &str) -> Result<String, Problem> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| Problem("damaged"))?;
    let mut xml = String::new();
    // a zip can claim to hold far more than any document does
    z.by_name(part).map_err(|_| Problem("damaged"))?.take(200 << 20).read_to_string(&mut xml).map_err(|_| Problem("damaged"))?;
    let mut r = Reader::from_str(&xml);
    let (mut out, mut inside, mut gone) = (String::new(), 0, 0);
    loop {
        match r.read_event().map_err(|_| Problem("damaged"))? {
            Event::Start(e) => match e.local_name().as_ref() {
                "t" | "p" | "h" if part == "content.xml" => inside += 1,
                "t" => inside += 1,
                "del" | "instrText" => gone += 1,
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                "p" | "h" => { out.push('\n'); if part == "content.xml" { inside -= 1; } }
                "t" => inside -= 1,
                "del" | "instrText" => gone -= 1,
                _ => {}
            },
            Event::Empty(e) => match e.local_name().as_ref() { "ta" | "s" => out.push(' '), "br" | "cr" | "line-break" => out.push('\n'), _ => {} },
            Event::Text(t) if inside > 0 && gone == 0 => out.push_str(&t),
            Event::GeneralRef(e) if inside > 0 && gone == 0 => out.push_str(&match e.as_ref() {
                "amp" => "&".to_owned(), "lt" => "<".to_owned(), "gt" => ">".to_owned(), "quot" => "\"".to_owned(), "apos" => "'".to_owned(),
                _ => e.resolve_char_ref().ok().flatten().map_or(String::new(), String::from),
            }),
            Event::Eof => return Ok(out),
            _ => {}
        }
    }
}

fn pdf(b: &[u8]) -> Result<String, Problem> {
    // the library panics on some broken files
    let b = b.to_vec();
    let text = std::thread::Builder::new().stack_size(16 << 20).spawn(move || pdf_extract::extract_text_from_mem(&b).ok()).ok().and_then(|t| t.join().ok()).flatten().ok_or(Problem("damaged"))?;
    // lines are cut at the page's width: join them unless the sentence ended or a new speaker starts
    let mut out = String::new();
    for l in text.lines().map(str::trim) {
        if l.is_empty() { if !out.ends_with('\n') { out.push('\n'); } continue; }
        if re!(r"^(?:page )?\d+(?: of \d+)?$").is_match(&l.to_lowercase()) { continue; }
        if speaker(l).is_some() && !out.ends_with('\n') { out.push('\n'); }
        if out.ends_with('-') && l.starts_with(char::is_lowercase) { out.pop(); } else if !out.is_empty() && !out.ends_with('\n') { out.push(' '); }
        out.push_str(l);
    }
    Ok(out)
}

fn rtf(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    let s = re!(r"(?s)\{\\(?:\*|fonttbl|colortbl|stylesheet|info|pict)[^{}]*(?:\{[^{}]*\}[^{}]*)*\}").replace_all(&s, "");
    let s = re!(r"\\'([0-9a-fA-F]{2})").replace_all(&s, |c: &regex::Captures| encoding_rs::WINDOWS_1252.decode_without_bom_handling(&[u8::from_str_radix(&c[1], 16).unwrap()]).0.into_owned());
    let s = re!(r"\\u(-?\d+) ?\??").replace_all(&s, |c: &regex::Captures| c[1].parse::<i32>().ok().and_then(|n| char::from_u32(if n < 0 { n + 65536 } else { n } as u32)).map_or(String::new(), String::from));
    let s = re!(r"\\(?:par|line)\b ?|\\\n").replace_all(&s, "\n");
    re!(r"\\[a-z]+-?\d* ?|[{}]").replace_all(&s, "").into_owned()
}

/// Cues joined back into speech; the speaker comes from <v Name> or "Name:".
fn subtitles(s: &str) -> String {
    let mut out = String::new();
    let mut last = String::new();
    for l in s.lines().map(str::trim) {
        if l.is_empty() || l == "WEBVTT" || l.contains("-->") || re!(r"^(?:\d+|NOTE\b.*|STYLE|Kind:.*|Language:.*|[0-9a-f-]{30,}(?:/\d+-\d+)?)$").is_match(l) { continue; }
        let l = re!(r"<v(?:\.[^ >]*)? ([^>]+)>").replace(l, "$1: ");
        let l = re!(r"<[^>]+>").replace_all(&l, "").into_owned();
        let who = speaker(&l).map(|s| s.0.to_owned());
        match who {
            Some(w) if w == last => out.push_str(&format!(" {}", speaker(&l).unwrap().1)),
            Some(w) => { out.push_str(&format!("\n{l}")); last = w; }
            None => { if !out.is_empty() { out.push(' '); } out.push_str(&l); }
        }
    }
    out
}

/// "Maria (00:12:01): text", "[00:01] P3: text", "I: text"
fn speaker(l: &str) -> Option<(&str, &str)> {
    let c = re!(r"^(?:[\[(]?\d{1,2}:\d{2}(?::\d{2})?(?:[.,]\d+)?[\])]?\s*[-–]?\s*)?([\p{L}][\p{L}\p{N}\p{M}_.'’#&/ -]{0,40}?)\s*(?:[\[(][^\])]{1,25}[\])]\s*|\d{1,2}:\d{2}(?::\d{2})?\s*)?[:：]\s*(.*)$").captures(l)?;
    let name = c.get(1)?.as_str().trim();
    (words(name) <= 5).then_some((name, c.get(2)?.as_str()))
}

const ASKS: &str = r"(?i)^(?:i|int|iv|q|m|mod|r1?es|interviewer(?:s|in)?|moderator\w*|facilitator|researcher|host|question|frage|onderzoeker|enquêteur|enquêtrice|entrevistador\w*|intervistatore|moderador\w*|प्रश्न|प्रश्नकर्ता)(?:[ _-]?\d{1,2})?$";

/// Splits a transcript into who said what. Without speaker names, numbered or short questions are taken as the interviewer's.
pub fn turns(paragraphs: &[String]) -> Vec<Turn> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for p in paragraphs { if let Some((s, _)) = speaker(p) { *count.entry(s).or_default() += 1; } }
    // a name that comes back is a speaker; "Note: ..." once is not
    let known = |s: &str| count.get(s).is_some_and(|&n| n >= 2) || re!(ASKS).is_match(s) && count.len() >= 2;
    let named = paragraphs.iter().filter(|p| speaker(p).is_some_and(|s| known(s.0))).count();
    let mut out: Vec<Turn> = vec![];
    if named >= 4 && named * 5 >= paragraphs.len() {
        for p in paragraphs {
            match speaker(p).filter(|s| known(s.0)) {
                Some((s, t)) => match out.last_mut() {
                    Some(l) if l.speaker == s => { l.text.push(' '); l.text.push_str(t); }
                    _ => out.push(Turn { speaker: s.to_owned(), text: t.trim().to_owned(), asks: false }),
                },
                None => if let Some(l) = out.last_mut() { l.text.push(if l.text.is_empty() { ' ' } else { '\n' }); l.text.push_str(p); },
            }
        }
        for t in &mut out { t.text = t.text.trim().to_owned(); }
        out.retain(|t| !t.text.is_empty());
        let mut names: Vec<String> = out.iter().map(|t| t.speaker.clone()).collect();
        names.sort();
        names.dedup();
        let mut asks: Vec<&String> = names.iter().filter(|n| re!(ASKS).is_match(n)).collect();
        if asks.is_empty() && names.len() > 1 {
            // whoever puts by far the most of their words as questions
            let rate = |n: &String| { let mine: Vec<&Turn> = out.iter().filter(|t| &t.speaker == n).collect(); (mine.iter().filter(|t| t.text.trim_end().ends_with(['?', '？', '؟'])).count() as f64 / mine.len() as f64, mine.len()) };
            let mut rates: Vec<_> = names.iter().map(|n| (n, rate(n))).filter(|r| r.1.1 >= 3).collect();
            rates.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
            if rates.len() > 1 && rates[0].1.0 >= 0.3 && rates[0].1.0 > 1.8 * rates[1].1.0 { asks.push(rates[0].0); }
        }
        let asks: Vec<String> = asks.into_iter().cloned().collect();
        for t in &mut out { t.asks = asks.contains(&t.speaker); }
        return out;
    }
    let numbered = paragraphs.iter().filter(|p| re!(r"^(?:Q\s*)?\d{1,3}\s*[.):]").is_match(p)).count();
    for p in paragraphs {
        let question = re!(r"^(?:Q\s*)?\d{1,3}\s*[.):]\s*\S").is_match(p) && numbered >= 3 || p.trim_end().ends_with('?') && words(p) <= 40;
        out.push(Turn { speaker: String::new(), text: p.clone(), asks: question });
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role { Interview, Brief }

/// Interviews have speakers or are long; a brief says what somebody wants to know.
pub fn role(name: &str, paragraphs: &[String], turns: &[Turn]) -> Role {
    let speech = turns.iter().filter(|t| !t.speaker.is_empty()).count();
    if re!(r"(?i)\.(?:vtt|srt)$").is_match(name) || speech >= 8 { return Role::Interview; }
    if re!(r"(?i)brief|proposal|objective|rfp|scope|guide|leitfaden|questionnaire|fragebogen|plan\b|_q\.").is_match(name) { return Role::Brief; }
    let head: String = paragraphs.iter().take(40).cloned().collect::<Vec<_>>().join(" ").to_lowercase();
    if re!(r"research (?:objective|question|aim)|objectives of|the client (?:wants|needs|would like)|business (?:question|objective)|we (?:want|need) to (?:know|understand|find out)|deliverables").is_match(&head) { return Role::Brief; }
    if speech >= 4 && turns.iter().any(|t| !t.asks && !t.speaker.is_empty()) { return Role::Interview; }
    if paragraphs.iter().map(|p| words(p)).sum::<usize>() > 600 { Role::Interview } else { Role::Brief }
}

/// A piece of what somebody said, small enough to be about one or two things.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Passage { pub speaker: String, pub text: String, pub question: String }

pub fn passages(turns: &[Turn]) -> Vec<Passage> {
    let mut out = vec![];
    let mut question = String::new();
    for t in turns {
        if t.asks { question.clone_from(&t.text); continue; }
        // "Yes." and "Mm-hm" say nothing without the question, and the question isn't theirs
        if words(&t.text) < 4 { continue; }
        for piece in pieces(&t.text, 140) { out.push(Passage { speaker: t.speaker.clone(), text: piece, question: crate::text::short(&question, 300) }); }
    }
    out
}

pub fn sentences(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut from = 0;
    for m in re!(r#"(?:[.!?…]+["'”’)\]]*|[।。！？])\s+|\n+"#).find_iter(s) {
        // "Dr. Smith", "e.g. this", "3. Next"
        let before = s[from..m.start()].rsplit(' ').next().unwrap_or("");
        let after = s[m.end()..].chars().next();
        if m.as_str().starts_with('.') && (after.is_some_and(char::is_lowercase) || re!(r"(?i)^(?:dr|mr|mrs|ms|prof|st|vs|e\.g|i\.e|etc|no|bzw|z\.b|\d{1,2}|[a-z])$").is_match(before)) { continue; }
        out.push(s[from..m.end()].trim());
        from = m.end();
    }
    out.push(s[from..].trim());
    out.retain(|x| !x.is_empty());
    out
}

fn pieces(s: &str, most: usize) -> Vec<String> {
    if words(s) <= most * 5 / 4 { return vec![s.to_owned()]; }
    let mut out: Vec<String> = vec![];
    for x in sentences(s) {
        match out.last_mut() {
            Some(l) if words(l) + words(x) <= most => { l.push(' '); l.push_str(x); }
            _ => out.push(x.to_owned()),
        }
    }
    // a tail of a few words belongs with what came before
    if out.len() > 1 && words(out.last().unwrap()) < 15 { let tail = out.pop().unwrap(); let l = out.last_mut().unwrap(); l.push(' '); l.push_str(&tail); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(s: &str) -> Vec<String> { s.lines().map(str::to_owned).collect() }

    #[test]
    fn named_speakers() {
        let t = turns(&lines("Interviewer: How was it?\nMaria (00:01:10): Fine, really good value.\nInterviewer: Why?\nMaria (00:01:20): Note: the price.\nIt was low.\nInterviewer: Thanks."));
        assert_eq!(t.len(), 5);
        assert!(t[0].asks && !t[1].asks);
        assert_eq!((t[3].speaker.as_str(), t[3].text.as_str()), ("Maria", "Note: the price.\nIt was low."));
    }
    #[test]
    fn interviewees_are_not_interviewers() {
        let p = lines("Interviewer: Hello there.\nInterviewee 10: Hello.\nInterviewer: Ready?\nInterviewee 10: Yes I am ready.");
        let t = turns(&p);
        assert_eq!(t.iter().filter(|t| t.asks).count(), 2);
        assert_eq!(role("Interview10.txt", &p, &t), Role::Interview);
    }
    #[test]
    fn an_interviewer_known_only_by_name() {
        let t = turns(&lines("Anna Lee: What do you cook?\nBen: Rice and beans most days.\nAnna Lee: And who shops?\nBen: I do it on Saturdays.\nAnna Lee: Where?\nBen: The market near me.\nAnna Lee: Why there?\nBen: It is cheap."));
        assert!(t.iter().all(|t| t.asks == (t.speaker == "Anna Lee")));
    }
    #[test]
    fn numbered_questions_without_names() {
        let t = turns(&lines("1. Why did you start?\nI liked the work a lot.\n2. And then I assume you moved.\nYes, to a bigger team.\n3. What changed?\nEverything did."));
        assert_eq!(t.iter().map(|t| t.asks).collect::<Vec<_>>(), [true, false, true, false, true, false]);
    }
    #[test]
    fn web_subtitles() {
        let p = paragraphs("a.vtt", b"WEBVTT\n\n1\n00:00:01.000 --> 00:00:03.000\n<v Tom>I think it's\n\n2\n00:00:03.000 --> 00:00:05.000\n<v Tom>too dear.\n\n3\n00:00:06.000 --> 00:00:07.000\n<v Moderator>Why?\n").unwrap();
        assert_eq!(p, ["Tom: I think it's too dear.", "Moderator: Why?"]);
    }
    #[test]
    fn long_answers_are_cut_between_sentences() {
        let s = "This is one sentence of nine words, more or less. ".repeat(40);
        let p = passages(&[Turn { speaker: "P1".into(), text: s, asks: false }]);
        assert!(p.len() >= 3 && p.iter().all(|p| p.text.ends_with('.') && words(&p.text) <= 175));
    }
    #[test]
    fn abbreviations_dont_end_sentences() { assert_eq!(sentences("I saw Dr. Smith, e.g. on Monday. He was kind! Yes").len(), 3); }
}
