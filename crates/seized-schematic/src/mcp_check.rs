//! Checks and explanation for agents (MCP-007, ADR-0204): the project checks run over all
//! of the project, some pages or what changed since a checkpoint, answered as structured
//! messages with their fix and nothing stored; a device explained (its tag's blocks, its
//! cross-references, its connections); a configurator value explained by its formula and the
//! parameters it read.

use std::collections::BTreeSet;

use seized_core::check;
use seized_core::command::Change;
use seized_core::object::ObjectId;
use serde_json::{Value as J, json};

use crate::state::AppState;

/// A message from a check run, as agents read it.
fn message_json(s: &AppState, m: &check::Message) -> J {
    let rule = check::rule(m.number);
    let id = |id: ObjectId| id.0.to_string();
    json!({
        "number": m.number,
        "category": format!("{:?}", m.category).to_lowercase(),
        "text": rule.map(|r| check::render(r.text(), &m.args)),
        "advice": rule.map(|r| r.help()),
        "fixes": crate::mcp_fix::fixes(s, m),
        "object": m.object.map(id),
        "device_tag": m.dt,
        "page": m.page.map(id),
        "related": m.related.iter().map(|r| id(*r)).collect::<Vec<_>>(),
        "at_mm": m.at.map(|(x, y)| [x, y]),
    })
}

pub fn checks_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "scope": {"type": "string", "enum": ["all", "pages", "since_checkpoint"],
                "description": "What to check: the whole project (default), `pages`, or the pages changed since `checkpoint`"},
            "pages": {"type": "array", "items": {"type": "string"}},
            "checkpoint": {"type": "string"},
            "numbers": {"type": "array", "items": {"type": "integer"},
                "description": "Only these message numbers (among those the project's check scheme runs)"}
        }
    })
}

impl AppState {
    /// The pages the objects changed since checkpoint `name` lie on, then or now.
    fn pages_since(&self, client: &str, name: &str) -> Result<Vec<ObjectId>, String> {
        let cp = self.checkpoint(client, name)?;
        let s = self.session().ok_or("No project is open")?;
        let st = s
            .states_since(cp.seq)
            .ok_or_else(|| format!("Checkpoint {name} is no longer in the undo history"))?;
        let mut pages = BTreeSet::new();
        for o in st.now.iter().chain(&st.then).flatten() {
            let page = if o.class == seized_core::props::class::PAGE {
                Some(o.id)
            } else {
                seized_core::find::page_of(&s.doc, o).or(o.parent.filter(|p| {
                    s.doc
                        .get(*p)
                        .is_some_and(|x| x.class == seized_core::props::class::PAGE)
                }))
            };
            pages.extend(page.filter(|p| s.doc.get(*p).is_some()));
        }
        Ok(pages.into_iter().collect())
    }

