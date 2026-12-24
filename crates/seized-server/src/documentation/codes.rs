//! QR codes (CLD-052): the code of a documentation, and what a code somebody scanned leads to.

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use http_body_util::BodyExt;
use rusqlite::{OptionalExtension, params};
use seized_core::documentation::{Documentation, Plate};
use serde::{Deserialize, Serialize};

use super::{places, plates, rows_of, seen_where, sending};
use crate::storage::bad;
use crate::{ApiError, AppState, internal, with};

/// `text` as a QR code in SVG.
pub(crate) fn svg(text: &str) -> Result<String, ApiError> {
    use std::fmt::Write;
    let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).map_err(internal)?;
    let mut path = String::new();
    for y in 0..q.size() {
        for x in (0..q.size()).filter(|x| q.get_module(*x, y)) {
            let _ = write!(path, "M{},{}h1v1h-1z", x + 4, y + 4);
        }
    }
    let size = q.size() + 8;
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\"><path fill=\"#fff\" d=\"M0 0h{size}v{size}H0z\"/><path d=\"{path}\"/></svg>"
    ))
}

/// What a scanned code leads to.
#[derive(Default, Serialize)]
pub(crate) struct Found {
    /// The documentations the caller sees: the code's own, or those of the enclosure.
    documentations: Vec<Documentation>,
    /// Another of the caller's organizations, which has it.
    organization: Option<String>,
    /// It is in their inbox.
    received: bool,
    /// It is a documentation's code, though none the caller sees.
    code: bool,
    /// What the code says of an enclosure or a component.
    plate: Option<Plate>,
}

/// `POST /documentations/scan`: where the text of a scanned code leads.
pub(crate) async fn scan(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(text): axum::Json<String>,
) -> Result<axum::Json<Found>, ApiError> {
    with(s, h, move |c, who| {
        let text = text.trim();
        if text.is_empty() || text.len() > 4000 {
            return Err(bad("There is nothing in this code"));
        }
        let all = places(c, &who.organization)?;
        let mut found = Found::default();
        if let Some((_, code)) = text.split_once("/documentation/#code=") {
            found.code = true;
            let docs = seen_where(c, &who, "d.code = ?4", &code)?;
            if docs.is_empty() {
                // Only of where the caller is a member, for others may not learn that it is there.
                found.organization = c
                    .query_row(
                        "SELECT o.name FROM documentations d
                         JOIN organizations o ON o.id = d.organization
                         JOIN accounts a ON a.organization = o.id AND a.state = 'joined'
                         JOIN accounts me ON me.identity = a.identity
                         WHERE d.code = ?1 AND me.id = ?2 AND o.id <> ?3 AND o.deleted IS NULL",
                        params![code, who.account.id, who.organization],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(internal)?;
                found.received = sending::holds(c, &who, code)?;
            }
            found.documentations = rows_of(c, &who, docs, &all)?;
            return Ok(axum::Json(found));
        }
        let plate = Plate::read(text);
        let mut docs = Vec::new();
        for d in seen_where(c, &who, "?4", &true)? {
            let mut there = plates(c, "doc_enclosures", "documentation", &d.id)?;
            if there.drain(..).any(|(_, p)| p.is(&plate)) {
                docs.push(d);
            }
        }
        found.documentations = rows_of(c, &who, docs, &all)?;
        found.plate = Some(plate);
        Ok(axum::Json(found))
    })
    .await
}

/// The width of a picture in points.
#[derive(Deserialize)]
pub(crate) struct Picture {
    width: usize,
}

/// The most points of a picture that is read: more only makes it slower.
const POINTS: usize = 1_500_000;

/// The texts of the QR codes in a picture of `width` points a row, a byte of brightness each.
fn read(width: usize, points: &[u8]) -> Vec<String> {
    let height = points.len() / width;
    let mut picture =
        rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| points[y * width + x]);
    picture
        .detect_grids()
        .into_iter()
        .filter_map(|g| g.decode().ok())
        .map(|(_, text)| text)
        .collect()
}

/// `PUT /documentations/read-code?width=N`: the texts of the QR codes in a picture, for
/// browsers that cannot read them. The page sends its brightness, whatever format it had.
pub(crate) async fn read_code(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(p): Query<Picture>,
    body: Body,
) -> Result<axum::Json<Vec<String>>, ApiError> {
    with(s, h, |c, who| {
        crate::accounts::limit(c, &format!("read-code:{}", who.account.id), 240, 60)
    })
    .await?;
    let points = http_body_util::Limited::new(body, POINTS)
        .collect()
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::PAYLOAD_TOO_LARGE,
                "The picture is too large".into(),
            )
        })?
        .to_bytes();
    if p.width < 21 || points.len() < p.width * 21 || points.len() % p.width != 0 {
        return Err(bad("That is no picture"));
    }
    tokio::task::spawn_blocking(move || read(p.width, &points))
        .await
        .map(axum::Json)
        .map_err(internal)
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn a_code_in_a_picture_is_read() {
        let text = "https://docs.example.com/documentation/#code=1f0e";
        let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).unwrap();
        let (scale, edge) = (5, 7);
        let side = (q.size() + 2 * edge) * scale;
        let points: Vec<u8> = (0..side * side)
            .map(|i| {
                let (x, y) = ((i % side) / scale - edge, (i / side) / scale - edge);
                if q.get_module(x, y) { 40 } else { 220 }
            })
            .collect();
        assert_eq!(read(side as usize, &points), [text]);
        assert!(read(200, &[128; 40_000]).is_empty());
    }
}
