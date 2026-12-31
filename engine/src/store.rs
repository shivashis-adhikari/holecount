//! One file per project: the files that were added, everything decided since, and every model reply.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::Problem;
use crate::model::Model;

pub struct Book(Mutex<Connection>);

#[derive(Clone, Debug, Serialize)]
pub struct Logged { pub id: i64, pub at: i64, pub step: String, pub model: String, pub system: String, pub prompt: String, pub reply: String, pub input: i64, pub output: i64 }

pub fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }

impl Book {
    pub fn open(path: &Path) -> Result<Self, Problem> {
        let c = Connection::open(path)?;
        c.execute_batch("pragma journal_mode=wal; pragma synchronous=normal; pragma busy_timeout=4000;
            create table if not exists kept(key text primary key, value text not null) without rowid;
            create table if not exists file(id integer primary key, name text not null, kind text not null, bytes blob not null);
            create table if not exists reply(id integer primary key, at integer not null, step text not null, model text not null, system text not null, prompt text not null, reply text not null, input integer not null, output integer not null);
            create index if not exists asked on reply(model, prompt);")?;
        Ok(Self(Mutex::new(c)))
    }
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let v: String = self.0.lock().unwrap().query_row("select value from kept where key=?", [key], |r| r.get(0)).optional().ok()??;
        serde_json::from_str(&v).ok()
    }
    pub fn put<T: Serialize>(&self, key: &str, value: &T) -> Result<(), Problem> {
        let v = serde_json::to_string(value).map_err(|_| Problem("disk"))?;
        self.0.lock().unwrap().execute("insert into kept values(?,?) on conflict(key) do update set value=excluded.value", [key, &v])?;
        Ok(())
    }
    pub fn drop(&self, key: &str) -> Result<(), Problem> { self.0.lock().unwrap().execute("delete from kept where key=?", [key])?; Ok(()) }
    /// Clears survey-scoped state when a survey file is removed or replaced, keeping interviews and aims intact.
    pub fn drop_survey_state(&self) -> Result<(), Problem> {
        let c = self.0.lock().unwrap();
        c.execute_batch("delete from kept where key in ('out','questions','weighting','cut') or (key like 'coding:%' and key != 'coding:interviews');")?;
        if let Some(raw) = c.query_row("select value from kept where key='use'", [], |r| r.get::<_, String>(0)).optional()? {
            if let Ok(mut map) = serde_json::from_str::<std::collections::BTreeMap<String, bool>>(&raw) {
                map.retain(|k, _| k == "interviews");
                if let Ok(v) = serde_json::to_string(&map) {
                    c.execute("insert into kept values('use',?) on conflict(key) do update set value=excluded.value", [&v])?;
                }
            }
        }
        Ok(())
    }
    pub fn add_file(&self, name: &str, kind: &str, bytes: &[u8]) -> Result<i64, Problem> {
        let c = self.0.lock().unwrap();
        c.execute("insert into file(name,kind,bytes) values(?,?,?)", params![name, kind, bytes])?;
        Ok(c.last_insert_rowid())
    }
    pub fn files(&self) -> Result<Vec<(i64, String, String)>, Problem> {
        let c = self.0.lock().unwrap();
        let mut q = c.prepare("select id,name,kind from file order by id")?;
        Ok(q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?)
    }
    pub fn bytes(&self, id: i64) -> Result<Vec<u8>, Problem> { Ok(self.0.lock().unwrap().query_row("select bytes from file where id=?", [id], |r| r.get(0))?) }
    pub fn set_kind(&self, id: i64, kind: &str) -> Result<(), Problem> { self.0.lock().unwrap().execute("update file set kind=? where id=?", params![kind, id])?; Ok(()) }
    pub fn remove_file(&self, id: i64) -> Result<(), Problem> { self.0.lock().unwrap().execute("delete from file where id=?", [id])?; Ok(()) }

