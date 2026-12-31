//! The one way in. The desktop app, the development server and the tests all go through `App::call`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::coding::{self, Coding, Said, Source, Unit, empty};
use crate::findings::{self, Coded, Fact, THEMES};
use crate::model::{self, Model, PRESETS, Server};
use crate::quality::{self, Fault};
use crate::report::{self, By, Report};
use crate::store::{Book, Desk, now};
use crate::tables::{self, Spec, Survey};
use crate::text::{masked, plain, words};
use crate::vars::{self, Kind, Part, Question};
use crate::talk::{self, Talk};
use crate::{Problem, answer, docs, export, re, sav, sheet, speech, stats};

/// Where keys are kept. The app uses the system's keychain; nothing else ever sees them.
pub trait Keys: Send + Sync {
    fn get(&self, service: &str) -> Option<String>;
    fn set(&self, service: &str, key: Option<&str>) -> Result<(), Problem>;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub service: String, pub url: String, pub model: String, /// What themes and answers are written in.
    pub language: String,
    /// Which speech model listens, and for Whisper, to what language.
    pub ears: String, pub spoken: String,
    /// Goes from recording to report without stopping to ask.
    pub auto: bool,
}
impl Default for Settings { fn default() -> Self { Self { service: String::new(), url: String::new(), model: String::new(), language: "English".into(), ears: "nepali".into(), spoken: String::new(), auto: false } } }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "lowercase")]
pub enum Weighting {
    #[default]
    None,
    /// A column of the file.
    Column { column: String },
    /// Shares the sample should have, by question and answer.
    Targets { targets: Vec<Target> },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Target { pub question: String, /// Code and share, adding up to 1.
    pub shares: Vec<(usize, f64)> }

#[derive(Clone, Debug, Serialize)]
struct Doc { id: i64, name: String, kind: String, words: usize, people: usize, passages: usize, /// Who this is, in a word: "health worker", "ward 4".
    group: String, secs: f32, talk: Option<Heard> }
/// Where a transcript stands.
#[derive(Clone, Debug, Serialize)]
struct Heard { lines: usize, waiting: usize, fixed: bool, missed: usize, checked: bool, english: bool, asker: bool }
impl Doc {
    fn hear(&mut self, t: &Talk) {
        self.words = t.lines.iter().map(|l| words(&l.text)).sum();
        self.talk = Some(Heard { lines: t.lines.len(), waiting: t.waiting(), fixed: t.fixed, missed: t.missed, checked: t.checked, english: t.lines.iter().any(|l| l.english.is_some()), asker: t.people.iter().any(|p| p.asks) });
    }
}

struct Text { id: String, title: String, interviews: bool, units: Vec<Unit>, coding: Coding, people: usize, on: bool }
impl Text { fn as_coded(&self) -> Coded<'_> { Coded { id: &self.id, title: &self.title, coding: &self.coding, units: &self.units, interviews: self.interviews, people: self.people } } }

struct State {
    name: String,
    file: Option<(i64, String)>,
    survey: Option<Survey>,
    weighting: Weighting,
    raked: Option<(usize, f64)>,
    quality: quality::Report,
    out: BTreeSet<usize>,
    cut: Vec<String>,
    docs: Vec<Doc>,
    brief: Vec<String>,
    aims: Vec<String>,
    texts: Vec<Text>,
    report: Option<Report>,
    details: BTreeMap<String, String>,
    talks: BTreeMap<i64, Talk>,
    /// What each interview comes to, and its speakers, before they're put together.
    said: BTreeMap<i64, (Vec<Unit>, Vec<String>)>,
    /// Everyone interviewed, by their place in the whole, with their group.
    who: Vec<(String, String)>,
}
pub struct Project { pub id: String, book: Book, state: RwLock<State> }

#[derive(Clone, Debug, Default, Serialize)]
struct Job { running: bool, what: String, project: String, step: String, text: Option<String>, done: usize, total: usize, error: Option<String>, serial: u64 }

pub struct App {
    dir: PathBuf,
    keys: Box<dyn Keys>,
    settings: Mutex<Settings>,
    open: Mutex<Option<Arc<Project>>>,
    job: Arc<Mutex<Job>>,
    stop: Arc<AtomicBool>,
    model: Mutex<Option<Arc<dyn Model>>>,
}

fn arg<T: serde::de::DeserializeOwned>(a: &Value, k: &str) -> Result<T, Problem> { serde_json::from_value(a[k].clone()).map_err(|_| Problem("argument")) }
fn some<T: serde::de::DeserializeOwned>(a: &Value, k: &str) -> Option<T> { serde_json::from_value(a[k].clone()).ok() }
fn value<T: Serialize>(v: T) -> Result<Value, Problem> { serde_json::to_value(v).map_err(|_| Problem("other")) }

impl App {
    pub fn new(dir: &Path, keys: Box<dyn Keys>) -> Result<Arc<Self>, Problem> {
        std::fs::create_dir_all(dir.join("projects"))?;
        // unpacked recordings are only kept while the app is open
        let _ = std::fs::remove_dir_all(dir.join("cache"));
        std::fs::create_dir_all(dir.join("cache"))?;
        let settings: Settings = std::fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Ok(Arc::new(Self { dir: dir.into(), keys, settings: Mutex::new(settings), open: Mutex::default(), job: Arc::default(), stop: Arc::default(), model: Mutex::default() }))
    }
    /// Tests put their own model in.
    pub fn use_model(&self, m: Arc<dyn Model>) { *self.model.lock().unwrap() = Some(m); }

    fn model(&self) -> Option<Arc<dyn Model>> {
        let mut m = self.model.lock().unwrap();
        if m.is_none() {
            let s = self.settings.lock().unwrap().clone();
            if s.model.is_empty() || !model::usable(&s.url) { return None; }
            let key = self.keys.get(&s.service);
            if key.is_none() && !model::is_local(&s.url) { return None; }
            *m = Some(Arc::new(Server::new(&s.url, &s.model, key)));
        }
        m.clone()
    }
    fn path(&self, id: &str) -> Result<PathBuf, Problem> {
        if !re!(r"^[a-z0-9]{1,24}$").is_match(id) { return Err(Problem("argument")); }
        Ok(self.dir.join("projects").join(format!("{id}.holecount")))
    }
    fn project(&self) -> Result<Arc<Project>, Problem> { self.open.lock().unwrap().clone().ok_or(Problem("closed")) }
    fn idle(&self) -> Result<(), Problem> { if self.job.lock().unwrap().running { Err(Problem("running")) } else { Ok(()) } }

    pub fn call(self: &Arc<Self>, method: &str, a: Value) -> Result<Value, Problem> {
        match method {
            "start" => { let s = self.settings.lock().unwrap().clone(); let open = self.open.lock().unwrap().as_ref().map(|p| p.id.clone()); let key = self.keys.get(&s.service).is_some(); value(json!({ "settings": s, "key": key, "services": PRESETS, "packs": self.packs(), "ready": self.model().is_some(), "projects": self.projects()?, "open": open, "version": env!("CARGO_PKG_VERSION") })) }
            "projects" => value(self.projects()?),
            "status" => { let mut j = value(&*self.job.lock().unwrap())?; j["resting"] = json!(self.model.lock().unwrap().as_ref().map_or(0, |m| m.resting())); Ok(j) }
            "stop" => { self.stop.store(true, Ordering::Relaxed); Ok(Value::Null) }
            "create" => {
                self.idle()?;
                let id = format!("{:x}{:03x}", now(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() % 4096));
                let paths: Vec<String> = some(&a, "paths").unwrap_or_default();
                let name = some::<String>(&a, "name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| guess_name(&paths));
                let book = Book::open(&self.path(&id)?)?;
                book.put("name", &name)?;
                book.put("changed", &now())?;
                let lost = add(&book, &paths, &self.cache(&id));
                if book.files()?.is_empty() && !paths.is_empty() { drop(book); let _ = std::fs::remove_file(self.path(&id)?); return Err(Problem(lost.first().map_or("empty", |l| l.1))); }
                *self.open.lock().unwrap() = Some(Arc::new(Project { state: RwLock::new(load(&book)?), id: id.clone(), book }));
                value(json!({ "id": id, "lost": lost }))
            }
            "open" => {
                let id: String = arg(&a, "id")?;
                if self.open.lock().unwrap().as_ref().is_some_and(|p| p.id == id) { return Ok(Value::Null); }
                self.idle()?;
                let path = self.path(&id)?;
                if !path.exists() { return Err(Problem("gone")); }
                let book = Book::open(&path)?;
                *self.open.lock().unwrap() = Some(Arc::new(Project { state: RwLock::new(load(&book)?), id, book }));
                Ok(Value::Null)
            }
            "close" => { self.idle()?; *self.open.lock().unwrap() = None; Ok(Value::Null) }
            "delete" => {
                self.idle()?;
                let id: String = arg(&a, "id")?;
                let path = self.path(&id)?;
                { let mut o = self.open.lock().unwrap(); if o.as_ref().is_some_and(|p| p.id == id) { *o = None; } }
                for end in ["", "-wal", "-shm"] { let mut p = path.clone().into_os_string(); p.push(end); let _ = std::fs::remove_file(p); }
                for f in std::fs::read_dir(self.dir.join("cache"))?.flatten() { if f.file_name().to_string_lossy().starts_with(&format!("{id}-")) { let _ = std::fs::remove_file(f.path()); } }
                Ok(Value::Null)
            }
            "settings" => self.set(&a),
            "models" => { let s = self.settings.lock().unwrap().clone(); value(model::list(&s.url, self.keys.get(&s.service).as_deref())?) }
            "test" => {
                let m = self.model().ok_or(Problem("nomodel"))?;
                let r = m.ask("Reply with one word.", "Reply with the word ready.", 20, &AtomicBool::new(false))?;
                value(json!({ "said": r.text }))
            }
            "significance" => {
                let g = |k| arg::<f64>(&a, k);
                let (p1, n1, p2, n2) = (g("p1")?, g("n1")?, g("p2")?, g("n2")?);
                if !(0.0..=1.0).contains(&p1) || !(0.0..=1.0).contains(&p2) || n1 < 2.0 || n2 < 2.0 { return Err(Problem("argument")); }
                value(json!({ "p": stats::proportions(p1, n1, p2, n2, 0.0), "small": n1.min(n2) < tables::SMALL as f64 }))
            }
            "run" => self.run(a),
            "forget" => { self.idle()?; speech::pack(&arg::<String>(&a, "pack")?).ok_or(Problem("argument"))?.remove(&self.ears()); value(self.packs()) }
            _ => { let p = self.project()?; self.on(&p, method, &a) }
        }
    }

    fn ears(&self) -> PathBuf { self.dir.join("models") }
    fn packs(&self) -> Vec<Value> { speech::PACKS.iter().map(|p| json!({ "id": p.id, "size": p.size(), "here": p.here(&self.ears()) })).collect() }
    fn cache(&self, project: &str) -> String { self.dir.join("cache").join(format!("{project}-")).to_string_lossy().into_owned() }
    /// The recording as a plain file that can be played from any point.
    fn sound(&self, p: &Project, id: i64) -> Result<PathBuf, Problem> {
        let path = PathBuf::from(format!("{}{id}.wav", self.cache(&p.id)));
        if !path.exists() {
            let name = p.state.read().unwrap().docs.iter().find(|d| d.id == id && d.kind == "audio").ok_or(Problem("argument"))?.name.clone();
            unpack(&path, &speech::read(&name, &p.book.bytes(id)?, &AtomicBool::new(false))?)?;
        }
        Ok(path)
    }

    fn projects(&self) -> Result<Vec<Value>, Problem> {
        let open = self.open.lock().unwrap().clone();
        let mut out = vec![];
        for e in std::fs::read_dir(self.dir.join("projects"))?.flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "holecount") { continue; }
            let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let read = |b: &Book| json!({ "id": id, "name": b.get::<String>("name").unwrap_or_default(), "changed": b.get::<i64>("changed").unwrap_or(0), "files": b.files().map(|f| f.len()).unwrap_or(0), "report": b.get::<Report>("report").is_some() });
            match open.as_ref().filter(|p| p.id == id) { Some(p) => out.push(read(&p.book)), None => if let Ok(b) = Book::open(&path) { out.push(read(&b)); } }
        }
        out.sort_by_key(|p| std::cmp::Reverse(p["changed"].as_i64()));
        Ok(out)
    }

