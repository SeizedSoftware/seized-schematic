//! Why an object is what it is (MCP-007): a connection by its course and the definition
//! points on it, a designation by the numbering that gives it, a property by what computes
//! it. Devices' tags and configurator values are explained in [`crate::mcp_check`].

use seized_core::connection::{self, ConnectionRef};
use seized_core::connection_data as cd;
use seized_core::derived::{self, Context};
use seized_core::identifier::Block;
use seized_core::numbering::{self, Online};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;
use serde_json::{Value as J, json};

use crate::mcp_read::typed;
use crate::state::AppState;

fn id(id: ObjectId) -> String {
    id.0.to_string()
}

fn ids(v: &[ObjectId]) -> Vec<String> {
    v.iter().map(|x| id(*x)).collect()
}

/// Which of `points` gives `key` the value `v`.
fn giver(doc: &Document, points: &[ObjectId], key: &str, v: &Value) -> Option<ObjectId> {
    points
        .iter()
        .copied()
        .find(|p| doc.get(*p).and_then(|o| o.get(key)) == Some(v))
}

impl AppState {
    /// Why connection `c` is there and has its data: the course it was found along, the
    /// definition points on it and which of them gives each value.
    pub(crate) fn explain_connection(&self, c: &Object) -> Result<J, String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let r = ConnectionRef::of(c).ok_or("It is no connection")?;
        let syntax = self.completion().syntax;
        let end = |e: Option<connection::End>| {
            let e = e?;
            let f = doc.get(e.function)?;
            Some(json!({
                "id": id(e.function),
                "device_tag": seized_core::function::Function(f).device_tag(&syntax),
                "point": e.point,
            }))
        };
        let mut out = json!({
            "source": end(r.source()),
            "target": end(r.target()),
            "pages": ids(&r.pages()),
        });
        let options = connection::Options::from_settings(&self.settings);
        let points = connection::stored_definition_points(c);
        let mut potentials = Vec::new();
        out["why"] = json!(match connection::course_of(doc, r, &options) {
            Some(w) => {
                out["course_mm"] = json!(
                    w.lines
                        .iter()
                        .map(|(a, b)| [a.x, a.y, b.x, b.y])
                        .collect::<Vec<_>>()
                );
                out["net_definition_point"] = json!(w.net.map(id));
                potentials = w.potential_points;
                if w.net.is_some() {
                    "The net definition point on its net gives the order its ends are wired in"
                } else {
                    "The connection points at its ends face each other, or are joined by connection symbols, along this course"
                }
            }
            None => "It has no course on a page: it was entered or imported, not drawn",
        });
        out["definition_points"] = json!(ids(&points));
        out["potential_definition_points"] = json!(ids(&potentials));
        let values: Vec<J> = cd::definition_point_keys()
            .filter_map(|key| Some((key, c.get(key).filter(|v| !cd::is_empty(v))?)))
            .map(|(key, v)| {
                let (from, by) = if let Some(p) = giver(doc, &points, key, v) {
                    ("definition_point", Some(p))
                } else if let Some(p) = giver(doc, &potentials, key, v) {
                    ("potential_definition_point", Some(p))
                } else {
                    ("connection_or_project_default", None)
                };
                json!({"key": key, "value": typed(v), "from": from, "id": by.map(id)})
            })
            .collect();
        out["values"] = json!(values);
        out["rule"] = json!(
            "A connection takes each value from the first definition point on its course that has it, highest first, then furthest left; then from its potential; then from the project's defaults"
        );
        out["numbering"] = self.explain_connection_number(doc, c, &points);
        Ok(out)
    }

    fn explain_connection_number(&self, doc: &Document, c: &Object, points: &[ObjectId]) -> J {
        use seized_core::connection_numbering as cn;
        let (name, scheme) = cn::scheme(&self.settings, None);
        let manual = points
            .iter()
            .filter_map(|p| doc.get(*p))
            .any(|p| p.get(cn::MANUAL_KEY) == Some(&Value::Bool(true)));
        json!({
            "designation": c.text(cd::DESIGNATION_KEY),
            "scheme": name,
            "formats": scheme.groups.iter().map(cn::FormatGroup::preview).collect::<Vec<_>>(),
            "set_by_hand": manual,
            "explanation": "The designation is on a definition point: numbering with the scheme writes it there, or a user does; one flagged as set by hand can be left out of numbering",
        })
    }

    /// How device `o`'s identifier is numbered: its group's format and what it makes of the
    /// identifier.
    pub(crate) fn explain_device_number(&self, o: &Object) -> J {
        let online = Online::from_settings(&self.settings);
        let definition = o.text(seized_core::connection::DEFINITION_KEY);
        let category = seized_core::function_definitions::library()
            .get(definition)
            .map_or(
                seized_core::device_structure::DeviceCategory::General,
                seized_core::device_structure::DeviceCategory::of,
            );
        let key = numbering::group_of(category);
        let group = online.group(key);
        let identifier = o.text(Block::Device.key());
        let parts = numbering::Parts {
            identifier: online.identifier(definition, "K"),
            page: "1",
            column: "1",
            row: "A",
        };
        let split = group.format.split(identifier.trim_start_matches('?'));
        json!({
            "identifier": identifier,
            "device_group": key,
            "numbered": group.enabled,
            "example": group.format.compose(&parts, 1),
            "before_the_counter": split.map(|(head, _)| head),
            "counter": split.map(|(_, n)| n),
            "explanation": "A new device takes its function's identifier letters and the next free counter of its group's format, counted among the devices of the same structure",
        })
    }

    /// Where value `index` of property `key` of object `object` comes from: stored, made by
    /// a block format from the properties it reads, or computed by the program.
    pub(crate) fn explain_property(
        &self,
        object: ObjectId,
        key: &str,
        index: u16,
    ) -> Result<J, String> {
        use seized_core::block_format as bf;
        let def = self.property_def(&[object], key)?;
        let doc = &self.session().ok_or("No project is open")?.doc;
        let o = doc
            .get(object)
            .ok_or_else(|| format!("There is no object {}", object.0))?;
        let ctx = Context::new(doc, &self.settings, self.display_format());
        let value = derived::value(&ctx, o, key, index);
        let mut out = json!({
            "id": id(object),
            "class": o.class,
            "key": key,
            "name": def.name,
            "index": index,
            "value": value.as_ref().map(typed),
            "meaning": def.description,
        });
        let format = if key == bf::VALUE_KEY {
            bf::format_text(&ctx, o, index).map(|t| {
                let own = o.props.get(bf::FORMAT_KEY, index).is_some();
                (bf::BlockFormat::from_text(t), own)
            })
        } else {
            seized_core::user_properties::block_format(doc, o, key).map(|f| (Ok(f), false))
        };
        if let Some((format, own)) = format {
            let format = format.map_err(|e| format!("Its format does not read: {e}"))?;
            out["how"] = json!("block_format");
            out["format_of"] = json!(if own { "object" } else { "project" });
            out["formula"] = json!(format.to_text());
            out["reads"] = json!(
                format
                    .sources(&ctx, o)
                    .into_iter()
                    .map(|s| json!({
                        "path": s.path, "objects": ids(&s.objects), "key": s.key,
                        "index": s.slot, "text": s.text, "hidden": s.hidden,
                    }))
                    .collect::<Vec<_>>()
            );
        } else if derived::is_builtin_derived(&o.class, key)
            || o.props.get(key, index) != value.as_ref()
        {
            out["how"] = json!("computed");
            out["explanation"] = json!(
                "The program computes it from the project whenever it is read; it is not stored and cannot be set"
            );
        } else if value.is_none() {
            out["how"] = json!("empty");
        } else {
            out["how"] = json!("stored");
        }
        Ok(out)
    }
}
