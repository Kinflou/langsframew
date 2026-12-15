//! What the site's source cards show (`sources/summary.<hash>.json`).

use super::normalise::VERDICTS;
use super::publish::put;
use crate::py::{self, Num, obj};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const SPARK_POINTS: usize = 40;

/// Largest-triangle-three-buckets: `ys` down to at most `n` values. A series
/// that already fits is returned unchanged (gaps kept); a longer one is
/// reduced over its non-null points, gaps dropped.
pub fn lttb(ys: &[Option<Num>], n: usize) -> Vec<Option<Num>> {
    if ys.len() <= n {
        return ys.to_vec();
    }
    let pts: Vec<(usize, Num)> = ys.iter().enumerate().filter_map(|(i, y)| y.map(|y| (i, y))).collect();
    if pts.len() <= n {
        return pts.into_iter().map(|(_, y)| Some(y)).collect();
    }
    let mut out = vec![pts[0]];
    let every = (pts.len() - 2) as f64 / (n - 2) as f64;
    let mut a = 0;
    for i in 0..n - 2 {
        let lo = ((i + 1) as f64 * every) as usize + 1;
        let hi = (((i + 2) as f64 * every) as usize + 1).min(pts.len());
        let nxt: &[(usize, Num)] = if lo < hi { &pts[lo..hi] } else { std::slice::from_ref(&pts[pts.len() - 1]) };
        let cx = nxt.iter().map(|p| p.0 as f64).sum::<f64>() / nxt.len() as f64;
        let cy = py::sum(nxt.iter().map(|p| p.1)).f() / nxt.len() as f64;
        let (blo, bhi) = ((i as f64 * every) as usize + 1, ((i + 1) as f64 * every) as usize + 1);
        let (ax, ay) = (pts[a].0 as f64, pts[a].1.f());
        let (mut best, mut best_area) = (blo, -1.0);
        for (j, p) in pts.iter().enumerate().take(bhi).skip(blo) {
            let area = ((ax - cx) * (p.1.f() - ay) - (ax - p.0 as f64) * (cy - ay)).abs();
            if area > best_area {
                best = j;
                best_area = area;
            }
        }
        out.push(pts[best]);
        a = best;
    }
    out.push(pts[pts.len() - 1]);
    out.into_iter().map(|(_, y)| Some(y)).collect()
}