    fn set(&self, a: &Value) -> Result<Value, Problem> {
        let mut s = self.settings.lock().unwrap();
        if let Some(v) = some::<String>(a, "service") {
            let p = PRESETS.iter().find(|p| p.id == v).ok_or(Problem("argument"))?;
            if s.service != v { s.model.clear(); s.url = p.url.into(); }
            s.service = v;
        }
        if let Some(v) = some::<String>(a, "url") { let v = v.trim().trim_end_matches('/').to_owned(); if !v.is_empty() && !model::usable(&v) { return Err(Problem("address")); } s.url = v; }
        if let Some(v) = some(a, "model") { s.model = v; }
        if let Some(v) = some::<String>(a, "ears") { if v == "voices" || speech::pack(&v).is_none() { return Err(Problem("argument")); } s.ears = v; }
        if let Some(v) = some(a, "spoken") { s.spoken = v; }
        if let Some(v) = some(a, "auto") { s.auto = v; }
        if let Some(v) = some(a, "language") { s.language = v; }
        if let Some(k) = some::<String>(a, "key") { let k = k.trim(); self.keys.set(&s.service, (!k.is_empty()).then_some(k))?; }
        let tmp = self.dir.join("settings.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&*s).map_err(|_| Problem("disk"))?)?;
        std::fs::rename(tmp, self.dir.join("settings.json"))?;
        let keyed = self.keys.get(&s.service).is_some();
        let s = { let copy = s.clone(); drop(s); copy };
        if ["service", "url", "model", "key"].iter().any(|k| !a[*k].is_null()) { *self.model.lock().unwrap() = None; }
        value(json!({ "settings": s, "key": keyed, "packs": self.packs(), "ready": self.model().is_some() }))
    }

    fn on(self: &Arc<Self>, p: &Project, method: &str, a: &Value) -> Result<Value, Problem> {
        let book = &p.book;
        match method {
            "clip" => { let (id, from, to) = (arg(a, "id")?, arg(a, "from")?, arg(a, "to")?); return value(base64::Engine::encode(&base64::engine::general_purpose::STANDARD, speech::clip(&self.sound(p, id)?, from, to)?)); }
            "question" => return self.question(p, &arg::<String>(a, "question")?),
            "chat" => {
                let mut c: Vec<Value> = book.get("chat").unwrap_or_default();
                if a["add"].is_object() { c.push(a["add"].clone()); if c.len() > 300 { c.drain(..c.len() - 300); } book.put("chat", &c)?; }
                if a["clear"] == true { c.clear(); book.drop("chat")?; }
                return value(c);
            }
            _ => {}
        }
        // everything that only looks
        {
            let s = p.state.read().unwrap();
            match method {
                "project" => return self.overview(p, &s),
                "questions" => return value(s.survey.iter().flat_map(|v| v.questions.iter().filter(|q| !q.id.starts_with(THEMES)).map(|q| { let x = &v.answers[&q.id]; let on = |i: &usize| v.included[*i]; json!({ "id": q.id, "text": q.text, "kind": q.kind, "grid": q.grid, "item": q.item, "about": q.about, "reversed": q.reversed, "base": (0..v.data.rows).filter(on).filter(|&i| x.base[i]).count(), "codes": q.codes.iter().enumerate().map(|(k, c)| json!({ "label": c.label, "part": c.part, "n": (0..v.data.rows).filter(on).filter(|&i| x.given[k][i]).count() })).collect::<Vec<_>>() }) })).collect::<Vec<_>>()),
                "table" => { let v = s.survey.as_ref().ok_or(Problem("nosurvey"))?; return value(tables::build(v, &arg(a, "spec")?).ok_or(Problem("notable"))?); }
                "quality" => return value(json!({ "report": s.quality, "out": s.out, "rows": s.survey.as_ref().map_or(0, |v| v.data.rows), "who": who(&s) })),
                "text" => { let t = text(&s, a)?; return value(json!({ "id": t.id, "title": t.title, "interviews": t.interviews, "people": t.people, "shares": findings::shares(s.survey.as_ref(), &t.as_coded()), "themes": t.coding.themes, "passes": t.coding.passes, "rounds": t.coding.rounds, "stale": t.coding.stale, "coded": !t.coding.coded.is_empty(), "nothing": t.coding.coded.iter().filter(|c| c.nothing).count(), "lost": t.coding.coded.iter().filter(|c| c.lost).count(), "unsure": unsure(t).len(), "sample": t.coding.sample.len(), "said": t.coding.sample.iter().filter(|u| t.coding.said.contains_key(u)).count(), "units": t.units.iter().filter(|u| !empty(&u.text)).count(), "model": t.coding.model })); }
                "units" => return units(text(&s, a)?, a),
                "next" => {
                    let t = text(&s, a)?;
                    let review: Option<usize> = some(a, "at");
                    let at = match review {
                        Some(k) if k < t.coding.sample.len() => Some(k),
                        Some(_) => None,
                        None => t.coding.sample.iter().position(|u| !t.coding.said.get(u).is_some_and(|x| t.coding.themes.iter().all(|t| x.frame.contains(&t.id)))),
                    };
                    return value(json!({ "at": at, "of": t.coding.sample.len(), "unit": at.map(|k| { let u = t.coding.sample[k]; json!({ "unit": u, "text": t.units[u].text, "question": t.units[u].question, "said": t.coding.said.get(&u).map(|s| &s.themes) }) }) }));
                }
                "report" => return value(s.report.as_ref().map(|r| shown(&s, r))),
                "facts" => return value(facts(&s)),
                "log" => return value(json!({ "items": book.logged(some(a, "before").unwrap_or(i64::MAX), 60)?, "spent": book.spent() })),
                "talk" => {
                    let id: i64 = arg(a, "id")?;
                    let d = s.docs.iter().find(|d| d.id == id).ok_or(Problem("argument"))?;
                    if let Some(t) = s.talks.get(&id) { return value(json!({ "doc": d, "people": t.people, "lines": t.lines.iter().map(|l| json!({ "start": l.start, "end": l.end, "who": l.who, "text": l.text, "heard": (l.heard != l.text).then_some(&l.heard), "fix": l.fix, "english": l.english })).collect::<Vec<_>>() })); }
                    if d.kind == "audio" { return value(json!({ "doc": d, "people": [], "lines": [] })); }
                    let turns = docs::turns(&docs::paragraphs(&d.name, &book.bytes(id)?)?);
                    let mut people: Vec<talk::Person> = vec![];
                    let lines: Vec<Value> = turns.iter().map(|t| { let who = people.iter().position(|p| p.name == t.speaker).unwrap_or_else(|| { people.push(talk::Person { name: t.speaker.clone(), asks: t.asks }); people.len() - 1 }); json!({ "who": who, "text": t.text }) }).collect();
                    return value(json!({ "doc": d, "people": people, "lines": lines }));
                }
                "matrix" => return value(s.texts.iter().find(|t| t.interviews && !t.coding.coded.is_empty()).map(|t| findings::matrix(&t.as_coded(), &s.who))),
                "relate" => {
                    let v = s.survey.as_ref().ok_or(Problem("nosurvey"))?;
                    let on = |k: &str| -> Result<Vec<f64>, Problem> { let x = v.answers.get(&arg::<String>(a, k)?).ok_or(Problem("argument"))?; let y = x.value.as_ref().ok_or(Problem("argument"))?; Ok((0..v.data.rows).map(|i| if v.included[i] && x.base[i] { y[i] } else { f64::NAN }).collect()) };
                    let (r, p, n) = stats::spearman(&on("a")?, &on("b")?, &v.weights);
                    return value(json!({ "r": r, "p": p, "n": n }));
                }
                "ask" => { let m = self.model().ok_or(Problem("nomodel"))?; return ask(&s, book, m.as_ref(), &arg::<String>(a, "question")?); }
                "export" => {
                    let path: String = arg(a, "path")?;
                    let bytes = make(&s, &arg::<String>(a, "kind")?, some(a, "id"))?;
                    // whole or not at all, even if the disk fills up
                    let tmp = format!("{path}.part");
                    std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, &path)).inspect_err(|_| { let _ = std::fs::remove_file(&tmp); })?;
                    return Ok(Value::Null);
                }
                _ => {}
            }
        }
        // everything that changes something waits for a run to finish, except checking the coding of a finished text
        self.idle()?;
        let mut s = p.state.write().unwrap();
        let s = &mut *s;
        match method {
            "rename" => { s.name = arg::<String>(a, "name")?.trim().to_owned(); if let Some(r) = &mut s.report { r.title.clone_from(&s.name); } book.put("name", &s.name)?; }
            "add" => { let lost = add(book, &arg::<Vec<String>>(a, "paths")?, &self.cache(&p.id)); *s = load(book)?; book.put("changed", &now())?; return value(json!({ "lost": lost })); }
            "remove" => {
                let id: i64 = arg(a, "id")?;
                let was_survey = book.files()?.iter().any(|f| f.0 == id && f.2 == "survey");
                book.remove_file(id)?;
                book.drop(&format!("talk:{id}"))?;
                book.drop(&format!("secs:{id}"))?;
                let _ = std::fs::remove_file(format!("{}{id}.wav", self.cache(&p.id)));
                if was_survey { book.drop_survey_state()?; }
                *s = load(book)?;
            }
            "kind" => { if s.docs.iter().any(|d| d.kind == "audio" && Some(d.id) == some(a, "id")) { return Err(Problem("argument")); } book.set_kind(arg(a, "id")?, match arg::<String>(a, "kind")?.as_str() { "brief" => "brief", _ => "interview" })?; *s = load(book)?; }
            "group" => {
                let id: i64 = arg(a, "id")?;
                let d = s.docs.iter_mut().find(|d| d.id == id).ok_or(Problem("argument"))?;
                d.group = crate::text::short(arg::<String>(a, "group")?.trim(), 60);
                let all: BTreeMap<String, &str> = s.docs.iter().filter(|d| !d.group.is_empty()).map(|d| (d.id.to_string(), d.group.as_str())).collect();
                book.put("groups", &all)?;
                gather(s, book)?;
            }
            "line" | "person" | "checked" | "settle" => {
                let id: i64 = arg(a, "id")?;
                let t = s.talks.get_mut(&id).ok_or(Problem("argument"))?;
                match method {
                    "line" => t.change(arg(a, "line")?, &arg::<String>(a, "do")?, some(a, "text"), some(a, "n"))?,
                    "person" => t.person(arg(a, "who")?, some(a, "name"), some(a, "asks"), some(a, "into"))?,
                    "checked" => t.checked = arg(a, "on")?,
                    _ => t.settle(arg(a, "accept")?),
                }
                put_talk(s, book, id)?;
                if method != "checked" { gather(s, book)?; }
            }
            "question" => {
                let id: String = arg(a, "id")?;
                let v = s.survey.as_mut().ok_or(Problem("nosurvey"))?;
                let q = v.questions.iter_mut().find(|q| q.id == id).ok_or(Problem("argument"))?;
                change(q, a)?;
                let list: Vec<&Question> = v.questions.iter().filter(|q| !q.id.starts_with(THEMES)).collect();
                book.put("questions", &list)?;
                *s = load(book)?;
            }
            "exclude" => { let rows: Vec<usize> = arg(a, "rows")?; let out: bool = arg(a, "out")?; for r in rows { if out { s.out.insert(r); } else { s.out.remove(&r); } } book.put("out", &s.out)?; count(s); }
            "weight" => { let w: Weighting = arg(a, "weighting")?; let old = std::mem::replace(&mut s.weighting, w); if let Err(p) = weigh(s) { s.weighting = old; weigh(s)?; return Err(p); } book.put("weighting", &s.weighting)?; }
            "cut" => { s.cut = arg(a, "questions")?; s.cut.truncate(8); book.put("cut", &s.cut)?; }
            "aims" => { s.aims = arg::<Vec<String>>(a, "aims")?.into_iter().map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).take(12).collect(); book.put("aims", &s.aims)?; }
            "details" => { s.details = arg(a, "details")?; book.put("details", &s.details)?; }
            "use" => { let on: bool = arg(a, "on")?; let t = text_mut(s, a)?; t.on = on; let id = t.id.clone(); let mut m: BTreeMap<String, bool> = book.get("use").unwrap_or_default(); m.insert(id, on); book.put("use", &m)?; }
            "theme" => {
                let t = text_mut(s, a)?;
                let c = &mut t.coding;
                match arg::<String>(a, "do")?.as_str() {
                    "add" => { let name: String = arg(a, "name")?; if name.trim().is_empty() || c.themes.iter().any(|t| plain(&t.name) == plain(&name)) { return Err(Problem("taken")); } let id = c.add(&name, &some::<String>(a, "about").unwrap_or_default()); c.stale.push(id); }
                    "change" => {
                        let id: u32 = arg(a, "theme")?;
                        let x = c.themes.iter_mut().find(|t| t.id == id).ok_or(Problem("argument"))?;
                        if let Some(n) = some::<String>(a, "name").filter(|n| !n.trim().is_empty()) { x.name = n.trim().into(); }
                        // another definition is another question to the coder; another name isn't
                        if let Some(b) = some::<String>(a, "about") && b.trim() != x.about { x.about = b.trim().into(); if !c.stale.contains(&id) { c.stale.push(id); } }
                    }
                    "merge" => c.merge(arg(a, "theme")?, arg(a, "into")?),
                    "drop" => c.drop_theme(arg(a, "theme")?),
                    "restart" => *c = Coding::default(),
                    _ => return Err(Problem("argument")),
                }
                keep(book, s, a)?;
            }
            "sample" => { let n: usize = arg(a, "size")?; let t = text_mut(s, a)?; t.coding.draw(&t.units, n.min(500)); keep(book, s, a)?; }
            "said" => {
                let unit: usize = arg(a, "unit")?;
                let t = text_mut(s, a)?;
                if unit >= t.units.len() { return Err(Problem("argument")); }
                if let (Some(theme_id), Some(accept)) = (some::<u32>(a, "unsure"), some::<bool>(a, "accept")) {
                    // Settle one undecided theme without clearing any sibling undecided themes on this unit.
                    let exists = t.coding.theme(theme_id).is_some();
                    if let Some(c) = t.coding.coded.get_mut(unit) {
                        c.unsure.retain(|&x| x != theme_id);
                        if accept && exists && !c.marks.iter().any(|m| m.theme == theme_id) {
                            c.marks.push(coding::Mark { theme: theme_id, start: 0, end: t.units[unit].text.len() });
                            c.nothing = false;
                        }
                    }
                } else {
                    let themes: Vec<u32> = arg(a, "themes")?;
                    let frame: Vec<u32> = t.coding.themes.iter().map(|t| t.id).collect();
                    let themes: Vec<u32> = themes.into_iter().filter(|t| frame.contains(t)).collect();
                    // the random sample says how good the coding is; anything else is only a correction
                    if t.coding.sample.contains(&unit) && some::<bool>(a, "blind").unwrap_or(false) { t.coding.fixed.remove(&unit); t.coding.said.insert(unit, Said { themes, frame }); } else { t.coding.fixed.insert(unit, themes); }
                }
                keep(book, s, a)?;
            }
            "undo" => { let unit: usize = arg(a, "unit")?; let t = text_mut(s, a)?; t.coding.fixed.remove(&unit); keep(book, s, a)?; }
            "claim" => {
                let r = s.report.as_mut().ok_or(Problem("noreport"))?;
                match arg::<String>(a, "do")?.as_str() {
                    "reword" => r.reword(arg(a, "id")?, &arg::<String>(a, "text")?),
                    "plain" => { let id: u32 = arg(a, "id")?; let facts = r.facts.clone(); if let Some(c) = r.sections.iter_mut().flat_map(|s| &mut s.claims).find(|c| c.id == id) && let Some(f) = c.facts.first().and_then(|f| facts.get(f)) { c.text = report::plainly(f); c.by = By::Code; c.odd.clear(); } }
                    "drop" => { let id: u32 = arg(a, "id")?; r.sections.iter_mut().for_each(|s| s.claims.retain(|c| c.id != id)); r.summary.retain(|c| *c != id); }
                    "lead" => { let id: u32 = arg(a, "id")?; if r.summary.contains(&id) { r.summary.retain(|c| *c != id); } else if r.claim(id).is_some() { r.summary.push(id); } }
                    "unquote" => { let (id, unit, source): (u32, usize, String) = (arg(a, "id")?, arg(a, "unit")?, arg(a, "source")?); r.sections.iter_mut().flat_map(|s| &mut s.claims).filter(|c| c.id == id).for_each(|c| c.quotes.retain(|q| q.unit != unit || q.source != source)); }
                    "reading" => { let i: usize = arg(a, "section")?; r.sections.get_mut(i).ok_or(Problem("argument"))?.reading = arg::<String>(a, "text")?.trim().to_owned(); }
                    "add" => {
                        let (i, id): (usize, String) = (arg(a, "section")?, arg(a, "fact")?);
                        let f = facts(s).into_iter().find(|f| f.id == id).ok_or(Problem("argument"))?;
                        let r = s.report.as_mut().unwrap();
                        // the report keeps its own numbering, so a fact from a later count needs a free one
                        let id = if r.facts.get(&f.id).is_some_and(|x| *x != f) { (1..).map(|n| format!("F{}", 9000 + n)).find(|k| !r.facts.contains_key(k)).unwrap() } else { f.id.clone() };
                        let f = Fact { id: id.clone(), ..f };
                        r.next += 1;
                        let c = report::Claim { id: r.next, text: report::plainly(&f), facts: vec![id.clone()], by: By::Code, quotes: vec![], turned: None, odd: vec![] };
                        r.facts.insert(id, f);
                        r.sections.get_mut(i).ok_or(Problem("argument"))?.claims.push(c);
                    }
                    _ => return Err(Problem("argument")),
                }
                book.put("report", &s.report)?;
            }
            _ => return Err(Problem("method")),
        }
        book.put("changed", &now())?;
        Ok(Value::Null)
    }

    fn overview(&self, p: &Project, s: &State) -> Result<Value, Problem> {
        let out = s.survey.as_ref().map(|v| {
            let w = v.weighted().then(|| { let on: Vec<f64> = (0..v.data.rows).filter(|&i| v.included[i]).map(|i| v.weights[i]).collect(); let (a, b) = (on.iter().sum::<f64>(), on.iter().map(|w| w * w).sum::<f64>()); let mean = a / on.len().max(1) as f64; json!({ "effective": stats::effective(a, b), "low": on.iter().copied().fold(f64::MAX, f64::min) / mean, "high": on.iter().copied().fold(0.0, f64::max) / mean, "off": s.raked.map(|r| r.1) }) });
            json!({ "id": s.file.as_ref().map(|f| f.0), "name": s.file.as_ref().map(|f| &f.1), "rows": v.data.rows, "included": v.included.iter().filter(|i| **i).count(), "columns": v.data.columns.len(), "questions": v.questions.iter().filter(|q| !q.id.starts_with(THEMES) && !matches!(q.kind, Kind::Id | Kind::Weight | Kind::Skip)).count(), "weighted": w,
                "weight_columns": v.data.columns.iter().enumerate().filter(|(i, c)| Some(*i) == v.data.weight || v.questions.iter().any(|q| q.kind == Kind::Weight && q.columns.first() == Some(&c.name))).map(|(_, c)| &c.name).collect::<Vec<_>>() })
        });
        let todo: usize = s.texts.iter().filter(|t| t.on && (t.coding.coded.is_empty() || !t.coding.stale.is_empty() || t.coding.waiting() > 0)).map(|t| t.units.iter().filter(|u| !empty(&u.text)).map(|u| 90 + words(&u.text) * 4).sum::<usize>()).sum();
        value(json!({
            "id": p.id, "name": s.name, "survey": out, "docs": s.docs, "aims": s.aims, "details": s.details, "weighting": s.weighting, "cut": s.cut, "brief": !s.brief.is_empty(),
            "flagged": s.quality.suggested.len(), "out": s.out.len(),
            "texts": s.texts.iter().map(|t| json!({ "id": t.id, "title": t.title, "interviews": t.interviews, "on": t.on, "people": t.people, "units": t.units.iter().filter(|u| !empty(&u.text)).count(), "themes": t.coding.themes.len(), "names": t.coding.themes.iter().map(|x| &x.name).collect::<Vec<_>>(), "coded": !t.coding.coded.is_empty(), "stale": !t.coding.stale.is_empty(), "waiting": t.coding.waiting(), "sample": t.coding.sample.len(), "said": t.coding.sample.iter().filter(|u| t.coding.said.contains_key(u)).count(), "unsure": unsure(t).len() })).collect::<Vec<_>>(),
            "report": s.report.as_ref().map(|r| json!({ "made": r.made, "model": r.model })), "tokens": todo, "ready": self.model().is_some(),
        }))
    }

    /// Starts a step, or everything from files to report. Each picks up where the last run left off.
    fn run(self: &Arc<Self>, a: Value) -> Result<Value, Problem> {
        let what: String = some(&a, "what").unwrap_or_else(|| "all".into());
        let p = if what == "fetch" { self.project().ok() } else { Some(self.project()?) };
        if matches!(what.as_str(), "fix" | "english" | "themes" | "code") && self.model().is_none() { return Err(Problem("nomodel")); }
        {
            let mut j = self.job.lock().unwrap();
            if j.running { return Err(Problem("running")); }
            *j = Job { running: true, what: what.clone(), project: p.as_ref().map_or(String::new(), |p| p.id.clone()), step: "start".into(), serial: j.serial + 1, ..Default::default() };
        }
        self.stop.store(false, Ordering::Relaxed);
        let me = self.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.go(p.as_deref(), &what, &a))).unwrap_or(Err(Problem("other")));
            let mut j = me.job.lock().unwrap();
            j.running = false;
            j.text = None;
            j.error = r.err().map(|e| e.0.to_owned());
        });
        Ok(Value::Null)
    }
    fn go(&self, p: Option<&Project>, what: &str, a: &Value) -> Result<(), Problem> {
        if what == "fetch" { return self.fetch(&arg::<Vec<String>>(a, "packs")?); }
        let p = p.ok_or(Problem("closed"))?;
        match what {
            "hear" => self.hear(p, a),
            "fix" | "english" => self.go_over(p, what, a),
            "themes" => self.work(p, false, Until::Themes),
            "code" => self.work(p, false, Until::Codes),
            "auto" => {
                self.hear(p, a)?;
                if self.model().is_some() {
                    self.go_over(p, "fix", a)?;
                    let mut s = p.state.write().unwrap();
                    let s = &mut *s;
                    for id in s.talks.iter().filter(|t| t.1.waiting() > 0).map(|t| *t.0).collect::<Vec<_>>() { s.talks.get_mut(&id).unwrap().settle(true); put_talk(s, &p.book, id)?; }
                    gather(s, &p.book)?;
                }
                self.work(p, false, Until::Report)
            }
            _ => self.work(p, some(a, "rewrite").unwrap_or(false), Until::Report),
        }
    }
    fn tell(&self, step: &str, done: usize, total: usize) { let mut j = self.job.lock().unwrap(); (j.step, j.done, j.total) = (step.to_owned(), done, total); }

    fn fetch(&self, packs: &[String]) -> Result<(), Problem> {
        let on: Vec<&speech::Pack> = packs.iter().map(|p| speech::pack(p).ok_or(Problem("argument"))).collect::<Result<_, _>>()?;
        let total: u64 = on.iter().map(|p| p.size()).sum();
        let mut before = 0;
        for p in on {
            p.fetch(&self.ears(), &self.stop, &|n| self.tell("fetch", ((before + n) / 1_000_000) as usize, (total / 1_000_000) as usize))?;
            before += p.size();
        }
        Ok(())
    }

    /// Writes out the recordings that aren't yet, or those asked for again.
    fn hear(&self, p: &Project, a: &Value) -> Result<(), Problem> {
        let ids: Option<Vec<i64>> = some(a, "ids");
        let todo: Vec<(i64, String)> = { let s = p.state.read().unwrap(); s.docs.iter().filter(|d| d.kind == "audio" && ids.as_ref().map_or(!s.talks.contains_key(&d.id), |i| i.contains(&d.id))).map(|d| (d.id, d.name.clone())).collect() };
        if todo.is_empty() { return Ok(()); }
        let (ears, spoken) = { let s = self.settings.lock().unwrap(); (s.ears.clone(), s.spoken.clone()) };
        let missing: Vec<String> = ["voices".to_owned(), ears.clone()].into_iter().filter(|x| speech::pack(x).is_some_and(|x| !x.here(&self.ears()))).collect();
        self.fetch(&missing)?;
        let people: usize = some(a, "people").unwrap_or(0);
        for (id, name) in todo {
            self.job.lock().unwrap().text = Some(name.clone());
            self.tell("open", 0, 0);
            let sound = speech::read(&name, &p.book.bytes(id)?, &self.stop)?;
            self.tell("voices", 0, 0);
            let spans = speech::voices(&self.ears(), &sound, people.min(12), &|a, b| self.tell("voices", a, b))?;
            if self.stop.load(Ordering::Relaxed) { return Err(Problem("stopped")); }
            self.tell("hear", 0, 0);
            let heard = speech::hear(&self.ears(), &ears, &spoken, &sound, &spans, &self.stop, &|a, b| self.tell("hear", a, b))?;
            // each one is safe as soon as it's done
            let mut s = p.state.write().unwrap();
            s.talks.insert(id, Talk::new(&heard, &spans, &ears));
            put_talk(&mut s, &p.book, id)?;
            gather(&mut s, &p.book)?;
        }
        p.book.put("changed", &now())
    }

    /// Corrections, or a translation, of every transcript that hasn't had one.
    fn go_over(&self, p: &Project, what: &str, a: &Value) -> Result<(), Problem> {
        let model = self.model().ok_or(Problem("nomodel"))?;
        let ids: Option<Vec<i64>> = some(a, "ids");
        let (todo, about) = {
            let s = p.state.read().unwrap();
            let todo: Vec<(i64, String)> = s.docs.iter().filter(|d| s.talks.get(&d.id).is_some_and(|t| ids.as_ref().map_or(what == "english" || !t.fixed, |i| i.contains(&d.id)))).map(|d| (d.id, d.name.clone())).collect();
            let mut about = format!("The study: {}.\n", s.name);
            if !s.aims.is_empty() { about += &format!("It wants to know:\n{}\n", s.aims.join("\n")); }
            if let Some(t) = s.details.get("terms").filter(|t| !t.trim().is_empty()) { about += &format!("Names and terms that come up: {}\n", t.trim()); }
            (todo, about + "\n")
        };
        for (id, name) in todo {
            self.job.lock().unwrap().text = Some(name);
            let tell = |step: &'static str, a: usize, b: usize| self.tell(step, a, b);
            let d = Desk { book: &p.book, model: model.as_ref(), stop: &self.stop, step: if what == "fix" { "fix" } else { "translate" }, tell: &tell };
            let mut t = p.state.read().unwrap().talks[&id].clone();
            if what == "fix" { talk::fix(&d, &mut t, &about)?; } else { talk::english(&d, &mut t, &about)?; }
            let mut s = p.state.write().unwrap();
            s.talks.insert(id, t);
            put_talk(&mut s, &p.book, id)?;
            gather(&mut s, &p.book)?;
        }
        Ok(())
    }

    /// A question in plain words goes to the survey or to the interviews, whichever can answer it.
    fn question(&self, p: &Project, question: &str) -> Result<Value, Problem> {
        let m = self.model().ok_or(Problem("nomodel"))?;
        let s = p.state.read().unwrap();
        let units: Vec<Unit> = s.texts.iter().find(|t| t.interviews).map(|t| t.units.clone()).unwrap_or_default();
        let stop = AtomicBool::new(false);
        let d = Desk { book: &p.book, model: m.as_ref(), stop: &stop, step: "ask", tell: &|_, _, _| {} };
        let table = s.survey.is_some() && (units.is_empty() || {
            let list: String = s.survey.iter().flat_map(|v| &v.questions).filter(|q| q.closed()).take(60).map(|q| format!("- {}\n", crate::text::short(&findings::title(q), 90))).collect();
            let r = d.ask("You sort a researcher's questions. Reply with one letter.", &format!("Survey questions with fixed answers:\n{list}\nThere are also interviews, where people talk in their own words.\n\nThe researcher asks: {question}\n\nA: This asks for numbers the survey has.\nB: This asks what people say, think or experience, for the interviews.\n\nA or B?"), 10)?;
            re!(r"\b([AB])\b").captures_iter(&r).last().is_some_and(|c| &c[1] == "A")
        });
        if table { match ask(&s, &p.book, m.as_ref(), question) {
            // the survey doesn't ask it, but somebody may have said it
            Err(Problem("nomatch")) if !units.is_empty() => {}
            r => return value(json!({ "table": r? })),
        } }
        let who = s.who.clone();
        // nobody has to wait for the model to go on working
        drop(s);
        if units.is_empty() { return Err(Problem("nointerviews")); }
        let r = answer::ask(&d, &units, question)?;
        value(json!({ "answer": { "read": r.read, "of": r.of, "dropped": r.dropped, "said": r.said.iter().map(|x| json!({ "text": x.text, "from": x.units.iter().map(|&u| json!({ "unit": u, "who": who.get(units[u].from).map(|w| &w.0), "text": units[u].text, "clip": units[u].clip })).collect::<Vec<_>>() })).collect::<Vec<_>>() } }))
    }

    fn work(&self, p: &Project, rewrite: bool, until: Until) -> Result<(), Problem> {
        let model = self.model();
        let job = self.job.clone();
        let tell = move |step: &'static str, done: usize, total: usize| { let mut j = job.lock().unwrap(); (j.step, j.done, j.total) = (step.to_owned(), done, total); };
        let language = self.settings.lock().unwrap().language.clone();
        let desk = model.as_deref().map(|m| Desk { book: &p.book, model: m, stop: &self.stop, step: "start", tell: &tell });

        let (aims, brief) = { let s = p.state.read().unwrap(); (s.aims.clone(), s.brief.clone()) };
        if aims.is_empty() && !brief.is_empty() {
            tell("brief", 0, 0);
            let found = report::aims(desk.as_ref(), &brief)?;
            p.book.put("aims", &found)?;
            p.state.write().unwrap().aims = found;
        }
        let mut changed = rewrite;
        if let Some(d) = &desk {
            let list: Vec<(usize, String)> = p.state.read().unwrap().texts.iter().enumerate().filter(|(_, t)| t.on && (t.coding.coded.is_empty() || !t.coding.stale.is_empty() || t.coding.waiting() > 0)).map(|(i, t)| (i, t.title.clone())).collect();
            for (i, title) in list {
                self.job.lock().unwrap().text = Some(title);
                let (units, mut c, question, interviews, id, aims) = { let s = p.state.read().unwrap(); let t = &s.texts[i]; (t.units.clone(), t.coding.clone(), t.title.clone(), t.interviews, t.id.clone(), s.aims.join("\n")) };
                let src = Source { question: &question, aims: &aims, interviews, language: &language };
                if c.themes.is_empty() {
                    match coding::draft(d, &src, &units, &mut c) { Err(Problem("notext" | "nothemes")) => continue, r => r? }
                    // the frame is kept even if the coding is stopped half way
                    p.state.write().unwrap().texts[i].coding = c.clone();
                    p.book.put(&format!("coding:{id}"), &c)?;
                }
                if until == Until::Themes { continue; }
                let stale = if c.coded.is_empty() { vec![] } else { c.stale.clone() };
                if c.coded.is_empty() || c.waiting() > 0 { coding::code(d, &src, &units, &mut c, &[])?; }
                if !stale.is_empty() { coding::code(d, &src, &units, &mut c, &stale)?; }
                p.book.put(&format!("coding:{id}"), &c)?;
                let mut s = p.state.write().unwrap();
                s.texts[i].coding = c;
                refresh(&mut s);
                changed = true;
            }
            self.job.lock().unwrap().text = None;
        }
        if until != Until::Report { return p.book.put("changed", &now()); }
        let none = p.state.read().unwrap().aims.is_empty();
        if none && let Some(d) = &desk {
            tell("brief", 0, 0);
            let found = { let s = p.state.read().unwrap(); let texts: Vec<Coded> = s.texts.iter().filter(|t| t.on).map(Text::as_coded).collect(); report::guess_aims(d, s.survey.as_ref(), &texts)? };
            p.book.put("aims", &found)?;
            p.state.write().unwrap().aims = found;
        }
        let s = p.state.read().unwrap();
        let all = facts(&s);
        // a report that's there already stays unless something it rests on has changed (exclusions, weights, cuts, or blind checks)
        let same = s.report.as_ref().is_some_and(|r| {
            r.sections.iter().map(|x| &x.aim).eq(s.aims.iter())
                && r.model == model.as_ref().map_or("", |m| m.name())
                && r.facts.values().all(|f| all.iter().any(|n| n.sort == f.sort && n.about == f.about && n.theme == f.theme && n.values == f.values && n.text == f.text && n.unchecked == f.unchecked))
        });
        if !changed && same { return Ok(()); }
        tell("write", 0, 0);
        let texts: Vec<Coded> = s.texts.iter().filter(|t| t.on && !t.coding.coded.is_empty()).map(Text::as_coded).collect();
        let mut r = report::write(desk.as_ref(), &s.name, &s.aims, &all, &texts, s.survey.as_ref())?;
        // what a person wrote is theirs and comes along
        if let Some(old) = &s.report {
            for (o, sec) in old.sections.iter().flat_map(|x| x.claims.iter().map(move |c| (c, &x.aim))).filter(|x| x.0.by == By::Person) {
                let mut c = o.clone();
                r.next += 1;
                c.id = r.next;
                // its facts are kept under numbers of their own
                c.facts = o.facts.iter().filter_map(|f| old.facts.get(f)).map(|f| { let id = (1..).map(|n| format!("F{}", 9000 + n)).find(|k| !r.facts.contains_key(k)).unwrap(); r.facts.insert(id.clone(), Fact { id: id.clone(), ..f.clone() }); id }).collect();
                match r.sections.iter_mut().position(|x| &x.aim == sec) { Some(k) => r.sections[k].claims.push(c), None => if let Some(x) = r.sections.last_mut() { x.claims.push(c); } }
            }
        }
        drop(texts);
        drop(s);
        p.book.put("report", &r)?;
        p.book.put("changed", &now())?;
        p.state.write().unwrap().report = Some(r);
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Until { Themes, Codes, Report }

fn unpack(path: &Path, sound: &[f32]) -> Result<(), Problem> {
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, speech::wav(speech::small(sound)))?;
    Ok(std::fs::rename(tmp, path)?)
}
fn put_talk(s: &mut State, book: &Book, id: i64) -> Result<(), Problem> {
    let t = &s.talks[&id];
    book.put(&format!("talk:{id}"), t)?;
    s.said.insert(id, spoken(id, t));
    if let Some(d) = s.docs.iter_mut().find(|d| d.id == id) { d.hear(t); }
    Ok(())
}
/// Passages with each speaker's number within this interview.
fn numbered(list: impl Iterator<Item = (docs::Passage, Option<(i64, f32, f32)>)>) -> (Vec<Unit>, Vec<String>) {
    let mut names: Vec<String> = vec![];
    let units = list.map(|(p, clip)| {
        let from = names.iter().position(|x| *x == p.speaker).unwrap_or_else(|| { names.push(p.speaker.clone()); names.len() - 1 });
        Unit { from, text: masked(&p.text), speaker: p.speaker, question: masked(&p.question), clip }
    }).collect();
    (units, names)
}
fn spoken(id: i64, t: &Talk) -> (Vec<Unit>, Vec<String>) { numbered(t.passages().into_iter().map(|(p, a, b)| (p, Some((id, a, b))))) }

