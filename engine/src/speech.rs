//! Recordings to words, on this computer: fetching the models, reading the audio, telling voices apart.
//! Nothing in here sends sound anywhere.

use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};
use sherpa_onnx::{LinearResampler, OfflineRecognizer, OfflineRecognizerConfig, OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

use crate::Problem;

/// Everything is heard, kept and played at 16 kHz, one channel.
pub const RATE: usize = 16_000;
pub const KINDS: [&str; 18] = ["m4a", "mp3", "wav", "ogg", "opus", "oga", "aac", "flac", "mp4", "mov", "webm", "mkv", "aiff", "caf", "amr", "3gp", "wma", "m4b"];

// ---- The models ----

struct Part { name: &'static str, url: &'static str, size: u64, sha: &'static str }
pub struct Pack { pub id: &'static str, parts: &'static [Part] }

const NEPALI: &str = "https://huggingface.co/OpenVoiceOS-Model-Exports/ai4bharat-indicconformer-ne-onnx/resolve/5b29dcf7cf27dfc6dbd2e5d2f72583cb9001ddb6/";
const WHISPER: &str = "https://huggingface.co/csukuangfj/sherpa-onnx-whisper-turbo/resolve/2ca6ff69fc878651b770880507669577ac41c2ff/";
const VOCAB: Part = Part { name: "vocab.txt", url: NEPALI, size: 2811, sha: "97d1001258ae296946245cc69fc75780273db0b663fc55ccd9a36047ee134ec0" };

pub const PACKS: [Pack; 4] = [
    Pack { id: "voices", parts: &[
        Part { name: "model.onnx", url: "https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/resolve/9403a6902bb58e3d5ae8c7e77c3422de279db2e0/", size: 5_992_913, sha: "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079" },
        Part { name: "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx", url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/", size: 28_281_165, sha: "53cab20ba8f2eb2f6e2d89ecc18e88ef3222169b61b4419cbc13666744a4574b" },
    ] },
    Pack { id: "nepali", parts: &[
        Part { name: "model.onnx", url: NEPALI, size: 685_514, sha: "3ed6bfab7afc58a7b6924c6f45c060c75e7d45172dd624e51c38482f882514cc" },
        Part { name: "model.onnx_data", url: NEPALI, size: 481_381_380, sha: "bdf5ff1f8b8dab3a162e8f7bf571fe57e8ebc5c86f796e91f3fbf405a84b5b32" },
        VOCAB,
    ] },
    Pack { id: "nepali-small", parts: &[
        Part { name: "model.int8.onnx", url: NEPALI, size: 137_677_313, sha: "d0ebb2298f49af137296169a9b2e7511e0aae62a780649a941ec7e10d2071513" },
        VOCAB,
    ] },
    Pack { id: "whisper", parts: &[
        Part { name: "turbo-encoder.int8.onnx", url: WHISPER, size: 674_716_297, sha: "b02dcdf54f348741e93fe732b67d933c8dcb6735655f710640143081db38878b" },
        Part { name: "turbo-decoder.int8.onnx", url: WHISPER, size: 361_080_764, sha: "20accd02388482eb3a46bd615631adfdc85e1eb2c7db9ea3f02a40ffe6b81547" },
        Part { name: "turbo-tokens.txt", url: WHISPER, size: 816_730, sha: "b34b360dbb493e781e479794586d661700670d65564001f23024971d1f2fa126" },
    ] },
];

pub fn pack(id: &str) -> Option<&'static Pack> { PACKS.iter().find(|p| p.id == id) }

impl Pack {
    fn file(&self, dir: &Path, name: &str) -> PathBuf { dir.join(self.id).join(name) }
    fn path(&self, dir: &Path, name: &str) -> Option<String> { Some(self.file(dir, name).to_string_lossy().into_owned()) }
    /// A file only gets its own name once its contents were checked.
    pub fn here(&self, dir: &Path) -> bool { self.parts.iter().all(|p| self.file(dir, p.name).exists()) }
    pub fn size(&self) -> u64 { self.parts.iter().map(|p| p.size).sum() }
    pub fn remove(&self, dir: &Path) { let _ = fs::remove_dir_all(dir.join(self.id)); }

    /// Downloads what is missing, from where the last try stopped. `tell` hears bytes done of this pack.
    pub fn fetch(&self, dir: &Path, stop: &AtomicBool, tell: &dyn Fn(u64)) -> Result<(), Problem> {
        fs::create_dir_all(dir.join(self.id))?;
        let mut before = 0;
        for p in self.parts {
            let done = self.file(dir, p.name);
            if !done.exists() {
                let part = self.file(dir, &format!("{}.part", p.name));
                let mut tries = 0;
                loop {
                    match p.fetch(&part, stop, &|n| tell(before + n)) {
                        Err(Problem("offline")) if tries < 5 => { tries += 1; std::thread::sleep(Duration::from_secs(tries)); }
                        r => break r?,
                    }
                }
                // the Nepali export lacks four facts the recogniser asks for
                if p.url == NEPALI && p.name.ends_with(".onnx") { fs::OpenOptions::new().append(true).open(&part)?.write_all(&described())?; }
                fs::rename(part, done)?;
            }
            before += p.size;
        }
        Ok(())
    }
}

impl Part {
    fn fetch(&self, to: &Path, stop: &AtomicBool, tell: &dyn Fn(u64)) -> Result<(), Problem> {
        let mut have = fs::metadata(to).map_or(0, |m| m.len());
        if have > self.size { fs::remove_file(to)?; have = 0; }
        if have < self.size {
            let agent: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(20))).timeout_recv_response(Some(Duration::from_secs(30))).build().into();
            let r = agent.get(format!("{}{}", self.url, self.name)).header("range", format!("bytes={have}-")).call().map_err(|e| { eprintln!("{}: {e}", self.name); Problem("offline") })?;
            // a server that ignores the range sends the whole file again
            if r.status() != 206 { have = 0; }
            let mut file = fs::OpenOptions::new().create(true).write(true).append(have > 0).truncate(have == 0).open(to)?;
            let mut body = r.into_body().into_reader();
            let mut buffer = vec![0; 1 << 17];
            loop {
                if stop.load(Ordering::Relaxed) { return Err(Problem("stopped")); }
                let n = body.read(&mut buffer).map_err(|_| Problem("offline"))?;
                if n == 0 { break; }
                file.write_all(&buffer[..n])?;
                have += n as u64;
                tell(have);
            }
            if have < self.size { return Err(Problem("offline")); }
        }
        let mut hash = Sha256::new();
        let (mut file, mut buffer) = (File::open(to)?, vec![0; 1 << 20]);
        loop { let n = file.read(&mut buffer)?; if n == 0 { break; } hash.update(&buffer[..n]); }
        if hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != self.sha { fs::remove_file(to)?; return Err(Problem("damaged")); }
        Ok(())
    }
}

/// An ONNX file is one protobuf message, and protobuf messages may be added to at the end: these are
/// four more entries of its field 14, the metadata.
fn described() -> Vec<u8> {
    let field = |n: u8, b: &[u8]| [&[n << 3 | 2, b.len() as u8], b].concat();
    [("vocab_size", "256"), ("subsampling_factor", "4"), ("normalize_type", "per_feature"), ("model_type", "EncDecHybridRNNTCTCBPEModel")]
        .iter().flat_map(|(k, v)| field(14, &[field(1, k.as_bytes()), field(2, v.as_bytes())].concat())).collect()
}

// ---- The sound ----

/// Reads nearly anything a phone or recorder makes. What the built-in readers can't take is tried with ffmpeg, if there is one.
pub fn read(name: &str, bytes: &[u8], stop: &AtomicBool) -> Result<Vec<f32>, Problem> {
    match decode(name, bytes, stop) {
        Err(Problem("audio")) => with_ffmpeg(bytes),
        r => r,
    }
}

fn decode(name: &str, bytes: &[u8], stop: &AtomicBool) -> Result<Vec<f32>, Problem> {
    let bad = |e: Error| { eprintln!("{name}: {e}"); Problem("audio") };
    let mut hint = Hint::new();
    if let Some((_, end)) = name.rsplit_once('.') { hint.with_extension(&end.to_lowercase()); }
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes.to_vec())), Default::default());
    let mut format = symphonia::default::get_probe().probe(&hint, source, Default::default(), Default::default()).map_err(bad)?;
    let track = format.default_track(TrackType::Audio).ok_or(Problem("audio"))?;
    let id = track.id;
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(Problem("audio"))?;
    let mut decoder = codecs.make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(bad)?;
    let (mut out, mut heard, mut mixed): (Vec<f32>, Vec<f32>, Vec<f32>) = Default::default();
    let mut to16: Option<(u32, LinearResampler)> = None;
    loop {
        if stop.load(Ordering::Relaxed) { return Err(Problem("stopped")); }
        // a recording cut off by an empty battery is still worth what came before
        let Ok(Some(packet)) = format.next_packet() else { break };
        if packet.track_id != id { continue; }
        let sound = match decoder.decode(&packet) { Ok(s) => s, Err(Error::DecodeError(_)) => continue, Err(_) => break };
        let (rate, channels) = (sound.spec().rate(), sound.spec().channels().count().max(1));
        sound.copy_to_vec_interleaved(&mut heard);
        mixed.clear();
        mixed.extend(heard.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
        if rate as usize == RATE { out.extend(&mixed); continue; }
        if to16.as_ref().is_none_or(|r| r.0 != rate) { to16 = Some((rate, LinearResampler::create(rate as i32, RATE as i32).ok_or(Problem("audio"))?)); }
        out.extend(to16.as_ref().unwrap().1.resample(&mixed, false));
    }
    if out.len() < RATE / 2 { return Err(Problem("audio")); }
    Ok(out)
}

