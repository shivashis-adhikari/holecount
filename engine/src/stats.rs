//! The arithmetic. Everything here is checked against SciPy and statsmodels in `scripts/check-stats.py`.

use statrs::distribution::{ChiSquared, ContinuousCDF, FisherSnedecor, Normal, StudentsT};

pub fn t_two_sided(t: f64, df: f64) -> f64 {
    if !t.is_finite() || df <= 0.0 { return f64::NAN; }
    // the distribution loses its last digits in the far tail and for huge df, where the normal is the same thing
    if df > 1e6 { return 2.0 * Normal::standard().sf(t.abs()); }
    StudentsT::new(0.0, 1.0, df).map_or(f64::NAN, |d| 2.0 * d.sf(t.abs()))
}
pub fn t_quantile(p: f64, df: f64) -> f64 {
    StudentsT::new(0.0, 1.0, df.clamp(1.0, 1e6)).map_or(f64::NAN, |d| d.inverse_cdf(p))
}
pub fn chi2_sf(x: f64, df: f64) -> f64 {
    if x <= 0.0 { return 1.0; }
    ChiSquared::new(df).map_or(f64::NAN, |d| d.sf(x))
}
pub fn f_sf(f: f64, d1: f64, d2: f64) -> f64 {
    if f <= 0.0 { return 1.0; }
    FisherSnedecor::new(d1, d2).map_or(f64::NAN, |d| d.sf(f))
}

/// A group's size once its weights are allowed for: (Σw)² / Σw².
pub fn effective(w: f64, w2: f64) -> f64 {
    if w2 > 0.0 { w * w / w2 } else { 0.0 }
}

/// Two column percentages. `e0` is the effective base of the people who are in both columns.
/// Falls back to Fisher's exact test when fewer than five are expected in a cell.
pub fn proportions(p1: f64, e1: f64, p2: f64, e2: f64, e0: f64) -> f64 {
    if e1 < 2.0 || e2 < 2.0 { return f64::NAN; }
    let p = (p1 * e1 + p2 * e2) / (e1 + e2);
    if p <= 0.0 || p >= 1.0 { return 1.0; }
    if e0 == 0.0 && p.min(1.0 - p) * e1.min(e2) < 5.0 {
        return fisher((p1 * e1).round() as u64, e1.round() as u64, (p2 * e2).round() as u64, e2.round() as u64);
    }
    let v = p * (1.0 - p) * (1.0 / e1 + 1.0 / e2 - 2.0 * e0 / (e1 * e2));
    if v <= 1e-15 { return f64::NAN; } // the same people in both
    t_two_sided((p1 - p2) / v.sqrt(), e1 + e2 - e0 - 2.0)
}

/// Welch's test for two means, from means, variances and effective bases.
pub fn means(m1: f64, v1: f64, e1: f64, m2: f64, v2: f64, e2: f64) -> f64 {
    if e1 < 2.0 || e2 < 2.0 { return f64::NAN; }
    let (a, b) = (v1 / e1, v2 / e2);
    if a + b <= 1e-300 { return if m1 == m2 { 1.0 } else { 0.0 }; }
    let df = (a + b).powi(2) / (a * a / (e1 - 1.0) + b * b / (e2 - 1.0));
    t_two_sided((m1 - m2) / (a + b).sqrt(), df)
}

fn ln_factorials(n: usize) -> Vec<f64> {
    let mut f = vec![0.0; n + 1];
    for i in 1..=n { f[i] = f[i - 1] + (i as f64).ln(); }
    f
}
/// Two-sided, adding up every table no likelier than the one seen. `a` of `n1` against `b` of `n2`.
pub fn fisher(a: u64, n1: u64, b: u64, n2: u64) -> f64 {
    let (a, n1, b, n2) = (a.min(n1) as usize, n1 as usize, b.min(n2) as usize, n2 as usize);
    let (k, n) = (a + b, n1 + n2);
    let f = ln_factorials(n);
    let ln = |x: usize| f[n1] - f[x] - f[n1 - x] + f[n2] - f[k - x] - f[n2 + x - k] - (f[n] - f[k] - f[n - k]);
    let seen = ln(a) + 1e-7;
    (k.saturating_sub(n2)..=k.min(n1)).map(ln).filter(|&l| l <= seen).map(f64::exp).sum::<f64>().min(1.0)
}