/// Puts the interviews together into one text to be coded, and fits the coding to it.
fn gather(s: &mut State, book: &Book) -> Result<(), Problem> {
    let (mut units, mut who): (Vec<Unit>, Vec<(String, String)>) = Default::default();
    for d in &mut s.docs {
        let Some((list, names)) = s.said.get(&d.id) else { continue };
        let stem = d.name.rsplit_once('.').map_or(d.name.as_str(), |x| x.0);
        for u in list { units.push(Unit { from: who.len() + u.from, speaker: if u.speaker.is_empty() { stem.to_owned() } else { u.speaker.clone() }, ..u.clone() }); }
        for n in names { who.push((if names.len() == 1 || n.is_empty() { stem.to_owned() } else { format!("{stem}, {n}") }, d.group.clone())); }
        (d.people, d.passages) = (names.len(), list.len());
    }
    let old = s.texts.iter().position(|t| t.interviews).map(|i| s.texts.remove(i));
    let (mut coding, on) = old.map_or_else(|| (book.get::<Coding>("coding:interviews").unwrap_or_default(), book.get::<BTreeMap<String, bool>>("use").and_then(|u| u.get("interviews").copied()).unwrap_or(true)), |t| (t.coding, t.on));
    s.who = who;
    if units.is_empty() { return Ok(()); }
    let before = coding.made_for.clone();
    coding.fit(&units);
    if before != coding.made_for { book.put("coding:interviews", &coding)?; }
    s.texts.insert(0, Text { id: "interviews".into(), title: "Interviews".into(), interviews: true, coding, units, people: s.who.len(), on });
    Ok(())
}

