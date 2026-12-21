//! A `ci` source's workflow runs, from the GitHub API (DATA.md, kind `ci`).

//
use std::collections::HashMap;
use std::sync::LazyLock;

//
use super::SourceError;

//
use regex::Regex;
use serde_json::Value;

const CI_EVENTS: [&str; 3] = ["push", "schedule", "workflow_dispatch"];
const CI_LIMIT: usize = 1000;

static GITHUB_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"github\.com[/:]([^/]+/[^/]+?)(?:\.git)?/?$").unwrap());

/// An HTTP GET: the response's status and body, or why there was none.
type Get = dyn Fn(&str, Option<&str>) -> Result<(u16, String), String>;

fn http_get(url: &str, token: Option<&str>) -> Result<(u16, String), String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut req = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "langsframew")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }

    let mut resp = req.call().map_err(|e| e.to_string())?;

    Ok((resp.status().as_u16(), resp.body_mut().read_to_string().map_err(|e| e.to_string())?))
}

/// The runs of the GitHub repository at `url` (a `Runs`).
pub(crate) fn runs(url: &str, branch: &str, token: Option<&str>) -> Result<Vec<Value>, SourceError> {
    let slug = GITHUB_RE.captures(url).ok_or_else(|| SourceError(format!("not a GitHub url: {url}")))?;

    fetch_runs(&http_get, &slug[1], branch, token)
}

/// The newest completed runs on `branch` for CI_EVENTS, at most CI_LIMIT, as
/// the API's objects.
fn fetch_runs(get: &Get, slug: &str, branch: &str, token: Option<&str>) -> Result<Vec<Value>, SourceError> {
    let unreachable = |e: String| SourceError(format!("GitHub API unreachable for {slug}: {e}"));
    let mut runs: HashMap<i64, Value> = HashMap::new();

    for event in CI_EVENTS {
        for page in 1..=CI_LIMIT / 100 {
            let url = format!(
                "https://api.github.com/repos/{slug}/actions/runs?status=completed\
                 &branch={branch}&event={event}&per_page=100&page={page}"
            );
            let (status, body) = get(&url, token).map_err(unreachable)?;
            if !(200..300).contains(&status) {
                let hint = if status == 403 || status == 429 { " (rate limited; set GITHUB_TOKEN)" } else { "" };
                return Err(SourceError(format!("GitHub API {status} for {slug}{hint}")));
            }
            let doc: Value = serde_json::from_str(&body).map_err(|e| unreachable(e.to_string()))?;
            let batch = doc["workflow_runs"].as_array().cloned().unwrap_or_default();
            let n = batch.len();
            runs.extend(batch.into_iter().filter_map(|r| Some((r["id"].as_i64()?, r))));
            if n < 100 {
                break;
            }
        }
    }

    let mut newest: Vec<(i64, Value)> = runs.into_iter().collect();
    newest.sort_by_key(|(id, r)| std::cmp::Reverse((r["created_at"].as_str().unwrap_or("").to_string(), *id)));
    newest.truncate(CI_LIMIT);

    Ok(newest.into_iter().map(|(_, r)| r).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn fetch_runs_paginates_filters_and_caps() {
        let pages: Rc<RefCell<HashMap<String, Vec<usize>>>> = Rc::default();
        let seen = pages.clone();
        let get = move |url: &str, token: Option<&str>| -> Result<(u16, String), String> {
            assert_eq!(token, Some("tok"));
            let q = |k: &str| url.split(&format!("&{k}=")).nth(1).unwrap().split('&').next().unwrap().to_string();
            let (ev, page) = (q("event"), q("page").parse::<usize>().unwrap());
            seen.borrow_mut().entry(ev.clone()).or_default().push(page);
            let base = match ev.as_str() {
                "push" => 0,
                "schedule" => 10000,
                _ => 20000,
            };
            let n = match (ev.as_str(), page) {
                ("push", 1) => 100,
                ("push", 2) => 5,
                _ => 0,
            };
            let batch: Vec<Value> = (0..n)
                .map(|i| serde_json::json!({"id": base + i + 1000 * page, "created_at": format!("2026-01-01T00:{:02}:00Z", i % 60)}))
                .collect();
            Ok((200, serde_json::json!({ "workflow_runs": batch }).to_string()))
        };
        let runs = fetch_runs(&get, "o/r", "main", Some("tok")).unwrap();
        assert_eq!(runs.len(), 105);
        assert_eq!(pages.borrow()["push"], vec![1, 2]);
        assert_eq!(pages.borrow()["schedule"], vec![1]);
    }
}