/// Pearson's χ² on a table of weighted counts, shrunk to the effective sample size. Returns p and Cramér's V.
pub fn crosstab(cells: &[Vec<f64>], shrink: f64) -> (f64, f64) {
    let rows: Vec<f64> = cells.iter().map(|r| r.iter().sum()).collect();
    let cols: Vec<f64> = (0..cells.first().map_or(0, Vec::len)).map(|j| cells.iter().map(|r| r[j]).sum()).collect();
    let n: f64 = rows.iter().sum();
    let (r, c) = (rows.iter().filter(|&&x| x > 0.0).count(), cols.iter().filter(|&&x| x > 0.0).count());
    if r < 2 || c < 2 { return (f64::NAN, 0.0); }
    let mut x = 0.0;
    for (i, row) in cells.iter().enumerate() {
        for (j, &o) in row.iter().enumerate() {
            let e = rows[i] * cols[j] / n;
            if e > 0.0 { x += (o - e).powi(2) / e; }
        }
    }
    let v = (x / n / ((r.min(c) - 1) as f64)).sqrt();
    (chi2_sf(x * shrink, ((r - 1) * (c - 1)) as f64), v)
}

/// Welch's one-way test over groups of (mean, variance, effective base). Returns p.
pub fn anova(groups: &[(f64, f64, f64)]) -> f64 {
    let g: Vec<_> = groups.iter().filter(|g| g.2 >= 2.0 && g.1 > 0.0).collect();
    if g.len() < 2 { return f64::NAN; }
    let k = g.len() as f64;
    let w: Vec<f64> = g.iter().map(|g| g.2 / g.1).collect();
    let sum: f64 = w.iter().sum();
    let mean = g.iter().zip(&w).map(|(g, w)| g.0 * w).sum::<f64>() / sum;
    let between = g.iter().zip(&w).map(|(g, w)| w * (g.0 - mean).powi(2)).sum::<f64>() / (k - 1.0);
    let h: f64 = g.iter().zip(&w).map(|(g, w)| (1.0 - w / sum).powi(2) / (g.2 - 1.0)).sum();
    let f = between / (1.0 + 2.0 * (k - 2.0) / (k * k - 1.0) * h);
    f_sf(f, k - 1.0, (k * k - 1.0) / (3.0 * h))
}

/// Spearman's rank correlation, weighted, for scales as well as numbers. Returns ρ, p and how many people it rests on.
pub fn spearman(x: &[f64], y: &[f64], w: &[f64]) -> (f64, f64, usize) {
    let on: Vec<usize> = (0..x.len()).filter(|&i| x[i].is_finite() && y[i].is_finite() && w[i] > 0.0).collect();
    let ranks = |v: &[f64]| {
        let mut order = on.clone();
        order.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
        let mut r = vec![0.0; v.len()];
        let mut i = 0;
        while i < order.len() {
            let mut j = i;
            while j + 1 < order.len() && v[order[j + 1]] == v[order[i]] { j += 1; }
            for k in i..=j { r[order[k]] = (i + j) as f64 / 2.0; }
            i = j + 1;
        }
        r
    };
    let (a, b) = (ranks(x), ranks(y));
    let sum = |f: &dyn Fn(usize) -> f64| on.iter().map(|&i| w[i] * f(i)).sum::<f64>();
    let all = sum(&|_| 1.0);
    let (ma, mb) = (sum(&|i| a[i]) / all, sum(&|i| b[i]) / all);
    let r = sum(&|i| (a[i] - ma) * (b[i] - mb)) / (sum(&|i| (a[i] - ma).powi(2)) * sum(&|i| (b[i] - mb).powi(2))).sqrt();
    let df = effective(all, on.iter().map(|&i| w[i] * w[i]).sum()) - 2.0;
    if !r.is_finite() || df < 1.0 { return (f64::NAN, f64::NAN, on.len()); }
    (r, t_two_sided(r * (df / (1.0 - r * r).max(1e-15)).sqrt(), df), on.len())
}

