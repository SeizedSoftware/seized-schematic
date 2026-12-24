//! The improvement program's reports (CLD-006, ADR-0322). They come without a sign-in and
//! nothing about the sender is kept: not the address, not the hour. There is no way to read
//! them over the network; the operator does it with `seized-server usage`.

use std::path::Path;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, params};
use seized_core::usage::Report;

use crate::accounts::{DAY, limit_client};
use crate::storage::bad;
use crate::{ApiError, AppState, internal, now};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS usage_reports (day INTEGER NOT NULL, report TEXT NOT NULL);
";

/// The reports kept; the oldest go first.
const MOST: i64 = 50_000;
/// Reports of one client an hour: a company behind one address closes its programs at five.
const CLIENT: i64 = 500;

fn keep(c: &Connection, report: &Report, most: i64) -> Result<(), String> {
    let text = serde_json::to_string(report).map_err(|e| e.to_string())?;
    c.execute(
        "INSERT INTO usage_reports (day, report) VALUES (?1, ?2)",
        params![now() / DAY, text],
    )
    .map_err(|e| e.to_string())?;
    c.execute(
        "DELETE FROM usage_reports WHERE rowid <= (SELECT MAX(rowid) FROM usage_reports) - ?1",
        params![most],
    )
    .map(drop)
    .map_err(|e| e.to_string())
}

/// `POST /usage`.
pub(crate) async fn take(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(report): axum::Json<Report>,
) -> Result<StatusCode, ApiError> {
    report.check().map_err(bad)?;
    crate::accounts::db(&s, move |c| {
        limit_client(c, &h, "usage", CLIENT)?;
        keep(c, &report, MOST).map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The kept reports of data directory `dir`, oldest first, each as a line of JSON.
pub fn reports(dir: &Path) -> Result<Vec<String>, String> {
    let c = crate::open(dir)?;
    let mut q = c
        .prepare("SELECT report FROM usage_reports ORDER BY rowid")
        .map_err(|e| e.to_string())?;
    let rows = q.query_map([], |r| r.get(0)).map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_reports_go_first() {
        let tmp = tempfile::tempdir().unwrap();
        let c = crate::open(tmp.path()).unwrap();
        for k in 0..5 {
            let report = Report {
                machine: format!("m{k}"),
                ..Report::default()
            };
            keep(&c, &report, 3).unwrap();
        }
        let left = reports(tmp.path()).unwrap();
        assert_eq!(left.len(), 3);
        assert!(left[0].contains("\"m2\"") && left[2].contains("\"m4\""));
    }
}