/// The site's fmtUnit (en-US, at most 2 decimals), for the card badges.
pub fn fmt_unit(v: Option<Num>, unit: &str) -> String {
    let Some(v) = v else { return "\u{2013}".into() };
    let num = |x: Num| {
        let s = py::decimal_2(x);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    match unit {
        "bytes" => {
            let a = v.f().abs();
            let (d, u) = if a >= 1e9 {
                (1e9, "GB")
            } else if a >= 1e6 {
                (1e6, "MB")
            } else if a >= 1e3 {
                (1e3, "KB")
            } else {
                (1.0, "B")
            };
            format!("{} {u}", num(Num::Float(v.f() / d)))
        }
        "s" => format!("{} s", num(v)),
        "%" => format!("{}%", num(v)),
        _ => match v {
            Num::Int(i) => py::group_int(i),
            Num::Float(f) => py::float_repr(f),
        },
    }
}

type Cols = Vec<HashMap<i64, Value>>;

fn get(cols: &Cols, i: usize, v: i64) -> Value {
    cols[i].get(&v).cloned().unwrap_or(Value::Null)
}

fn sum_at(cols: &Cols, ms: &[Value], vs: &[i64], pick: impl Fn(&Value) -> bool) -> Vec<Option<Num>> {
    vs.iter()
        .map(|&v| {
            let xs: Vec<Num> =
                ms.iter().enumerate().filter(|(_, m)| pick(m)).filter_map(|(i, _)| Num::of(&get(cols, i, v))).collect();
            (!xs.is_empty()).then(|| py::sum(xs))
        })
        .collect()
}

/// A card: the latest version, a sparkline over the newest cycle and a
/// status line. `cols[i]` maps a version's index to the value of
/// `index.metrics[i]` (the newest cycle's chunk).
pub fn card_summary(index: &Value, cols: &Cols) -> Value {
    let vers = index["versions"].as_array().expect("versions");
    let ms = index["metrics"].as_array().expect("metrics");
    let cycles = index["cycles"].as_array().expect("cycles");
    let newest = &cycles[cycles.len() - 1]["id"];
    let vs: Vec<i64> = (0..vers.len() as i64).filter(|&i| vers[i as usize]["cycle"] == *newest).collect();
    let hi = *vs.last().expect("a version in the newest cycle");
    let last = vers.len() as i64 - 1;
    let kind = index["kind"].as_str().unwrap_or("");
    let mut badge = Value::Null;
    let row = |key: &str, metric: &str| ms.iter().position(|m| m["key"] == key && m["metric"] == metric);
    let metric = |m: &Value| m["metric"].as_str().unwrap_or("").to_string();

    let (label, spark): (String, Vec<Option<Num>>) = match kind {
        "bench" => {
            let spark = vs
                .iter()
                .map(|&v| {
                    let (mut tot, mut n) = (0.0f64, 0);
                    for i in 0..ms.len() {
                        if let (Some(b), Some(x)) = (Num::of(&get(cols, i, hi)), Num::of(&get(cols, i, v)))
                            && b.f() > 0.0
                            && x.f() > 0.0
                        {
                            tot += (x.f() / b.f()).ln();
                            n += 1;
                        }
                    }
                    (n > 0).then(|| Num::Float((tot / n as f64).exp()))
                })
                .collect();
            ("geometric mean, relative to the newest version".into(), spark)
        }
        "fuzz" => {
            let spark = sum_at(cols, ms, &vs, |m| metric(m) == "executions");
            let (mut findings, mut fails) = (Num::Int(0), 0);
            for (i, m) in ms.iter().enumerate() {
                let x = get(cols, i, last);
                if metric(m) == "findings"
                    && let Some(x) = Num::of(&x)
                {
                    findings = findings + x;
                }
                if m["type"] == "verdict" && x == "fail" {
                    fails += 1;
                }
            }
            badge = if findings.f() != 0.0 || fails != 0 {
                obj([
                    ("text", format!("{} findings, {fails} failing properties", findings.py_str()).into()),
                    ("cls", "s-fail".into()),
                ])
            } else {
                obj([("text", "no findings, all properties pass".into()), ("cls", "s-pass".into())])
            };
            ("total executions".into(), spark)
        }
        "size" => {
            let spark = sum_at(cols, ms, &vs, |m| metric(m) == "bytes");
            let t = sum_at(cols, ms, &[last], |m| metric(m) == "bytes")[0];
            let keys: HashSet<String> = ms.iter().map(|m| m["key"].as_str().unwrap_or("").to_string()).collect();
            badge = obj([
                ("text", format!("{} in {} artifacts", fmt_unit(t, "bytes"), keys.len()).into()),
                ("cls", "".into()),
            ]);
            ("total bytes, all artifacts".into(), spark)
        }
        "compile" => {
            let r = ms.iter().position(|m| m["key"] == "total");
            let spark = vs.iter().map(|&v| r.and_then(|r| Num::of(&get(cols, r, v)))).collect();
            if let Some(r) = r {
                let text = format!("{} clean build", fmt_unit(Num::of(&get(cols, r, last)), "s"));
                badge = obj([("text", text.into()), ("cls", "".into())]);
            }
            ("total build time".into(), spark)
        }
        "coverage" => {
            let r = row("total", "lines");
            let spark = vs.iter().map(|&v| r.and_then(|r| Num::of(&get(cols, r, v)))).collect();
            if let Some(r) = r {
                let text = format!("{} of lines covered", fmt_unit(Num::of(&get(cols, r, last)), "%"));
                badge = obj([("text", text.into()), ("cls", "".into())]);
            }
            ("total line coverage".into(), spark)
        }
        "ci" => {
            const W: usize = 10;
            let verdicts: Vec<usize> = (0..ms.len()).filter(|&i| metric(&ms[i]) == "conclusion").collect();
            let seq: Vec<Option<String>> = vs
                .iter()
                .map(|&v| {
                    verdicts.iter().map(|&i| get(cols, i, v)).find_map(|x| match x.as_str() {
                        Some(s @ ("pass" | "fail")) => Some(s.to_string()),
                        _ => None,
                    })
                })
                .collect();
            let spark = (0..seq.len())
                .map(|k| {
                    let w: Vec<&String> = seq[(k + 1).saturating_sub(W)..=k].iter().flatten().collect();
                    let pass = w.iter().filter(|x| x.as_str() == "pass").count();
                    (!w.is_empty()).then(|| Num::Float(pass as f64 / w.len() as f64 * 100.0))
                })
                .collect();
            let judged: Vec<&String> = seq.iter().flatten().collect();
            let passed = judged.iter().filter(|x| x.as_str() == "pass").count();
            let rate = (!judged.is_empty()).then(|| passed as f64 / judged.len() as f64 * 100.0);
            // Decimal(rate).quantize(Decimal('1'), ROUND_HALF_UP), on the exact float
            let rate_txt = rate.map_or("\u{2013}".to_string(), |r| {
                let f = r.floor();
                format!("{}", if r - f >= 0.5 { f + 1.0 } else { f } as i64)
            });
            badge = obj([
                ("text", format!("{rate_txt}% of {} runs passed", judged.len()).into()),
                ("cls", if rate.is_some_and(|r| r < 90.0) { "s-fail" } else { "s-pass" }.into()),
            ]);
            (format!("pass rate, last {W} runs"), spark)
        }
        _ => {
            let rows: Vec<usize> = (0..ms.len()).filter(|&i| metric(&ms[i]) == "verdict").collect();
            let spark = vs
                .iter()
                .map(|&v| Some(Num::Int(rows.iter().filter(|&&i| get(cols, i, v) == "proven").count() as i128)))
                .collect();
            let mut counts: HashMap<String, usize> = HashMap::new();
            for &i in &rows {
                if let Value::String(x) = get(cols, i, last) {
                    *counts.entry(x).or_default() += 1;
                }
            }
            let c = |k: &str| counts.get(k).copied().unwrap_or(0);
            let text: Vec<String> = VERDICTS.iter().filter(|k| c(k) > 0).map(|k| format!("{} {k}", c(k))).collect();
            let cls = if c("regressed") > 0 {
                "s-regressed"
            } else if c("unsupported") > 0 || c("unproven") > 0 {
                "s-partial"
            } else {
                "s-proven"
            };
            badge = obj([("text", text.join(", ").into()), ("cls", cls.into())]);
            ("proven cells".into(), spark)
        }
    };

    let lv = &vers[last as usize];
    let spark: Vec<Value> =
        lttb(&spark, SPARK_POINTS).into_iter().map(|y| y.map_or(Value::Null, |y| y.round(6).value())).collect();
    obj([
        ("label", lv["label"].clone()),
        ("date", lv["date"].clone()),
        ("release", lv["release"].clone()),
        ("spark", spark.into()),
        ("sparkLabel", label.into()),
        ("badge", badge),
    ])
}

fn read_json(path: &Path) -> std::io::Result<Value> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

/// One small file with every ok source's card; returns its relative path.
pub fn write_summary(out: &Path, entries: &[Value]) -> std::io::Result<String> {
    let mut cards = Map::new();
    for e in entries {
        if e["status"] != "ok" {
            continue;
        }
        let index = read_json(&out.join(e["index"].as_str().expect("an index path")))?;
        let cycles = index["cycles"].as_array().expect("cycles");
        let chunk = read_json(&out.join(cycles[cycles.len() - 1]["chunk"].as_str().expect("a chunk path")))?;
        let versions: Vec<i64> =
            chunk["versions"].as_array().expect("versions").iter().filter_map(Value::as_i64).collect();
        let cols: Cols = chunk["values"]
            .as_array()
            .expect("values")
            .iter()
            .map(|row| versions.iter().copied().zip(row.as_array().expect("a row").iter().cloned()).collect())
            .collect();
        cards.insert(e["id"].as_str().expect("an id").to_string(), card_summary(&index, &cols));
    }
    put(out, "sources", "summary", &obj([("sources", Value::Object(cards))]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lttb_shapes() {
        let i = |x| Some(Num::Int(x));
        assert_eq!(lttb(&[i(1), None, i(3)], SPARK_POINTS), vec![i(1), None, i(3)]);
        let ys: Vec<Option<Num>> = (0..500).map(|k| Some(Num::Float((k % 7) as f64))).collect();
        let out = lttb(&ys, SPARK_POINTS);
        assert_eq!(out.len(), 40);
        assert_eq!((out[0], out[39]), (ys[0], ys[499]));
        let gaps: Vec<Option<Num>> = (0..200).map(|k| if k % 2 == 1 { Some(Num::Float(1.0)) } else { None }).collect();
        assert_eq!(lttb(&gaps, SPARK_POINTS)[0], Some(Num::Float(1.0)));
    }

    #[test]
    fn fmt_units() {
        assert_eq!(fmt_unit(Some(Num::Int(1234567)), "bytes"), "1.23 MB");
        assert_eq!(fmt_unit(Some(Num::Float(12.5)), "s"), "12.5 s");
        assert_eq!(fmt_unit(Some(Num::Float(87.456)), "%"), "87.46%");
        assert_eq!(fmt_unit(None, "%"), "\u{2013}");
        assert_eq!(fmt_unit(Some(Num::Int(512)), "bytes"), "512 B");
    }
}