fn with_ffmpeg(bytes: &[u8]) -> Result<Vec<f32>, Problem> {
    // an app started from the Dock doesn't see the shell's PATH
    let tool = ["ffmpeg", "/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"].into_iter().find(|t| Command::new(t).arg("-version").output().is_ok()).ok_or(Problem("audio"))?;
    // mp4 and its kin keep their index at the end, so this can't go through a pipe
    let from = std::env::temp_dir().join(format!("holecount-{}-{:?}", std::process::id(), std::thread::current().id()));
    fs::write(&from, bytes)?;
    let out = Command::new(tool).args(["-v", "error", "-nostdin", "-i"]).arg(&from).args(["-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"]).output();
    let _ = fs::remove_file(&from);
    let out: Vec<f32> = out?.stdout.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    if out.len() < RATE / 2 { return Err(Problem("audio")); }
    Ok(out)
}

const HEAD: usize = 44;
/// A plain 16-bit WAV, which every browser engine plays.
pub fn wav(samples: impl ExactSizeIterator<Item = i16>) -> Vec<u8> {
    let n = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(HEAD + n as usize);
    b.extend(b"RIFF"); b.extend((36 + n).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(1u16.to_le_bytes());
    b.extend((RATE as u32).to_le_bytes()); b.extend((RATE as u32 * 2).to_le_bytes()); b.extend(2u16.to_le_bytes()); b.extend(16u16.to_le_bytes()); b.extend(b"data"); b.extend(n.to_le_bytes());
    for s in samples { b.extend(s.to_le_bytes()); }
    b
}
pub fn small(s: &[f32]) -> impl ExactSizeIterator<Item = i16> + '_ { s.iter().map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16) }

/// The part of a WAV made by `wav` between two times, as a WAV of its own.
pub fn clip(path: &Path, from: f32, to: f32) -> Result<Vec<u8>, Problem> {
    use std::io::{Seek, SeekFrom};
    let mut f = File::open(path)?;
    let most = (f.metadata()?.len() as usize).saturating_sub(HEAD) / 2;
    let at = |t: f32| ((t.max(0.0) * RATE as f32) as usize).min(most);
    let (a, b) = (at(from), at(to.min(from + 120.0)));
    f.seek(SeekFrom::Start((HEAD + a * 2) as u64))?;
    let mut raw = vec![0; b.saturating_sub(a) * 2];
    f.read_exact(&mut raw)?;
    Ok(wav(raw.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]))))
}