fn guess_name(paths: &[String]) -> String {
    let stem = |p: &String| Path::new(p).file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ").trim().to_owned());
    paths.iter().find(|p| is_survey(p)).or(paths.first()).and_then(stem).filter(|s| !s.is_empty()).unwrap_or_else(|| "New project".into())
}
fn ending(p: &str) -> String { p.rsplit('.').next().unwrap_or("").to_lowercase() }
fn is_survey(p: &str) -> bool { matches!(ending(p).as_str(), "sav" | "zsav" | "csv" | "tsv" | "xlsx" | "xls" | "xlsm" | "xlsb" | "ods") }

fn read_survey(name: &str, b: &[u8]) -> Result<crate::data::Data, Problem> {
    let mut d = match ending(name).as_str() { "sav" | "zsav" => sav::read(b)?, "csv" | "tsv" => sheet::csv(b)?, _ => sheet::excel(b)? };
    if d.rows == 0 || d.columns.is_empty() { return Err(Problem("empty")); }
    vars::add_age_bands(&mut d);
    Ok(d)
}
/// Puts files in the project. What couldn't be read comes back by name with the reason.
fn add(book: &Book, paths: &[String], cache: &str) -> Vec<(String, &'static str)> {
    let mut lost = vec![];
    for p in paths {
        let name = Path::new(p).file_name().map_or(p.clone(), |n| n.to_string_lossy().into_owned());
        let one = || -> Result<(), Problem> {
            let kind = ending(&name);
            let audio = speech::KINDS.contains(&kind.as_str());
            if std::fs::metadata(p)?.len() > if audio { 4_000_000_000 } else { 400_000_000 } { return Err(Problem("big")); }
            if audio {
                let b = std::fs::read(p)?;
                let sound = speech::read(&name, &b, &AtomicBool::new(false))?;
                // an hour of studio sound is ten times what speech needs
                let id = if b.len() > sound.len() * 5 / 2 { drop(b); book.add_file(&name, "audio", &speech::wav(speech::small(&sound)))? } else { book.add_file(&name, "audio", &b)? };
                book.put(&format!("secs:{id}"), &(sound.len() as f32 / speech::RATE as f32))?;
                return unpack(Path::new(&format!("{cache}{id}.wav")), &sound);
            }
            if !is_survey(&name) && !docs::KINDS.contains(&kind.as_str()) { return Err(Problem("kind")); }
            let b = std::fs::read(p)?;
            if is_survey(&name) {
                read_survey(&name, &b)?;
                // ponytail: one survey file a project; waves and merges when someone needs them
                if book.files()?.iter().any(|f| f.2 == "survey") { return Err(Problem("second")); }
                book.add_file(&name, "survey", &b)?;
            } else {
                let text = docs::paragraphs(&name, &b)?;
                let role = docs::role(&name, &text, &docs::turns(&text));
                book.add_file(&name, if role == docs::Role::Brief { "brief" } else { "interview" }, &b)?;
            }
            Ok(())
        };
        if let Err(e) = one() { lost.push((name, e.0)); }
    }
    lost
}