    /// Runs the project checks of the project's scheme (MCP-007) over `args`' scope and
    /// answers their messages; nothing is stored, so the user's message list stays theirs.
    pub fn agent_checks(&self, client: &str, args: &J) -> Result<J, String> {
        let scheme = self.check_scheme();
        let values = self
            .check_schemes
            .get(&scheme)
            .ok_or_else(|| format!("There is no check scheme {scheme}"))?
            .values
            .clone();
        let ids = |v: &J| -> Result<Vec<ObjectId>, String> {
            v.as_array()
                .ok_or("Give the pages as a list")?
                .iter()
                .map(|x| crate::mcp_edit::page_id(self, x))
                .collect()
        };
        let pages = match args.get("scope").and_then(J::as_str).unwrap_or("all") {
            "pages" => Some(ids(&args["pages"])?),
            "since_checkpoint" => Some(self.pages_since(
                client,
                args["checkpoint"].as_str().ok_or("Name the checkpoint")?,
            )?),
            _ => None,
        };
        let numbers: Option<BTreeSet<u32>> = args.get("numbers").and_then(J::as_array).map(|a| {
            a.iter()
                .filter_map(J::as_u64)
                .filter_map(|n| u32::try_from(n).ok())
                .collect()
        });
        let rules: Vec<&'static dyn check::Rule> = check::rules()
            .iter()
            .copied()
            .filter(|r| check::class_of(r.number()).0 != seized_core::part_check::CLASS)
            .filter(|r| numbers.as_ref().is_none_or(|n| n.contains(&r.number())))
            .collect();
        let completion = self.completion();
        let doc = &self.session().ok_or("No project is open")?.doc;
        let scope = pages.clone();
        let ctx = check::CheckContext {
            doc,
            completion: &completion,
            settings: &self.settings,
            pages,
            objects: None,
        };
        let ran = check::run_rules(
            &ctx,
            &check::Run {
                scheme_name: &scheme,
                scheme: &values,
                limit: check::MAX_MESSAGES,
                now: self.env.now(),
                version: env!("CARGO_PKG_VERSION"),
                clock: None,
                contributed: &[],
            },
            &rules,
        )?;
        let messages: Vec<J> = ran
            .changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) if o.class == check::MESSAGE_CLASS => {
                    Some(message_json(self, &check::Message::of(doc, o)))
                }
                _ => None,
            })
            .collect();
        let count = |c: &str| messages.iter().filter(|m| m["category"] == c).count();
        Ok(json!({
            "scheme": scheme,
            "pages": scope.map(|p| p.iter().map(|id| id.0.to_string()).collect::<Vec<_>>()),
            "errors": count("error"),
            "warnings": count("warning"),
            "notes": count("note"),
            "messages": messages,
            "failed_checks": ran.failed,
        }))
    }

    /// Explains object `id` (MCP-007): a device's tag block by block (its own value, or the
    /// one it takes from its page), its cross-reference and what it refers to, and the
    /// connections at its points.
    pub fn explain_object(&self, id: ObjectId) -> Result<J, String> {
        use seized_core::device_tag;
        let s = self.session().ok_or("No project is open")?;
        let doc = &s.doc;
        let o = doc
            .get(id)
            .ok_or_else(|| format!("There is no object {}", id.0))?;
        let mut out = json!({"id": id.0.to_string(), "class": o.class});
        if let Some(component) =
            Some(o.text(crate::config_generate_ui::CONFIG_PAGE_KEY)).filter(|c| !c.is_empty())
        {
            out["generated_by"] = json!({
                "component": component,
                "explanation": "The configurator generated it from this component; explain one of the component's parameters for the formula behind a value",
            });
        }
        if o.class == seized_core::connection::CLASS {
            out["connection"] = self.explain_connection(o)?;
        }
        if o.class != seized_core::function::CLASS {
            return Ok(out);
        }
        out["numbering"] = self.explain_device_number(o);
        let c = self.completion();
        let ctx = seized_core::derived::Context::new(doc, &self.settings, self.display_format());
        let own: Vec<(String, String)> = device_tag::blocks_of(o)
            .into_iter()
            .map(|(b, v)| (format!("{b:?}"), v))
            .collect();
        let page = seized_core::find::page_of(doc, o);
        out["device_tag"] = json!({
            "shown": device_tag::shown(doc, o, &c),
            "full": seized_core::function::Function(o).device_tag(&c.syntax),
            "own_blocks": own.iter().filter(|(_, v)| !v.is_empty()).map(|(b, v)| json!({"block": b, "value": v})).collect::<Vec<_>>(),
            "explanation": "Blocks the function leaves empty are taken from its page's structure; the tag shown leaves out what its page already says.",
        });
        let targets = seized_core::xref::targets(doc, o, &c, &ctx.xref, &ctx.pages);
        out["cross_reference"] = json!({
            "text": seized_core::xref::text(doc, o, &c, &ctx.xref, &ctx.pages),
            "main_function": seized_core::function::Function(o).is_main(),
            "refers_to": targets.iter().map(|t| json!({
                "id": t.id.0.to_string(),
                "device_tag": device_tag::shown(doc, t, &c),
                "location": seized_core::xref::location(doc, t, page, &ctx.pages, &ctx.xref.format),
                "main_function": seized_core::function::Function(t).is_main(),
            })).collect::<Vec<_>>(),
            "explanation": "A main function lists its auxiliary functions by connection point designation; an auxiliary function names its main function; each location is page and column (row where the format shows rows).",
        });
        let connections: Vec<J> = seized_core::connection::connections(doc)
            .filter_map(|cr| {
                let (a, b) = (cr.source()?, cr.target()?);
                let (mine, other) = if a.function == id {
                    (a, b)
                } else if b.function == id {
                    (b, a)
                } else {
                    return None;
                };
                let far = doc.get(other.function)?;
                Some(json!({
                    "id": cr.0.id.0.to_string(),
                    "point": mine.point,
                    "to": {
                        "id": other.function.0.to_string(),
                        "device_tag": device_tag::shown(doc, far, &c),
                        "point": other.point,
                    },
                }))
            })
            .collect();
        out["connections"] = json!(connections);
        Ok(out)
    }

    /// Explains configurator value `parameter` of component `component` (MCP-007): its
    /// value, the formula giving it, the parameters that formula read with their values, and
    /// the whole evaluation as the formula inspector records it.
    pub fn explain_value(&self, component: &str, parameter: &str) -> Result<J, String> {
        use seized_core::{config_analysis as ca, config_component as cc};
        let doc = self.config_doc().ok_or("No configurator model is open")?;
        let instance = ObjectId::parse(component)
            .or_else(|| seized_core::config_action::named(doc, component).map(|o| o.id))
            .ok_or_else(|| format!("There is no component {component}"))?;
        if !cc::has_parameter(doc, instance, parameter) {
            return Err(format!("{component} has no parameter {parameter}"));
        }
        let trace = ca::inspect(doc, instance, parameter, false);
        let datum = |r: &Result<seized_core::config_component::Datum, String>| match r {
            Ok(d) => seized_core::config_job::datum_json(doc, d),
            Err(e) => json!({"error": e}),
        };
        let root = trace.nodes.first().ok_or("Nothing was evaluated")?;
        let formula = root.children.first().map(|k| trace.nodes[*k].expr.clone());
        // The parameters read: the `$Name` nodes below the root, each once.
        let mut seen = BTreeSet::new();
        let read: Vec<J> = trace
            .nodes
            .iter()
            .skip(1)
            .filter(|n| is_parameter(&n.expr) && seen.insert(n.expr.clone()))
            .map(
                |n| json!({"parameter": n.expr.trim_start_matches('$'), "value": datum(&n.result)}),
            )
            .collect();
        Ok(json!({
            "component": component,
            "parameter": parameter,
            "value": datum(&root.result),
            "formula": formula,
            "reads": read,
            "trace": trace.nodes.iter().map(|n| json!({
                "expr": n.expr,
                "evaluated": n.branch == seized_core::config_formula::Branch::Taken,
                "result": datum(&n.result),
                "children": n.children,
            })).collect::<Vec<_>>(),
        }))
    }
}