// ---- Who speaks when ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span { pub start: f32, pub end: f32, pub who: usize }

/// `people` is how many voices there are, or 0 to work it out.
pub fn voices(dir: &Path, sound: &[f32], people: usize, tell: &dyn Fn(usize, usize)) -> Result<Vec<Span>, Problem> {
    let p = pack("voices").unwrap();
    let threads = crate::cores().clamp(1, 6) as i32;
    let mut c = OfflineSpeakerDiarizationConfig::default();
    c.segmentation.pyannote.model = p.path(dir, p.parts[0].name);
    c.segmentation.num_threads = threads;
    c.embedding.model = p.path(dir, p.parts[1].name);
    c.embedding.num_threads = threads;
    c.clustering.num_clusters = if people > 0 { people as i32 } else { -1 };
    c.clustering.threshold = 0.6;
    let d = OfflineSpeakerDiarization::create(&c).ok_or(Problem("speech"))?;
    // silence comes back as no result rather than an empty one
    let Some(found) = d.process_with_callback(sound, |a, b| tell(a as usize, b as usize)) else { return Ok(vec![]) };
    let raw: Vec<Span> = found.sort_by_start_time().iter().map(|s| Span { start: s.start, end: s.end, who: s.speaker as usize }).collect();
    Ok(tidy(raw, people > 0))
}

