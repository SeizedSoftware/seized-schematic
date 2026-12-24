//! The order service (T12.11, ADR-0213; spec BLD-028, BLD-029): production orders of an
//! organization, created from order data the desktop built, from a project backup in data
//! management or from spreadsheet rows, singly or as a series of up to 30; the overview with
//! derived statuses; orders opened and closed (in use); bulk rename, workplace assignment and
//! delete, refused while any chosen order is in use. Managing needs the Designer role, opening
//! the User role.

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::ItemKind;
use seized_core::cloud_access::{Op, Role};
use seized_core::prod_order::{
    self as po, Bulk, BulkRequest, NewOrder, NewSeries, Order, OrderData, OrderSettings,
    OrderSource, OrderSummary, StepRequest, UpdateRequest, UpdateSummary,
};

use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS orders (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    name TEXT NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS order_models (
    organization TEXT NOT NULL REFERENCES organizations(id), sha256 TEXT NOT NULL,
    sent INTEGER NOT NULL, PRIMARY KEY (organization, sha256));
";

fn bad(what: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, what.into())
}

fn conflict(what: impl Into<String>) -> ApiError {
    ApiError(StatusCode::CONFLICT, what.into())
}

fn may_manage(who: &Caller) -> Result<(), ApiError> {
    if who.role >= Role::Designer {
        Ok(())
    } else {
        Err(forbidden("manage orders"))
    }
}

pub(crate) fn may_work(who: &Caller) -> Result<(), ApiError> {
    if who.role >= Role::User {
        Ok(())
    } else {
        Err(forbidden("open orders"))
    }
}

fn json<T: serde::Serialize>(v: &T) -> Result<String, ApiError> {
    serde_json::to_string(v).map_err(internal)
}

/// Order `id` of the caller's organization.
fn load(c: &Connection, who: &Caller, id: &str) -> Result<Order, ApiError> {
    let body: String = c
        .query_row(
            "SELECT body FROM orders WHERE id = ?1 AND organization = ?2",
            params![id, who.organization],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "No such order".into()))?;
    serde_json::from_str(&body).map_err(internal)
}

/// Writes order `o` back.
fn save(c: &Connection, o: &Order) -> Result<(), ApiError> {
    c.execute(
        "UPDATE orders SET name = ?1, body = ?2 WHERE id = ?3",
        params![o.name, json(o)?, o.id],
    )
    .map_err(internal)?;
    Ok(())
}

/// The bytes an order of `data` takes in the database.
fn size(data: &OrderData) -> Result<u64, ApiError> {
    Ok(json(data)?.len() as u64)
}

fn insert(
    c: &Connection,
    who: &Caller,
    name: &str,
    workplaces: &[String],
    data: &OrderData,
) -> Result<Order, ApiError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(bad("Name the order"));
    }
    let t = now();
    let order = Order {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        workplaces: workplaces
            .iter()
            .map(|w| w.trim().to_string())
            .filter(|w| !w.is_empty())
            .collect(),
        created: t,
        edited: t,
        in_use_by: None,
        check_mode: false,
        data: data.clone(),
        modification_mode: false,
        modifications: Vec::new(),
        steps: Default::default(),
        locks: Default::default(),
        groups: Default::default(),
        history: Vec::new(),
        instructions: Vec::new(),
        comments: Vec::new(),
        tags: Default::default(),
        activity: Vec::new(),
        people: Default::default(),
    };
    c.execute(
        "INSERT INTO orders (id, organization, name, body) VALUES (?1, ?2, ?3, ?4)",
        params![order.id, who.organization, order.name, json(&order)?],
    )
    .map_err(internal)?;
    Ok(order)
}