fn load(book: &Book) -> Result<State, Problem> {
    let mut s = State { name: book.get("name").unwrap_or_default(), file: None, survey: None, weighting: Weighting::None, raked: None, quality: Default::default(), out: BTreeSet::new(), cut: vec![], docs: vec![], brief: vec![], aims: book.get("aims").unwrap_or_default(), texts: vec![], report: book.get("report").flatten(), details: book.get("details").unwrap_or_default(), talks: BTreeMap::new(), said: BTreeMap::new(), who: vec![] };
    let groups: BTreeMap<String, String> = book.get("groups").unwrap_or_default();
    let using: BTreeMap<String, bool> = book.get("use").unwrap_or_default();
    for (id, name, kind) in book.files()? {
        let doc = Doc { id, name: name.clone(), kind: kind.clone(), words: 0, people: 0, passages: 0, group: groups.get(&id.to_string()).cloned().unwrap_or_default(), secs: book.get(&format!("secs:{id}")).unwrap_or(0.0), talk: None };
        if kind == "audio" {
            s.docs.push(doc);
            if let Some(t) = book.get::<Talk>(&format!("talk:{id}")) { s.docs.last_mut().unwrap().hear(&t); s.said.insert(id, spoken(id, &t)); s.talks.insert(id, t); }
            continue;
        }
        let bytes = book.bytes(id)?;
        if kind == "survey" {
            let d = read_survey(&name, &bytes)?;
            let mut q: Vec<Question> = book.get("questions").unwrap_or_default();
            if q.is_empty() || q.iter().any(|q| q.columns.iter().any(|c| !d.columns.iter().any(|x| &x.name == c))) { q = vars::find(&d); }
            s.weighting = book.get("weighting").unwrap_or_else(|| d.weight.map_or(Weighting::None, |w| Weighting::Column { column: d.columns[w].name.clone() }));
            let n = d.rows;
            let v = Survey::new(Arc::new(d), q, None, vec![true; n]);
            s.quality = quality::check(&v);
            s.out = book.get("out").unwrap_or_else(|| s.quality.suggested.iter().copied().collect());
            s.out.retain(|&i| i < n);
            for q in v.questions.iter().filter(|q| q.kind == Kind::Text) {
                let Some(c) = v.data.columns.iter().find(|c| c.name == q.columns[0]) else { continue };
                let units: Vec<Unit> = c.texts().iter().enumerate().filter(|(_, t)| !t.trim().is_empty()).map(|(from, t)| Unit { from, text: masked(t.trim()), ..Default::default() }).collect();
                let real: Vec<&Unit> = units.iter().filter(|u| !empty(&u.text)).collect();
                if real.len() < 10 { continue; }
                let other = re!(r"(?i)\b(?:other|others|specify|sonstiges?|andere[sr]?|anders|autre|otros?|please state|bitte angeben)\b").is_match(&q.text);
                let on = using.get(&q.id).copied().unwrap_or(real.len() >= 50 && !other);
                s.texts.push(Text { id: q.id.clone(), title: findings::title(q), interviews: false, coding: book.get(&format!("coding:{}", q.id)).unwrap_or_default(), people: real.len(), units, on });
            }
            s.file = Some((id, name));
            s.survey = Some(v);
        } else {
            let text = docs::paragraphs(&name, &bytes)?;
            let turns = docs::turns(&text);
            let all: usize = text.iter().map(|p| words(p)).sum();
            if kind == "brief" { s.brief.extend(text); } else { s.said.insert(id, numbered(docs::passages(&turns).into_iter().map(|p| (p, None)))); }
            s.docs.push(Doc { words: all, ..doc });
        }
    }
    gather(&mut s, book)?;
    // coding only counts for the text it was made for
    for t in s.texts.iter_mut().filter(|t| !t.interviews) { t.coding.fit(&t.units); }
    count(&mut s);
    weigh(&mut s).or_else(|_| { s.weighting = Weighting::None; weigh(&mut s) })?;
    s.cut = book.get::<Vec<String>>("cut").map(|c| c.into_iter().filter(|q| s.survey.as_ref().is_some_and(|v| v.question(q).is_some())).collect()).unwrap_or_else(|| s.survey.as_ref().map(findings::banner).unwrap_or_default());
    refresh(&mut s);
    Ok(s)
}