/// Numbers people in the order they first speak. When the number was worked out, a "voice" with next to
/// nothing to say is a cough or a door, and what it said goes to whoever is nearest.
fn tidy(mut raw: Vec<Span>, counted: bool) -> Vec<Span> {
    let total: f32 = raw.iter().map(|s| s.end - s.start).sum();
    let says = |who: usize| raw.iter().filter(|s| s.who == who).map(|s| s.end - s.start).sum::<f32>();
    let mut order: Vec<usize> = vec![];
    for s in &raw { if !order.contains(&s.who) && (counted || says(s.who) >= (total * 0.02).min(5.0)) { order.push(s.who); } }
    raw.retain_mut(|s| order.iter().position(|w| *w == s.who).map(|k| s.who = k).is_some());
    raw
}

/// Whose word it is: whoever is speaking then, staying with the last speaker when two talk at once.
fn whose(t: f32, spans: &[Span], last: usize) -> usize {
    let mut on = spans.iter().filter(|s| s.start <= t && t <= s.end);
    if let Some(first) = on.next() { return if first.who == last || on.any(|s| s.who == last) { last } else { first.who }; }
    let far = |s: &Span| if t < s.start { s.start - t } else { t - s.end };
    spans.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map_or(last, |s| s.who)
}

// ---- What they say ----

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Word { pub start: f32, pub end: f32, pub text: String }

/// Pieces of 8 to 20 seconds, cut where it is quietest.
fn quiet_cuts(sound: &[f32]) -> Vec<(usize, usize)> {
    const STEP: usize = RATE / 20;
    let loud: Vec<f32> = sound.chunks(STEP).map(|c| c.iter().map(|x| x * x).sum()).collect();
    let mut out = vec![];
    let mut at = 0;
    while sound.len() - at > 20 * RATE {
        let (from, to) = (at / STEP + 160, (at / STEP + 400).min(loud.len() - 4));
        let cut = (from..to).min_by(|a, b| loud[*a..a + 4].iter().sum::<f32>().total_cmp(&loud[*b..b + 4].iter().sum())).unwrap_or(to) * STEP + 2 * STEP;
        out.push((at, cut));
        at = cut;
    }
    if sound.len() > at { out.push((at, sound.len())); }
    out
}
/// One person at a time, up to 25 seconds: for models that don't say when each word was, and that make things up in silence.
fn turn_cuts(spans: &[Span], most: usize) -> Vec<(usize, usize)> {
    let mut on: Vec<Span> = vec![];
    for s in spans {
        match on.last_mut() { Some(l) if l.who == s.who && s.start - l.end < 1.0 && s.end - l.start <= 25.0 => l.end = l.end.max(s.end), _ => on.push(*s) }
    }
    let at = |t: f32| ((t.max(0.0) * RATE as f32) as usize).min(most);
    on.iter().flat_map(|s| { let n = ((s.end - s.start) / 25.0).ceil().max(1.0); let each = (s.end - s.start) / n; (0..n as usize).map(move |k| (at(s.start - 0.1 + each * k as f32), at(s.start + 0.1 + each * (k + 1) as f32))) }).filter(|(a, b)| b - a > RATE / 5).collect()
}

