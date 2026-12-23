//! Part selection by action (API-035): the part chooser opened by `PartSelection`, whose
//! choice goes on to the action the caller named. An action cannot wait for the user, so the
//! results the caller asks for reach it as that action's parameters.

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Channel, Param};
use seized_core::object::ObjectId;
use seized_core::parts;

use crate::parts_editor::PartsEditor;
use crate::state::AppState;

/// An open part selection.
pub struct PartRequest {
    editor: PartsEditor,
    /// Only one part is taken.
    single: bool,
    /// The action run with the choice, and what it was asked to be given besides.
    action: String,
    context: ActionContext,
}

impl AppState {
    fn part_selection_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use crate::action_params::{failed, given, invalid};
        let action = given(c, "Action").ok_or_else(|| invalid("Action is needed"))?;
        if self.actions.get(action).is_none() {
            return Err(failed(format!("There is no action {action}")));
        }
        self.parts_database().map_err(failed)?;
        let mut context = c.clone();
        for own in ["Action", "SingleSelection"] {
            context.remove(own);
        }
        self.part_request = Some(PartRequest {
            editor: PartsEditor {
                read_only: true,
                choosing: true,
                prop_tree: true,
                ..Default::default()
            },
            single: given(c, "SingleSelection") != Some("0"),
            action: action.to_string(),
            context,
        });
        Ok(())
    }

    /// Hands `chosen` (none: cancelled) to the action `request` names: `Count`, and by index
    /// from 1 `PartNumber`, `Variant` and `PartType`.
    fn answer_part_request(
        &mut self,
        request: PartRequest,
        chosen: &[ObjectId],
    ) -> Result<(), String> {
        let PartRequest {
            single,
            action,
            mut context,
            ..
        } = request;
        let taken = if single {
            &chosen[..chosen.len().min(1)]
        } else {
            chosen
        };
        let doc = &self.parts_database()?.session.doc;
        let found: Vec<_> = taken.iter().filter_map(|id| doc.get(*id)).collect();
        context.set("Count", found.len().to_string());
        for (n, o) in (1..).zip(found) {
            let part = parts::Part(o);
            context.set(&format!("PartNumber{n}"), part.number());
            context.set(&format!("Variant{n}"), part.variant());
            context.set(&format!("PartType{n}"), o.text(parts::GENERIC_GROUP_KEY));
        }
        self.run_action(Some(Channel::Script), &action, &mut context)
            .map_err(|e| format!("{action}: {e}"))
    }
}

/// The open part selection's window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut request) = state.part_request.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Part selection"))
        .id(egui::Id::unique("part_request"))
        .default_size([520.0, 520.0])
        .show(ctx, |ui| {
            let ed = &mut request.editor;
            crate::parts_editor::toolbar(state, ui, &i, ed);
            ui.separator();
            crate::parts_editor::navigation(state, ui, &i, ed);
            ui.separator();
            answer = crate::parts_editor::chooser_ok_cancel(ui, &i, ed);
        });
    let Some(ok) = answer else {
        state.part_request = Some(request);
        return;
    };
    let chosen = if ok {
        state.parts_chosen(&request.editor)
    } else {
        Vec::new()
    };
    if let Err(e) = state.answer_part_request(request, &chosen) {
        state.report_error(e);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const PARAMS: &[Param] = &[
        Param::required(
            "Action",
            "The action run after the choice, with the call's other parameters and Count, PartNumber1, Variant1, PartType1, PartNumber2, …; Count is 0 when the user cancels",
        ),
        Param::optional("SingleSelection", "0: several parts may be chosen", "1")
            .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "PartSelection",
            "Part selection",
            "Let the user choose parts of the parts database and hand them to an action",
        )
        .params(PARAMS)
        .channels(seized_core::action::Channels {
            command_line: false,
            script: true,
            ribbon: false,
        }),
        |s: &mut AppState, c| s.part_selection_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn the_chosen_parts_reach_the_action_named() {
        // API-035 acceptance: part selection with multi-select; both part numbers are read
        // from the context.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let ids: Vec<ObjectId> = ["A.1", "B.2"]
            .into_iter()
            .map(|n| {
                let (id, c) = parts::new_part(&db.session.doc, db.root, n, "").unwrap();
                db.session.commit("p", vec![c]).unwrap();
                id
            })
            .collect();
        let reg = std::rc::Rc::get_mut(&mut s.actions).expect("no action is running");
        reg.register(
            ActionDef::new("Acme.Take", "Take parts", "A test receiver"),
            |s: &mut AppState, c: &mut ActionContext| {
                s.status = ["Count", "PartNumber1", "PartNumber2", "Order"]
                    .map(|k| c.get(k).unwrap_or("-"))
                    .join(" ");
                Ok(())
            },
        );
        let ask = |s: &mut AppState, single: &str| {
            let mut c = ActionContext::from([
                ("Action", "Acme.Take"),
                ("SingleSelection", single),
                ("Order", "7"),
            ]);
            s.run_action(Some(Channel::Script), "PartSelection", &mut c)
                .unwrap();
            s.part_request.take().expect("the chooser is open")
        };
        let request = ask(&mut s, "0");
        s.answer_part_request(request, &ids).unwrap();
        assert_eq!(s.status, "2 A.1 B.2 7");
        let request = ask(&mut s, "1");
        s.answer_part_request(request, &ids).unwrap();
        assert_eq!(s.status, "1 A.1 - 7");
        let request = ask(&mut s, "1");
        s.answer_part_request(request, &[]).unwrap();
        assert_eq!(s.status, "0 - - 7");
        let mut c = ActionContext::from([("Action", "Nobody.Knows")]);
        assert!(
            s.run_action(Some(Channel::Script), "PartSelection", &mut c)
                .is_err()
        );
    }
}