/// The order data `source` gives (BLD-029): data as built, a project backup restored and
/// read with the desktop's code (off the database lock), or template rows.
async fn data_of(s: &AppState, h: &HeaderMap, source: OrderSource) -> Result<OrderData, ApiError> {
    match source {
        OrderSource::Data { data } => Ok(data),
        OrderSource::Rows { rows } => po::from_rows(&rows).map_err(bad),
        OrderSource::Item { id } => {
            let dir = s.dir.clone();
            let blob = with(s.clone(), h.clone(), move |c, who| {
                may_manage(&who)?;
                let (item, _) = crate::storage::checked(c, &who, &id, Op::Download)?;
                if item.kind != ItemKind::Project {
                    return Err(bad("Orders are made from project backups"));
                }
                Ok(crate::storage::blob(&dir, &item.sha256))
            })
            .await?;
            let scratch = s
                .dir
                .join("orders-incoming")
                .join(uuid::Uuid::new_v4().to_string());
            let dir = s.dir.clone();
            let (data, kept) = tokio::task::spawn_blocking(move || {
                std::fs::create_dir_all(&scratch).map_err(internal)?;
                let read = seized_store::orders::of_backup(&blob, &scratch)
                    .map_err(|e| bad(format!("The project cannot be read: {e}")))
                    .and_then(|(data, models)| {
                        let kept = keep_models(&dir, &data, &models)?;
                        Ok((data, kept))
                    });
                let _ = std::fs::remove_dir_all(&scratch);
                read
            })
            .await
            .map_err(internal)??;
            with(s.clone(), h.clone(), move |c, who| {
                may_manage(&who)?;
                kept.iter().try_for_each(|sha| own_model(c, &who, sha))
            })
            .await?;
            Ok(data)
        }
    }
}

/// Copies the 3D models `data` names from the folder `models` of the project it was read from
/// into the server's files; the hashes copied. A model the project lost is left out: its box is
/// drawn instead.
fn keep_models(
    dir: &std::path::Path,
    data: &OrderData,
    models: &std::path::Path,
) -> Result<Vec<String>, ApiError> {
    let mut kept = Vec::new();
    for hash in data.models() {
        let Some(file) = seized_store::models::file_in(models, hash).filter(|f| f.is_file()) else {
            continue;
        };
        let incoming = crate::storage::Incoming::new(dir)?;
        std::fs::copy(file, &incoming.path).map_err(internal)?;
        let (sha, _) = crate::storage::hash_file(&incoming.path)?;
        if sha == hash {
            incoming.store(dir, &sha)?;
            kept.push(sha);
        }
    }
    Ok(kept)
}

/// Notes that the caller's organization has model `sha`.
fn own_model(c: &Connection, who: &Caller, sha: &str) -> Result<(), ApiError> {
    c.execute(
        "INSERT INTO order_models (organization, sha256, sent) VALUES (?1, ?2, ?3)
         ON CONFLICT (organization, sha256) DO UPDATE SET sent = ?3",
        params![who.organization, sha, now()],
    )
    .map_err(internal)?;
    Ok(())
}

/// Seconds a model nobody draws is kept: its order may still be on its way.
const MODEL_KEPT: i64 = 24 * 3600;

/// Drops the models of the caller's organization that none of its orders draws any more.
pub(crate) fn drop_models(
    c: &Connection,
    dir: &std::path::Path,
    who: &Caller,
) -> Result<(), ApiError> {
    let unused = c
        .prepare(
            "SELECT sha256 FROM order_models m WHERE organization = ?1 AND sent < ?2 AND NOT EXISTS
             (SELECT 1 FROM orders o WHERE o.organization = ?1 AND instr(o.body, m.sha256) > 0)",
        )
        .map_err(internal)?
        .query_map(params![who.organization, now() - MODEL_KEPT], |r| {
            r.get::<_, String>(0)
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    for sha in unused {
        c.execute(
            "DELETE FROM order_models WHERE organization = ?1 AND sha256 = ?2",
            params![who.organization, sha],
        )
        .map_err(internal)?;
        crate::storage::collect(c, dir, &sha)?;
    }
    Ok(())
}

/// `POST /order-models/missing`: which of the 3D models `hashes` the organization has not
/// sent yet, so that a further order of the same parts sends nothing twice.
pub(crate) async fn missing_models(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(hashes): axum::Json<Vec<String>>,
) -> Result<axum::Json<Vec<String>>, ApiError> {
    with(s, h, move |c, who| {
        may_manage(&who)?;
        let mut out = Vec::new();
        for hash in hashes {
            if !has_model(c, &who, &hash)? {
                out.push(hash);
            }
        }
        Ok(axum::Json(out))
    })
    .await
}

fn has_model(c: &Connection, who: &Caller, hash: &str) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT COUNT(*) > 0 FROM order_models WHERE organization = ?1 AND sha256 = ?2",
        params![who.organization, hash],
        |r| r.get(0),
    )
    .map_err(internal)
}

