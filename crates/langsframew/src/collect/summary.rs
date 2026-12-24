//! What the site's source cards show (`sources/summary.<hash>.json`).

//
use std::collections::{HashMap, HashSet};
use std::path::Path;

//
use super::config::{COMPARED, work};
use super::publish::{better, put};
use super::verdicts::VERDICTS;
use super::warn;

//
use serde_json::{Map, Value, json};

pub const SPARK_POINTS: usize = 40;

/// Largest-triangle-three-buckets: `ys` down to at most `n` values. A series
/// that already fits is returned unchanged (gaps kept); a longer one is
/// reduced over its non-null points, gaps dropped.
pub fn lttb(ys: &[Option<f64>], n: usize) -> Vec<Option<f64>> {
    if ys.len() <= n {
        return ys.to_vec();
    }

    let pts: Vec<(f64, f64)> = ys.iter().enumerate().filter_map(|(i, y)| Some((i as f64, (*y)?))).collect();
    if pts.len() <= n {
        return pts.into_iter().map(|p| Some(p.1)).collect();
    }

    let every = (pts.len() - 2) as f64 / (n - 2) as f64;
    let bucket = |i: usize| ((i as f64 * every) as usize + 1).min(pts.len() - 1);
    let mut out = vec![pts[0]];
    let mut a = pts[0];

    for i in 0..n - 2 {
        // the next bucket's average, and the point here making the largest triangle with it and `a`
        let next = &pts[bucket(i + 1)..bucket(i + 2).max(bucket(i + 1) + 1)];
        let (cx, cy) = next.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        let (cx, cy) = (cx / next.len() as f64, cy / next.len() as f64);
        let area = |p: &(f64, f64)| ((a.0 - cx) * (p.1 - a.1) - (a.0 - p.0) * (cy - a.1)).abs();
        let here = pts[bucket(i)..bucket(i + 1)].iter();
        a = *here.reduce(|best, p| if area(p) > area(best) { p } else { best }).expect("a point");
        out.push(a);
    }

    out.push(pts[pts.len() - 1]);

    out.into_iter().map(|p| Some(p.1)).collect()
}

/// A number as the site's fmtUnit writes it: en-US, at most 2 decimals.
pub(crate) fn number(x: f64) -> String {
    let s = format!("{:.2}", x.abs());
    let (int, frac) = s.split_once('.').expect("two decimals");
    let mut grouped = String::new();

    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }

        grouped.push(c);
    }

    let frac = frac.trim_end_matches('0');

    format!("{}{grouped}{}{frac}", if x < 0.0 { "-" } else { "" }, if frac.is_empty() { "" } else { "." })
}

/// A value with its unit, for the card badges.
pub fn fmt_unit(v: Option<f64>, unit: &str) -> String {
    let Some(v) = v else { return "\u{2013}".into() };

    match unit {
        "bytes" => {
            let (d, u) =
                [(1e9, "GB"), (1e6, "MB"), (1e3, "KB")].into_iter().find(|(d, _)| v.abs() >= *d).unwrap_or((1.0, "B"));

            format!("{} {u}", number(v / d))
        }
        "s" => format!("{} s", number(v)),
        "%" => format!("{}%", number(v)),
        _ => number(v),
    }
}

/// A chunk's values: `cols[i]` maps a version's index to the value of metric `i`.
type Cols = Vec<HashMap<u64, Value>>;

