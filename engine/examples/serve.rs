//! The engine over http on this machine only, for working on the interface in a browser and for scripts.
//! serve <folder for projects> [port]   The key comes from HOLECOUNT_KEY and is never written down.
use holecount_engine::{Problem, app::{App, Keys}};

struct Env;
impl Keys for Env {
    fn get(&self, _: &str) -> Option<String> { std::env::var("HOLECOUNT_KEY").ok() }
    fn set(&self, _: &str, _: Option<&str>) -> Result<(), Problem> { Ok(()) }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let app = App::new(a[1].as_ref(), Box::new(Env)).unwrap();
    let server = tiny_http::Server::http(("127.0.0.1", a.get(2).map_or(5191, |p| p.parse().unwrap()))).unwrap();
    for mut r in server.incoming_requests() {
        let app = app.clone();
        std::thread::spawn(move || {
            // only pages from this machine: the browser says where a request comes from
            let from = r.headers().iter().find(|h| h.field.equiv("origin")).map(|h| h.value.as_str().to_owned());
            if from.is_some_and(|o| !o.starts_with("http://localhost:") && !o.starts_with("http://127.0.0.1:")) { let _ = r.respond(tiny_http::Response::empty(403)); return; }
            let mut body = String::new();
            let _ = r.as_reader().read_to_string(&mut body);
            let method = r.url().trim_start_matches("/api/").to_owned();
            let args = serde_json::from_str(&body).unwrap_or(serde_json::json!({}));
            let (status, out) = match app.call(&method, args) { Ok(v) => (200, v), Err(e) => (400, serde_json::json!({ "problem": e.0 })) };
            let _ = r.respond(tiny_http::Response::from_string(out.to_string()).with_status_code(status).with_header("content-type: application/json".parse::<tiny_http::Header>().unwrap()));
        });
    }
}