/// `PUT /order-models/{hash}`: a 3D model an order's layout draws (BLD-042), stored by its
/// content.
pub(crate) async fn put_model(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(hash): UrlPath<String>,
    body: axum::body::Body,
) -> Result<StatusCode, ApiError> {
    with(s.clone(), h.clone(), |_, who| may_manage(&who)).await?;
    let (incoming, sha, _) = crate::storage::receive(&s, &h, body).await?;
    if sha != hash {
        return Err(bad("The model is not the one its name says"));
    }
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        may_manage(&who)?;
        incoming.store(&dir, &sha)?;
        own_model(c, &who, &sha)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `GET /order-models/{hash}`.
pub(crate) async fn get_model(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(hash): UrlPath<String>,
) -> Result<axum::response::Response, ApiError> {
    let dir = s.dir.clone();
    let (file, size) = with(s, h, move |c, who| {
        may_work(&who)?;
        if !has_model(c, &who, &hash)? {
            return Err(ApiError(StatusCode::NOT_FOUND, "No such model".into()));
        }
        let f = std::fs::File::open(crate::storage::blob(&dir, &hash)).map_err(internal)?;
        let size = f.metadata().map_err(internal)?.len();
        Ok((f, size))
    })
    .await?;
    Ok(crate::storage::send_blob(file, size, "model", false))
}

/// `GET /orders`: the overview (BLD-028).
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<OrderSummary>>, ApiError> {
    with(s, h, |c, who| {
        may_work(&who)?;
        summaries(c, &who).map(axum::Json)
    })
    .await
}

/// The overview rows of the caller's organization, by name.
pub(crate) fn summaries(c: &Connection, who: &Caller) -> Result<Vec<OrderSummary>, ApiError> {
    let mut st = c
        .prepare("SELECT body FROM orders WHERE organization = ?1 ORDER BY name")
        .map_err(internal)?;
    let bodies = st
        .query_map(params![who.organization], |r| r.get::<_, String>(0))
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    let t = now();
    bodies
        .iter()
        .map(|b| {
            serde_json::from_str::<Order>(b)
                .map(|o| o.summary(t, &who.account.id))
                .map_err(internal)
        })
        .collect()
}

/// `POST /orders`: one order (BLD-029).
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewOrder>,
) -> Result<(StatusCode, axum::Json<Order>), ApiError> {
    with(s.clone(), h.clone(), |_, who| may_manage(&who)).await?;
    let data = data_of(&s, &h, n.source).await?;
    with(s.clone(), h, move |c, who| {
        may_manage(&who)?;
        crate::storage::room(c, &s, &who.organization, size(&data)?)?;
        let o = insert(c, &who, &n.name, &n.workplaces, &data)?;
        Ok((StatusCode::CREATED, axum::Json(o)))
    })
    .await
}

/// `POST /orders/series`: up to 30 orders from one source (BLD-029).
pub(crate) async fn series(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewSeries>,
) -> Result<(StatusCode, axum::Json<Vec<OrderSummary>>), ApiError> {
    with(s.clone(), h.clone(), |_, who| may_manage(&who)).await?;
    let names = po::series_names(&n.base, n.count, &n.names).map_err(bad)?;
    let data = data_of(&s, &h, n.source).await?;
    with(s.clone(), h, move |c, who| {
        may_manage(&who)?;
        let all = size(&data)?.saturating_mul(names.len() as u64);
        crate::storage::room(c, &s, &who.organization, all)?;
        let t = now();
        let mut out = Vec::new();
        for (k, name) in names.iter().enumerate() {
            let workplaces: Vec<String> = n.workplaces.get(k).cloned().into_iter().collect();
            out.push(insert(c, &who, name, &workplaces, &data)?.summary(t, &who.account.id));
        }
        Ok((StatusCode::CREATED, axum::Json(out)))
    })
    .await
}