/// Who counts, after exclusions.
fn count(s: &mut State) { if let Some(v) = &mut s.survey { v.included = (0..v.data.rows).map(|i| !s.out.contains(&i)).collect(); let _ = weigh(s); } }

fn weigh(s: &mut State) -> Result<(), Problem> {
    s.raked = None;
    let Some(v) = &mut s.survey else { return Ok(()) };
    let n = v.data.rows;
    v.weights = match &s.weighting {
        Weighting::None => vec![1.0; n],
        Weighting::Column { column } => {
            let c = v.data.columns.iter().find(|c| &c.name == column).ok_or(Problem("argument"))?;
            let w: Vec<f64> = c.numbers().iter().map(|x| if x.is_finite() && *x > 0.0 { *x } else { 0.0 }).collect();
            if w.len() != n || w.iter().all(|x| *x == 0.0) { return Err(Problem("weights")); }
            w
        }
        Weighting::Targets { targets } => {
            if targets.is_empty() { vec![1.0; n] } else {
                let on: Vec<usize> = (0..n).filter(|&i| v.included[i]).collect();
                let mut groups = vec![];
                let mut wants = vec![];
                for t in targets {
                    let a = v.answers.get(&t.question).ok_or(Problem("argument"))?;
                    if (t.shares.iter().map(|x| x.1).sum::<f64>() - 1.0).abs() > 0.005 || t.shares.iter().any(|x| x.1 < 0.0 || x.0 >= a.given.len()) { return Err(Problem("sum")); }
                    let g: Vec<Option<usize>> = on.iter().map(|&i| t.shares.iter().position(|x| a.given[x.0][i])).collect();
                    // nobody can stand in for a group with nobody in it
                    if t.shares.iter().enumerate().any(|(k, x)| x.1 > 0.0 && !g.contains(&Some(k))) { return Err(Problem("nobody")); }
                    groups.push(g);
                    wants.push(t.shares.iter().map(|x| x.1).collect());
                }
                let r = stats::rake(on.len(), &groups, &wants, &vec![1.0; on.len()], 5.0);
                s.raked = Some((r.rounds, r.off));
                let mut w = vec![0.0; n];
                for (k, &i) in on.iter().enumerate() { w[i] = r.weights[k]; }
                w
            }
        }
    };
    Ok(())
}

