//! The pages of a generated schematic (ADR-0175; spec ECC-013, ECM-040 to ECM-046, ECA-027,
//! ECA-038, ECA-041): each page component's macro inserted under its page number with its
//! parameters in its placeholders and texts, and each fragment's macro placed with its plug
//! on the socket it names, on the page or on another fragment.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use seized_core::command::{Change, remove_subtree};
use seized_core::config_discipline::{self as cd, Fragment, Page, Placed, Plan};
use seized_core::config_macro::Naming;
use seized_core::config_model as cm;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::page_copy::{self, CopyRow};
use seized_core::props::class;
use seized_core::value::Value;
use seized_core::{groups, macro_box, placeholder};
use seized_geom::{Point, Rect, Shape, pt};

use crate::config_generate_ui::CONFIG_PAGE_KEY;
use crate::state::AppState;

/// What a generation works from: the plan, the model it was made of, and what the model
/// variables and the preferences ask for.
pub(crate) struct Generation {
    pub plan: Plan,
    pub cdoc: Document,
    pub names: cd::Names,
    pub naming: Naming,
    /// ECA-027: a fault is reported and its page or fragment left out.
    pub continue_on_error: bool,
    pub keep_anchors: bool,
    pub keep_window_boxes: bool,
    pub keep_symbol_boxes: bool,
    pub group_macros: bool,
    pub delete_placeholders: bool,
    pub messages: Vec<String>,
}

impl Generation {
    /// `message` reported, or the end of the generation when faults are not skipped.
    fn fault(&mut self, message: String) -> Result<(), String> {
        if !self.continue_on_error {
            return Err(message);
        }
        self.messages.push(message);
        Ok(())
    }