/// `GET /orders/{id}`.
pub(crate) async fn get_order(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Order>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        load(c, &who, &id).map(axum::Json)
    })
    .await
}

/// `POST /orders/{id}/open`: the caller works on the order; it shows in use (BLD-028).
/// Refused while someone else has it open.
pub(crate) async fn open(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Order>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let mut o = load(c, &who, &id)?;
        if let Some(other) = o.in_use_by.as_ref().filter(|a| **a != who.account.id) {
            let name = o.people.get(other).unwrap_or(other);
            return Err(conflict(format!("The order is in use by {name}")));
        }
        o.people
            .insert(who.account.id.clone(), who.account.name.clone());
        o.in_use_by = Some(who.account.id.clone());
        o.edited = now();
        save(c, &o)?;
        Ok(axum::Json(o))
    })
    .await
}

/// `POST /orders/{id}/close`: the order is no longer in use; by whoever has it open, or a
/// manager freeing it.
pub(crate) async fn close(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let mut o = load(c, &who, &id)?;
        if o.in_use_by.as_deref().is_some_and(|a| a != who.account.id) {
            may_manage(&who)?;
        }
        o.in_use_by = None;
        o.steps.clear();
        save(c, &o)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /orders/bulk`: rename, assign a workplace or delete several orders (BLD-028); refused
/// while any of them is in use, and then nothing changes.
pub(crate) async fn bulk(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(b): axum::Json<BulkRequest>,
) -> Result<StatusCode, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        may_manage(&who)?;
        if b.ids.is_empty() {
            return Err(bad("Choose the orders"));
        }
        let orders = b
            .ids
            .iter()
            .map(|id| load(c, &who, id))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(o) = orders.iter().find(|o| o.in_use_by.is_some()) {
            return Err(conflict(format!("{} is in use", o.name)));
        }
        let tx = c.unchecked_transaction().map_err(internal)?;
        match &b.action {
            Bulk::Rename { names } => {
                if names.len() != orders.len() {
                    return Err(bad("Give one name per order"));
                }
                for (o, n) in orders.into_iter().zip(names) {
                    if n.trim().is_empty() {
                        return Err(bad("Name the order"));
                    }
                    save(
                        &tx,
                        &Order {
                            name: n.trim().to_string(),
                            ..o
                        },
                    )?;
                }
            }
            Bulk::AssignWorkplace { workplace } => {
                for mut o in orders {
                    let wp = workplace.trim().to_string();
                    if !wp.is_empty() && !o.workplaces.contains(&wp) {
                        o.workplaces.push(wp);
                    }
                    save(&tx, &o)?;
                }
            }
            Bulk::Delete => {
                for o in &orders {
                    tx.execute("DELETE FROM orders WHERE id = ?1", params![o.id])
                        .map_err(internal)?;
                }
            }
        }
        tx.commit().map_err(internal)?;
        drop_models(c, &dir, &who)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /orders/{id}/update`: the order's data from a newer project, the work done carried
/// over (BLD-030); refused in check mode. The summary, of a preview without the update.
pub(crate) async fn update(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(u): axum::Json<UpdateRequest>,
) -> Result<axum::Json<UpdateSummary>, ApiError> {
    // Refused before the newer project is read.
    let check = id.clone();
    with(s.clone(), h.clone(), move |c, who| {
        may_manage(&who)?;
        let o = load(c, &who, &check)?;
        if o.check_mode {
            return Err(conflict("An order in check mode cannot be updated"));
        }
        Ok(())
    })
    .await?;
    let data = data_of(&s, &h, u.source).await?;
    with(s.clone(), h, move |c, who| {
        may_manage(&who)?;
        let mut o = load(c, &who, &id)?;
        let sum = o.update(&data).map_err(conflict)?;
        if u.preview {
            return Ok(axum::Json(sum));
        }
        crate::storage::room(c, &s, &who.organization, size(&data)?)?;
        o.edited = now();
        save(c, &o)?;
        drop_models(c, &s.dir, &who)?;
        Ok(axum::Json(sum))
    })
    .await
}

/// `POST /orders/{id}/settings`: check mode and modification mode.
pub(crate) async fn settings(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(set): axum::Json<OrderSettings>,
) -> Result<axum::Json<Order>, ApiError> {
    with(s, h, move |c, who| {
        may_manage(&who)?;
        let mut o = load(c, &who, &id)?;
        match set.check_mode {
            Some(true) if !o.check_mode => {
                seized_core::prod_check::enter_check_mode(&mut o).map_err(conflict)?
            }
            Some(false) => seized_core::prod_check::leave_check_mode(&mut o),
            _ => {}
        }
        if let Some(on) = set.modification_mode {
            o.modification_mode = on;
        }
        save(c, &o)?;
        Ok(axum::Json(o))
    })
    .await
}

/// `POST /orders/{id}/steps`: the caller works in a step (BLD-030); refused while someone
/// else is in a step it excludes.
pub(crate) async fn enter_step(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(r): axum::Json<StepRequest>,
) -> Result<axum::Json<Order>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let mut o = load(c, &who, &id)?;
        o.enter_step(&who.account.id, r.step).map_err(conflict)?;
        save(c, &o)?;
        Ok(axum::Json(o))
    })
    .await
}