/// A card: the latest version, a sparkline over the newest cycle and a
/// status line.
pub fn card_summary(index: &Value, cols: &Cols) -> Value {
    let vers = index["versions"].as_array().expect("versions");
    let ms = index["metrics"].as_array().expect("metrics");
    let newest = &index["cycles"].as_array().and_then(|c| c.last()).expect("a cycle")["id"];
    let vs: Vec<u64> = (0..vers.len() as u64).filter(|&i| vers[i as usize]["cycle"] == *newest).collect();
    let (hi, last) = (*vs.last().expect("a version in the newest cycle"), vers.len() as u64 - 1);
    let get = |i: usize, v: u64| cols[i].get(&v).unwrap_or(&Value::Null);
    let num = |i: usize, v: u64| get(i, v).as_f64();
    let rows = |pick: &dyn Fn(&Value) -> bool| -> Vec<usize> { (0..ms.len()).filter(|&i| pick(&ms[i])).collect() };
    let total = |rs: &[usize], v: u64| -> Option<f64> {
        let xs: Vec<f64> = rs.iter().filter_map(|&i| num(i, v)).collect();

        (!xs.is_empty()).then(|| xs.iter().sum())
    };

    let badge = |text: String, cls: &str| json!({"text": text, "cls": cls});

    let (label, spark, badge): (String, Vec<Option<f64>>, Value) = match index["kind"].as_str().unwrap_or("") {
        "bench" => {
            let spark = vs
                .iter()
                .map(|&v| {
                    let logs: Vec<f64> = (0..ms.len())
                        .filter_map(|i| Some((num(i, v)?, num(i, hi)?)))
                        .filter(|(x, b)| *x > 0.0 && *b > 0.0)
                        .map(|(x, b)| (x / b).ln())
                        .collect();

                    (!logs.is_empty()).then(|| (logs.iter().sum::<f64>() / logs.len() as f64).exp())
                })
                .collect();

            ("geometric mean, relative to the newest version".into(), spark, Value::Null)
        }
        "fuzz" => {
            let execs = rows(&|m| m["metric"] == "executions");
            let findings: f64 = rows(&|m| m["metric"] == "findings").iter().filter_map(|&i| num(i, last)).sum();
            let fails = rows(&|m| m["type"] == "verdict").iter().filter(|&&i| get(i, last) == "fail").count();
            let b = if findings > 0.0 || fails > 0 {
                badge(format!("{findings} findings, {fails} failing properties"), "s-fail")
            } else {
                badge("no findings, all properties pass".into(), "s-pass")
            };

            ("total executions".into(), vs.iter().map(|&v| total(&execs, v)).collect(), b)
        }
        "size" => {
            // An artifact is counted once per target it's built for, and not once it's gone.
            let bytes = rows(&|m| m["metric"].as_str().is_some_and(|m| m == "bytes" || m.starts_with("bytes@")));
            let artifacts = bytes.iter().filter(|&&i| num(i, last).is_some()).count();
            let b = badge(format!("{} in {artifacts} artifacts", fmt_unit(total(&bytes, last), "bytes")), "");

            ("total bytes, all artifacts".into(), vs.iter().map(|&v| total(&bytes, v)).collect(), b)
        }
        kind @ ("compile" | "coverage") => {
            let (label, metric, unit, text) = if kind == "compile" {
                ("total build time", None, "s", "clean build")
            } else {
                ("total line coverage", Some("lines"), "%", "of lines covered")
            };
            let r = ms.iter().position(|m| m["key"] == "total" && metric.is_none_or(|x| m["metric"] == x));
            let spark = vs.iter().map(|&v| r.and_then(|r| num(r, v))).collect();
            let b = r.map_or(Value::Null, |r| badge(format!("{} {text}", fmt_unit(num(r, last), unit)), ""));

            (label.into(), spark, b)
        }
        "ci" => {
            const W: usize = 10;
            let conclusions = rows(&|m| m["metric"] == "conclusion");
            let seq: Vec<Option<bool>> = vs
                .iter()
                .map(|&v| {
                    let judged =
                        conclusions.iter().find_map(|&i| get(i, v).as_str().filter(|s| matches!(*s, "pass" | "fail")));
                    judged.map(|s| s == "pass")
                })
                .collect();
            let rate = |w: &[Option<bool>]| {
                let judged: Vec<bool> = w.iter().flatten().copied().collect();

                (!judged.is_empty()).then(|| judged.iter().filter(|p| **p).count() as f64 / judged.len() as f64 * 100.0)
            };
            let spark = (0..seq.len()).map(|k| rate(&seq[(k + 1).saturating_sub(W)..=k])).collect();
            let all = rate(&seq);
            let judged = seq.iter().flatten().count();
            let text = format!("{}% of {judged} runs passed", all.map_or("\u{2013}".into(), |r| r.round().to_string()));
            let cls = if all.is_some_and(|r| r < 90.0) { "s-fail" } else { "s-pass" };

            (format!("pass rate, last {W} runs"), spark, badge(text, cls))
        }
        _ => {
            // A parent's verdict comes from its parts, which are counted instead.
            let parents: HashSet<&str> =
                index["features"].as_object().into_iter().flatten().filter_map(|(_, f)| f["parent"].as_str()).collect();
            let counted = |m: &Value| {
                m["key"].as_str().and_then(|k| k.split_once('/')).is_some_and(|(_, f)| !parents.contains(f))
            };
            let verdicts = rows(&|m| m["metric"] == "verdict" && counted(m));
            let spark =
                vs.iter().map(|&v| Some(verdicts.iter().filter(|&&i| get(i, v) == "proven").count() as f64)).collect();
            let mut counts: HashMap<&str, usize> = HashMap::new();
            for &i in &verdicts {
                if let Some(x) = get(i, last).as_str() {
                    *counts.entry(x).or_default() += 1;
                }
            }
            let c = |k: &str| counts.get(k).copied().unwrap_or(0);
            let text: Vec<String> = VERDICTS.iter().filter(|k| c(k) > 0).map(|k| format!("{} {k}", c(k))).collect();
            let cls = match (c("regressed"), c("unsupported") + c("unproven")) {
                (1.., _) => "s-regressed",
                (_, 1..) => "s-partial",
                _ => "s-proven",
            };

            ("proven cells".into(), spark, badge(text.join(", "), cls))
        }
    };

    let lv = &vers[last as usize];
    let round = |y: f64| (y * 1e6).round() / 1e6;
    let spark: Vec<Option<f64>> = lttb(&spark, SPARK_POINTS).into_iter().map(|y| y.map(round)).collect();

    json!({"label": lv["label"], "date": lv["date"], "release": lv["release"],
           "spark": spark, "sparkLabel": label, "badge": badge})
}