    fn value<'p>(&self, p: &'p Placed, name: &str) -> Option<&'p str> {
        p.values
            .iter()
            .find(|(n, _)| !name.is_empty() && n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// A fragment's macro as it is placed: its plug, which goes on the socket, and its extent,
/// both relative to the macro's handle.
struct Handle {
    at: Point,
    extent: Rect,
}

impl AppState {
    /// The pages of `g` (those of page components `only`, when given) generated into the open
    /// project; the new pages, marked with their component.
    pub(crate) fn generate_pages(
        &mut self,
        g: &mut Generation,
        only: Option<&[ObjectId]>,
    ) -> Result<Vec<ObjectId>, String> {
        // The boxes of a macro come in only when they are to stay; the project's own setting
        // is for macros the user inserts.
        let boxes = self.settings.bool(macro_box::INSERT_BOXES_SETTING);
        let keep = g.keep_window_boxes || g.keep_symbol_boxes;
        self.settings
            .set(macro_box::INSERT_BOXES_SETTING, Value::Bool(keep))
            .map_err(|e| e.to_string())?;
        let done = self.generate_each_page(g, only);
        self.settings
            .set(macro_box::INSERT_BOXES_SETTING, Value::Bool(boxes))
            .map_err(|e| e.to_string())?;
        let pages = done?;
        self.finish_pages(g, &pages)?;
        Ok(pages)
    }

    fn generate_each_page(
        &mut self,
        g: &mut Generation,
        only: Option<&[ObjectId]>,
    ) -> Result<Vec<ObjectId>, String> {
        let mut generated: Vec<ObjectId> = Vec::new();
        // ECM-040: the number the next page of a chapter gets.
        let mut next = g.plan.chapters.clone();
        let wanted = |p: &Page| only.is_none_or(|o| o.contains(&p.placed.component));
        self.progress
            .expect(g.plan.pages.iter().filter(|p| wanted(p)).count());
        for page in g.plan.pages.clone() {
            let chapter = page.chapter.filter(|c| next.contains_key(c));
            let number = page
                .number
                .clone()
                .or_else(|| chapter.map(|c| next[&c].clone()));
            let numbered = page.number.is_none().then_some(chapter).flatten();
            let skipped = !wanted(&page);
            let following = if skipped {
                // Its pages still take their numbers of the chapter.
                match (numbered, &number) {
                    (Some(_), Some(from)) => self
                        .macro_page_count(&page.placed)
                        .map(|n| Some(page_number_after(from, n))),
                    _ => Ok(None),
                }
            } else {
                self.generate_page(g, &page, number.as_deref(), &generated)
                    .map(|new| {
                        generated.extend(&new);
                        // After the name the last page got, which a taken number changed.
                        let doc = self.project_doc().ok()?;
                        let last = seized_core::page::PageRef(doc.get(*new.last()?)?);
                        Some(page_number_after(last.name(), 1))
                    })
            };
            match following {
                Ok(following) => {
                    if let (Some(c), Some(n)) = (numbered, following) {
                        next.insert(c, n);
                    }
                }
                Err(e) => g.fault(e)?,
            }
            if !skipped {
                self.progress
                    .step(&cm::absolute_name(&g.cdoc, page.placed.component))?;
            }
        }
        Ok(generated)
    }

    /// How many pages component `p`'s macro makes.
    fn macro_page_count(&self, p: &Placed) -> Result<usize, String> {
        let file = self.resource_file(p.component, &p.resource)?;
        if macro_kind(&file) != Some(seized_core::macros::Kind::Page) {
            return Ok(1);
        }
        Ok(self.page_macro_paste(&file, None)?.rows.len())
    }

    /// Page component `page` generated: its pages, with its values and its fragments.
    fn generate_page(
        &mut self,
        g: &mut Generation,
        page: &Page,
        number: Option<&str>,
        generated: &[ObjectId],
    ) -> Result<Vec<ObjectId>, String> {
        // ECM-010: an internal resource is read from the resource cache.
        let file = self.resource_file(page.placed.component, &page.placed.resource)?;
        let blocks = cd::blocks(
            &g.cdoc,
            &g.plan.structure,
            page.placed.component,
            &g.names,
            "",
        );
        let label = cm::absolute_name(&g.cdoc, page.placed.component);
        self.check_blocks(g, &label, &blocks)?;
        let new = if macro_kind(&file) == Some(seized_core::macros::Kind::Page) {
            self.paste_page_macro(g, &file, &label, &blocks, number, generated)?
        } else {
            vec![self.page_of_window_macro(g, page, &file, &label, &blocks, number, generated)?]
        };
        // ECM-048: generated pages are marked with their component, so later runs find and
        // replace only them.
        let marks: Vec<Change> = new
            .iter()
            .map(|p| Change::set(*p, CONFIG_PAGE_KEY, Value::Text(label.clone())))
            .collect();
        self.commit_generated(marks)?;
        let objects = self.objects_on(&new);
        self.finish_macro(g, &page.placed, &objects)?;
        // ECA-039: the page component's identifier blocks on its pages.
        self.set_blocks(&new, &blocks)?;
        // ECM-041: and the page properties its parameters name.
        let (props, more) =
            cd::properties(&g.cdoc, &g.plan.structure, page.placed.component, &g.names);
        g.messages.extend(more);
        for p in &new {
            let messages = self.set_generated_properties(*p, &props)?;
            g.messages.extend(messages);
        }
        for (on, at, fragments) in self.sockets_among(g, &page.sockets, &objects, &file)? {
            self.place_fragments(g, on, at, &fragments)?;
        }
        Ok(new)
    }

    /// The pages of page macro `file` inserted under `number` or the next free names.
    fn paste_page_macro(
        &mut self,
        g: &mut Generation,
        file: &Path,
        label: &str,
        blocks: &[(seized_core::identifier::Block, String)],
        number: Option<&str>,
        generated: &[ObjectId],
    ) -> Result<Vec<ObjectId>, String> {
        let before: HashSet<ObjectId> = self.page_order().into_iter().collect();
        let mut d = self.page_macro_paste(file, None)?;
        for r in &mut d.rows {
            for (b, v) in &mut r.structure {
                if let Some((_, own)) = blocks.iter().find(|(x, _)| x == b) {
                    v.clone_from(own);
                }
            }
        }
        d.overwrite = self.name_rows(g, &mut d.rows, label, number, generated)?;
        self.unattended(|s| s.paste_pages(&d))?;
        Ok(self
            .page_order()
            .into_iter()
            .filter(|p| !before.contains(p))
            .collect())
    }

    /// A page holding window or symbol macro `file` where it was drawn (ECM-040).
    #[allow(clippy::too_many_arguments)]
    fn page_of_window_macro(
        &mut self,
        g: &mut Generation,
        page: &Page,
        file: &Path,
        label: &str,
        blocks: &[(seized_core::identifier::Block, String)],
        number: Option<&str>,
        generated: &[ObjectId],
    ) -> Result<ObjectId, String> {
        let letter = chosen_variant(g, &page.placed, file)?;
        let loaded = seized_store::macro_file::load(file, letter)?;
        let page_type = loaded
            .page
            .as_ref()
            .map_or(seized_core::PageType::SchematicMultiLine, |p| {
                seized_core::page::PageRef(p).page_type()
            });
        let mut structure = self.structure_of(None);
        for (b, v) in &mut structure {
            if let Some((_, own)) = blocks.iter().find(|(x, _)| x == b) {
                v.clone_from(own);
            }
        }
        let mut rows = [CopyRow {
            source_structure: Vec::new(),
            source_name: String::new(),
            source_description: String::new(),
            structure,
            name: String::new(),
            description: String::new(),
        }];
        if self.name_rows(g, &mut rows, label, number, generated)? {
            let doc = self.project_doc()?;
            let old = page_copy::existing_pages(doc, &rows, &self.page_structure);
            self.delete_pages(&old)?;
        }
        let [row] = &rows;
        let new = self.create_page_in(&row.name, page_type, "", &row.structure)?;
        let at = loaded.variant.origin.unwrap_or(pt(0.0, 0.0));
        self.unattended(|s| s.place_macro(file, letter, new, at))?;
        Ok(new)
    }

    /// Names the pages to insert (ECM-042, ECU-061): from `number`, replacing an earlier
    /// generation's pages of that number (true then), else from the next free name on. A
    /// number a page of this generation or one drawn by hand has is reported and not used.
    fn name_rows(
        &self,
        g: &mut Generation,
        rows: &mut [CopyRow],
        label: &str,
        number: Option<&str>,
        generated: &[ObjectId],
    ) -> Result<bool, String> {
        if let Some(n) = number {
            page_copy::number_rows(rows, n, 1);
            let doc = self.project_doc()?;
            let taken = page_copy::existing_pages(doc, rows, &self.page_structure);
            let replaceable = |p: &ObjectId| {
                !generated.contains(p)
                    && doc
                        .get(*p)
                        .is_some_and(|o| !o.text(CONFIG_PAGE_KEY).is_empty())
            };
            if taken.iter().all(replaceable) {
                return Ok(!taken.is_empty());
            }
            g.fault(format!(
                "{label}: the page number {n} is taken; the next free one is used"
            ))?;
        }
        // Every page generated gets the next free name, so two pages from one page macro
        // (ECT-025) are two pages, not one replacing the other.
        if let Some(first) = rows.first() {
            let start = self.suggest_page_name(&first.structure);
            page_copy::number_rows(rows, &start, 1);
        }
        Ok(false)
    }

    /// The identifiers `blocks` checked by the project's rules (ECM-042: the template's hold
    /// for generated pages too).
    fn check_blocks(
        &self,
        g: &mut Generation,
        label: &str,
        blocks: &[(seized_core::identifier::Block, String)],
    ) -> Result<(), String> {
        let syntax = &self.page_structure.syntax;
        for (b, v) in blocks
            .iter()
            .filter(|(b, _)| *b != seized_core::identifier::Block::Device)
        {
            if let Err(e) = syntax.levels(*b, v) {
                return Err(format!("{label}: {e}"));
            }
        }
        for v in seized_core::device_tag::SyntaxCheck::from_settings(&self.settings)
            .check_identifiers(blocks, syntax)
        {
            g.fault(format!(
                "{label}: {} {}: {}",
                v.block.label(),
                v.identifier,
                v.messages.join(", ")
            ))?;
        }
        Ok(())
    }

    /// Where each of `sockets` that takes fragments lies among the texts `objects` of macro
    /// `file`: its page, its point and its fragments. They are looked up before anything is
    /// placed, since a fragment may bring sockets of the same name.
    fn sockets_among(
        &self,
        g: &mut Generation,
        sockets: &[cd::Socket],
        objects: &[ObjectId],
        file: &Path,
    ) -> Result<Vec<(ObjectId, Point, Vec<Fragment>)>, String> {
        let mut out = Vec::new();
        for socket in sockets.iter().filter(|s| !s.fragments.is_empty()) {
            let token = cd::socket_token(&socket.name);
            let found: Vec<(ObjectId, Point)> = {
                let doc = self.project_doc()?;
                objects
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .filter(|o| reads(o, &token))
                    .filter_map(|o| Some((o.parent?, point_of(o)?)))
                    .collect()
            };
            match found.as_slice() {
                [] => g.fault(format!("{}: no free text {token}", file.display()))?,
                [(on, at), more @ ..] => {
                    // ECM-044: a socket name is unique within its component.
                    if !more.is_empty() {
                        g.fault(format!("{}: {token} is there twice", file.display()))?;
                    }
                    out.push((*on, *at, socket.fragments.clone()));
                }
            }
        }
        Ok(out)
    }

    /// `fragments` side by side on `page`, the first one's plug at `at` (ECM-044); how far
    /// they reach to the right of `at`.
    fn place_fragments(
        &mut self,
        g: &mut Generation,
        page: ObjectId,
        at: Point,
        fragments: &[Fragment],
    ) -> Result<f64, String> {
        let mut shift = 0.0;
        for f in fragments {
            match self.place_fragment(g, page, pt(at.x + shift, at.y), f) {
                Ok(width) => shift += width,
                Err(e) => g.fault(e)?,
            }
        }
        Ok(shift)
    }

    /// Fragment `f` with its plug at `at` on `page`, then the fragments on its own sockets
    /// (ECC-013); its width with them.
    fn place_fragment(
        &mut self,
        g: &mut Generation,
        page: ObjectId,
        at: Point,
        f: &Fragment,
    ) -> Result<f64, String> {
        let file = self.resource_file(f.placed.component, &f.placed.resource)?;
        let letter = chosen_variant(g, &f.placed, &file)?;
        let h = handle(&file, letter, &f.plug)?;
        let before: HashSet<ObjectId> = self.objects_on(&[page]).into_iter().collect();
        let offset = pt(at.x - h.at.x, at.y - h.at.y);
        self.unattended(|s| s.place_macro(&file, letter, page, offset))?;
        let new: Vec<ObjectId> = self
            .objects_on(&[page])
            .into_iter()
            .filter(|o| !before.contains(o))
            .collect();
        // ECA-039: the fragment's identifier blocks and device identifier on the functions
        // it placed.
        self.set_fragment_blocks(g, f.placed.component, &new)?;
        self.finish_macro(g, &f.placed, &new)?;
        if g.group_macros {
            let doc = self.project_doc()?;
            let units: Vec<ObjectId> = new
                .iter()
                .filter_map(|id| doc.get(*id))
                .filter(|o| o.parent == Some(page) && groups::group_of(o).is_none())
                .filter(|o| !is_anchor(o))
                .map(|o| o.id)
                .collect();
            let (_, cs) = groups::group(page, &units, None);
            self.commit_generated(cs)?;
        }
        let left = at.x - h.at.x + h.extent.min.x;
        let mut right = left + (h.extent.max.x - h.extent.min.x);
        for (on, socket, fragments) in self.sockets_among(g, &f.sockets, &new, &file)? {
            right = right.max(socket.x + self.place_fragments(g, on, socket, &fragments)?);
        }
        Ok(right - left)
    }

    /// The values of component `p` in its macro's objects `objects`: placeholders and texts
    /// filled, hidden values hidden, macro boxes gone unless they are to stay, and the
    /// placeholders marked with the component (ECM-046: the way back to it).
    fn finish_macro(
        &mut self,
        g: &Generation,
        p: &Placed,
        objects: &[ObjectId],
    ) -> Result<(), String> {
        let values: HashMap<String, String> = p.values.iter().cloned().collect();
        let hidden = self.hidden_targets(objects);
        let label = cm::absolute_name(&g.cdoc, p.component);
        let file = self.resource_file(p.component, &p.resource)?;
        let keep_boxes = match macro_kind(&file) {
            Some(seized_core::macros::Kind::Symbol) => g.keep_symbol_boxes,
            _ => g.keep_window_boxes,
        };
        let changes = {
            let doc = self.project_doc()?;
            let mut cs = Vec::new();
            for o in objects.iter().filter_map(|id| doc.get(*id)) {
                if placeholder::is(o) {
                    cs.push(Change::set(
                        o.id,
                        CONFIG_PAGE_KEY,
                        Value::Text(label.clone()),
                    ));
                } else if macro_box::is(o) && !keep_boxes {
                    cs.extend(remove_subtree(doc, o.id));
                }
            }
            cs
        };
        self.commit_generated(changes)?;
        self.fill_placeholders(objects, &values, "Generate")
            .map_err(|e| format!("{label}: {e}"))?;
        self.hide(&hidden)?;
        self.fill_texts(objects, &values)
    }

    /// ECM-043: every placeholder `#<Name>` of the macros to be placed finds the value set
    /// its component's parameter names; a missing one ends the generation before it begins.
    pub(crate) fn check_value_sets(
        &self,
        g: &Generation,
        only: Option<&[ObjectId]>,
    ) -> Result<(), String> {
        for page in &g.plan.pages {
            if only.is_some_and(|o| !o.contains(&page.placed.component)) {
                continue;
            }
            let all = std::iter::once(&page.placed)
                .chain(page.fragments().into_iter().map(|f| &f.placed));
            for p in all {
                // A macro that cannot be read is a fault of its own page.
                let Ok(doc) = self
                    .resource_file(p.component, &p.resource)
                    .and_then(|f| seized_store::macro_file::read(&f))
                else {
                    continue;
                };
                for o in doc.of_class(placeholder::CLASS) {
                    let Some(name) = seized_core::config_macro::value_set_parameter(o) else {
                        continue;
                    };
                    let label = cm::absolute_name(&g.cdoc, p.component);
                    let value = g
                        .value(p, name)
                        .ok_or_else(|| format!("{label}: there is no parameter {name}"))?;
                    if placeholder::Data::of(o).set(value).is_none() {
                        return Err(format!("{label}.{name}: there is no value set '{value}'"));
                    }
                }
            }
        }
        Ok(())
    }

    /// What generated pages lose at the end: the socket and plug texts and the placeholder
    /// objects, unless the preferences keep them (ECA-027).
    fn finish_pages(&mut self, g: &Generation, pages: &[ObjectId]) -> Result<(), String> {
        let objects = self.objects_on(pages);
        let changes = {
            let doc = self.project_doc()?;
            objects
                .iter()
                .filter_map(|id| doc.get(*id))
                .filter(|o| {
                    (!g.keep_anchors && is_anchor(o))
                        || (g.delete_placeholders && placeholder::is(o))
                })
                .flat_map(|o| remove_subtree(doc, o.id))
                .collect()
        };
        self.commit_generated(changes)
    }

    /// Changes `cs` as a step of the generation, if there are any.
    pub(crate) fn commit_generated(&mut self, cs: Vec<Change>) -> Result<(), String> {
        if cs.is_empty() {
            return Ok(());
        }
        self.harness_project_commit("Generate", cs)
    }

    /// Everything on `pages`, without the pages themselves.
    fn objects_on(&self, pages: &[ObjectId]) -> Vec<ObjectId> {
        self.session()
            .map(|s| {
                pages
                    .iter()
                    .flat_map(|p| s.doc.subtree(*p).into_iter().skip(1))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The properties `props` (key or name, slot, text) set on object `id` of the generated
    /// project (ECM-041); messages for those it does not have.
    pub(crate) fn set_generated_properties(
        &mut self,
        id: ObjectId,
        props: &[(String, u16, String)],
    ) -> Result<Vec<String>, String> {
        let lang = self.source_lang();
        let mut messages = Vec::new();
        let mut cs = Vec::new();
        {
            let s = self.session().ok_or("no project is open")?;
            let o = s.doc.get(id).ok_or("The generated object is gone")?;
            for (key, slot, text) in props {
                // A user-defined property is also found by the name its users see.
                let def = s
                    .registry
                    .get(&o.class, key)
                    .or_else(|| s.registry.class(&o.class).find(|d| d.name == *key));
                let Some(def) = def else {
                    messages.push(format!("There is no property {key}"));
                    continue;
                };
                match seized_core::props::parse_value(
                    def,
                    text,
                    o.props.get(&def.key, *slot),
                    &lang,
                ) {
                    Ok(value) => cs.push(Change::SetProp {
                        id,
                        key: def.key.clone(),
                        slot: *slot,
                        value,
                    }),
                    Err(e) => messages.push(format!("{}: {e}", def.name)),
                }
            }
        }
        self.commit_generated(cs)?;
        Ok(messages)
    }

    /// The parameter tokens (`<Type:Name>`, ECM-012, ECM-043) of the texts among `objects`
    /// replaced by their values; a text with a `hidden_` one is hidden.
    fn fill_texts(
        &mut self,
        objects: &[ObjectId],
        values: &HashMap<String, String>,
    ) -> Result<(), String> {
        use seized_core::{config_resource as cr, text::CONTENT_KEY};
        let mut changes = Vec::new();
        let mut hidden = Vec::new();
        let doc = self.project_doc()?;
        for o in objects
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| o.class == class::TEXT)
        {
            let fill = |t: &str| cr::fill_tokens(t, |n| values.get(n).cloned());
            let of_hidden = |t: &str| {
                cr::text_tokens(t)
                    .iter()
                    .any(|x| x.name.starts_with("hidden_") && values.contains_key(&x.name))
            };
            let (new, hide) = match o.get(CONTENT_KEY) {
                // A language-neutral text of an old macro.
                Some(Value::Text(t)) => (fill(t).map(seized_core::text::neutral), of_hidden(t)),
                Some(Value::MlText(m)) => {
                    let mut new = m.clone();
                    let mut any = false;
                    for t in new.0.values_mut() {
                        if let Some(f) = fill(t) {
                            *t = f;
                            any = true;
                        }
                    }
                    (
                        any.then_some(Value::MlText(new)),
                        m.0.values().any(|t| of_hidden(t)),
                    )
                }
                _ => continue,
            };
            changes.extend(new.map(|v| Change::set(o.id, CONTENT_KEY, v)));
            if hide {
                hidden.push(o.id);
            }
        }
        self.commit_generated(changes)?;
        self.hide(&hidden)
    }

    /// ECM-043: the objects the placeholders among `objects` give a `hidden_` variable's
    /// value: the value is set, the object then hidden.
    pub(crate) fn hidden_targets(&self, objects: &[ObjectId]) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let mut out: Vec<ObjectId> = Vec::new();
        for p in objects
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .filter(|p| placeholder::is(p))
        {
            for a in placeholder::Data::of(p).assignments {
                if a.expression.contains("<hidden_") && !out.contains(&a.object) {
                    out.push(a.object);
                }
            }
        }
        out
    }

    /// Objects `ids` moved onto the invisible layer of hidden configurator values, made in
    /// the project the first time (ECM-043).
    pub(crate) fn hide(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        use seized_core::layers;
        if ids.is_empty() {
            return Ok(());
        }
        const NAME: &str = "Configurator hidden values";
        let mut cs = Vec::new();
        let layer = {
            let doc = self.project_doc()?;
            let all = layers::Layers::of(doc);
            match doc
                .of_class(layers::CLASS)
                .find(|o| {
                    o.get(layers::DESCRIPTION_KEY).is_some_and(|v| match v {
                        Value::MlText(t) => t.0.values().any(|x| x == NAME),
                        _ => false,
                    })
                })
                .and_then(|o| o.get(layers::ID_KEY).and_then(Value::as_int))
            {
                Some(id) => id,
                None => {
                    let project = doc
                        .of_class(class::PROJECT)
                        .next()
                        .map(|o| o.id)
                        .ok_or("The generated project has no project object")?;
                    let base = all
                        .get(layers::TEXTS)
                        .cloned()
                        .ok_or("The project has no texts layer")?;
                    let (id, mut insert) = layers::create(&all, project, &base);
                    if let Some(Change::Insert(o)) = insert.first_mut() {
                        o.props
                            .insert_raw(layers::VISIBLE_KEY, 0, Value::Bool(false));
                        o.props.insert_raw(layers::PRINT_KEY, 0, Value::Bool(false));
                        o.props.insert_raw(
                            layers::DESCRIPTION_KEY,
                            0,
                            Value::MlText(seized_core::value::MlText::single(
                                self.source_lang(),
                                NAME,
                            )),
                        );
                    }
                    cs.extend(insert);
                    id
                }
            }
        };
        for id in ids {
            cs.push(Change::set(*id, layers::LAYER_KEY, Value::Int(layer)));
        }
        self.commit_generated(cs)
    }

    /// The identifier blocks `blocks` on the generated pages `ids`, which have no device
    /// identifier.
    fn set_blocks(
        &mut self,
        ids: &[ObjectId],
        blocks: &[(seized_core::identifier::Block, String)],
    ) -> Result<(), String> {
        let cs: Vec<Change> = ids
            .iter()
            .flat_map(|id| {
                blocks
                    .iter()
                    .filter(|(b, _)| *b != seized_core::identifier::Block::Device)
                    .map(move |(b, v)| Change::set(*id, b.key(), Value::Text(v.clone())))
            })
            .collect();
        self.commit_generated(cs)
    }

    /// ECA-039: fragment `component`'s blocks on the functions among `placed`, each device
    /// identifier composed on the function's own.
    fn set_fragment_blocks(
        &mut self,
        g: &Generation,
        component: ObjectId,
        placed: &[ObjectId],
    ) -> Result<(), String> {
        let mut cs = Vec::new();
        {
            let doc = self.project_doc()?;
            for f in placed
                .iter()
                .filter_map(|id| doc.get(*id))
                .filter(|o| o.class == seized_core::function::CLASS)
            {
                let existing = f.text(seized_core::identifier::Block::Device.key());
                for (b, v) in cd::blocks(&g.cdoc, &g.plan.structure, component, &g.names, existing)
                {
                    cs.push(Change::set(f.id, b.key(), Value::Text(v)));
                }
            }
        }
        self.commit_generated(cs)
    }
}

fn macro_kind(file: &Path) -> Option<seized_core::macros::Kind> {
    seized_core::macros::Kind::of_path(file)
}

/// The variant of macro `file` that component `p`'s parameters choose (ECA-041).
fn chosen_variant(g: &Generation, p: &Placed, file: &Path) -> Result<char, String> {
    let variants = seized_core::macros::variants(&seized_store::macro_file::read(file)?);
    g.naming
        .choose(
            &variants,
            g.value(p, &g.naming.variant),
            g.value(p, &g.naming.representation),
        )
        .map_err(|e| {
            format!(
                "{}: {}: {e}",
                cm::absolute_name(&g.cdoc, p.component),
                file.display()
            )
        })
}

/// Variant `letter` of macro `file` as placed by its plug `plug`.
fn handle(file: &Path, letter: char, plug: &str) -> Result<Handle, String> {
    let loaded = seized_store::macro_file::load(file, letter)?;
    let token = cd::plug_token(plug);
    let at = loaded
        .objects
        .iter()
        .find(|o| reads(o, &token))
        .and_then(point_of)
        .ok_or_else(|| format!("{} has no free text {token}", file.display()))?;
    let extent = loaded
        .objects
        .iter()
        .filter_map(seized_core::graphics::shape_of)
        .map(Shape::bounds)
        .reduce(Rect::union)
        .unwrap_or(Rect { min: at, max: at });
    Ok(Handle { at, extent })
}

/// The page number `n` pages after `from`, whose text before the trailing digits stays.
fn page_number_after(from: &str, n: usize) -> String {
    let digits = from.chars().rev().take_while(char::is_ascii_digit).count();
    let (stem, number) = from.split_at(from.len() - digits);
    match number.parse::<u64>() {
        Ok(k) => format!("{stem}{}", k + n as u64),
        // No number to count from: the pages after it count from 1 as its rows did.
        Err(_) => format!("{stem}{}", n as u64 + 1),
    }
}

/// Whether text object `o` reads `token` exactly (a socket or plug anchor, ECM-044).
fn reads(o: &Object, token: &str) -> bool {
    o.class == class::TEXT && anchor_text(o).trim() == token
}

/// The words of a text, which for an anchor are the same in every language.
fn anchor_text(o: &Object) -> String {
    seized_core::text::content_of(o, &seized_core::value::Lang::new("en"))
}

/// Where a text or graphic is held.
pub(crate) fn point_of(o: &Object) -> Option<Point> {
    match seized_core::graphics::shape_of(o)? {
        Shape::Point { at } => Some(*at),
        s => Some(s.bounds().min),
    }
}

fn is_anchor(o: &Object) -> bool {
    o.class == class::TEXT && {
        let t = anchor_text(o);
        let t = t.trim();
        t.starts_with("#<Socket:") || t.starts_with("#<Plug:")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_generate_ui::{Reuse, tests::macros};
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_component as cc;
    use seized_core::config_model::AssemblyKind;
    use seized_core::function::Representation;
    use seized_core::text;

    /// What a drawn test macro holds.
    #[derive(Default)]
    struct Drawing<'a> {
        /// Texts by place and content.
        texts: &'a [(f64, f64, &'a str)],
        /// A placeholder object's name, bound to the last text, and its value sets, each the
        /// text's value under its name.
        placeholder: Option<(&'a str, &'a [(&'a str, &'a str)])>,
        representation: Option<Representation>,
        /// A macro box around it.
        boxed: bool,
    }

    /// Window macro `name` in `dir`, variant `letter`, drawn as `d` says.
    fn window(s: &mut AppState, dir: &Path, name: &str, letter: char, d: &Drawing) -> PathBuf {
        let at = dir.join("drawing");
        let file = at.join("Drawing.ssch");
        if !file.exists() {
            s.create_project(&at, "Drawing").unwrap();
        } else if s.project.as_ref().is_none_or(|p| p.path != file) {
            s.open_project(&file, seized_store::project_file::OpenMode::Default)
                .unwrap();
        }
        let st = s.structure_of(None);
        let n = s.suggest_page_name(&st);
        let page = s
            .create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)
            .unwrap();
        let commit = |s: &mut AppState, cs| {
            s.project.as_mut().unwrap().session.commit("t", cs).unwrap();
        };
        let mut ids = Vec::new();
        for (x, y, content) in d.texts {
            let (id, c) = text::new_text(
                page,
                pt(*x, *y),
                [(text::CONTENT_KEY, Value::Text((*content).into()))],
            );
            commit(s, vec![c]);
            ids.push(id);
        }
        if let Some((name, sets)) = d.placeholder {
            let mut data = placeholder::Data::default();
            data.bind(*ids.last().unwrap(), text::CONTENT_KEY, 0, "<Value>")
                .unwrap();
            for (set, value) in sets {
                data.sets.push(placeholder::ValueSet {
                    name: (*set).into(),
                    values: [("Value".to_string(), (*value).to_string())].into(),
                });
            }
            let (id, c) = placeholder::new(page, pt(90.0, 90.0), name, &data);
            commit(s, vec![c]);
            ids.push(id);
        }
        if d.boxed {
            let (id, c) = macro_box::new(
                page,
                Shape::Rectangle {
                    corner: pt(0.0, 0.0),
                    width: 100.0,
                    height: 100.0,
                    angle: 0.0,
                },
                macro_box::Usage::Defining,
            );
            commit(s, vec![c]);
            ids.push(id);
        }
        s.element_selection.page = Some(page);
        s.element_selection.ids = ids.into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(crate::state::Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!("the save dialog opens")
        };
        m.name = name.into();
        m.dir = dir.join("macros").display().to_string();
        m.letter = letter;
        if let Some(r) = d.representation {
            m.representation = r.code();
        }
        s.save_macro(&m, true).unwrap();
        dir.join("macros").join(format!("{name}.sschwm"))
    }

    /// A model beside the macros with library L and its top-level class Machine.
    struct Model {
        library: ObjectId,
        machine: ObjectId,
    }

    impl Model {
        fn new(s: &mut AppState, dir: &Path) -> Model {
            s.settings
                .set(CONNECTION_SETTING, Value::Text(String::new()))
                .unwrap();
            s.open_configurator().unwrap();
            s.switch_model(&dir.join("m.sscm"), false).unwrap();
            let library = s
                .new_config_assembly(
                    AssemblyKind::Library,
                    "L",
                    &["Base".into(), "Schematic".into()],
                )
                .unwrap();
            let machine = s
                .new_config_class(library, "Machine", cc::MECHATRONIC)
                .unwrap();
            s.config_commit("levels", cc::set_levels(machine, &[], true))
                .unwrap();
            Model { library, machine }
        }

        /// Class `name` of `kind` with resource `file` and parameters, installed as `installed`.
        fn class(
            &self,
            s: &mut AppState,
            name: &str,
            kind: &str,
            file: Option<&Path>,
            parameters: &[(&str, &str, &str)],
            installed: &[&str],
        ) -> ObjectId {
            let id = s.new_config_class(self.library, name, kind).unwrap();
            let m = s.config_doc().unwrap().clone();
            let mut cs: Vec<Change> = file
                .map(|f| cd::set_resource(id, &f.display().to_string()))
                .into_iter()
                .collect();
            for (n, ty, f) in parameters {
                cs.push(cc::add_parameter(&m, id, n, ty, "", f).unwrap().1);
            }
            s.config_commit("setup", cs).unwrap();
            for i in installed {
                let (_, c) = cc::add_installed(
                    s.config_doc().unwrap(),
                    self.machine,
                    i,
                    &format!("L.{name}"),
                )
                .unwrap();
                s.config_commit("install", vec![c]).unwrap();
            }
            id
        }

        /// Project Line with one Machine: the project and the Machine.
        fn project(&self, s: &mut AppState) -> (ObjectId, ObjectId) {
            let p = s
                .new_config_assembly(AssemblyKind::Project, "Line", &["L".into()])
                .unwrap();
            let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
            let m = s.drop_config_class(root, "L.Machine").unwrap();
            (p, m)
        }
    }

    fn part(s: &AppState, machine: ObjectId, name: &str) -> ObjectId {
        s.config_doc()
            .unwrap()
            .children(machine)
            .find(|o| cm::name(o) == name)
            .unwrap()
            .id
    }

    /// The generated pages: name, and the texts on it by content with their places.
    fn pages(s: &AppState) -> Vec<(String, Vec<(String, Point)>)> {
        let doc = s.project_doc().unwrap();
        s.page_order()
            .into_iter()
            .map(|p| {
                let mut texts: Vec<(String, Point)> = doc
                    .children(p)
                    .filter(|o| o.class == class::TEXT)
                    .map(|o| (anchor_text(o), point_of(o).unwrap()))
                    .collect();
                texts.sort_by(|a, b| a.0.cmp(&b.0));
                let name = seized_core::page::PageRef(doc.get(p).unwrap()).name();
                (name.to_string(), texts)
            })
            .collect()
    }

    fn at(texts: &[(String, Point)], t: &str) -> Point {
        texts
            .iter()
            .find(|(c, _)| c == t)
            .unwrap_or_else(|| panic!("{t} in {texts:?}"))
            .1
    }

    #[test]
    fn a_fragment_takes_fragments_on_its_own_sockets() {
        // ECC-013: a reversing circuit with a brake fragment on it; ECM-044: placed by the
        // extension points alone. The brake's socket has the name of the page's.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, _) = macros(&mut s, tmp.path());
        let reversing = window(
            &mut s,
            tmp.path(),
            "Reversing",
            'A',
            &Drawing {
                texts: &[
                    (50.0, 50.0, "#<Plug:EP>"),
                    (90.0, 30.0, "#<Socket:S1>"),
                    (60.0, 40.0, "reversing"),
                ],
                ..Drawing::default()
            },
        );
        let brake = window(
            &mut s,
            tmp.path(),
            "Brake",
            'A',
            &Drawing {
                texts: &[(20.0, 20.0, "#<Plug:EP>"), (25.0, 10.0, "brake")],
                ..Drawing::default()
            },
        );
        let m = Model::new(&mut s, tmp.path());
        m.class(
            &mut s,
            "MotorPage",
            cd::PAGE,
            Some(&page_macro),
            &[("S1", "Socket", "P"), ("Title", "String", "Motors")],
            &["Page"],
        );
        m.class(
            &mut s,
            "Reversing",
            cd::FRAGMENT,
            Some(&reversing),
            &[("EP", "Plug", "P"), ("S1", "Socket", "Brakes")],
            &["Drive"],
        );
        m.class(
            &mut s,
            "Brake",
            cd::FRAGMENT,
            Some(&brake),
            &[("EP", "Plug", "Brakes")],
            &["Brake"],
        );
        let (p, machine) = m.project(&mut s);
        let g = s
            .generate_schematic_project(p, None, Reuse::Preference)
            .unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        let all = pages(&s);
        let texts = &all[0].1;
        // The page's socket lies at 100, 200.
        let (r, b) = (at(texts, "reversing"), at(texts, "brake"));
        assert_eq!((r.x, r.y), (110.0, 190.0));
        assert_eq!((b.x, b.y), (145.0, 170.0));
        assert!(texts.iter().all(|(t, _)| !t.starts_with("#<")), "{texts:?}");
        // ECU-061: a fragment on a fragment stands for its page.
        let brake = part(&s, machine, "Brake");
        s.generate_schematic_project(p, Some(&[brake]), Reuse::Keep)
            .unwrap();
        assert_eq!(pages(&s).len(), 1);
        // ECA-027: with the texts kept and each fragment a group.
        for k in ["keep_anchor_texts", "group_macros"] {
            s.settings
                .set(&format!("user.configurator.{k}"), Value::Bool(true))
                .unwrap();
        }
        s.generate_schematic_project(p, None, Reuse::Fresh).unwrap();
        let doc = s.project_doc().unwrap();
        assert_eq!(doc.of_class(class::GROUP).count(), 2);
        assert_eq!(
            pages(&s)[0]
                .1
                .iter()
                .filter(|(t, _)| t.starts_with("#<"))
                .count(),
            4
        );
    }

    #[test]
    fn chapters_and_page_numbers_name_the_pages() {
        // ECM-040: pages of a chapter are numbered from its number, a page's own number wins;
        // ECU-061: with the numbers set, updating replaces the page of the same number.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, _) = macros(&mut s, tmp.path());
        let sketch = window(
            &mut s,
            tmp.path(),
            "Sketch",
            'A',
            &Drawing {
                texts: &[(30.0, 40.0, "sketch")],
                ..Drawing::default()
            },
        );
        let m = Model::new(&mut s, tmp.path());
        m.class(
            &mut s,
            "Sensors",
            cd::CHAPTER,
            None,
            &[("PageNumber", "Integer", "200")],
            &["Chapter"],
        );
        m.class(
            &mut s,
            "SensorPage",
            cd::PAGE,
            Some(&page_macro),
            &[
                ("Title", "String", "Sensors"),
                ("SortOrder", "Integer", "2"),
            ],
            &["A", "B"],
        );
        // ECM-040: a page's resource may be a window macro.
        m.class(
            &mut s,
            "SketchPage",
            cd::PAGE,
            Some(&sketch),
            &[("PageNumber", "String", "7"), ("SortOrder", "Integer", "1")],
            &["Sketch"],
        );
        let (p, machine) = m.project(&mut s);
        let plan = s.schematic_plan(p).unwrap();
        let chapter = part(&s, machine, "Chapter");
        assert_eq!(plan.structure.children(chapter).len(), 3);
        let g = s
            .generate_schematic_project(p, None, Reuse::Preference)
            .unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        let names = |s: &AppState| -> Vec<String> { pages(s).into_iter().map(|p| p.0).collect() };
        assert_eq!(names(&s), ["7", "200", "201"]);
        let texts = &pages(&s)[0].1;
        let sketched = at(texts, "sketch");
        assert_eq!((sketched.x, sketched.y), (30.0, 40.0));
        let before = s.page_order();
        let b = part(&s, machine, "B");
        s.generate_schematic_project(p, Some(&[b]), Reuse::Keep)
            .unwrap();
        assert_eq!(names(&s), ["7", "200", "201"]);
        let after = s.page_order();
        assert_eq!(before[..2], after[..2]);
        assert_ne!(before[2], after[2]);
        // Two pages of one number: reported, the second gets the next free name; with faults
        // not skipped, nothing is generated.
        s.set_config_value(b, "SortOrder", "2").unwrap();
        s.set_config_value(chapter, "PageNumber", "7").unwrap();
        let g = s.generate_schematic_project(p, None, Reuse::Fresh).unwrap();
        assert_eq!(g.messages.len(), 1, "{:?}", g.messages);
        assert_eq!(names(&s).len(), 3);
        s.settings
            .set("user.configurator.continue_on_error", Value::Bool(false))
            .unwrap();
        assert!(s.generate_schematic_project(p, None, Reuse::Fresh).is_err());
    }

    #[test]
    fn parameters_choose_the_variant_and_the_value_set_of_a_macro() {
        // ECA-041, ECM-043: representation type and variant are parameters with the file's
        // values to choose from; `#<Voltage>` takes the value set the parameter names.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, _) = macros(&mut s, tmp.path());
        let sets: &[(&str, &str)] = &[("230V", "L N"), ("400V", "L1 L2 L3")];
        let mut coil = PathBuf::new();
        for (letter, r, t) in [
            ('A', Representation::MultiLine, "multi"),
            ('B', Representation::SingleLine, "single"),
        ] {
            coil = window(
                &mut s,
                tmp.path(),
                "Coil",
                letter,
                &Drawing {
                    texts: &[
                        (50.0, 50.0, "#<Plug:EP>"),
                        (60.0, 50.0, t),
                        (60.0, 40.0, "supply"),
                    ],
                    placeholder: Some(("#<Voltage>", sets)),
                    representation: Some(r),
                    boxed: true,
                },
            );
        }
        let m = Model::new(&mut s, tmp.path());
        m.class(
            &mut s,
            "MotorPage",
            cd::PAGE,
            Some(&page_macro),
            &[("S1", "Socket", "P"), ("Title", "String", "Motors")],
            &["Page"],
        );
        // ECM-010: the class takes its parameters from the macro when it is synchronized.
        let class = m.class(&mut s, "Coil", cd::FRAGMENT, Some(&coil), &[], &["Coil"]);
        assert_eq!(s.synchronize_resources(class, false), Ok(1));
        s.apply_synchronization(class).unwrap();
        assert_eq!(s.synchronize_resources(class, false), Ok(0));
        let choices = |s: &AppState, n: &str| {
            let doc = s.config_doc().unwrap();
            let c = doc.get(class).unwrap();
            let p = cc::parameters(doc, c)
                .into_iter()
                .find(|p| cm::name(p) == n)
                .unwrap_or_else(|| panic!("no parameter {n}"));
            seized_core::config_param_def::selection(doc, p)
                .iter()
                .map(|d| cd::text_of(doc, d))
                .collect::<Vec<_>>()
        };
        assert_eq!(choices(&s, "Variant"), ["A", "B"]);
        assert_eq!(choices(&s, "RepresentationType"), ["Allpolig", "Einpolig"]);
        assert_eq!(choices(&s, "Voltage"), ["230V", "400V"]);
        let (p, machine) = m.project(&mut s);
        let c = part(&s, machine, "Coil");
        for (n, v) in [
            ("EP", "P"),
            ("Variant", "B"),
            ("RepresentationType", "Einpolig"),
            ("Voltage", "400V"),
        ] {
            s.set_config_value(c, n, v).unwrap();
        }
        assert!(s.set_config_value(c, "Voltage", "24V").is_err());
        let g = s
            .generate_schematic_project(p, None, Reuse::Preference)
            .unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        let texts = &pages(&s)[0].1;
        at(texts, "single");
        at(texts, "L1 L2 L3");
        {
            let doc = s.project_doc().unwrap();
            let named = |n: &str| {
                doc.of_class(placeholder::CLASS)
                    .find(|o| o.text(placeholder::NAME_KEY) == n)
            };
            assert!(named("#<Voltage>").is_none());
            // ECM-046: the way back to the component.
            assert_eq!(
                named("Voltage").unwrap().text(CONFIG_PAGE_KEY),
                "Line.Machine1.Coil"
            );
            // ECM-043: macro boxes are removed by default.
            assert_eq!(doc.of_class(macro_box::CLASS).count(), 0);
        }
        for k in ["keep_window_macro_boxes", "delete_placeholders"] {
            s.settings
                .set(&format!("user.configurator.{k}"), Value::Bool(true))
                .unwrap();
        }
        s.generate_schematic_project(p, None, Reuse::Fresh).unwrap();
        let doc = s.project_doc().unwrap();
        assert_eq!(doc.of_class(macro_box::CLASS).count(), 1);
        assert_eq!(doc.of_class(placeholder::CLASS).count(), 0);
        // A value set the macro does not have ends the generation before it begins.
        window(
            &mut s,
            tmp.path(),
            "Coil",
            'B',
            &Drawing {
                texts: &[(50.0, 50.0, "#<Plug:EP>"), (60.0, 40.0, "supply")],
                placeholder: Some(("#<Voltage>", &sets[..1])),
                representation: Some(Representation::SingleLine),
                boxed: false,
            },
        );
        let e = s
            .generate_schematic_project(p, None, Reuse::Fresh)
            .unwrap_err();
        assert!(e.contains("400V"), "{e}");
        assert!(s.schematic_file(p).unwrap().is_some(), "still there");
    }

    #[test]
    fn a_macro_archive_holds_the_macros_of_named_boxes_and_the_pictures() {
        // ECU-055 AC: two components name one macro and its variants; the picture map says
        // where the picture goes; without a named box the page would be the macro.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, _) = macros(&mut s, tmp.path());
        let coil = window(
            &mut s,
            tmp.path(),
            "Coil",
            'A',
            &Drawing {
                texts: &[(50.0, 50.0, "#<Plug:EP>"), (60.0, 40.0, "coil")],
                placeholder: Some(("Vars", &[])),
                representation: None,
                boxed: true,
            },
        );
        let basic = tmp.path().join("template.sschb");
        s.save_basic_project(&basic).unwrap();
        std::fs::write(tmp.path().join("front.png"), b"PNG").unwrap();
        s.settings
            .set(
                "user.configurator.keep_window_macro_boxes",
                Value::Bool(true),
            )
            .unwrap();
        let m = Model::new(&mut s, tmp.path());
        m.class(
            &mut s,
            "Wiring",
            cd::DIAGRAM,
            Some(&basic),
            &[
                (
                    "PartAttributes",
                    "Map",
                    "=Map{Pair{'part_number', 'ACME.1'}}",
                ),
                (
                    "PicturePath",
                    "Map",
                    "=Map{Pair{'src', 'front.png'}, Pair{'dest', 'acme/doors'}}",
                ),
            ],
            &["D"],
        );
        m.class(
            &mut s,
            "MotorPage",
            cd::PAGE,
            Some(&page_macro),
            &[("S1", "Socket", "P"), ("Title", "String", "Box")],
            &["Page"],
        );
        for (class, letter) in [("CoilA", "A"), ("CoilB", "B")] {
            m.class(
                &mut s,
                class,
                cd::FRAGMENT,
                Some(&coil),
                &[
                    ("EP", "Plug", "P"),
                    ("MacroBoxName", "String", "acme/Coil"),
                    ("MacroVariant", "String", letter),
                    ("MacroRepresentationType", "String", "Einpolig"),
                    ("MacroInsertionPoint", "String", "true"),
                ],
                &[class],
            );
        }
        let (p, _) = m.project(&mut s);
        let out = s.generate_macro_archive(p, "archives").unwrap();
        let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
        for n in [
            "macros/acme/Coil.sschwm",
            "pictures/acme/doors/front.png",
            "partxml/ACME.1.xml",
        ] {
            assert!(text.contains(n), "{n}");
        }
        assert!(!text.contains(".sschpm"));
        // Boxes of both macro kinds at once would leave a macro in a macro.
        s.settings
            .set(
                "user.configurator.keep_symbol_macro_boxes",
                Value::Bool(true),
            )
            .unwrap();
        assert!(
            s.generate_macro_archive(p, "archives")
                .unwrap_err()
                .contains("not both")
        );
    }
}
