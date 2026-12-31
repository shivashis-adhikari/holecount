//! The whole way through the one entry point, with a scripted model that also misbehaves.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use holecount_engine::Problem;
use holecount_engine::app::{App, Keys};
use holecount_engine::model::{Model, Reply};
use serde_json::{Value, json};

struct NoKeys;
impl Keys for NoKeys {
    fn get(&self, _: &str) -> Option<String> { None }
    fn set(&self, _: &str, _: Option<&str>) -> Result<(), Problem> { Ok(()) }
}

/// Answers each kind of question in the asked-for format from words in the text.
struct Scripted { /// Writes findings that break every rule.
    liar: bool }
impl Model for Scripted {
    fn name(&self) -> &str { "scripted" }
    fn parallel(&self) -> usize { 2 }
    fn ask(&self, system: &str, prompt: &str, _: u32, _: &AtomicBool) -> Result<Reply, Problem> {
        let text = if prompt.contains("One theme per line") {
            "Price | Says it costs too much\nTaste | Talks about how it tastes\nTime | Says it takes long".to_owned()
        } else if system.contains("Codebook:") {
            let themes: Vec<String> = system.lines().skip_while(|l| *l != "Codebook:").skip(1).map_while(|l| l.split_once(". ").map(|x| x.1.split(':').next().unwrap().to_lowercase())).collect();
            let mut out = String::new();
            for l in prompt.lines() {
                let Some((n, rest)) = l.trim_start_matches(['[', '(']).split_once([']', '.', ')', ':']) else { continue };
                let Ok(n) = n.trim().parse::<usize>() else { continue };
                let low = rest.to_lowercase();
                let hit: Vec<(usize, &str)> = themes.iter().enumerate().filter_map(|(i, t)| { let w = match t.as_str() { "price" => "expensive", "taste" => "tasty", _ => "hours" }; low.contains(w).then_some((i + 1, w)) }).collect();
                if hit.is_empty() { out += &format!("{n} | 0\n"); }
                for (i, w) in hit { out += &format!("{n} | {i} | {w}\n"); }
            }
            out
        } else if prompt.contains("asks for numbers the survey has") { if prompt.contains("asks: How many") { "A".into() } else { "B".into() }
        } else if prompt.contains("Passages from research interviews") { "It costs too much [1].\nNobody ever cooks [7].\nIt is a fine thing to say without a source.".into()
        } else if prompt.contains("Which is true, A or B?") { if prompt.contains("A: The passages show this.") { "A".into() } else { "B".into() }
        } else if self.liar { "Sales rose 340% because everyone loves the brand.".into() } else { "NONE".into() };
        Ok(Reply { text, input: 10, output: 10 })
    }
}