/// `language` is only for Whisper: a code such as "en", or nothing to let it decide.
pub fn hear(dir: &Path, pack_id: &str, language: &str, sound: &[f32], spans: &[Span], stop: &AtomicBool, tell: &(dyn Fn(usize, usize) + Sync)) -> Result<Vec<Word>, Problem> {
    let p = pack(pack_id).ok_or(Problem("argument"))?;
    let whisper = pack_id == "whisper";
    let mut c = OfflineRecognizerConfig::default();
    if whisper {
        c.model_config.whisper.encoder = p.path(dir, p.parts[0].name);
        c.model_config.whisper.decoder = p.path(dir, p.parts[1].name);
        c.model_config.whisper.language = Some(language.to_owned());
        c.model_config.whisper.task = Some("transcribe".into());
    } else { c.model_config.nemo_ctc.model = p.path(dir, p.parts[0].name); }
    c.model_config.tokens = p.path(dir, p.parts.last().unwrap().name);
    // several pieces at once with two threads each beats one piece with all of them
    let hands = (crate::cores() / 2).clamp(1, if whisper { 2 } else { 4 });
    c.model_config.num_threads = if whisper { (crate::cores() / 2).clamp(1, 4) as i32 } else { 2 };
    let r = OfflineRecognizer::create(&c).ok_or(Problem("speech"))?;
    let cuts = if whisper { turn_cuts(spans, sound.len()) } else { quiet_cuts(sound) };
    let done = AtomicUsize::new(0);
    let words = crate::each(&cuts, hands, |&(a, b)| {
        if stop.load(Ordering::Relaxed) { return vec![]; }
        let s = r.create_stream();
        s.accept_waveform(RATE as i32, &sound[a..b]);
        r.decode(&s);
        let from = a as f32 / RATE as f32;
        let out = s.get_result().map(|g| match g.timestamps.filter(|t| t.len() == g.tokens.len() && !whisper) {
            Some(t) => timed(&g.tokens, &t, from),
            None => spread(&g.text, from, b as f32 / RATE as f32),
        }).unwrap_or_default();
        tell(done.fetch_add(1, Ordering::Relaxed) + 1, cuts.len());
        out
    });
    if stop.load(Ordering::Relaxed) { return Err(Problem("stopped")); }
    let mut words: Vec<Word> = words.into_iter().flatten().collect();
    for w in &mut words { w.text = spelled(&w.text); }
    Ok(words)
}

/// The model can put a vowel sign after a letter that can't carry one, which shows as a dotted circle.
/// After अ it is the vowel itself, and of two in a row the last one counts.
fn spelled(s: &str) -> String {
    const SIGNS: std::ops::RangeInclusive<char> = '\u{93E}'..='\u{94C}';
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let last = out.chars().last();
        if SIGNS.contains(&c) {
            if last.is_some_and(|l| SIGNS.contains(&l)) { out.pop(); }
            let whole = match c { 'ा' => 'आ', 'ो' => 'ओ', 'ौ' => 'औ', _ => ' ' };
            if last == Some('अ') && whole != ' ' { out.pop(); out.push(whole); continue; }
            if out.is_empty() { continue; }
        }
        out.push(c);
    }
    out
}

/// Pieces of words back into words. A piece that starts one starts with a space.
fn timed(tokens: &[String], times: &[f32], from: f32) -> Vec<Word> {
    let mut out: Vec<Word> = vec![];
    for (t, at) in tokens.iter().zip(times) {
        let at = from + at;
        let new = t.starts_with([' ', '▁']) || out.is_empty();
        let t = t.trim_start_matches([' ', '▁']);
        if t.is_empty() || t == "<unk>" { continue; }
        if new { if let Some(l) = out.last_mut() { l.end = l.end.min(at); } out.push(Word { start: at, end: at + 0.2, text: t.to_owned() }); }
        else if let Some(l) = out.last_mut() { l.text.push_str(t); l.end = at + 0.2; }
    }
    out
}
fn spread(text: &str, from: f32, to: f32) -> Vec<Word> {
    let w: Vec<&str> = text.split_whitespace().collect();
    let each = (to - from) / w.len().max(1) as f32;
    w.iter().enumerate().map(|(i, t)| Word { start: from + each * i as f32, end: from + each * (i + 1) as f32, text: (*t).to_owned() }).collect()
}