pub fn read_json(path: &Path) -> std::io::Result<Value> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

/// A bench or size source's numbers at its latest version, by metric and key.
type Bench = HashMap<String, HashMap<String, f64>>;

fn latest(index: &Value, cols: &Cols) -> Bench {
    let last = index["versions"].as_array().expect("versions").len() as u64 - 1;
    let mut metrics = Bench::new();

    for (m, col) in index["metrics"].as_array().expect("metrics").iter().zip(cols) {
        let name = |k: &str| m[k].as_str().expect("a name").to_string();
        let numbers = metrics.entry(name("metric")).or_default();

        if let Some(x) = col.get(&last).and_then(Value::as_f64) {
            numbers.insert(name("key"), x);
        }
    }

    metrics
}

/// A comparison's side at its source's latest version: its numbers, by the work they measure
/// (`config::work`). Warns when the source is published and none of them is the side's.
fn side_work(comparison: &str, side: &Value, benches: &HashMap<String, Bench>) -> HashMap<String, f64> {
    let text = |k: &str| side[k].as_str().expect("a string");
    let (source, metric, keys) = (text("source"), text("metric"), side["keys"].as_str());
    let Some(bench) = benches.get(source) else { return HashMap::new() };
    let work = work(keys);
    let numbers = bench.get(metric).into_iter().flatten();
    let found: HashMap<String, f64> = numbers.filter_map(|(k, x)| Some((work(k)?, *x))).collect();

    if found.is_empty() {
        let under = keys.map(|k| format!(" under {k:?}")).unwrap_or_default();
        warn(&format!("comparison {comparison}: {}: {source} has no {metric}{under}", text("name")));
    }

    found
}