/// `POST /orders/{id}/steps/leave`: the caller leaves its step.
pub(crate) async fn leave_step(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let mut o = load(c, &who, &id)?;
        o.steps.remove(&who.account.id);
        save(c, &o)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /orders/{id}/work`: work on the order (BLD-035, BLD-036), by whoever has it open;
/// the order after it and the item to open next.
pub(crate) async fn work(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(action): axum::Json<seized_core::prod_work::WorkAction>,
) -> Result<axum::Json<seized_core::prod_work::WorkAnswer>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let mut o = load(c, &who, &id)?;
        if o.in_use_by.as_deref() != Some(who.account.id.as_str()) {
            return Err(conflict("Open the order to work on it"));
        }
        o.edited = now();
        let settings = crate::production::settings_of(c, &who.organization)?;
        let by = seized_core::prod_work::Worker {
            account: &who.account.id,
            name: &who.account.name,
            at: o.edited,
            workflow: &settings.workflow,
        };
        let next = seized_core::prod_work::apply(&mut o, by, &action).map_err(conflict)?;
        // BLD-049: who changed what when, for the processing time and the counts.
        if let Some((step, items)) = action.changes() {
            o.activity.push(seized_core::prod_check::Activity {
                account: who.account.id.clone(),
                at: o.edited,
                step,
                items,
            });
        }
        save(c, &o)?;
        Ok(axum::Json(seized_core::prod_work::WorkAnswer {
            order: o,
            next,
        }))
    })
    .await
}

/// `POST /orders/{id}/instructions`: instructions from the template's rows, added (BLD-032).
pub(crate) async fn import_instructions(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(r): axum::Json<seized_core::prod_notes::ImportInstructions>,
) -> Result<axum::Json<Order>, ApiError> {
    with(s, h, move |c, who| {
        may_manage(&who)?;
        let mut o = load(c, &who, &id)?;
        let new = seized_core::prod_notes::instructions_from_rows(&r.rows).map_err(bad)?;
        o.instructions.extend(new);
        save(c, &o)?;
        Ok(axum::Json(o))
    })
    .await
}

/// `POST /orders/{id}/instructions/delete`: instructions `indexes` removed (BLD-032).
pub(crate) async fn delete_instructions(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(indexes): axum::Json<Vec<usize>>,
) -> Result<axum::Json<Order>, ApiError> {
    with(s, h, move |c, who| {
        may_manage(&who)?;
        let mut o = load(c, &who, &id)?;
        let mut k = 0;
        o.instructions.retain(|_| {
            let keep = !indexes.contains(&k);
            k += 1;
            keep
        });
        save(c, &o)?;
        Ok(axum::Json(o))
    })
    .await
}

/// `POST /orders/{id}/tags`: a tag on items or off them (BLD-034), by whoever has the order
/// open, with the organization's tags switched on.
pub(crate) async fn tags(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(r): axum::Json<seized_core::prod_notes::TagRequest>,
) -> Result<axum::Json<Order>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let mut o = load(c, &who, &id)?;
        if o.in_use_by.as_deref() != Some(who.account.id.as_str()) {
            return Err(conflict("Open the order to work on it"));
        }
        let settings = crate::production::settings_of(c, &who.organization)?;
        if !settings.tags_enabled {
            return Err(conflict("Tags are switched off"));
        }
        seized_core::prod_notes::tag_items(&mut o, &settings.tags, &r.items, &r.tag, r.on)
            .map_err(bad)?;
        save(c, &o)?;
        Ok(axum::Json(o))
    })
    .await
}

/// Mails with comments one organization sends a day.
const MAILS: i64 = 500;

/// `POST /orders/{id}/comments/mail`: comments `indexes` mailed with their files (BLD-033),
/// through the mail server of the settings, so that the sender learns at once when it does not
/// take the mail.
pub(crate) async fn mail_comments(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(r): axum::Json<seized_core::prod_notes::MailComments>,
) -> Result<StatusCode, ApiError> {
    let (server, mail) = with(s, h, move |c, who| {
        may_work(&who)?;
        // To any address: for organizations the operator knows, and not without end.
        crate::accounts::organizations::must_company(c, &who.organization, "mails from orders")?;
        crate::accounts::limit(
            c,
            &format!("order-mails:{}", who.organization),
            MAILS,
            crate::accounts::DAY,
        )?;
        let o = load(c, &who, &id)?;
        let settings = crate::production::settings_of(c, &who.organization)?;
        if settings.mail.address.trim().is_empty() {
            return Err(conflict("No mail server is configured"));
        }
        let to = seized_core::mail::recipients(&r.to);
        let mail = seized_core::prod_notes::comment_mail(&o, &r.indexes, &settings.mail.from, &to)
            .map_err(bad)?;
        Ok((settings.mail, mail))
    })
    .await?;
    // Beside the database: a slow mail server must not hold up the workshop.
    tokio::task::spawn_blocking(move || crate::mailer::send(&server, &mail))
        .await
        .map_err(internal)?
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e))?;
    Ok(StatusCode::NO_CONTENT)
}

/// The time range of the monitoring, seconds since 1970; the last week by default.
#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct Range {
    from: Option<i64>,
    to: Option<i64>,
}

/// `GET /monitoring`: the administrator's monitoring (BLD-049).
pub(crate) async fn monitoring(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::extract::Query(r): axum::extract::Query<Range>,
) -> Result<axum::Json<seized_core::prod_check::Monitoring>, ApiError> {
    with(s, h, move |c, who| {
        may_manage(&who)?;
        let mut st = c
            .prepare("SELECT body FROM orders WHERE organization = ?1")
            .map_err(internal)?;
        let bodies = st
            .query_map(params![who.organization], |r| r.get::<_, String>(0))
            .map_err(internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(internal)?;
        let orders = bodies
            .iter()
            .map(|b| serde_json::from_str::<Order>(b).map_err(internal))
            .collect::<Result<Vec<_>, _>>()?;
        let t = now();
        let to = r.to.unwrap_or(t);
        let from = r.from.unwrap_or(to - 7 * 24 * 3600);
        Ok(axum::Json(seized_core::prod_check::monitoring(
            &orders,
            t,
            from,
            to,
            &who.account.id,
        )))
    })
    .await
}

/// `GET /orders/{id}/report`: the order's status report as CSV (BLD-049).
pub(crate) async fn report(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<String>, ApiError> {
    with(s, h, move |c, who| {
        may_manage(&who)?;
        let o = load(c, &who, &id)?;
        Ok(axum::Json(seized_core::prod_check::status_csv(&o)))
    })
    .await
}

/// `POST /orders/{id}/holders`: the wire-fabrication machine's CSV read into the order
/// (BLD-048); the holders assigned and the wires the order lacks.
pub(crate) async fn holders(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(r): axum::Json<seized_core::prod_devices::MachineFile>,
) -> Result<axum::Json<seized_core::prod_devices::HolderResult>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let mut o = load(c, &who, &id)?;
        if o.in_use_by.as_deref() != Some(who.account.id.as_str()) {
            return Err(conflict("Open the order to work on it"));
        }
        let result = seized_core::prod_devices::read_machine_csv(&mut o, &r.csv).map_err(bad)?;
        save(c, &o)?;
        Ok(axum::Json(result))
    })
    .await
}