/// Words into lines, each one person's, broken at pauses.
pub fn lines(words: &[Word], spans: &[Span]) -> Vec<(Span, String)> {
    let mut out: Vec<(Span, String)> = vec![];
    let mut last = 0;
    for w in words {
        let who = whose((w.start + w.end) / 2.0, spans, last);
        let same = out.last().is_some_and(|(s, _)| {
            let (pause, long) = (w.start - s.end, s.end - s.start);
            s.who == who && !(pause > 1.2 && long > 4.0 || pause > 0.35 && long > 20.0 || long > 40.0)
        });
        if same { let (s, t) = out.last_mut().unwrap(); s.end = w.end; t.push(' '); t.push_str(&w.text); }
        else { out.push((Span { start: w.start, end: w.end, who }, w.text.clone())); }
        last = who;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(start: f32, text: &str) -> Word { Word { start, end: start + 0.3, text: text.into() } }

    #[test]
    fn vowel_signs_land_on_letters() {
        for (heard, right) in [("अो", "ओ"), ("अाए", "आए"), ("बाोको", "बोको"), ("ोको", "को"), ("गर्नुपर्\u{200d}यो", "गर्नुपर्\u{200d}यो"), ("आएको छौँ", "आएको छौँ"), ("clinic", "clinic")] { assert_eq!(spelled(heard), right); }
    }
    #[test]
    fn pieces_become_words() {
        let t: Vec<String> = [" म", "े", "ट", " यो"].map(String::from).to_vec();
        let got = timed(&t, &[0.1, 0.2, 0.3, 0.45], 10.0);
        assert_eq!(got.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["मेट", "यो"]);
        assert!(got[0].start > 10.0 && got[0].end <= got[1].start);
    }
    #[test]
    fn a_change_of_voice_starts_a_line_and_talking_over_does_not() {
        let spans = [Span { start: 0.0, end: 2.0, who: 0 }, Span { start: 1.5, end: 1.9, who: 1 }, Span { start: 3.0, end: 5.0, who: 1 }];
        let got = lines(&[w(0.1, "a"), w(1.0, "b"), w(1.6, "c"), w(3.1, "d"), w(6.0, "e")], &spans);
        assert_eq!(got.iter().map(|(s, t)| (s.who, t.as_str())).collect::<Vec<_>>(), [(0, "a b c"), (1, "d e")]);
    }
    #[test]
    fn a_cough_is_not_a_person() {
        let s = |start, end, who| Span { start, end, who };
        let got = tidy(vec![s(0.0, 60.0, 4), s(60.0, 60.4, 2), s(61.0, 90.0, 7)], false);
        assert_eq!(got, [s(0.0, 60.0, 0), s(61.0, 90.0, 1)]);
        assert_eq!(tidy(vec![s(0.0, 60.0, 4), s(60.0, 60.4, 2)], true).len(), 2);
    }
    #[test]
    fn cuts_cover_everything_and_fall_in_the_quiet() {
        let mut s = vec![0.5; 50 * RATE];
        s[15 * RATE..15 * RATE + RATE / 2].fill(0.0);
        let cuts = quiet_cuts(&s);
        assert!(cuts[0].1 >= 15 * RATE && cuts[0].1 <= 15 * RATE + RATE / 2);
        assert!(cuts.windows(2).all(|c| c[0].1 == c[1].0) && cuts[0].0 == 0 && cuts.last().unwrap().1 == s.len() && cuts.iter().all(|c| c.1 - c.0 <= 21 * RATE));
    }
    #[test]
    fn a_clip_is_the_right_length() {
        let p = std::env::temp_dir().join(format!("clip-{}.wav", std::process::id()));
        fs::write(&p, wav(small(&vec![0.1; 3 * RATE]))).unwrap();
        assert_eq!(clip(&p, 1.0, 2.0).unwrap().len(), HEAD + 2 * RATE);
        assert_eq!(clip(&p, 2.5, 9.0).unwrap().len(), HEAD + RATE);
        fs::remove_file(p).unwrap();
    }
}