/// Each comparison's ratios, by its id: per side in `sources`, in their order, its numbers over the
/// reference's, each at its latest version. Of compile times it is the whole build's: a mean over the
/// crates would count a small one as much as a large one. Null for a side without a benchmark in common with the
/// reference, or with either unpublished.
fn ratios(benches: &HashMap<String, Bench>, comparisons: &[Value]) -> Map<String, Value> {
    let mut out = Map::new();

    for c in comparisons {
        let id = c["id"].as_str().expect("an id");
        let reference = side_work(id, &c["against"], benches);
        let ratio = |side: &Value| {
            let mut own = side_work(id, side, benches);

            if c["kind"] == "compile" && own.contains_key("total") && reference.contains_key("total") {
                own.retain(|k, _| k == "total");
            }

            let mut logs: Vec<f64> = own
                .iter()
                .filter_map(|(k, x)| Some((x, reference.get(k)?)))
                .filter(|(x, r)| **x > 0.0 && **r > 0.0)
                .map(|(x, r)| (x / r).ln())
                .collect();
            // Summed in one order, so the same input gives the same bytes.
            logs.sort_by(f64::total_cmp);

            if logs.is_empty() {
                return Value::Null;
            }

            let mean = (logs.iter().sum::<f64>() / logs.len() as f64).exp();
            let metric = side["metric"].as_str().expect("a metric");

            // Sizes and compile times improve the way benchmarks do.
            json!({"ratio": (mean * 1e6).round() / 1e6, "keys": logs.len(), "better": better("bench", metric, "number")})
        };

        out.insert(id.to_string(), c["sources"].as_array().expect("sides").iter().map(ratio).collect());
    }

    out
}

