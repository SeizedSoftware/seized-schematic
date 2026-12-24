//! The reporting service (SYS-022, SYS-031): it answers with the usage log on a port of its
//! own, in a process of its own, so that stopping it leaves the seats alone. The report itself
//! is made where it was asked for (`seized_store::seat_report`).

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Extension, Json, Router};
use seized_core::seats::{Excerpt, Password};

use super::admin::{Span, excerpt};
use super::state::Stored;
use super::{Bound, No, Options, PasswordGate, Running, Way, bad, bearer, runtime};

struct Reports {
    dir: PathBuf,
    options: Options,
    gate: PasswordGate,
}

impl Reports {
    /// The seat server's state as it is now: it runs beside this service and changes it.
    fn stored(&self) -> Result<Stored, No> {
        let s = Stored::load(&self.dir)?;
        if s.published.reporting {
            return Ok(s);
        }
        Err(No(
            StatusCode::FORBIDDEN,
            None,
            "The reporting service is switched off in the seat server's settings".into(),
        ))
    }
}

/// `POST /sign-in`, with the administrator's password.
async fn sign_in(
    State(r): State<Arc<Reports>>,
    Extension(way): Extension<Way>,
    Json(p): Json<Password>,
) -> Result<Json<String>, No> {
    way.must_be_safe()?;
    let hash = r.stored()?.password;
    let now = (r.options.clock)();
    r.gate.check(way.from, now, hash, p.password).await?;
    Ok(Json(r.gate.sign_in(now)))
}

/// `POST /log`: what is logged of a period.
async fn log(
    State(r): State<Arc<Reports>>,
    Extension(way): Extension<Way>,
    h: HeaderMap,
    Json(p): Json<Span>,
) -> Result<Json<Excerpt>, No> {
    way.must_be_safe()?;
    let now = (r.options.clock)();
    if !r.gate.signed_in(bearer(&h), now) {
        return Err(No(
            StatusCode::UNAUTHORIZED,
            None,
            "Enter the administrator's password".into(),
        ));
    }
    r.gate.tidy(now);
    let (stored, dir) = (r.stored()?, r.dir.clone());
    let all = tokio::task::spawn_blocking(move || excerpt(&stored, &dir, p.from, p.to))
        .await
        .map_err(|e| e.to_string())?
        .map_err(bad)?;
    Ok(Json(all))
}

/// What the server of data directory `dir` logged from second `from` to second `to`, for a
/// report made beside it: whoever may read its files needs no service and no password.
pub fn local_log(dir: &std::path::Path, from: i64, to: i64) -> Result<Excerpt, String> {
    excerpt(&Stored::load(dir)?, dir, from, to)
}

/// Serves the usage log of data directory `dir` at `options.addr` until it is dropped.
pub fn start_reports(dir: &std::path::Path, options: Options) -> Result<Running, String> {
    Stored::load(dir)?;
    let rt = runtime()?;
    let bound = rt.block_on(Bound::new(&options.addr, &options.key_store))?;
    let addr = bound.addr()?;
    let routes = Router::new()
        .route("/sign-in", post(sign_in))
        .route("/log", post(log))
        .layer(axum::extract::DefaultBodyLimit::max(1 << 16))
        .with_state(Arc::new(Reports {
            dir: dir.to_path_buf(),
            options,
            gate: PasswordGate::default(),
        }));
    let app = Router::new().nest("/reports/v1", routes);
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let thread = std::thread::spawn(move || rt.block_on(bound.serve(app, stopped)));
    Ok(Running {
        addr,
        pair_addr: None,
        stop,
        thread: Some(thread),
    })
}
