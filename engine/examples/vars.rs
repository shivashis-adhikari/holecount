//! Lists the questions found in a survey file.
use holecount_engine::{sav, sheet, vars};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let b = std::fs::read(&path).unwrap();
    let mut d = if path.ends_with("sav") { sav::read(&b) } else if path.ends_with("csv") { sheet::csv(&b) } else { sheet::excel(&b) }.unwrap();
    vars::add_age_bands(&mut d);
    for q in vars::find(&d) {
        let a = vars::answers(&d, &q);
        let codes: Vec<String> = q.codes.iter().map(|c| format!("{}{}={}", match c.part { vars::Part::Answer => "", vars::Part::Aside => "~", vars::Part::Missing => "!" }, if c.rank == c.value || q.kind == vars::Kind::Multi { c.value.to_string() } else { format!("{}@{}", c.value, c.rank) }, holecount_engine::text::short(&c.label, 22))).collect();
        println!("{:?}{}{}\t{}\t{} base\t{}{}\t{}", q.kind, if q.about { " ABOUT" } else { "" }, if q.reversed { " REV" } else { "" }, q.id, a.base.iter().filter(|b| **b).count(), holecount_engine::text::short(&q.text, 70),
            q.grid.as_ref().map_or(String::new(), |g| format!(" «{} / {}»", holecount_engine::text::short(g, 40), q.item.as_deref().unwrap_or(""))), codes[..codes.len().min(9)].join(", "));
    }
}