/// One small file with every ok source's card and the declared comparisons' ratios;
/// returns its relative path.
pub fn write_summary(out: &Path, entries: &[Value], comparisons: &[Value]) -> std::io::Result<String> {
    let mut cards = Map::new();
    let mut benches = HashMap::new();

    for e in entries.iter().filter(|e| e["status"] == "ok") {
        let index = read_json(&out.join(e["index"].as_str().expect("an index path")))?;
        let newest = index["cycles"].as_array().and_then(|c| c.last()).expect("a cycle");
        let chunk = read_json(&out.join(newest["chunk"].as_str().expect("a chunk path")))?;
        let versions: Vec<u64> = chunk["versions"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
        let cols: Cols = chunk["values"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| versions.iter().copied().zip(row.as_array().into_iter().flatten().cloned()).collect())
            .collect();
        let id = e["id"].as_str().expect("an id");

        if e["kind"].as_str().is_some_and(|k| COMPARED.contains(&k)) {
            benches.insert(id.to_string(), latest(&index, &cols));
        }

        cards.insert(id.to_string(), card_summary(&index, &cols));
    }

    let ratios = ratios(&benches, comparisons);

    put(out, "sources", "summary", &json!({"sources": cards, "ratios": ratios}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lttb_shapes() {
        assert_eq!(lttb(&[Some(1.0), None, Some(3.0)], SPARK_POINTS), vec![Some(1.0), None, Some(3.0)]);
        let ys: Vec<Option<f64>> = (0..500).map(|k| Some((k % 7) as f64)).collect();
        let out = lttb(&ys, SPARK_POINTS);
        assert_eq!(out.len(), 40);
        assert_eq!((out[0], out[39]), (ys[0], ys[499]));
        let gaps: Vec<Option<f64>> = (0..200).map(|k| (k % 2 == 1).then_some(1.0)).collect();
        assert_eq!(lttb(&gaps, SPARK_POINTS), vec![Some(1.0); 40]);
    }

    #[test]
    fn declared_ratios() {
        let benches: HashMap<String, Bench> = serde_json::from_value(json!({
            "ts": {"instructions": {"a": 900.0}, "instructions-opt": {"a": 20.0, "b": 80.0, "x": 5.0}},
            "rust": {"instructions": {"a": 10.0, "b": 10.0, "zero": 0.0}},
            "go": {"instructions": {"a": 30.0, "zero": 4.0}},
            "parser": {"instructions": {"parse": 1.0}},
        }))
        .unwrap();
        let side = |s: &str, m: &str, keys: Value| json!({"source": s, "name": s, "metric": m, "keys": keys});
        let whole = |s: &str, m: &str| side(s, m, Value::Null);
        let of = |id: &str, against: Value, sources: Value| json!({"id": id, "against": against, "sources": sources});
        let r = ratios(
            &benches,
            &[
                of(
                    "runtime",
                    whole("rust", "instructions"),
                    json!([
                        whole("ts", "instructions-opt"),
                        whole("go", "instructions"),
                        whole("parser", "instructions"), // nothing in common
                        whole("go", "ns"),               // no such metric
                        whole("gone", "instructions"),   // unpublished
                    ]),
                ),
                // The same source again, against another.
                of("scripts", whole("ts", "instructions"), json!([whole("go", "instructions")])),
                of("gone", whole("gone", "instructions"), json!([whole("go", "instructions")])),
            ],
        );
        // Only shared keys, and never over zero.
        assert_eq!(
            Value::from(r),
            json!({"runtime": [{"ratio": 4.0, "keys": 2, "better": "lower"}, {"ratio": 3.0, "keys": 1, "better": "lower"},
                               null, null, null],
                   "scripts": [{"ratio": 0.033333, "keys": 1, "better": "lower"}],
                   "gone": [null]})
        );
        // Compile times: the whole build's, not a mean over crates, when both have it.
        let builds: HashMap<String, Bench> = serde_json::from_value(json!({
            "all": {"seconds": {"total": 100.0, "app": 40.0, "small": 1.0}},
            "less": {"seconds": {"total": 60.0, "app": 40.0, "small": 4.0}},
            "crates": {"seconds": {"app": 80.0}},
        }))
        .unwrap();
        let mut c =
            of("builds", whole("all", "seconds"), json!([whole("less", "seconds"), whole("crates", "seconds")]));
        c["kind"] = "compile".into();
        assert_eq!(
            Value::from(ratios(&builds, &[c])),
            json!({"builds": [{"ratio": 0.6, "keys": 1, "better": "lower"}, {"ratio": 2.0, "keys": 1, "better": "lower"}]})
        );
        // Within one source: matched by what the patterns' wildcards stand for.
        let one: HashMap<String, Bench> = serde_json::from_value(json!({"rust": {"instructions": {
            "abi/feed/16": 30.0, "core/feed/16": 10.0, "abi/feed/256": 12.0, "core/feed/256": 10.0, "abi/hash": 5.0,
            "encode/call/16": 10.0, "encode/rpc/16": 20.0, "decode/call/16": 1.0, "decode/rpc/16": 50.0,
        }}}))
        .unwrap();
        let part = |keys: &str| side("rust", "instructions", keys.into());
        assert_eq!(
            Value::from(ratios(
                &one,
                &[
                    of("abi", part("core/**"), json!([part("abi/**")])),
                    of("calls", part("*/call/*"), json!([part("*/rpc/*"), part("*/none/*")]))
                ]
            )),
            json!({"abi": [{"ratio": 1.897367, "keys": 2, "better": "lower"}],
                   "calls": [{"ratio": 10.0, "keys": 2, "better": "lower"}, null]})
        );
        // Published benches are compared only when declared.
        assert!(ratios(&benches, &[]).is_empty());
    }

    #[test]
    fn fmt_units() {
        assert_eq!(fmt_unit(Some(1234567.0), "bytes"), "1.23 MB");
        assert_eq!(fmt_unit(Some(12.5), "s"), "12.5 s");
        assert_eq!(fmt_unit(Some(87.456), "%"), "87.46%");
        assert_eq!(fmt_unit(Some(1234.0), "s"), "1,234 s");
        assert_eq!(fmt_unit(None, "%"), "\u{2013}");
        assert_eq!(fmt_unit(Some(512.0), "bytes"), "512 B");
    }
}
