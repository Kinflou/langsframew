//! A source's versions over time: dates, commits and release cycles.

//
use std::collections::HashMap;

//
use super::RELEASES;
use super::rng::Rng;
use crate::collect::git::Tag;
use crate::collect::{UNRELEASED, iso};

//
use chrono::DateTime;

/// `(id, commit, date, cycle)` per version, and the release tags.
pub(super) type Timeline = (Vec<(String, String, String, String)>, HashMap<String, Tag>);

pub(super) fn fmt(t: i64) -> String {
    iso(DateTime::from_timestamp(t, 0).expect("in range"))
}

/// `n` versions about `step_hours` apart: three released cycles then unreleased.
pub(super) fn timeline(n: usize, step_hours: f64, rng: &mut Rng) -> Timeline {
    let mut t = 1_767_258_000; // 2026-01-01T09:00:00Z
    let dates: Vec<i64> = (0..n)
        .map(|_| {
            t += (step_hours * 3600.0 * rng.uniform(0.5, 1.5)) as i64;

            t
        })
        .collect();

    let bounds = [(n * 3 / 10).max(1), (n * 5 / 10).max(2), (n * 7 / 10).max(3)];
    let tags = RELEASES
        .iter()
        .zip(bounds)
        .map(|(v, b)| {
            (v.to_string(), Tag { name: format!("v{v}"), version: v.to_string(), date: fmt(dates[b.min(n) - 1] + 300) })
        })
        .collect();
    let rows = dates
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let cycle = bounds.iter().position(|b| i < *b).map_or(UNRELEASED, |k| RELEASES[k]);

            (rng.hash(), rng.hash(), fmt(*d), cycle.to_string())
        })
        .collect();

    (rows, tags)
}