/// Benjamini and Hochberg: each p as the lowest false discovery rate at which it still counts.
pub fn discovery(p: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..p.len()).filter(|&i| p[i].is_finite()).collect();
    order.sort_by(|&a, &b| p[a].total_cmp(&p[b]));
    let m = order.len() as f64;
    let mut q = vec![f64::NAN; p.len()];
    let mut least = 1.0f64;
    for (rank, &i) in order.iter().enumerate().rev() {
        least = least.min(p[i] * m / (rank + 1) as f64);
        q[i] = least;
    }
    q
}
/// Holm's step-down correction, for the pairs inside one table.
pub fn holm(p: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..p.len()).filter(|&i| p[i].is_finite()).collect();
    order.sort_by(|&a, &b| p[a].total_cmp(&p[b]));
    let mut q = vec![f64::NAN; p.len()];
    let mut most = 0.0f64;
    for (rank, &i) in order.iter().enumerate() {
        most = most.max((p[i] * (order.len() - rank) as f64).min(1.0));
        q[i] = most;
    }
    q
}

/// Half the width of a 95% interval for a share, by Wilson's method. Returns (low, high).
pub fn wilson(p: f64, n: f64) -> (f64, f64) {
    if n <= 0.0 { return (0.0, 1.0); }
    let z = 1.959_963_984_540_054_f64;
    let d = 1.0 + z * z / n;
    let mid = (p + z * z / (2.0 * n)) / d;
    let half = z / d * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt();
    ((mid - half).max(0.0), (mid + half).min(1.0))
}

/// Krippendorff's α for two coders and yes/no codes. With no variation at all it can't be worked out.
pub fn alpha(a: &[bool], b: &[bool]) -> f64 {
    let n = a.len() as f64;
    let ones = a.iter().chain(b).filter(|x| **x).count() as f64;
    let zeros = 2.0 * n - ones;
    let apart = a.iter().zip(b).filter(|(x, y)| x != y).count() as f64;
    if ones == 0.0 || zeros == 0.0 { return f64::NAN; }
    1.0 - (2.0 * n - 1.0) * 2.0 * apart / (2.0 * ones * zeros)
}
/// Cohen's κ for yes/no codes.
pub fn kappa(a: &[bool], b: &[bool]) -> f64 {
    let n = a.len() as f64;
    let same = a.iter().zip(b).filter(|(x, y)| x == y).count() as f64 / n;
    let (pa, pb) = (a.iter().filter(|x| **x).count() as f64 / n, b.iter().filter(|x| **x).count() as f64 / n);
    let chance = pa * pb + (1.0 - pa) * (1.0 - pb);
    if chance >= 1.0 { return f64::NAN; }
    (same - chance) / (1.0 - chance)
}

pub struct Corrected { pub share: f64, pub low: f64, pub high: f64 }