/// Coded text takes its place among the questions.
fn refresh(s: &mut State) {
    let Some(v) = &mut s.survey else { return };
    v.questions.retain(|q| !q.id.starts_with(THEMES));
    for t in s.texts.iter().filter(|t| !t.interviews && !t.coding.coded.is_empty()) {
        let (q, a) = findings::as_question(v, &t.id, &t.title, &t.coding, &t.units);
        v.add(q, a);
    }
}
fn keep(book: &Book, s: &mut State, a: &Value) -> Result<(), Problem> { let t = text(s, a)?; book.put(&format!("coding:{}", t.id), &t.coding)?; refresh(s); Ok(()) }
fn text<'a>(s: &'a State, a: &Value) -> Result<&'a Text, Problem> { let id: String = arg(a, "text")?; s.texts.iter().find(|t| t.id == id).ok_or(Problem("argument")) }
fn text_mut<'a>(s: &'a mut State, a: &Value) -> Result<&'a mut Text, Problem> { let id: String = arg(a, "text")?; s.texts.iter_mut().find(|t| t.id == id).ok_or(Problem("argument")) }
fn unsure(t: &Text) -> Vec<usize> { (0..t.coding.coded.len()).filter(|i| !t.coding.coded[*i].unsure.is_empty() && !t.coding.fixed.contains_key(i) && !t.coding.said.contains_key(i)).collect() }

fn units(t: &Text, a: &Value) -> Result<Value, Problem> {
    let theme: Option<u32> = some(a, "theme");
    let find = plain(&some::<String>(a, "find").unwrap_or_default());
    let show: String = some(a, "show").unwrap_or_default();
    let odd: BTreeSet<usize> = if show == "unsure" { unsure(t).into_iter().collect() } else { BTreeSet::new() };
    let on: Vec<usize> = (0..t.units.len()).filter(|&i| {
        let c = t.coding.coded.get(i);
        (match show.as_str() { "unsure" => odd.contains(&i), "none" => c.is_some() && t.coding.themes_of(i).is_empty() && !empty(&t.units[i].text), "fixed" => t.coding.fixed.contains_key(&i), _ => !empty(&t.units[i].text) })
            && theme.is_none_or(|x| t.coding.themes_of(i).contains(&x)) && (find.is_empty() || plain(&t.units[i].text).contains(&find))
    }).collect();
    let (at, most): (usize, usize) = (some(a, "at").unwrap_or(0), 60);
    value(json!({ "total": on.len(), "items": on.iter().skip(at).take(most).map(|&i| { let c = t.coding.coded.get(i); json!({ "unit": i, "from": t.units[i].from, "speaker": t.units[i].speaker, "question": t.units[i].question, "text": t.units[i].text, "clip": t.units[i].clip, "themes": t.coding.themes_of(i), "marks": c.map(|c| c.marks.iter().map(|m| json!({ "theme": m.theme, "start": chars(&t.units[i].text, m.start), "end": chars(&t.units[i].text, m.end) })).collect::<Vec<_>>()), "unsure": c.map(|c| &c.unsure), "fixed": t.coding.fixed.contains_key(&i), "said": t.coding.said.contains_key(&i) }) }).collect::<Vec<_>>() }))
}
/// JavaScript counts text in UTF-16.
fn chars(s: &str, byte: usize) -> usize { s.get(..byte).map_or(0, |s| s.encode_utf16().count()) }

/// Enough about each flagged respondent to judge the flag.
fn who(s: &State) -> Vec<Value> {
    let Some(v) = &s.survey else { return vec![] };
    let id = v.questions.iter().find(|q| q.kind == Kind::Id).and_then(|q| v.data.columns.iter().find(|c| c.name == q.columns[0]));
    let mut by: BTreeMap<usize, Vec<(Fault, &str)>> = BTreeMap::new();
    for f in &s.quality.flags { by.entry(f.row).or_default().push((f.fault, &f.detail)); }
    let mut on: Vec<_> = by.into_iter().collect();
    on.sort_by_key(|(r, f)| (!s.quality.suggested.contains(r), std::cmp::Reverse(f.len()), *r));
    on.into_iter().map(|(r, f)| json!({ "row": r, "id": id.map(|c| match &c.cells { crate::data::Cells::Number(x) => findings::decimal(x[r]), crate::data::Cells::Text(x) => x[r].clone() }), "flags": f, "suggested": s.quality.suggested.contains(&r), "out": s.out.contains(&r) })).collect()
}

fn change(q: &mut Question, a: &Value) -> Result<(), Problem> {
    if let Some(t) = some::<String>(a, "label").filter(|t| !t.trim().is_empty()) { if q.item.is_some() { q.item = Some(t.trim().into()); } else { q.text = t.trim().into(); } }
    if let Some(k) = some::<Kind>(a, "kind") {
        // a kind only fits columns of its own sort
        let fits = match (q.kind, k) { (x, y) if x == y => true, (_, Kind::Skip) => true, (Kind::Multi, _) | (_, Kind::Multi) => false, (_, Kind::Single | Kind::Scale) => !q.codes.is_empty(), _ => true };
        if !fits { return Err(Problem("kindfit")); }
        q.kind = k;
    }
    if let Some(b) = some(a, "about") { q.about = b; }
    if let Some(b) = some(a, "reversed") { q.reversed = b; }
    if let Some(c) = some::<Vec<Value>>(a, "codes") {
        for (code, new) in q.codes.iter_mut().zip(&c) {
            if let Some(l) = some::<String>(new, "label").filter(|l| !l.trim().is_empty()) { code.label = l.trim().into(); }
            if let Some(p) = some::<Part>(new, "part") { code.part = p; }
        }
    }
    Ok(())
}

fn facts(s: &State) -> Vec<Fact> {
    let texts: Vec<Coded> = s.texts.iter().filter(|t| t.on && !t.coding.coded.is_empty()).map(Text::as_coded).collect();
    findings::facts(s.survey.as_ref(), &texts, &s.cut)
}

/// A question in plain words becomes a table. The model picks the questions; code counts.
fn ask(s: &State, book: &Book, m: &dyn Model, question: &str) -> Result<Value, Problem> {
    let v = s.survey.as_ref().ok_or(Problem("nosurvey"))?;
    let on: Vec<&Question> = v.questions.iter().filter(|q| q.closed() || q.kind == Kind::Number).collect();
    let list: String = on.iter().enumerate().map(|(i, q)| format!("{}. {}{}\n", i + 1, crate::text::short(&findings::title(q), 130), if q.closed() { format!(" [{}]", crate::text::short(&q.answers().map(|c| c.1.label.as_str()).collect::<Vec<_>>().join("; "), 90)) } else { String::new() })).collect();
    let stop = AtomicBool::new(false);
    let d = Desk { book, model: m, stop: &stop, step: "ask", tell: &|_, _, _| {} };
    let r = d.ask("You turn a researcher's request into a cross-table. Reply only in the format asked for.", &format!("Survey questions, with answers in brackets:\n{list}\nRequest: {question}\n\nWhich question should be in the rows, which questions should it be split by, and should only some people be counted?\nReply on three lines:\nROWS: one number\nBY: numbers separated by commas, or NONE\nONLY: question number = exact answer text, or NONE\nIf no question fits the request, reply only: NO MATCH"), 200)?;
    let line = |k: &str| r.lines().find_map(|l| l.trim().trim_matches('*').strip_prefix(k)).map(|l| l.trim_matches(['*', ' ', ':']).to_owned()).unwrap_or_default();
    let nums = |s: &str| re!(r"\d+").find_iter(s).filter_map(|m| on.get(m.as_str().parse::<usize>().ok()?.checked_sub(1)?)).map(|q| q.id.clone()).collect::<Vec<_>>();
    let rows = nums(&line("ROWS")).into_iter().next().ok_or(Problem("nomatch"))?;
    let mut spec = Spec { banner: nums(&line("BY")).into_iter().filter(|q| *q != rows).take(4).collect(), question: rows, ..Default::default() };
    if let Some((q, answer)) = line("ONLY").split_once('=') && let Some(id) = nums(q).into_iter().next() && let Some(q) = v.question(&id) {
        let want = plain(answer);
        let codes: Vec<usize> = q.answers().filter(|c| { let l = plain(&c.1.label); l == want || want.split([';', ',']).any(|w| w.trim() == l) }).map(|c| c.0).collect();
        // an answer that isn't one of the answers would quietly count nobody
        if codes.is_empty() { return Err(Problem("nomatch")); }
        spec.filter.push(tables::Filter { question: id, codes, not: false });
    }
    value(spec)
}