/// Whether trace expression `expr` is a parameter read, `$Name` or `$Part.Name`.
fn is_parameter(expr: &str) -> bool {
    expr.strip_prefix('$').is_some_and(|n| {
        !n.is_empty()
            && n.chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
    })
}

pub fn explain_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "string", "description": "An object of the project: a device is explained by its tag, numbering, cross-reference and connections, a connection by its course and definition points"},
            "property": {"type": "string", "description": "With `id`: the property whose value is explained, by key"},
            "index": {"type": "integer", "description": "The property's index, where it has several values"},
            "component": {"type": "string", "description": "A configurator component, by id or dotted name (P.M1)"},
            "parameter": {"type": "string", "description": "The component's parameter whose value is explained"}
        }
    })
}

pub fn explain(s: &mut AppState, a: &J) -> Result<J, String> {
    match (
        a["id"].as_str(),
        a["component"].as_str(),
        a["parameter"].as_str(),
    ) {
        (Some(id), _, _) => {
            let id = ObjectId::parse(id).ok_or_else(|| format!("{id} is no object id"))?;
            match a["property"].as_str() {
                Some(key) => {
                    let index = a["index"].as_u64().unwrap_or(0);
                    let index = u16::try_from(index).map_err(|_| "The index is too high")?;
                    s.explain_property(id, key, index)
                }
                None => s.explain_object(id),
            }
        }
        (None, Some(c), Some(p)) => s.explain_value(c, p),
        _ => Err("Give an object `id`, or a `component` and its `parameter`".into()),
    }
}