/// A theme's share once a person has coded a random sample of the answers.
///
/// `model[i]` is the model's code for answer i, `w` its weight, and `person` holds (i, code) for the sample.
/// The person's codes replace the model's where there are any; elsewhere the model's are moved by the average error found.
/// This is design-based supervised learning (Egami et al. 2023) with the model's own label as the predictor,
/// scaled by λ (Angelopoulos et al., PPI++), so a useless coder can't make things worse than the sample alone.
pub fn corrected(model: &[bool], w: &[f64], person: &[(usize, bool)]) -> Corrected {
    let big: f64 = model.len() as f64;
    let n = person.len() as f64;
    let total: f64 = w.iter().sum();
    let num = |b: bool| f64::from(u8::from(b));
    let seen_w: f64 = person.iter().map(|&(i, _)| w[i]).sum();
    if n < 2.0 || total <= 0.0 || seen_w <= 0.0 { return Corrected { share: f64::NAN, low: 0.0, high: 1.0 }; }

    let my = person.iter().map(|&(i, y)| w[i] * num(y)).sum::<f64>() / seen_w;
    let mf = person.iter().map(|&(i, _)| w[i] * num(model[i])).sum::<f64>() / seen_w;
    let (mut cov, mut var) = (0.0, 0.0);
    for &(i, y) in person {
        cov += w[i] * (num(y) - my) * (num(model[i]) - mf);
        var += w[i] * (num(model[i]) - mf).powi(2);
    }
    // two answers' worth of "as good as its label says" keeps λ from jumping about when a theme is rare in the sample
    let steady = 2.0 * mf.max(1.0 / n) * (1.0 - mf.min(1.0 - 1.0 / n)) * seen_w / n;
    let lambda = ((cov + steady) / (var + steady)).clamp(0.0, 1.0);

    let everyone = model.iter().zip(w).map(|(&m, w)| w * num(m)).sum::<f64>() / total;
    let share = lambda * everyone + my - lambda * mf;

    // Two parts: which answers the person happened to see, and which people happened to be surveyed.
    // One extra miss and one extra false alarm are put in, so a clean sample doesn't pretend to prove a clean coder.
    let scale = (n / seen_w).powi(2);
    let rest: f64 = person.iter().map(|&(i, y)| scale * w[i] * w[i] * (num(y) - lambda * num(model[i]) - (my - lambda * mf)).powi(2)).sum();
    let pad = 2.0 * (1.0 - lambda / 2.0).powi(2);
    let miss = (rest + pad) / (n - 1.0).max(1.0);
    let size = effective(total, w.iter().map(|w| w * w).sum());
    let s = share.clamp(0.5 / big, 1.0 - 0.5 / big);
    let v = miss / n * (1.0 - n / big).max(0.0) + s * (1.0 - s) / size;
    let half = t_quantile(0.975, n - 1.0) * v.sqrt();
    // the ends are worked out on the log-odds scale, which keeps them inside 0 and 1 and lopsided when they should be
    let odds = (s / (1.0 - s)).ln();
    let reach = half / (s * (1.0 - s));
    let back = |x: f64| 1.0 / (1.0 + (-x).exp());
    let (low, high) = if reach < 3.0 { (back(odds - reach), back(odds + reach)) } else { ((s - half).max(0.0), (s + half).min(1.0)) };
    Corrected { share: share.clamp(0.0, 1.0), low, high }
}

pub struct Raked { pub weights: Vec<f64>, pub rounds: usize, pub off: f64 }

/// Scales weights so mean == 1 while every weight strictly stays inside [1/cap, cap].
fn normalize_capped(w: &mut [f64], cap: f64) {
    let n = w.len() as f64;
    if w.is_empty() || cap <= 1.0 { return; }
    let lo_bound = 1.0 / cap;
    let min_pos = w.iter().copied().filter(|&x| x > 0.0).fold(f64::INFINITY, f64::min);
    if !min_pos.is_finite() { w.fill(1.0); return; }
    let (mut lo, mut hi) = (0.0, cap / min_pos);
    for _ in 0..54 {
        let mid = 0.5 * (lo + hi);
        let mean = w.iter().map(|&x| (x * mid).clamp(lo_bound, cap)).sum::<f64>() / n;
        if mean < 1.0 { lo = mid; } else { hi = mid; }
    }
    let scale = 0.5 * (lo + hi);
    for x in w { *x = (*x * scale).clamp(lo_bound, cap); }
}

