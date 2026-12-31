//! Answers one JSON request a line, for `scripts/check-stats.py`. With `coverage`, measures how often the corrected
//! interval for a theme's share holds the truth.

use std::io::BufRead;

use holecount_engine::stats::*;
use serde_json::{Value, json};

fn main() {
    if std::env::args().nth(1).as_deref() == Some("coverage") { return coverage(); }
    for line in std::io::stdin().lock().lines() {
        let q: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let a = &q["a"];
        let n = |i: usize| a[i].as_f64().unwrap();
        let list = |v: &Value| -> Vec<f64> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect() };
        let out = match q["f"].as_str().unwrap() {
            "t" => json!(t_two_sided(n(0), n(1))),
            "chi2" => json!(chi2_sf(n(0), n(1))),
            "f" => json!(f_sf(n(0), n(1), n(2))),
            "tq" => json!(t_quantile(n(0), n(1))),
            "fisher" => json!(fisher(n(0) as u64, n(1) as u64, n(2) as u64, n(3) as u64)),
            "prop" => json!(proportions(n(0), n(1), n(2), n(3), n(4))),
            "means" => json!(means(n(0), n(1), n(2), n(3), n(4), n(5))),
            "crosstab" => { let t: Vec<Vec<f64>> = a[0].as_array().unwrap().iter().map(&list).collect(); let (p, v) = crosstab(&t, n(1)); json!([p, v]) }
            "anova" => json!(anova(&a[0].as_array().unwrap().iter().map(|g| { let g = list(g); (g[0], g[1], g[2]) }).collect::<Vec<_>>())),
            "spearman" => { let (r, p, _) = spearman(&list(&a[0]), &list(&a[1]), &list(&a[2])); json!([r, p]) }
            "bh" => json!(discovery(&list(&a[0]))),
            "holm" => json!(holm(&list(&a[0]))),
            "wilson" => { let (l, h) = wilson(n(0), n(1)); json!([l, h]) }
            "kappa" => { let b = |v: &Value| list(v).iter().map(|x| *x > 0.0).collect::<Vec<_>>(); json!([kappa(&b(&a[0]), &b(&a[1])), alpha(&b(&a[0]), &b(&a[1]))]) }
            "drivers" => { let x: Vec<Vec<f64>> = a[0].as_array().unwrap().iter().map(&list).collect(); match drivers(&x, &list(&a[1]), &list(&a[2])) { Some(d) => json!([d.share, d.r2]), None => Value::Null } }
            "rake" => {
                let g: Vec<Vec<Option<usize>>> = a[0].as_array().unwrap().iter().map(|g| g.as_array().unwrap().iter().map(|c| c.as_u64().map(|c| c as usize)).collect()).collect();
                let t: Vec<Vec<f64>> = a[1].as_array().unwrap().iter().map(&list).collect();
                let r = rake(g[0].len(), &g, &t, &vec![1.0; g[0].len()], 1e9);
                json!(r.weights)
            }
            other => panic!("{other}"),
        };
        println!("{out}");
    }
}

/// xorshift, so the run is the same every time
struct Dice(u64);
impl Dice {
    fn roll(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as f64 / (1u64 << 53) as f64 }
}

fn coverage() {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    println!("answers sample truth sens spec weights | plain bias, holds truth | corrected bias, holds truth, width | sample-only width");
    for (big, n) in [(400, 50), (1000, 100), (2000, 100), (2000, 200), (300, 150)] {
        for (truth, sens, spec) in [(0.30, 0.85, 0.95), (0.30, 0.60, 0.98), (0.05, 0.80, 0.97), (0.10, 0.95, 0.99), (0.60, 0.90, 0.80), (0.02, 1.0, 0.995), (0.30, 1.0, 1.0), (0.20, 0.3, 0.7)] {
            for weighted in [false, true] {
                let runs = 1500;
                let (mut plain_in, mut fixed_in, mut plain_bias, mut fixed_bias, mut width, mut alone) = (0, 0, 0.0, 0.0, 0.0, 0.0);
                for _ in 0..runs {
                    let mut model = Vec::with_capacity(big);
                    let mut real = Vec::with_capacity(big);
                    let mut w = Vec::with_capacity(big);
                    for _ in 0..big {
                        let y = dice.roll() < truth;
                        real.push(y);
                        model.push(if y { dice.roll() < sens } else { dice.roll() >= spec });
                        w.push(if weighted { 0.4 + 1.6 * dice.roll() } else { 1.0 });
                    }
                    let mut left: Vec<usize> = (0..big).collect();
                    let person: Vec<(usize, bool)> = (0..n).map(|_| { let i = left.swap_remove((dice.roll() * left.len() as f64) as usize); (i, real[i]) }).collect();
                    let total: f64 = w.iter().sum();
                    let plain = model.iter().zip(&w).map(|(m, w)| w * f64::from(u8::from(*m))).sum::<f64>() / total;
                    let (l, h) = wilson(plain, effective(total, w.iter().map(|w| w * w).sum()));
                    plain_in += i32::from(l <= truth && truth <= h);
                    plain_bias += plain - truth;
                    let c = corrected(&model, &w, &person);
                    fixed_in += i32::from(c.low <= truth && truth <= c.high);
                    fixed_bias += c.share - truth;
                    width += c.high - c.low;
                    let own = person.iter().filter(|p| p.1).count() as f64 / n as f64;
                    let (l, h) = wilson(own, n as f64);
                    alone += h - l;
                }
                let r = f64::from(runs);
                println!("{big:5} {n:4} {truth:.2} {sens:.2} {spec:.3} {} | {:+.1} {:5.1}% | {:+.1} {:5.1}% {:.1} | {:.1}", u8::from(weighted),
                    100.0 * plain_bias / r, 100.0 * f64::from(plain_in) / r, 100.0 * fixed_bias / r, 100.0 * f64::from(fixed_in) / r, 100.0 * width / r, 100.0 * alone / r);
            }
        }
    }
}