/// The report as it reads now, with figures brought up to date and anything that no longer holds pointed out.
fn shown(s: &State, r: &Report) -> Value {
    let now = facts(s);
    let mut old = vec![];
    let mut facts = r.facts.clone();
    for f in facts.values_mut() {
        match now.iter().find(|n| n.sort == f.sort && n.about == f.about && n.theme == f.theme && (n.text == f.text || n.theme.is_some())) {
            Some(n) if n.values == f.values && n.text == f.text => {}
            _ => old.push(f.id.clone()),
        }
    }
    let texts: Vec<Coded> = s.texts.iter().filter(|t| !t.coding.coded.is_empty()).map(Text::as_coded).collect();
    // a transcript can be put right after it was quoted
    let stands = |q: &findings::Quote| texts.iter().find(|t| t.id == q.source).is_some_and(|t| t.units.get(q.unit).is_some_and(|u| u.text.split_whitespace().collect::<Vec<_>>().join(" ").contains(q.text.trim_matches(['…', ' ']))));
    let claim = |c: &report::Claim| json!({ "id": c.id, "text": r.said(c), "by": c.by, "turned": c.turned, "odd": c.odd, "lead": r.summary.contains(&c.id), "changed": c.facts.iter().any(|f| old.contains(f)) || c.facts.is_empty() && c.quotes.iter().any(|q| !stands(q)), "unchecked": c.facts.iter().any(|f| facts.get(f).is_some_and(|f| f.unchecked)), "quotes": c.quotes.iter().map(|q| json!({ "text": q.text, "english": q.english, "unit": q.unit, "source": q.source, "speaker": credit(s, q), "clip": s.texts.iter().find(|t| t.id == q.source).and_then(|t| t.units.get(q.unit)).filter(|u| crate::text::find(&u.text, q.text.trim_matches(['…', ' '])).is_some()).and_then(|u| u.clip) })).collect::<Vec<_>>(), "facts": c.facts.iter().filter_map(|f| facts.get(f)).map(|f| json!({ "id": f.id, "sort": f.sort, "text": report::filled(&report::plainly(f), &facts), "spec": f.spec, "p": f.p, "chart": findings::chart(s.survey.as_ref(), f, &texts), "source": f.theme.map(|_| f.about[0].trim_start_matches(THEMES)), "theme": f.theme })).collect::<Vec<_>>() });
    json!({ "title": r.title, "made": r.made, "model": r.model, "summary": r.summary.iter().filter_map(|i| r.claim(*i)).map(|c| json!({ "id": c.id, "text": r.said(c) })).collect::<Vec<_>>(), "sections": r.sections.iter().map(|x| json!({ "aim": x.aim, "reading": x.reading, "beside": x.beside, "claims": x.claims.iter().map(claim).collect::<Vec<_>>() })).collect::<Vec<_>>(), "method": method(s) })
}
/// Who said it, without saying who: a number for people interviewed, their group for people surveyed.
fn credit(s: &State, q: &findings::Quote) -> String {
    if q.source == "interviews" { return format!("Participant {}", q.from + 1); }
    let Some(v) = &s.survey else { return String::new() };
    s.cut.iter().take(2).filter_map(|id| { let q2 = v.question(id)?; let a = &v.answers[id]; q2.answers().find(|(k, _)| a.given[*k][q.from]).map(|c| c.1.label.clone()) }).collect::<Vec<_>>().join(", ")
}

/// How it was done, from what was done. Things only the firm knows are left for them to fill in.
fn method(s: &State) -> Vec<String> {
    let mut out = vec![];
    let get = |k: &str| s.details.get(k).map(|v| v.trim()).filter(|v| !v.is_empty());
    for (k, before) in [("sponsor", "Commissioned by"), ("conductor", "Carried out by"), ("population", "Population studied:"), ("sample", "Where the sample came from:"), ("mode", "How people were interviewed:"), ("dates", "Fieldwork:"), ("languages", "Languages:")] { if let Some(v) = get(k) { out.push(format!("{before} {}.", v.trim_end_matches('.'))); } }
    let random = get("random").is_some_and(|r| r == "yes");
    if let Some(v) = &s.survey {
        let n = v.included.iter().filter(|i| **i).count();
        out.push(format!("The survey results are based on {} people.", findings::whole(n)));
        if !s.out.is_empty() { out.push(format!("{} of the {} in the file were left out after checks for copied, rushed, patterned or meaningless answers.", findings::whole(s.out.len()), findings::whole(v.data.rows))); }
        match &s.weighting {
            Weighting::None => out.push("The results are not weighted.".into()),
            w if v.weighted() => {
                let on: Vec<f64> = (0..v.data.rows).filter(|&i| v.included[i]).map(|i| v.weights[i]).collect();
                let e = stats::effective(on.iter().sum(), on.iter().map(|w| w * w).sum());
                let how = match w { Weighting::Column { column } => format!("the weights supplied in the file ({column})"), Weighting::Targets { targets } => format!("raking to known shares for {}", targets.iter().filter_map(|t| v.question(&t.question)).map(|q| format!("“{}”", crate::text::short(&q.text, 60))).collect::<Vec<_>>().join(", ")), Weighting::None => String::new() };
                out.push(format!("The results are weighted by {how}. After weighting, the sample is worth {e:.0} unweighted interviews."));
            }
            _ => {}
        }
        if random { let on: Vec<f64> = (0..v.data.rows).filter(|&i| v.included[i]).map(|i| v.weights[i]).collect(); let e = stats::effective(on.iter().sum(), on.iter().map(|w| w * w).sum()); out.push(format!("The margin of sampling error for the whole sample is plus or minus {:.1} percentage points at 95% confidence, larger for subgroups.", 1.96 * (0.25 / e).sqrt() * 100.0)); }
        else { out.push("No margin of sampling error is given, because the sample is not known to be a random one.".into()); }
        out.push(format!("Differences between groups were tested two-sided at the 95% level using effective sample sizes. Differences were looked for in every closed question, so the list was held to a false discovery rate of 5%. Groups under {} people were not tested.", tables::SMALL));
    }
    if !s.talks.is_empty() {
        let n = s.talks.len();
        let of = |k: usize| if k == n { "all".to_owned() } else { k.to_string() };
        let mut l = format!("{n} recording{} written down by speech recognition software running on the researcher's own computer.", if n == 1 { " was" } else { "s were" });
        let (fixed, checked) = (s.talks.values().filter(|t| t.fixed).count(), s.talks.values().filter(|t| t.checked).count());
        if fixed > 0 { l += &format!(" An AI model suggested corrections to {}.", of(fixed)); }
        l += &if checked == 0 { " No person has checked the transcripts against the recordings.".into() } else { format!(" A person checked {} of them.", of(checked)) };
        out.push(l);
    }
    for t in s.texts.iter().filter(|t| t.on && !t.coding.coded.is_empty()) {
        let c = &t.coding;
        let what = if t.interviews { format!("{} passages from {} people interviewed", findings::whole(t.units.len()), findings::whole(t.people)) } else { format!("{} open answers to “{}”", findings::whole(t.units.iter().filter(|u| !empty(&u.text)).count()), crate::text::short(&t.title, 80)) };
        let mut l = format!("{what} were coded into {} themes by an AI model ({}), twice and independently, with differences settled by a further question.", c.themes.len(), if c.model.is_empty() { "unknown" } else { &c.model });
        let k: Vec<f64> = c.passes.values().copied().filter(|k| k.is_finite()).collect();
        if !k.is_empty() { l += &format!(" The two passes agreed with an average kappa of {:.2}.", k.iter().sum::<f64>() / k.len() as f64); }
        let said = c.sample.iter().filter(|u| c.said.contains_key(u)).count();
        if said >= 30 {
            let k: Vec<f64> = findings::shares(s.survey.as_ref(), &t.as_coded()).iter().filter_map(|x| x.kappa).collect();
            l += &format!(" A person coded a random sample of {said} without seeing the model's codes; average kappa with the model {:.2}.", k.iter().sum::<f64>() / k.len().max(1) as f64);
            if !t.interviews { l += " Shares of themes were corrected with that sample, and their intervals include coding error."; }
        } else { l += " No person has checked a sample of the coding, so shares of themes are the model's own."; }
        out.push(l);
    }
    if let Some(r) = &s.report && !r.model.is_empty() { out.push(format!("An AI model ({}) chose and worded the findings. All figures were calculated by software and inserted into the text, and each sentence was checked against them.{}", r.model, if r.sections.iter().flat_map(|s| &s.claims).any(|c| c.facts.is_empty() && !c.quotes.is_empty()) { " Findings from the interviews rest on the passages quoted under them, and the model was asked again, twice, whether those passages show it." } else { "" })); }
    if s.texts.iter().any(|t| t.interviews && t.on && !t.coding.coded.is_empty()) { out.push("The people interviewed are not a statistical sample. How many of them raised a theme says nothing about how common it is among others.".into()); }
    out
}

fn make(s: &State, kind: &str, id: Option<i64>) -> Result<Vec<u8>, Problem> {
    let texts: Vec<Coded> = s.texts.iter().filter(|t| !t.coding.coded.is_empty()).map(Text::as_coded).collect();
    match kind {
        "tables" => export::tables(s.survey.as_ref().ok_or(Problem("nosurvey"))?, &s.cut, &s.name, &texts),
        "coding" => export::coding(&texts, s.survey.as_ref(), texts.iter().find(|t| t.interviews).map(|t| findings::matrix(t, &s.who)).as_ref()),
        "talk-docx" | "talk-txt" | "talk-srt" => {
            let on: Vec<(&str, &Talk)> = s.docs.iter().filter(|d| id.is_none_or(|i| i == d.id)).filter_map(|d| Some((d.name.rsplit_once('.').map_or(d.name.as_str(), |n| n.0), s.talks.get(&d.id)?))).collect();
            if on.is_empty() { return Err(Problem("argument")); }
            Ok(match kind {
                "talk-docx" => export::transcripts(&s.name, &on)?,
                "talk-txt" => on.iter().map(|(n, t)| format!("{n}\n\n{}\n", t.plain_text())).collect::<String>().into_bytes(),
                _ if on.len() > 1 => return Err(Problem("argument")),
                _ => on[0].1.subtitles().into_bytes(),
            })
        }
        "sav" => Ok(sav::write(&export::coded_data(s.survey.as_ref().ok_or(Problem("nosurvey"))?, &texts))),
        "csv" => export::csv(&export::coded_data(s.survey.as_ref().ok_or(Problem("nosurvey"))?, &texts)),
        "word" | "slides" => {
            let r = s.report.as_ref().ok_or(Problem("noreport"))?;
            let m = method(s);
            let who = |q: &findings::Quote| credit(s, q);
            if kind == "word" { export::word(r, s.survey.as_ref(), &m, &who, &texts) } else { export::slides(r, s.survey.as_ref(), &m, &who, &texts) }
        }
        _ => Err(Problem("argument")),
    }
}