/// Weights that make the sample match each target. `groups[t][i]` is person i's category in target t, if known.
/// Someone with no category in a target keeps the weight the other targets give.
pub fn rake(n: usize, groups: &[Vec<Option<usize>>], targets: &[Vec<f64>], start: &[f64], cap: f64) -> Raked {
    let mut w = start.to_vec();
    let mut rounds = 0;
    for round in 1..=500 {
        rounds = round;
        let mut step_off = 0.0f64;
        for (g, t) in groups.iter().zip(targets) {
            let mut have = vec![0.0; t.len()];
            for i in 0..n { if let Some(c) = g[i] { have[c] += w[i]; } }
            let all: f64 = have.iter().sum();
            let want: f64 = t.iter().zip(&have).filter(|(_, h)| **h > 0.0).map(|(t, _)| t).sum();
            for i in 0..n {
                if let Some(c) = g[i] && have[c] > 0.0 {
                    let ratio = t[c] / want * all / have[c];
                    step_off = step_off.max((ratio - 1.0).abs());
                    w[i] *= ratio;
                }
            }
        }
        let prev = w.clone();
        normalize_capped(&mut w, cap);
        let moved = w.iter().zip(&prev).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        if step_off < 1e-7 || (round > 10 && moved < 1e-9) { break; }
    }
    // Report the true post-cap, post-normalization max share gap (in percentage points / 100).
    let mut off = 0.0f64;
    for (g, t) in groups.iter().zip(targets) {
        let mut have = vec![0.0; t.len()];
        for i in 0..n { if let Some(c) = g[i] { have[c] += w[i]; } }
        let all: f64 = have.iter().sum();
        let want: f64 = t.iter().zip(&have).filter(|(_, h)| **h > 0.0).map(|(t, _)| t).sum();
        if all > 0.0 && want > 0.0 {
            for c in 0..t.len() {
                if have[c] > 0.0 { off = off.max((have[c] / all - t[c] / want).abs()); }
            }
        }
    }
    Raked { weights: w, rounds, off }
}

/// Eigenvalues and vectors (in columns) of a symmetric matrix, by Jacobi's rotations.
fn eigen(mut a: Vec<Vec<f64>>) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a.len();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect()).collect();
    for _ in 0..100 {
        let rest: f64 = (0..n).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        if rest < 1e-22 { break; }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q].abs() < 1e-300 { continue; }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..n { let (x, y) = (a[k][p], a[k][q]); a[k][p] = c * x - s * y; a[k][q] = s * x + c * y; }
                for k in 0..n { let (x, y) = (a[p][k], a[q][k]); a[p][k] = c * x - s * y; a[q][k] = s * x + c * y; }
                for row in &mut v { let (x, y) = (row[p], row[q]); row[p] = c * x - s * y; row[q] = s * x + c * y; }
            }
        }
    }
    ((0..n).map(|i| a[i][i]).collect(), v)
}

pub struct Drivers { pub share: Vec<f64>, pub sign: Vec<f64>, pub r2: f64, pub n: usize }

