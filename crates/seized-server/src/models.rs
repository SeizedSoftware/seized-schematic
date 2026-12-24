//! Configurator models on the server (ECM-002, ADR-0289): whole model files in revisions. The
//! desktop works on a copy and merges when another member saved first.

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use seized_core::cloud::{NewRevisionedFile, RevisionedFile};
use seized_store::config_model_store::ModelDb;

use crate::revisions::{self, Kind, Revision};
use crate::{ApiError, AppState};

pub(crate) const FILES: Kind = Kind {
    table: "config_models",
    label: "configurator model",
    change: "change configurator models",
    extension: "sscm",
    make: |p, _| ModelDb::create(p).map(drop),
    check: |p| ModelDb::open(p, true).map(drop),
};

pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<RevisionedFile>>, ApiError> {
    revisions::list(&FILES, s, h).await
}

/// `POST /config-models`: an empty model, created online (ECM-002).
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewRevisionedFile>,
) -> Result<(StatusCode, axum::Json<RevisionedFile>), ApiError> {
    revisions::create(&FILES, s, h, n).await
}

/// `GET /config-models/{id}/content?revision=N`.
pub(crate) async fn download(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<Revision>,
) -> Result<Response, ApiError> {
    revisions::download(&FILES, s, h, id, q).await
}

/// `PUT /config-models/{id}/content?base=N`.
pub(crate) async fn upload(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<Revision>,
    body: Body,
) -> Result<axum::Json<RevisionedFile>, ApiError> {
    revisions::upload(&FILES, s, h, id, q, body).await
}