    fn asked(&self, model: &str, system: &str, prompt: &str) -> Option<String> {
        self.0.lock().unwrap().query_row("select reply from reply where model=? and prompt=? and system=? order by id desc limit 1", [model, prompt, system], |r| r.get(0)).optional().ok()?
    }
    fn log(&self, step: &str, model: &str, system: &str, prompt: &str, r: &crate::model::Reply) -> Result<(), Problem> {
        self.0.lock().unwrap().execute("insert into reply(at,step,model,system,prompt,reply,input,output) values(?,?,?,?,?,?,?,?)", params![now(), step, model, system, prompt, r.text, r.input as i64, r.output as i64])?;
        Ok(())
    }
    pub fn logged(&self, before: i64, most: usize) -> Result<Vec<Logged>, Problem> {
        let c = self.0.lock().unwrap();
        let mut q = c.prepare("select id,at,step,model,system,prompt,reply,input,output from reply where id<? order by id desc limit ?")?;
        Ok(q.query_map(params![before, most as i64], |r| Ok(Logged { id: r.get(0)?, at: r.get(1)?, step: r.get(2)?, model: r.get(3)?, system: r.get(4)?, prompt: r.get(5)?, reply: r.get(6)?, input: r.get(7)?, output: r.get(8)? }))?.collect::<Result<_, _>>()?)
    }
    /// Requests, tokens in and tokens out so far.
    pub fn spent(&self) -> (i64, i64, i64) {
        self.0.lock().unwrap().query_row("select count(*),coalesce(sum(input),0),coalesce(sum(output),0) from reply", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap_or_default()
    }
    pub fn models(&self) -> Vec<String> {
        let c = self.0.lock().unwrap();
        c.prepare("select distinct model from reply order by model").and_then(|mut q| q.query_map([], |r| r.get(0))?.collect()).unwrap_or_default()
    }
}

/// Asking the model on behalf of a project: remembered, logged, stoppable, several at a time.
pub struct Desk<'a> {
    pub book: &'a Book,
    pub model: &'a dyn Model,
    pub stop: &'a AtomicBool,
    pub step: &'static str,
    /// Called after each reply with how many of this batch are done, and out of how many.
    pub tell: &'a (dyn Fn(&'static str, usize, usize) + Sync),
}

impl Desk<'_> {
    pub fn at(&self, step: &'static str) -> Desk<'_> { Desk { step, ..*self } }
    pub fn ask(&self, system: &str, prompt: &str, tokens: u32) -> Result<String, Problem> {
        if self.stop.load(Ordering::Relaxed) { return Err(Problem("stopped")); }
        if let Some(r) = self.book.asked(self.model.name(), system, prompt) { return Ok(r); }
        let r = self.model.ask(system, prompt, tokens, self.stop)?;
        self.book.log(self.step, self.model.name(), system, prompt, &r)?;
        Ok(r.text)
    }
    /// Asks many things at once. A question the service declines or garbles comes back as None;
    /// a problem that would spoil all of them stops the lot.
    pub fn many<T: Sync, R: Send>(&self, items: &[T], work: impl Fn(&T) -> Result<R, Problem> + Sync) -> Result<Vec<Option<R>>, Problem> {
        let fatal: Mutex<Option<Problem>> = Mutex::new(None);
        let (done, lost) = (AtomicU64::new(0), AtomicU64::new(0));
        (self.tell)(self.step, 0, items.len());
        let out = crate::each(items, self.model.parallel(), |t| {
            if fatal.lock().unwrap().is_some() { return None; }
            let r = work(t);
            (self.tell)(self.step, done.fetch_add(1, Ordering::Relaxed) as usize + 1, items.len());
            match r {
                Ok(r) => Some(r),
                Err(Problem("declined" | "empty" | "refused" | "service")) if lost.fetch_add(1, Ordering::Relaxed) < 3 + items.len() as u64 / 10 => None,
                Err(p) => { fatal.lock().unwrap().get_or_insert(p); None }
            }
        });
        match fatal.into_inner().unwrap() { Some(p) => Err(p), None => Ok(out) }
    }
}