/// How much of an outcome each of several related ratings accounts for: Johnson's relative weights.
/// `x[k][i]` is person i's rating of item k; only people who rated everything are used.
pub fn drivers(x: &[Vec<f64>], y: &[f64], w: &[f64]) -> Option<Drivers> {
    let k = x.len();
    let rows: Vec<usize> = (0..y.len()).filter(|&i| w[i] > 0.0 && y[i].is_finite() && x.iter().all(|c| c[i].is_finite())).collect();
    if k < 2 || rows.len() < (10 * k).max(50) { return None; }
    let total: f64 = rows.iter().map(|&i| w[i]).sum();
    let standard = |c: &[f64]| -> Option<Vec<f64>> {
        let m = rows.iter().map(|&i| w[i] * c[i]).sum::<f64>() / total;
        let s = (rows.iter().map(|&i| w[i] * (c[i] - m).powi(2)).sum::<f64>() / total).sqrt();
        (s > 1e-9).then(|| rows.iter().map(|&i| (c[i] - m) / s).collect())
    };
    let z: Vec<Vec<f64>> = x.iter().map(|c| standard(c)).collect::<Option<_>>()?;
    let zy = standard(y)?;
    let dot = |a: &[f64], b: &[f64]| rows.iter().enumerate().map(|(r, &i)| w[i] * a[r] * b[r]).sum::<f64>() / total;
    let rxx: Vec<Vec<f64>> = z.iter().map(|a| z.iter().map(|b| dot(a, b)).collect()).collect();
    let rxy: Vec<f64> = z.iter().map(|a| dot(a, &zy)).collect();
    let (values, q) = eigen(rxx);
    if values.iter().any(|&v| v < 1e-6) { return None; } // two items are the same question
    let root = |i: usize, j: usize| (0..k).map(|m| q[i][m] * values[m].sqrt() * q[j][m]).sum::<f64>();
    let inverse = |i: usize, j: usize| (0..k).map(|m| q[i][m] / values[m].sqrt() * q[j][m]).sum::<f64>();
    let beta: Vec<f64> = (0..k).map(|i| (0..k).map(|j| inverse(i, j) * rxy[j]).sum()).collect();
    let raw: Vec<f64> = (0..k).map(|i| (0..k).map(|j| root(i, j).powi(2) * beta[j].powi(2)).sum()).collect();
    let r2: f64 = raw.iter().sum();
    if r2 < 1e-9 { return None; }
    Some(Drivers { share: raw.iter().map(|r| r / r2).collect(), sign: rxy.iter().map(|r| r.signum()).collect(), r2, n: rows.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6, "{a} is not {b}"); }

    #[test]
    fn known_values() {
        near(t_two_sided(2.0, 10.0), 0.073_388_034_8);
        near(chi2_sf(3.841_458_820_694_124, 1.0), 0.05);
        near(fisher(1, 10, 11, 14), 0.002_759_456_2); // R's help page for fisher.test
        near(effective(10.0, 10.0), 10.0);
        // 60% of 200 against 48% of 200
        near(proportions(0.6, 200.0, 0.48, 200.0, 0.0), 0.016_506_773);
    }
    #[test]
    fn overlap_makes_a_paired_difference_clearer() {
        assert!(proportions(0.6, 200.0, 0.5, 200.0, 150.0) < proportions(0.6, 200.0, 0.5, 200.0, 0.0));
    }
    #[test]
    fn raking_hits_both_targets() {
        let a: Vec<_> = (0..100).map(|i| Some(usize::from(i < 70))).collect();
        let b: Vec<_> = (0..100).map(|i| Some(i % 3)).collect();
        let r = rake(100, &[a.clone(), b.clone()], &[vec![0.5, 0.5], vec![0.2, 0.3, 0.5]], &[1.0; 100], 5.0);
        let share = |g: &[Option<usize>], c| r.weights.iter().zip(g).filter(|x| *x.1 == Some(c)).map(|x| x.0).sum::<f64>() / 100.0;
        near(share(&a, 1), 0.5);
        near(share(&b, 2), 0.5);
        assert!(r.off < 1e-6);
    }
    #[test]
    fn raking_strictly_respects_cap_and_reports_true_share_gap() {
        // 5% in sample vs 50% target (needs 10x, must be capped at 5x)
        let g: Vec<_> = (0..100).map(|i| Some(usize::from(i < 5))).collect();
        let r = rake(100, &[g.clone()], &[vec![0.5, 0.5]], &[1.0; 100], 5.0);
        let max_w = r.weights.iter().copied().fold(0.0, f64::max);
        let min_w = r.weights.iter().copied().fold(f64::INFINITY, f64::min);
        let mean_w = r.weights.iter().sum::<f64>() / 100.0;
        assert!(max_w <= 5.0 + 1e-6, "max weight {max_w} exceeded cap 5.0");
        assert!(min_w >= 0.2 - 1e-6, "min weight {min_w} below 1/cap");
        near(mean_w, 1.0);
        let got_share = r.weights.iter().zip(&g).filter(|x| *x.1 == Some(1)).map(|x| x.0).sum::<f64>() / 100.0;
        near(r.off, (got_share - 0.5).abs());
    }
    #[test]
    fn coders() {
        let (a, b) = ([true, true, false, false, true, false], [true, false, false, false, true, false]);
        near(kappa(&a, &b), 2.0 / 3.0);
        assert!(alpha(&a, &a) > 0.999 && alpha(&[false; 4], &[false; 4]).is_nan());
    }
}
