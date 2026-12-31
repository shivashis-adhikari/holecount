//! The language model behind any of the common services. Two formats cover nearly all of them:
//! OpenAI's chat completions, which most copy, and Anthropic's messages.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::{Problem, re};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply { pub text: String, pub input: u64, pub output: u64 }

pub trait Model: Sync + Send {
    fn name(&self) -> &str;
    /// How many questions it can take at once.
    fn parallel(&self) -> usize;
    fn ask(&self, system: &str, prompt: &str, tokens: u32, stop: &AtomicBool) -> Result<Reply, Problem>;
    /// Seconds until the service takes requests again.
    fn resting(&self) -> u64 { 0 }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Preset { pub id: &'static str, pub name: &'static str, pub url: &'static str, pub key: bool }
const fn preset(id: &'static str, name: &'static str, url: &'static str, key: bool) -> Preset { Preset { id, name, url, key } }
pub const PRESETS: &[Preset] = &[
    preset("anthropic", "Anthropic", "https://api.anthropic.com/v1", true),
    preset("openai", "OpenAI", "https://api.openai.com/v1", true),
    preset("google", "Google Gemini", "https://generativelanguage.googleapis.com/v1beta/openai", true),
    preset("openrouter", "OpenRouter", "https://openrouter.ai/api/v1", true),
    preset("azure", "Azure OpenAI", "https://YOUR-RESOURCE.openai.azure.com/openai/v1", true),
    preset("mistral", "Mistral", "https://api.mistral.ai/v1", true),
    preset("deepseek", "DeepSeek", "https://api.deepseek.com/v1", true),
    preset("groq", "Groq", "https://api.groq.com/openai/v1", true),
    preset("xai", "xAI", "https://api.x.ai/v1", true),
    preset("together", "Together", "https://api.together.xyz/v1", true),
    preset("fireworks", "Fireworks", "https://api.fireworks.ai/inference/v1", true),
    preset("gonka", "GonkaRouter", "https://api.gonkarouter.io/v1", true),
    preset("ollama", "Ollama", "http://localhost:11434/v1", false),
    preset("lmstudio", "LM Studio", "http://localhost:1234/v1", false),
    preset("other", "Other", "", true),
];

pub struct Server {
    /// Up to and including /v1.
    pub url: String,
    pub name: String,
    pub key: Option<String>,
    gate: Gate,
    /// What this model has refused to be told, so it's only told once.
    refused: Mutex<Refused>,
    /// How long an answer usually takes, in seconds.
    usual: Mutex<Option<f64>>,
}
#[derive(Clone, Copy, Default)]
struct Refused { temperature: bool, tokens: bool, effort: bool, /// Thinks past every limit, so it's told not to from the start.
    thinks: bool }

impl Server {
    pub fn new(url: &str, name: &str, key: Option<String>) -> Self {
        Self { url: url.trim().trim_end_matches('/').to_owned(), name: name.trim().to_owned(), key: key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()), gate: Gate::default(), refused: Mutex::default(), usual: Mutex::default() }
    }
}

/// How many requests the service has turned out to take at once. Some accounts get four.
struct Gate(Mutex<Room>, Condvar);
struct Room { inside: usize, most: usize, served: usize, /// The service asked everyone to wait until then.
    until: Option<Instant> }
impl Default for Gate {
    fn default() -> Self { Self(Mutex::new(Room { inside: 0, most: usize::MAX, served: 0, until: None }), Condvar::new()) }
}
impl Gate {
    fn enter(&self, stop: &AtomicBool) -> Result<(), Problem> {
        let mut g = self.0.lock().unwrap();
        while g.inside >= g.most || g.until.is_some_and(|t| t > Instant::now()) {
            if stop.load(Ordering::Relaxed) { return Err(Problem("stopped")); }
            g = self.1.wait_timeout(g, Duration::from_millis(50)).unwrap().0;
        }
        g.inside += 1;
        Ok(())
    }
    /// Of 24 sent and 20 refused, the last refusal leaves four running, and that's the limit.
    /// A service can also be busy with somebody else, so after a while one more is tried.
    fn leave(&self, refused: bool, wait: Option<Duration>) {
        let mut g = self.0.lock().unwrap();
        if let Some(w) = wait { g.until = g.until.max(Some(Instant::now() + w)); }
        g.inside -= 1;
        g.served = if refused { 0 } else { g.served + 1 };
        if refused { g.most = g.most.min(g.inside.max(1)); }
        else if g.served >= 20 { (g.most, g.served) = (g.most.saturating_add(1), 0); }
        self.1.notify_one();
    }
}

pub fn is_local(url: &str) -> bool { re!(r"^https?://(?:localhost|127\.|\[::1\]|192\.168\.|10\.)").is_match(url) }
fn is_anthropic(url: &str) -> bool { re!(r"^https://[\w.-]*anthropic\.com\b").is_match(url) }

/// A key goes over https, or to a machine on this network.
pub fn usable(url: &str) -> bool { url.starts_with("https://") && !url.contains("YOUR-RESOURCE") || is_local(url) }

fn agent(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(seconds))).http_status_as_error(false).max_redirects(0).build().into()
}
const fn code(status: u16) -> &'static str {
    match status { 401 | 403 => "key", 402 => "credit", 404 => "missing", 429 => "busy", 400 | 413 | 422 => "refused", _ => "service" }
}