fn folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("holecount-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn files(d: &std::path::Path) -> Vec<String> {
    let mut csv = String::from("id,Gender,Would you buy it again?,Why?\n");
    let why = ["Far too expensive for me", "It is tasty and I like it", "It takes hours to cook", "Tasty but expensive", "No idea", "I just never got around to it"];
    for i in 0..240 {
        let g = if i % 2 == 0 { "Woman" } else { "Man" };
        let yes = if i % 2 == 0 { i % 10 < 8 } else { i % 10 < 4 };
        csv += &format!("{i},{g},{},{} ({i})\n", if yes { "Yes" } else { "No" }, why[i % 6]);
    }
    std::fs::write(d.join("survey.csv"), csv).unwrap();
    std::fs::write(d.join("Ann.txt"), "Interviewer: What do you think of it?\nAnn: It is tasty, but honestly far too expensive for a normal week.\nInterviewer: Anything else?\nAnn: It takes hours to cook, and I don't have hours.\n").unwrap();
    std::fs::write(d.join("Brief.txt"), "Project brief\n\nResearch questions\n1. Would people buy it again?\n2. Why or why not?\n").unwrap();
    ["survey.csv", "Ann.txt", "Brief.txt"].map(|f| d.join(f).to_string_lossy().into_owned()).to_vec()
}
fn wait(app: &Arc<App>) -> Value {
    for _ in 0..600 {
        let s = app.call("status", json!({})).unwrap();
        if s["running"] == false { return s; }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("the run never ended");
}

fn whole(name: &str, model: Option<Scripted>) -> (Arc<App>, Value, std::path::PathBuf) {
    let d = folder(name);
    let app = App::new(&d.join("data"), Box::new(NoKeys)).unwrap();
    if let Some(m) = model { app.use_model(Arc::new(m)); }
    let r = app.call("create", json!({ "paths": files(&d) })).unwrap();
    assert_eq!(r["lost"], json!([]));
    app.call("run", json!({})).unwrap();
    let s = wait(&app);
    assert_eq!(s["error"], Value::Null, "{s}");
    let report = app.call("report", json!({})).unwrap();
    (app, report, d)
}
fn sentences(r: &Value) -> Vec<String> {
    r["sections"].as_array().unwrap().iter().flat_map(|s| s["claims"].as_array().unwrap()).map(|c| c["text"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn works_without_a_model() {
    let (app, r, d) = whole("none", None);
    let said = sentences(&r);
    assert!(said.iter().any(|t| t.contains("60%")), "{said:?}");
    assert!(said.iter().any(|t| t.contains("80%") && t.contains("40%")), "{said:?}");
    for (kind, end) in [("tables", "xlsx"), ("word", "docx"), ("slides", "pptx"), ("sav", "sav"), ("csv", "csv")] {
        let path = d.join(format!("out.{end}"));
        app.call("export", json!({ "kind": kind, "path": path })).unwrap_or_else(|p| panic!("{kind}: {}", p.0));
        assert!(std::fs::metadata(&path).unwrap().len() > 500, "{kind}");
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn codes_counts_and_corrects() {
    let (app, r, d) = whole("codes", Some(Scripted { liar: false }));
    let p = app.call("project", json!({})).unwrap();
    assert!(p["texts"].as_array().unwrap().iter().any(|t| t["interviews"] == true), "Ann.txt should be detected as an interview: {p}");
    let id = p["texts"].as_array().unwrap().iter().find(|t| t["interviews"] == false).unwrap()["id"].clone();
    let t = app.call("text", json!({ "text": id })).unwrap();
    let share = |t: &Value, name: &str| { let k = t["themes"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap()["id"].clone(); t["shares"].as_array().unwrap().iter().find(|s| s["theme"] == k).unwrap().clone() };
    assert!((share(&t, "Price")["share"].as_f64().unwrap() - 80.0 / 240.0).abs() < 0.03, "{t}");
    assert!(!sentences(&r).is_empty());
    // a person who disagrees with the model everywhere moves the total, and the interval says how sure it is
    app.call("sample", json!({ "text": id, "size": 50 })).unwrap();
    let mut n = 0;
    loop {
        let x = app.call("next", json!({ "text": id })).unwrap();
        let Some(u) = x["unit"].as_object() else { break };
        app.call("said", json!({ "text": id, "unit": u["unit"], "themes": [], "blind": true })).unwrap();
        n += 1;
    }
    assert_eq!(n, 50);
    let t = app.call("text", json!({ "text": id })).unwrap();
    let s = share(&t, "Price");
    assert!(s["share"].as_f64().unwrap() < 0.1 && s["high"].as_f64().is_some(), "{s}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_lying_model_gets_nothing_through() {
    let (_, r, d) = whole("liar", Some(Scripted { liar: true }));
    let all = r.to_string();
    assert!(!all.contains("340") && !all.contains("everyone loves"), "{all}");
    assert!(!sentences(&r).is_empty());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn replacing_survey_clears_stale_state_and_run_refreshes_stale_report() {
    let (app, r1, d) = whole("replace", None);
    let p1 = app.call("project", json!({})).unwrap();
    let survey_id = p1["survey"]["id"].as_i64().unwrap();
    // exclude the first 100 rows (mostly Yes/No mix) and re-run without rewrite: report must refresh!
    let mut rows: Vec<usize> = (0..120).filter(|i| i % 2 == 0).collect(); // drop 60 women (mostly Yes)
    app.call("exclude", json!({ "rows": rows, "out": true })).unwrap();
    let p_ex = app.call("project", json!({})).unwrap();
    assert_eq!(p_ex["out"], 60);
    app.call("run", json!({})).unwrap();
    let s = wait(&app);
    assert_eq!(s["error"], Value::Null, "{s}");
    let r2 = app.call("report", json!({})).unwrap();
    assert_ne!(sentences(&r1), sentences(&r2), "report must refresh when survey exclusions change");

    // remove survey and replace with a smaller 40-row survey: old exclusions/weights/coding must vanish
    app.call("remove", json!({ "id": survey_id })).unwrap();
    let mut small = String::from("id,Choice\n");
    for i in 0..40 { small += &format!("{i},{}\n", if i % 2 == 0 { "A" } else { "B" }); }
    let small_path = d.join("small.csv");
    std::fs::write(&small_path, small).unwrap();
    app.call("add", json!({ "paths": [small_path] })).unwrap();
    let p2 = app.call("project", json!({})).unwrap();
    assert_eq!(p2["out"], 0);
    assert_eq!(p2["survey"]["rows"], 40);
    assert_eq!(p2["survey"]["included"], 40);
    let q = app.call("quality", json!({})).unwrap();
    assert_eq!(q["out"], json!([]));
    rows.clear();
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn review_checks_stepping_single_unsure_and_exports() {
    let (app, _, d) = whole("review", Some(Scripted { liar: false }));
    let p = app.call("project", json!({})).unwrap();
    let id = p["texts"].as_array().unwrap().iter().find(|t| t["interviews"] == false).unwrap()["id"].as_str().unwrap().to_owned();
    let t = app.call("text", json!({ "text": id })).unwrap();
    let themes: Vec<i64> = t["themes"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect();
    assert!(themes.len() >= 2);

    // blind sample: mark two units, then step through them with `at` for Review checks
    app.call("sample", json!({ "text": id, "size": 5 })).unwrap();
    let first = app.call("next", json!({ "text": id })).unwrap();
    let u0 = first["unit"]["unit"].as_i64().unwrap();
    app.call("said", json!({ "text": id, "unit": u0, "themes": [themes[0]], "blind": true })).unwrap();
    let second = app.call("next", json!({ "text": id })).unwrap();
    let u1 = second["unit"]["unit"].as_i64().unwrap();
    app.call("said", json!({ "text": id, "unit": u1, "themes": [themes[1]], "blind": true })).unwrap();
    let rev0 = app.call("next", json!({ "text": id, "at": 0 })).unwrap();
    assert_eq!(rev0["at"], 0);
    assert_eq!(rev0["unit"]["unit"], u0);
    assert_eq!(rev0["unit"]["said"], json!([themes[0]]));
    let rev1 = app.call("next", json!({ "text": id, "at": 1 })).unwrap();
    assert_eq!(rev1["at"], 1);
    assert_eq!(rev1["unit"]["unit"], u1);
    assert_eq!(rev1["unit"]["said"], json!([themes[1]]));

    // after blind checking, `run` refreshes report even without `rewrite: true`
    let before = app.call("report", json!({})).unwrap();
    // check all 5 sample units as empty so shares shift
    for _ in 0..3 {
        let nx = app.call("next", json!({ "text": id })).unwrap();
        let Some(u) = nx["unit"].as_object() else { break };
        app.call("said", json!({ "text": id, "unit": u["unit"], "themes": [], "blind": true })).unwrap();
    }
    app.call("run", json!({})).unwrap();
    assert_eq!(wait(&app)["error"], Value::Null);
    let after = app.call("report", json!({})).unwrap();
    assert!(after["made"].as_i64().unwrap() >= before["made"].as_i64().unwrap());

    // coding Excel export succeeds and is non-empty
    let coding_xlsx = d.join("coding.xlsx");
    app.call("export", json!({ "kind": "coding", "path": coding_xlsx })).unwrap();
    assert!(std::fs::metadata(&coding_xlsx).unwrap().len() > 1000);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn goes_step_by_step_and_answers_questions() {
    let d = folder("steps");
    let app = App::new(&d.join("data"), Box::new(NoKeys)).unwrap();
    app.use_model(Arc::new(Scripted { liar: false }));
    app.call("create", json!({ "paths": files(&d) })).unwrap();
    let run = |what: &str| { app.call("run", json!({ "what": what })).unwrap(); assert_eq!(wait(&app)["error"], Value::Null, "{what}"); app.call("project", json!({})).unwrap() };
    let talk = |p: &Value| p["texts"].as_array().unwrap().iter().find(|t| t["interviews"] == true).unwrap().clone();

    // each step stops where it says it does
    let p = run("themes");
    assert_eq!((&talk(&p)["coded"], &p["report"]), (&json!(false), &Value::Null));
    assert_eq!(talk(&p)["names"].as_array().unwrap().len(), 3);
    assert!(app.call("matrix", json!({})).unwrap().is_null());
    let p = run("code");
    assert_eq!((&talk(&p)["coded"], &p["report"]), (&json!(true), &Value::Null));

    // who said what, under the group they were put in
    let ann = p["docs"].as_array().unwrap().iter().find(|x| x["kind"] == "interview").unwrap()["id"].clone();
    app.call("group", json!({ "id": ann, "group": " cooks " })).unwrap();
    let m = app.call("matrix", json!({})).unwrap();
    assert_eq!((&m["rows"][0]["name"], &m["rows"][0]["group"]), (&json!("Ann"), &json!("cooks")));
    assert_eq!(m["rows"][0]["cells"].as_array().unwrap().iter().filter(|c| c["n"] == 1).count(), 3);
    assert_eq!(talk(&app.call("project", json!({})).unwrap())["waiting"], 0, "a new group is no reason to code again");

    // an answer keeps only sentences with a passage behind them
    let a = app.call("question", json!({ "question": "What do they say about cost?" })).unwrap()["answer"].clone();
    assert_eq!((a["said"].as_array().unwrap().len(), &a["dropped"], &a["said"][0]["from"][0]["who"]), (1, &json!(2), &json!("Ann")));

    // the conversation is there after closing
    for t in ["one", "two"] { app.call("chat", json!({ "add": { "by": "me", "text": t } })).unwrap(); }
    let id = p["id"].clone();
    app.call("close", json!({})).unwrap();
    app.call("open", json!({ "id": id })).unwrap();
    assert_eq!(app.call("chat", json!({})).unwrap()[1]["text"], "two");
    assert_eq!(talk(&app.call("project", json!({})).unwrap())["coded"], true);
    let _ = std::fs::remove_dir_all(d);
}

/// Needs the speech models, so it only runs where HOLECOUNT_MODELS and HOLECOUNT_RECORDING say where they are.
#[test]
fn a_recording_becomes_a_transcript_that_can_be_put_right() {
    let (Ok(models), Ok(sound)) = (std::env::var("HOLECOUNT_MODELS"), std::env::var("HOLECOUNT_RECORDING")) else { return };
    let d = folder("sound");
    std::fs::create_dir_all(d.join("data")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(models, d.join("data/models")).unwrap();
    let app = App::new(&d.join("data"), Box::new(NoKeys)).unwrap();
    app.call("create", json!({ "paths": [sound] })).unwrap();
    app.call("run", json!({ "what": "hear", "people": 2 })).unwrap();
    assert_eq!(wait(&app)["error"], Value::Null);
    let doc = || app.call("project", json!({})).unwrap()["docs"][0].clone();
    let id = doc()["id"].clone();
    let talk = || app.call("talk", json!({ "id": id })).unwrap();
    let t = talk();
    let (people, lines) = (t["people"].as_array().unwrap().len(), t["lines"].as_array().unwrap().len());
    assert_eq!(people, 2);
    assert!(lines >= 4);
    app.call("line", json!({ "id": id, "line": 1, "do": "split", "n": 8 })).unwrap();
    assert_eq!(talk()["lines"].as_array().unwrap().len(), lines + 1);
    app.call("line", json!({ "id": id, "line": 2, "do": "join" })).unwrap();
    app.call("line", json!({ "id": id, "line": 1, "do": "text", "text": "नमस्ते" })).unwrap();
    app.call("person", json!({ "id": id, "who": 1, "name": "Sita" })).unwrap();
    app.call("checked", json!({ "id": id, "on": true })).unwrap();
    assert_eq!((&talk()["lines"][1]["text"], &talk()["people"][1]["name"], &doc()["talk"]["checked"]), (&json!("नमस्ते"), &json!("Sita"), &json!(true)));
    assert!(app.call("clip", json!({ "id": id, "from": 1.0, "to": 2.0 })).unwrap().as_str().unwrap().len() > 40_000);
    for (kind, has) in [("talk-txt", "Sita"), ("talk-srt", "-->")] {
        let out = d.join(kind);
        app.call("export", json!({ "kind": kind, "path": out, "id": id })).unwrap();
        assert!(std::fs::read_to_string(&out).unwrap().contains(has));
    }
    let _ = std::fs::remove_dir_all(d);
}