/// Runs a request on its own thread so that Stop doesn't have to wait for the network.
fn until_stopped<T: Send + 'static>(stop: &AtomicBool, work: impl FnOnce() -> T + Send + 'static) -> Result<T, Problem> {
    let (send, receive) = channel();
    std::thread::spawn(move || send.send(work()));
    loop {
        match receive.recv_timeout(Duration::from_millis(50)) {
            Ok(done) => return Ok(done),
            Err(RecvTimeoutError::Disconnected) => return Err(Problem("service")),
            Err(RecvTimeoutError::Timeout) if stop.load(Ordering::Relaxed) => return Err(Problem("stopped")),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn headers<B>(mut r: ureq::RequestBuilder<B>, url: &str, key: Option<&str>) -> ureq::RequestBuilder<B> {
    if is_anthropic(url) { r = r.header("anthropic-version", "2023-06-01"); }
    let Some(key) = key else { return r };
    if is_anthropic(url) { r.header("x-api-key", key) } else if url.contains(".azure.com") { r.header("api-key", key) } else { r.header("authorization", format!("Bearer {key}")) }
}

impl Server {
    /// `room` is how many tokens to allow on top for thinking; `quiet` asks for none of it.
    fn body(&self, system: &str, prompt: &str, tokens: u32, room: u32, quiet: bool) -> Value {
        let no = *self.refused.lock().unwrap();
        let user = json!({ "role": "user", "content": prompt });
        if is_anthropic(&self.url) {
            // current Claude models think unless told how little, and refuse a temperature
            let mut b = json!({ "model": self.name, "max_tokens": tokens + room, "system": system, "messages": [user] });
            if !no.effort { b["output_config"] = json!({ "effort": "low" }); }
            return b;
        }
        let mut b = json!({ "model": self.name, "messages": [{ "role": "system", "content": system }, user] });
        b[if no.tokens { "max_completion_tokens" } else { "max_tokens" }] = (tokens + room).into();
        if !no.temperature { b["temperature"] = 0.into(); }
        if !no.effort && !is_local(&self.url) {
            if self.url.contains("openrouter.ai") { b["reasoning"] = if quiet { json!({ "enabled": false }) } else { json!({ "effort": "low" }) }; }
            else if quiet && re!(r"deepseek\.com|gonkarouter\.io").is_match(&self.url) {
                b["thinking"] = json!({ "type": "disabled" });
                if self.url.contains("gonkarouter") { b["chat_template_kwargs"] = json!({ "thinking": false, "enable_thinking": false }); }
            } else if re!(r"deepseek\.com|gonkarouter\.io|openai\.com|azure\.com|googleapis\.com").is_match(&self.url) { b["reasoning_effort"] = "low".into(); }
            else if quiet { b["reasoning_effort"] = "none".into(); }
        }
        b
    }
    /// After a 400: was it something that can be left out? Then leave it out from now on.
    fn learn(&self, why: &str) -> bool {
        let mut no = self.refused.lock().unwrap();
        let why = why.to_lowercase();
        let flag = if why.contains("max_completion_tokens") || why.contains("max_tokens") && why.contains("unsupported") { &mut no.tokens }
            else if why.contains("temperature") { &mut no.temperature }
            else if re!(r"reasoning|effort|thinking|output_config|chat_template").is_match(&why) { &mut no.effort }
            else { return false };
        !std::mem::replace(flag, true)
    }
}

impl Model for Server {
    fn name(&self) -> &str { &self.name }
    fn parallel(&self) -> usize {
        if is_local(&self.url) { 2 }
        else if self.url.contains("gonkarouter") { 4 }
        else { 12 }
    }

    fn resting(&self) -> u64 { self.gate.0.lock().unwrap().until.map_or(0, |t| t.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u64) }
    fn ask(&self, system: &str, prompt: &str, tokens: u32, stop: &AtomicBool) -> Result<Reply, Problem> {
        let claude = is_anthropic(&self.url);
        let url = if claude { format!("{}/messages", self.url) } else { format!("{}/chat/completions", self.url) };
        let quiet0 = self.url.contains("gonkarouter") || self.refused.lock().unwrap().thinks;
        let (mut room, mut quiet, mut tries, mut spent) = (if quiet0 { 0 } else { 4000 }, quiet0, 0, (0, 0));
        loop {
            if stop.load(Ordering::Relaxed) { return Err(Problem("stopped")); }
            // An answer that takes far longer than usual is lost, and asking again is faster than waiting.
            let patience = if is_local(&self.url) { 600.0 } else if tries > 1 { 180.0 } else { self.usual.lock().unwrap().map_or(60.0, |u| (u * 4.0).clamp(25.0, 120.0)) };
            let agent = agent(patience as u64);
            let request = headers(agent.post(&url), &self.url, self.key.as_deref());
            let sent = self.body(system, prompt, tokens, room, quiet);
            self.gate.enter(stop)?;
            let began = std::time::Instant::now();
            let answered = until_stopped(stop, move || {
                let mut r = request.send_json(sent)?;
                let wait = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
                let (status, text) = (r.status().as_u16(), r.body_mut().read_to_string().unwrap_or_default());
                // OpenRouter holds credit back for every request that is running: too many at once, not out of credit
                let held = status == 402 && text.contains("in-flight");
                Ok::<_, ureq::Error>((if held { 429 } else { status }, wait, text))
            });
            let refused = matches!(answered, Ok(Ok((429, ..))));
            // a limit per minute holds for every request, so one refusal is enough to know
            self.gate.leave(refused, match answered { Ok(Ok((429, Some(s), _))) => Some(Duration::from_secs(s.min(120))), _ => None });
            if std::env::var_os("HOLECOUNT_TRACE").is_some() { eprintln!("    {:.1?} {:?} try {tries}", began.elapsed(), answered.as_ref().map(|r| r.as_ref().map(|r| (r.0, r.1, r.2.len())))); }
            let (timed_out, status, wait, text) = match answered? {
                Ok((s, w, t)) => (false, s, w, t),
                // one lost connection among many shouldn't cost the whole run
                Err(ureq::Error::Timeout(_)) if tries < 4 => (true, 503, Some(0), String::new()),
                Err(_) if tries < 2 => (false, 503, None, String::new()),
                Err(_) => return Err(Problem("offline")),
            };
            if status == 200 {
                let took = began.elapsed().as_secs_f64();
                let mut usual = self.usual.lock().unwrap();
                *usual = Some(usual.map_or(took, |u| u * 0.8 + took * 0.2));
                drop(usual);
                let reply: Value = serde_json::from_str(&text).map_err(|_| Problem("service"))?;
                if reply.get("error").is_some() || (!claude && reply["choices"].as_array().is_none_or(Vec::is_empty)) {
                    if tries < 4 {
                        tries += 1;
                        let delay = (800u64 << tries).min(10_000);
                        until_stopped(stop, move || std::thread::sleep(Duration::from_millis(delay)))?;
                        continue;
                    }
                    return Err(Problem("service"));
                }
                let (said, cut, used) = if claude {
                    let said = reply["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str().filter(|_| b["type"] == "text")).collect::<String>();
                    if reply["stop_reason"] == "refusal" { return Err(Problem("declined")); }
                    (said, reply["stop_reason"] == "max_tokens", ("input_tokens", "output_tokens"))
                } else {
                    let c = &reply["choices"][0];
                    (c["message"]["content"].as_str().unwrap_or("").to_owned(), c["finish_reason"] == "length", ("prompt_tokens", "completion_tokens"))
                };
                spent.0 += reply["usage"][used.0].as_u64().unwrap_or(0);
                spent.1 += reply["usage"][used.1].as_u64().unwrap_or(0);
                let said = re!(r"(?s)<think>.*?(?:</think>|$)").replace_all(&said, "").trim().to_owned();
                // it thought until the tokens ran out and never got to the end of the answer
                if cut && !quiet { (room, quiet) = (12_000, true); continue; }
                if quiet && !quiet0 && !said.is_empty() { self.refused.lock().unwrap().thinks = true; }
                if said.is_empty() && tries < 2 { tries += 1; quiet = true; continue; }
                return if said.is_empty() { Err(Problem("empty")) } else { Ok(Reply { text: said, input: spent.0, output: spent.1 }) };
            }
            if matches!(status, 400 | 422) && self.learn(&text) { continue; }
            if timed_out {
                tries += 1;
                quiet = true;
                room = 0;
                continue;
            }
            if (status == 429 || status >= 500) && tries < 7 {
                tries += 1;
                if status == 429 && wait.is_some() { continue; }
                let wait = wait.map_or(400 << tries, |s| s * 1000).min(30_000);
                until_stopped(stop, move || std::thread::sleep(Duration::from_millis(wait)))?;
                continue;
            }
            return Err(Problem(code(status)));
        }
    }
}

pub fn list(url: &str, key: Option<&str>) -> Result<Vec<String>, Problem> {
    if !usable(url) { return Err(Problem("address")); }
    let url = url.trim().trim_end_matches('/');
    let limit = if is_anthropic(url) { "?limit=1000" } else { "" };
    let mut r = headers(agent(15).get(format!("{url}/models{limit}")), url, key).call().map_err(|_| Problem("offline"))?;
    if r.status() != 200 { return Err(Problem(code(r.status().as_u16()))); }
    let reply: Value = r.body_mut().read_json().map_err(|_| Problem("service"))?;
    let mut names: Vec<String> = reply["data"].as_array().or(reply.as_array()).into_iter().flatten()
        .filter_map(|m| Some(m["id"].as_str()?.trim_start_matches("models/").to_owned()))
        .filter(|n| !re!(r"(?i)embed|whisper|tts|dall-e|image|moderation|rerank|transcribe|realtime|audio|veo|imagen|sora").is_match(n)).collect();
    names.sort();
    names.dedup();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Answers each request in turn from a script, and keeps what it was sent.
    fn fake(script: Vec<(u16, &'static str)>) -> (String, Arc<Mutex<Vec<Value>>>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.server_addr());
        let seen = Arc::new(Mutex::new(vec![]));
        let keep = seen.clone();
        std::thread::spawn(move || for (status, body) in script {
            let mut r = server.recv().unwrap();
            let mut s = String::new();
            r.as_reader().read_to_string(&mut s).unwrap();
            keep.lock().unwrap().push(serde_json::from_str(&s).unwrap());
            r.respond(tiny_http::Response::from_string(body).with_status_code(status)).unwrap();
        });
        (url, seen)
    }
    const OK: &str = r#"{"choices":[{"message":{"content":"<think>hm</think>Yes"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#;

    #[test]
    fn what_a_model_refuses_is_left_out_and_remembered() {
        let (url, seen) = fake(vec![
            (400, r#"{"error":{"message":"Unsupported parameter: 'max_tokens'. Use 'max_completion_tokens' instead."}}"#),
            (400, r#"{"error":{"message":"'temperature' does not support 0 with this model"}}"#), (200, OK), (200, OK),
        ]);
        let m = Server::new(&url, "x", None);
        let r = m.ask("s", "p", 100, &AtomicBool::new(false)).unwrap();
        assert_eq!(r, Reply { text: "Yes".into(), input: 5, output: 2 });
        m.ask("s", "p", 100, &AtomicBool::new(false)).unwrap();
        let seen = seen.lock().unwrap();
        for body in &seen[2..] { assert!(body.get("max_tokens").is_none() && body.get("temperature").is_none() && body.get("max_completion_tokens").is_some()); }
        assert_eq!(seen.len(), 4);
    }
    #[test]
    fn one_refusal_holds_everyone_back() {
        let (g, stop) = (Gate::default(), AtomicBool::new(false));
        g.enter(&stop).unwrap();
        g.leave(true, Some(Duration::from_millis(300)));
        let began = Instant::now();
        std::thread::scope(|s| for _ in 0..3 { s.spawn(|| { g.enter(&stop).unwrap(); assert!(began.elapsed().as_millis() >= 290); g.leave(false, None); }); });
        assert!(began.elapsed().as_millis() < 900);
    }
    #[test]
    fn busy_is_waited_out_and_a_bad_key_is_not() {
        let (url, _) = fake(vec![(429, "{}"), (503, "oops"), (200, OK)]);
        assert_eq!(Server::new(&url, "x", None).ask("s", "p", 9, &AtomicBool::new(false)).unwrap().text, "Yes");
        let (url, seen) = fake(vec![(401, "{}")]);
        assert_eq!(Server::new(&url, "x", Some("k".into())).ask("s", "p", 9, &AtomicBool::new(false)), Err(Problem("key")));
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
    #[test]
    fn an_answer_cut_short_is_asked_for_again() {
        let (url, _) = fake(vec![(200, r#"{"choices":[{"message":{"content":""},"finish_reason":"length"}]}"#), (200, OK)]);
        assert_eq!(Server::new(&url, "x", None).ask("s", "p", 9, &AtomicBool::new(false)).unwrap().text, "Yes");
    }
    #[test]
    fn keys_only_go_to_safe_addresses() {
        assert!(usable("https://api.openai.com/v1") && usable("http://localhost:11434/v1"));
        assert!(!usable("http://example.com/v1") && !usable("https://YOUR-RESOURCE.openai.azure.com/openai/v1"));
    }
}
