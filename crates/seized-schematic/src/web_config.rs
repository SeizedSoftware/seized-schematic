//! The web configurator (T11.62, ADR-0187; spec ECA-005, ECA-006, ECA-008, ECA-059, ECU-002):
//! form UI pages rendered as HTML and answered over HTTP. One renderer and one request
//! handler serve two hosts: the server variant, where every browser session gets its own copy
//! of a base model, and the desktop's second renderer, a listener on 127.0.0.1 answered from
//! the window's frame loop on the desktop's own model.
//!
//! The browser offers groups, lines, tabbed panes (every tab as a section), gaps, labels,
//! text, password, check, toggle, combo and radio inputs, action buttons and links, loops and
//! web links; other elements show a note. Inputs and actions are named by their position in
//! the page (`i:0.2`, `a:1.0.3`): a post finds them again by walking the same page.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use seized_core::config_component::{self as cc, Datum};
use seized_core::config_form::{self as cfm, Element, Form, InputKind, Scope, Tabs};
use seized_core::object::{Document, ObjectId};

use crate::listener::Listener;
use crate::state::AppState;

/// An HTTP request, as far as the configurator reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    pub method: String,
    /// The path without the query.
    pub path: String,
    /// Query and form fields, in order.
    pub fields: Vec<(String, String)>,
    /// The session cookie's value.
    pub session: Option<String>,
    /// The headers, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body as sent.
    pub body: Vec<u8>,
}

impl Request {
    /// Header `name` (lower case), if sent.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// An HTTP response.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    fn html(body: String) -> Self {
        Response {
            status: 200,
            content_type: "text/html; charset=utf-8".into(),
            headers: Vec::new(),
            body: body.into_bytes(),
        }
    }

    /// A form page. What a browser may do with it is said once, here: run the page's own
    /// script and no other, send the form back to where it came from, and neither show it in
    /// another site's frame nor tell another site its address, which holds the desktop
    /// renderer's token.
    fn page(body: String) -> Self {
        let mut r = Response::html(body);
        r.headers = vec![
            (
                "Content-Security-Policy".into(),
                format!(
                    "default-src 'none'; style-src 'unsafe-inline'; script-src '{}'; form-action 'self'; frame-src http: https:; frame-ancestors 'none'; base-uri 'none'",
                    script_hash()
                ),
            ),
            ("Referrer-Policy".into(), "no-referrer".into()),
            ("Cache-Control".into(), "no-store".into()),
        ];
        r
    }

    fn text(status: u16, body: &str) -> Self {
        Response {
            status,
            content_type: "text/plain; charset=utf-8".into(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        }
    }

    fn redirect(to: &str) -> Self {
        Response {
            status: 303,
            content_type: "text/plain; charset=utf-8".into(),
            headers: vec![("Location".into(), to.into())],
            body: Vec::new(),
        }
    }

    /// The body as text (tests).
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// `text` safe inside HTML text and attribute values.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// One page being drawn or searched: the component, the loop variables bound here.
struct Walk<'a> {
    doc: &'a Document,
    this: ObjectId,
    vars: BTreeMap<String, Datum>,
}

impl Walk<'_> {
    fn scope(&self) -> Scope<'_> {
        Scope {
            doc: self.doc,
            this: self.this,
            vars: &self.vars,
        }
    }
}

/// What an input reads and writes: a parameter of a component.
fn input_target(w: &Walk, receiver: &str) -> Result<(ObjectId, String), String> {
    seized_core::config_formula::receiver(w.doc, w.this, &w.vars, receiver)
}

/// The choices of a combo or radio input: its values, else the parameter's selection list.
fn choices(
    w: &Walk,
    values: Option<&str>,
    component: ObjectId,
    name: &str,
) -> Result<Vec<(String, Datum)>, String> {
    if let Some(v) = values {
        return cfm::choices(&w.scope(), v);
    }
    let doc = w.doc;
    let param = doc
        .get(component)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
        .and_then(|c| {
            cc::parameters(doc, c)
                .into_iter()
                .find(|q| seized_core::config_model::name(q) == name)
        })
        .ok_or("The input's parameter is gone")?;
    Ok(seized_core::config_param_def::selection(doc, param)
        .into_iter()
        .map(|d| (seized_core::config_discipline::text_of(doc, &d), d))
        .collect())
}

fn text_of(doc: &Document, d: &Datum) -> String {
    seized_core::config_discipline::text_of(doc, d)
}

/// Whether a container is entered, and whether what it holds is read-only: the one rule for
/// drawing a page and for taking what a browser sends back.
fn entered(
    w: &Walk,
    visible: &str,
    readonly: &Option<String>,
    ro: bool,
) -> Result<Option<bool>, String> {
    if !cfm::flag(&w.scope(), visible, true)? {
        return Ok(None);
    }
    cfm::readonly(&w.scope(), readonly.as_deref(), ro).map(Some)
}

/// Draws `els` into `out`.
fn elements(out: &mut String, w: &mut Walk, els: &[Element], ro: bool, path: &str) {
    for (k, e) in els.iter().enumerate() {
        let p = if path.is_empty() {
            k.to_string()
        } else {
            format!("{path}.{k}")
        };
        if let Err(e) = element(out, w, e, ro, &p) {
            out.push_str(&format!("<p class=\"error\">{}</p>", escape(&e)));
        }
    }
}

fn element(
    out: &mut String,
    w: &mut Walk,
    e: &Element,
    ro: bool,
    path: &str,
) -> Result<(), String> {
    match e {
        Element::Group {
            title,
            readonly,
            visible,
            children,
            ..
        } => {
            let Some(ro) = entered(w, visible, readonly, ro)? else {
                return Ok(());
            };
            let title = cfm::text_attr(&w.scope(), title)?;
            out.push_str(&format!("<fieldset><legend>{}</legend>", escape(&title)));
            elements(out, w, children, ro, path);
            out.push_str("</fieldset>");
        }
        Element::Line {
            readonly,
            visible,
            children,
            ..
        } => {
            let Some(ro) = entered(w, visible, readonly, ro)? else {
                return Ok(());
            };
            out.push_str("<div class=\"line\">");
            elements(out, w, children, ro, path);
            out.push_str("</div>");
        }
        Element::TabbedPane { readonly, tabs, .. } => {
            let ro = cfm::readonly(&w.scope(), readonly.as_deref(), ro)?;
            for_tabs(w, tabs, path, &mut |w, tab, tpath| {
                let ro = cfm::readonly(&w.scope(), tab.readonly.as_deref(), ro)?;
                let title = cfm::text_attr(&w.scope(), &tab.title)?;
                out.push_str(&format!("<section><h3>{}</h3>", escape(&title)));
                elements(out, w, &tab.children, ro, tpath);
                out.push_str("</section>");
                Ok(())
            })?;
        }
        Element::Gap { px, .. } => {
            out.push_str(&format!("<div style=\"height:{px}px\"></div>"));
        }
        Element::Label { text, visible, .. } => {
            if cfm::flag(&w.scope(), visible, true)? {
                let shown = cfm::text(&w.scope(), text)?;
                out.push_str(&format!("<span class=\"label\">{}</span>", escape(&shown)));
            }
        }
        Element::Input {
            kind,
            receiver,
            values,
            key,
            text,
            readonly,
            visible,
            ..
        } => {
            if !cfm::flag(&w.scope(), visible, true)? {
                return Ok(());
            }
            if key.is_some() {
                return Err("An input with a key is not offered in the browser".into());
            }
            let ro = cfm::readonly(&w.scope(), readonly.as_deref(), ro)?;
            let (component, name) = input_target(w, receiver)?;
            let value = cc::value(w.doc, component, &name)?;
            let field = format!("i:{path}");
            let disabled = if ro { " disabled" } else { "" };
            match kind {
                InputKind::Text => {
                    out.push_str(&format!(
                        "<input type=\"text\" name=\"{field}\" aria-label=\"{}\" value=\"{}\" data-submit{disabled}>",
                        escape(&name),
                        escape(&text_of(w.doc, &value))
                    ));
                }
                InputKind::Password => {
                    // Its value stays here: a page's source is read by whoever sees the browser.
                    let set = value != Datum::Null && !text_of(w.doc, &value).is_empty();
                    out.push_str(&format!(
                        "<input type=\"password\" name=\"{field}\" aria-label=\"{}\" placeholder=\"{}\" data-submit{disabled}>",
                        escape(&name),
                        if set { "••••••" } else { "" }
                    ));
                }
                InputKind::Check | InputKind::Toggle => {
                    let on = matches!(value, Datum::Bool(true));
                    let caption = text
                        .as_deref()
                        .map(|t| cfm::text_attr(&w.scope(), t))
                        .transpose()?;
                    out.push_str(&format!(
                        "<input type=\"hidden\" name=\"{field}\" value=\"false\"><label><input type=\"checkbox\" name=\"{field}\" value=\"true\"{} data-submit{disabled}> {}</label>",
                        if on { " checked" } else { "" },
                        escape(caption.as_deref().unwrap_or(&name))
                    ));
                }
                InputKind::Combo | InputKind::Radio => {
                    let list = choices(w, values.as_deref(), component, &name)?;
                    out.push_str(&format!(
                        "<select name=\"{field}\" aria-label=\"{}\" data-submit{disabled}>",
                        escape(&name)
                    ));
                    if !list.iter().any(|(_, d)| *d == value) {
                        out.push_str("<option value=\"\" selected></option>");
                    }
                    for (k, (shown, d)) in list.iter().enumerate() {
                        out.push_str(&format!(
                            "<option value=\"{k}\"{}>{}</option>",
                            if *d == value { " selected" } else { "" },
                            escape(shown)
                        ));
                    }
                    out.push_str("</select>");
                }
            }
        }
        Element::Action {
            name,
            button,
            text,
            readonly,
            visible,
            ..
        } => {
            if !cfm::flag(&w.scope(), visible, true)? {
                return Ok(());
            }
            let enabled = !cfm::readonly(&w.scope(), readonly.as_deref(), false)?;
            let mut caption = cfm::text(&w.scope(), text)?;
            if caption.is_empty() {
                caption.clone_from(name);
            }
            let caption = caption.replace('&', "");
            out.push_str(&format!(
                "<button type=\"submit\" name=\"a:{path}\" class=\"{}\"{}>{}</button>",
                if *button { "button" } else { "link" },
                if enabled { "" } else { " disabled" },
                escape(&caption)
            ));
        }
        Element::Loop {
            receiver,
            variable,
            children,
            ..
        } => {
            let items = w.scope().list(receiver)?;
            for (k, item) in items.into_iter().enumerate() {
                let outer = w.vars.clone();
                if let Some(v) = variable {
                    w.vars.insert(v.clone(), item);
                }
                elements(out, w, children, ro, &format!("{path}.{k}"));
                w.vars = outer;
            }
        }
        Element::Browser { url, visible, .. } => {
            if cfm::flag(&w.scope(), visible, true)? {
                let url = cfm::text_attr(&w.scope(), url)?;
                // Not `javascript:` and the like: the address may hold what a visitor typed.
                let web = ["http://", "https://"].iter().any(|p| {
                    url.trim()
                        .get(..p.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(p))
                });
                out.push_str(&if web {
                    // ECU-036: the page itself, kept from steering the form's, and the link for
                    // sites that let no other page show them.
                    format!(
                        "<iframe class=\"web\" src=\"{0}\" title=\"{0}\" referrerpolicy=\"no-referrer\" sandbox=\"allow-scripts allow-forms allow-same-origin allow-popups\"></iframe><br><a href=\"{0}\" target=\"_blank\" rel=\"noopener noreferrer\">{0}</a>",
                        escape(url.trim())
                    )
                } else {
                    format!("<span class=\"label\">{}</span>", escape(&url))
                });
            }
        }
        _ => {
            out.push_str(&format!(
                "<p class=\"note\">Line {}: this element is shown in the desktop program only.</p>",
                e.line()
            ));
        }
    }
    Ok(())
}

/// Calls `f` for every tab of `tabs` with its path, loop tabs once per item with the variable
/// bound.
fn for_tabs(
    w: &mut Walk,
    tabs: &[Tabs],
    path: &str,
    f: &mut dyn FnMut(&mut Walk, &cfm::Tab, &str) -> Result<(), String>,
) -> Result<(), String> {
    for (k, t) in tabs.iter().enumerate() {
        match t {
            Tabs::Static(tab) => f(w, tab, &format!("{path}.t{k}"))?,
            Tabs::Loop {
                receiver,
                variable,
                tabs,
            } => {
                for (n, item) in w.scope().list(receiver)?.into_iter().enumerate() {
                    let outer = w.vars.clone();
                    if let Some(v) = variable {
                        w.vars.insert(v.clone(), item);
                    }
                    for (j, tab) in tabs.iter().enumerate() {
                        f(w, tab, &format!("{path}.t{k}.{n}.{j}"))?;
                    }
                    w.vars = outer;
                }
            }
        }
    }
    Ok(())
}

/// An element of a page with the loop variables bound where it is, and whether the containers
/// around it make it read-only.
struct Found {
    element: Element,
    vars: BTreeMap<String, Datum>,
    readonly: bool,
}

/// The element at `target` in `els`, if the page shows it: what is in a hidden container is not
/// there for a browser that names it all the same.
fn find(
    w: &mut Walk,
    els: &[Element],
    ro: bool,
    path: &str,
    target: &str,
) -> Result<Option<Found>, String> {
    for (k, e) in els.iter().enumerate() {
        let p = if path.is_empty() {
            k.to_string()
        } else {
            format!("{path}.{k}")
        };
        if p == target {
            return Ok(Some(Found {
                element: e.clone(),
                vars: w.vars.clone(),
                readonly: ro,
            }));
        }
        if !target.starts_with(&format!("{p}.")) {
            continue;
        }
        match e {
            Element::Group {
                readonly,
                visible,
                children,
                ..
            }
            | Element::Line {
                readonly,
                visible,
                children,
                ..
            } => {
                return match entered(w, visible, readonly, ro)? {
                    Some(ro) => find(w, children, ro, &p, target),
                    None => Ok(None),
                };
            }
            Element::Loop {
                receiver,
                variable,
                children,
                ..
            } => {
                for (n, item) in w.scope().list(receiver)?.into_iter().enumerate() {
                    let ip = format!("{p}.{n}");
                    if !target.starts_with(&format!("{ip}.")) {
                        continue;
                    }
                    if let Some(v) = variable {
                        w.vars.insert(v.clone(), item);
                    }
                    return find(w, children, ro, &ip, target);
                }
            }
            Element::TabbedPane { readonly, tabs, .. } => {
                let ro = cfm::readonly(&w.scope(), readonly.as_deref(), ro)?;
                let mut found = None;
                for_tabs(w, tabs, &p, &mut |w, tab, tpath| {
                    if found.is_none() && target.starts_with(&format!("{tpath}.")) {
                        let ro = cfm::readonly(&w.scope(), tab.readonly.as_deref(), ro)?;
                        found = find(w, &tab.children, ro, tpath, target)?;
                    }
                    Ok(())
                })?;
                return Ok(found);
            }
            _ => {}
        }
    }
    Ok(None)
}

/// The page `id` of project component `instance`.
fn form(doc: &Document, instance: ObjectId, id: &str) -> Result<Form, String> {
    crate::config_form_ui::pages(doc, instance)?
        .into_iter()
        .find(|f| f.id == id)
        .ok_or_else(|| format!("There is no form page {id}"))
}

const SCRIPT: &str = "document.querySelectorAll('[data-submit]').forEach(function(e){e.addEventListener('change',function(){e.form.submit();});});";

/// The source a Content-Security-Policy names [`SCRIPT`] by.
fn script_hash() -> String {
    use sha2::Digest as _;
    format!(
        "sha256-{}",
        seized_core::base64::encode(&sha2::Sha256::digest(SCRIPT))
    )
}

const STYLE: &str = "<style>body{font-family:sans-serif;margin:1rem}fieldset{margin:.5rem 0}.line{display:flex;gap:.5rem;align-items:center;margin:.25rem 0}.error{color:#a00}.note{color:#666;font-style:italic}iframe.web{width:100%;height:20rem;border:1px solid #ccc}button.link{border:none;background:none;color:#06c;text-decoration:underline;cursor:pointer}</style>";

/// Page `id` of project component `instance` as an HTML document posting to `post`, with
/// `messages` (errors of the last post) at the top and `extra` (download links) below.
pub fn render_page(
    doc: &Document,
    instance: ObjectId,
    id: &str,
    post: &str,
    messages: &[String],
    extra: &str,
) -> Result<String, String> {
    let f = form(doc, instance, id)?;
    let mut w = Walk {
        doc,
        this: instance,
        vars: BTreeMap::new(),
    };
    let title = cfm::text_attr(&w.scope(), &f.title)?;
    let ro = cfm::readonly(&w.scope(), f.readonly.as_deref(), false)?;
    let mut body = String::new();
    elements(&mut body, &mut w, &f.children, ro, "");
    let errors: String = messages
        .iter()
        .map(|m| format!("<p class=\"error\">{}</p>", escape(m)))
        .collect();
    Ok(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{0}</title>{STYLE}</head><body><h1>{0}</h1>{errors}<form method=\"post\" action=\"{1}\">{body}</form>{extra}<script>{SCRIPT}</script></body></html>",
        escape(&title),
        escape(post)
    ))
}

impl AppState {
    /// Applies posted `fields` to page `id` of `instance` (ADR-0187): every input written
    /// where its value changed, then the action pressed, if any. The errors, in order.
    pub fn apply_web_post(
        &mut self,
        instance: ObjectId,
        id: &str,
        fields: &[(String, String)],
    ) -> Vec<String> {
        let mut errors = Vec::new();
        // A checkbox posts its hidden "false" and, when ticked, "true": the last value wins.
        let mut inputs: BTreeMap<&str, &str> = BTreeMap::new();
        let mut action = None;
        for (k, v) in fields {
            if let Some(p) = k.strip_prefix("i:") {
                inputs.insert(p, v);
            } else if let Some(p) = k.strip_prefix("a:") {
                action = Some(p);
            }
        }
        for (path, value) in inputs {
            if let Err(e) = self.write_web_input(instance, id, path, value) {
                errors.push(e);
            }
        }
        if let Some(path) = action
            && let Err(e) = self.run_web_action(instance, id, path)
        {
            errors.push(e);
        }
        errors
    }

    fn web_element(&self, instance: ObjectId, id: &str, path: &str) -> Result<Found, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let f = form(doc, instance, id)?;
        let mut w = Walk {
            doc,
            this: instance,
            vars: BTreeMap::new(),
        };
        let ro = cfm::readonly(&w.scope(), f.readonly.as_deref(), false)?;
        find(&mut w, &f.children, ro, "", path)?
            .ok_or_else(|| format!("The page has no element {path} any more"))
    }

    fn write_web_input(
        &mut self,
        instance: ObjectId,
        id: &str,
        path: &str,
        value: &str,
    ) -> Result<(), String> {
        let found = self.web_element(instance, id, path)?;
        let Element::Input {
            kind,
            receiver,
            values,
            key,
            readonly,
            visible,
            ..
        } = found.element
        else {
            return Err(format!("{path} is no input"));
        };
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let w = Walk {
            doc,
            this: instance,
            vars: found.vars,
        };
        // A browser sends what it likes: only what the page lets a visitor change is written.
        // A read-only input is passed over in silence, as a page drawn before it became
        // read-only still sends it.
        match entered(&w, &visible, &readonly, found.readonly)? {
            Some(false) if key.is_none() => {}
            Some(true) => return Ok(()),
            _ => return Err(format!("The page has no element {path} any more")),
        }
        let (component, name) = input_target(&w, &receiver)?;
        let current = cc::value(doc, component, &name)?;
        let new = match kind {
            InputKind::Text | InputKind::Password => {
                if text_of(doc, &current) == value
                    || kind == InputKind::Password && value.is_empty()
                {
                    return Ok(());
                }
                // A value, never a formula: formulas read files, data sources and the
                // environment.
                seized_core::config_param_def::literal(doc, component, &name, value)?
            }
            InputKind::Check | InputKind::Toggle => Datum::Bool(value == "true"),
            InputKind::Combo | InputKind::Radio => {
                if value.is_empty() {
                    return Ok(());
                }
                let k: usize = value.parse().map_err(|_| format!("{value} is no choice"))?;
                choices(&w, values.as_deref(), component, &name)?
                    .into_iter()
                    .nth(k)
                    .map(|(_, d)| d)
                    .ok_or_else(|| format!("{value} is no choice"))?
            }
        };
        if new == current {
            return Ok(());
        }
        self.write_form_datum(component, &name, &new)
    }

    fn run_web_action(&mut self, instance: ObjectId, id: &str, path: &str) -> Result<(), String> {
        let Found { element, vars, .. } = self.web_element(instance, id, path)?;
        let Element::Action {
            name,
            arguments,
            readonly,
            visible,
            ..
        } = element
        else {
            return Err(format!("{path} is no action"));
        };
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let w = Walk {
            doc,
            this: instance,
            vars: vars.clone(),
        };
        match entered(&w, &visible, &readonly, false)? {
            Some(false) => {}
            Some(true) => return Err(format!("{name} is read-only")),
            None => return Err(format!("The page has no element {path} any more")),
        }
        self.run_form_action_with(instance, &name, &arguments, &vars, None)
    }
}

/// The renderer form pages open with on the desktop (ECU-002): `egui` or `html`.
pub const RENDERER_SETTING: &str = "user.configurator.form_renderer";

/// The desktop's listener for the browser renderer (ECU-002): on 127.0.0.1 only, every URL
/// carrying a random token so another user of the computer cannot drive the model.
pub struct LocalWeb {
    listener: Listener,
    pub port: u16,
    pub token: String,
}

impl AppState {
    /// The address of page `id` of `instance` in the browser renderer, opening the listener
    /// first if none is open.
    pub fn local_form_url(&mut self, instance: ObjectId, id: &str) -> Result<String, String> {
        if self.local_web.is_none() {
            let listener =
                Listener::bind("127.0.0.1:0", self.wake.clone()).map_err(|e| e.to_string())?;
            self.local_web = Some(LocalWeb {
                port: listener.address.port(),
                listener,
                token: uuid::Uuid::new_v4().simple().to_string(),
            });
        }
        let w = self.local_web.as_ref().expect("just opened");
        Ok(format!(
            "http://127.0.0.1:{}{}",
            w.port,
            local_path(instance, id, &w.token)
        ))
    }

    /// Answers the browser renderer's requests waiting now (from the frame loop): against the
    /// open model, as the window's own pages are.
    pub fn poll_local_web(&mut self) {
        loop {
            let Some(w) = &self.local_web else { return };
            let Some(mut incoming) = w.listener.next() else {
                return;
            };
            let r = match &incoming.request {
                Ok(req) => self.handle_local(req),
                Err(e) => Response::text(400, e),
            };
            let _ = write_response(&mut incoming.stream, &r);
        }
    }

    /// Answers request `req` of the browser renderer: `/form/<component>/<page>?token=…`.
    pub fn handle_local(&mut self, req: &Request) -> Response {
        let Some(token) = self.local_web.as_ref().map(|w| w.token.clone()) else {
            return Response::text(404, "Not found");
        };
        if !req.fields.iter().any(|(k, v)| k == "token" && *v == token) {
            return Response::text(403, "Forbidden");
        }
        let mut parts = req.path.trim_start_matches('/').splitn(3, '/');
        let (Some("form"), Some(component), Some(id)) = (parts.next(), parts.next(), parts.next())
        else {
            return Response::text(404, "Not found");
        };
        let Some(instance) = ObjectId::parse(component) else {
            return Response::text(404, "Not found");
        };
        let here = local_path(instance, id, &token);
        if req.method == "POST" {
            let errors = self.apply_web_post(instance, id, &req.fields);
            for e in errors {
                self.report_action_error(e);
            }
            return Response::redirect(&here);
        }
        let Some(doc) = self.config_doc() else {
            return Response::text(404, "The model is closed");
        };
        match render_page(doc, instance, id, &here, &[], "") {
            Ok(html) => Response::page(html),
            Err(e) => Response::text(404, &e),
        }
    }
}

/// `text` as one part of a URL's path.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The browser renderer's path of page `id` of `instance`.
fn local_path(instance: ObjectId, id: &str, token: &str) -> String {
    format!("/form/{}/{}?token={token}", instance.0, encode(id))
}

/// What the server variant is configured with (ECA-006, ECA-008, ECA-059).
#[derive(Debug, Clone, PartialEq)]
pub struct WebOptions {
    /// The application's name in the call URL `/<app>/main`.
    pub app: String,
    pub base_models: PathBuf,
    pub session_models: PathBuf,
    /// The model's file name without `.sscm`.
    pub model: String,
    /// The project component holding the initial form, by absolute name.
    pub component: String,
    /// The initial form's id.
    pub form: String,
    /// The scheme and host download links carry (`https://configurator.example.com`).
    pub alias: Option<String>,
    /// Seconds a session may stay idle.
    pub idle: Duration,
    /// How many sessions may be open.
    pub max_sessions: usize,
    /// The configuration folder the sessions' engines use.
    pub config: PathBuf,
}

impl WebOptions {
    /// The options of startup file options `web` (ADR-0187), the engines' configuration folder
    /// `config`: base and session folders, model, component and form are required.
    pub fn from_startup(
        web: &seized_core::startup::WebStartup,
        config: PathBuf,
    ) -> Result<WebOptions, String> {
        let need = |v: &Option<String>, what: &str| {
            v.clone()
                .ok_or_else(|| format!("-Dconfigurator.{what} is required"))
        };
        Ok(WebOptions {
            app: web.app.clone().unwrap_or_else(|| "web".into()),
            base_models: web
                .base_models
                .clone()
                .ok_or("-Dconfigurator.base_models is required")?,
            session_models: web
                .session_models
                .clone()
                .ok_or("-Dconfigurator.session_models is required")?,
            model: need(&web.model, "web_model")?,
            component: need(&web.component, "web_component")?,
            form: need(&web.form, "web_form")?,
            alias: web.download_alias.clone(),
            idle: Duration::from_secs(web.idle_seconds.unwrap_or(1800)),
            max_sessions: web.max_sessions.unwrap_or(50),
            config,
        })
    }
}

struct Session {
    /// On the heap: the whole program's state is large, and the map moves its entries over the
    /// stack.
    state: Box<AppState>,
    file: PathBuf,
    instance: ObjectId,
    last: Instant,
    /// Whether its visitor has sent anything yet.
    used: bool,
    messages: Vec<String>,
}

/// The most a browser sends with a form.
const MAX_FORM: usize = 1 << 20;

/// The server variant (ECA-005): sessions with their own model copies.
pub struct WebConfigurator {
    pub options: WebOptions,
    sessions: BTreeMap<String, Session>,
}

impl WebConfigurator {
    pub fn new(options: WebOptions) -> Result<Self, String> {
        let base = options.base_models.join(format!("{}.sscm", options.model));
        if !base.is_file() {
            return Err(format!("{}: no base model", base.display()));
        }
        std::fs::create_dir_all(&options.session_models)
            .map_err(|e| format!("{}: {e}", options.session_models.display()))?;
        remove_leftovers(&options);
        Ok(WebConfigurator {
            options,
            sessions: BTreeMap::new(),
        })
    }

    /// The open sessions' model files.
    pub fn session_files(&self) -> Vec<PathBuf> {
        self.sessions.values().map(|s| s.file.clone()).collect()
    }

    fn main_path(&self) -> String {
        format!("/{}/main", self.options.app)
    }

    /// Ends the sessions idle since before `now - idle`, removing their files.
    fn expire(&mut self, now: Instant) {
        let idle = self.options.idle;
        let gone: Vec<String> = self
            .sessions
            .iter()
            .filter(|(_, s)| now.duration_since(s.last) > idle)
            .map(|(k, _)| k.clone())
            .collect();
        for k in gone {
            self.end(&k);
        }
    }

    /// Ends session `id`, removing its files.
    fn end(&mut self, id: &str) {
        if let Some(s) = self.sessions.remove(id) {
            // The engine lets go of the model before its folder goes.
            let dir = s.file.parent().map(Path::to_path_buf);
            drop(s);
            if let Some(dir) = dir {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    /// Makes room for one more session. When all are taken, the one idle longest whose visitor
    /// has sent nothing gives way: it holds nothing to lose, and programs that only look at the
    /// address cannot keep visitors out. False when every session is in use.
    fn make_room(&mut self) -> bool {
        while self.sessions.len() >= self.options.max_sessions {
            let Some(k) = self
                .sessions
                .iter()
                .filter(|(_, s)| !s.used)
                .min_by_key(|(_, s)| s.last)
                .map(|(k, _)| k.clone())
            else {
                return false;
            };
            self.end(&k);
        }
        true
    }

    /// A new session: a copy of the base model in a folder of its own below the session
    /// folder (its generated files go beside it), opened in an engine of its own on the initial
    /// form's component.
    fn open_session(&mut self, now: Instant) -> Result<String, String> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let o = &self.options;
        let base = o.base_models.join(format!("{}.sscm", o.model));
        let dir = o.session_models.join(&id);
        let opened = Self::open_copy(o, &base, &dir);
        let (state, file, instance) = opened.inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&dir);
        })?;
        self.sessions.insert(
            id.clone(),
            Session {
                state,
                file,
                instance,
                last: now,
                used: false,
                messages: Vec::new(),
            },
        );
        Ok(id)
    }

    /// The base model copied to `dir` and opened, and the initial form's component in it.
    fn open_copy(
        o: &WebOptions,
        base: &Path,
        dir: &Path,
    ) -> Result<(Box<AppState>, PathBuf, ObjectId), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = dir.join(format!("{}.sscm", o.model));
        std::fs::copy(base, &file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut state = Box::new(AppState::with_config(
            Box::new(seized_store::project_file::SystemEnv),
            seized_store::settings_store::ConfigDirs::at(&o.config),
        ));
        state.begin_seats(&crate::seats::Start {
            silent: true,
            ..Default::default()
        });
        state.need_module(seized_core::features::CONFIGURATOR)?;
        state.open_config_model(&file)?;
        let doc = state
            .config_doc()
            .ok_or("The session's model did not open")?;
        let instance = seized_core::config_action::named(doc, &o.component)
            .filter(|c| c.class == cc::INSTANCE_CLASS)
            .map(|c| c.id)
            .ok_or_else(|| format!("There is no project component {}", o.component))?;
        Ok((state, file, instance))
    }

    /// Answers `req` at time `now`. A fault in the program costs the session it happened in,
    /// not everyone's.
    pub fn handle(&mut self, req: &Request, now: Instant) -> Response {
        let answered =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.answer(req, now)));
        let mut r = answered.unwrap_or_else(|_| {
            if let Some(id) = &req.session {
                self.end(id);
            }
            Response::text(500, "The request failed. Start again.")
        });
        r.headers
            .push(("X-Content-Type-Options".into(), "nosniff".into()));
        r
    }

    fn answer(&mut self, req: &Request, now: Instant) -> Response {
        self.expire(now);
        if !matches!(req.method.as_str(), "GET" | "POST") {
            return Response::text(405, "Only GET and POST");
        }
        if req.body.len() > MAX_FORM {
            return Response::text(400, "The form is too long");
        }
        let main = self.main_path();
        let download = format!("/{}/download/", self.options.app);
        if req.path == main {
            return self.answer_main(req, &main, now);
        }
        let Some(name) = req.path.strip_prefix(&download) else {
            return Response::text(404, "Not found");
        };
        let Some(s) = req
            .session
            .as_ref()
            .and_then(|id| self.sessions.get_mut(id))
        else {
            return Response::text(403, "The session has ended");
        };
        s.last = now;
        // Only a file the page lists, so the name leads nowhere else.
        let output = s.state.config_base_dir().join("output");
        if !output_files(&output).iter().any(|f| f == name) {
            return Response::text(404, "No such file");
        }
        match std::fs::read(output.join(name)) {
            Ok(body) => Response {
                status: 200,
                content_type: "application/octet-stream".into(),
                headers: vec![
                    ("Content-Disposition".into(), attachment(name)),
                    ("Cache-Control".into(), "no-store".into()),
                ],
                body,
            },
            Err(e) => failure(&format!("{name}: {e}")),
        }
    }

    fn answer_main(&mut self, req: &Request, main: &str, now: Instant) -> Response {
        let known = req
            .session
            .as_ref()
            .filter(|s| self.sessions.contains_key(*s));
        let (id, new) = match known {
            Some(id) => (id.clone(), false),
            None if !self.make_room() => {
                return Response::text(503, "Too many visitors. Try again later.");
            }
            None => match self.open_session(now) {
                Ok(id) => (id, true),
                Err(e) => return failure(&e),
            },
        };
        let mut r = if req.method == "POST" {
            let s = self.sessions.get_mut(&id).expect("just found");
            s.used = true;
            s.messages = s
                .state
                .apply_web_post(s.instance, &self.options.form, &req.fields);
            if s.state.config_model_dirty()
                && let Err(e) = s.state.save_model()
            {
                s.messages.push(e);
            }
            // Where the server keeps its files is no visitor's business.
            let folder = self.options.session_models.join(&id).display().to_string();
            for m in &mut s.messages {
                *m = m.replace(&folder, "");
            }
            Response::redirect(main)
        } else {
            self.page(&id)
        };
        if let Some(s) = self.sessions.get_mut(&id) {
            s.last = now;
        }
        if new {
            // Behind an https address the cookie, which is the whole key to a session, must
            // not go over a connection others can read.
            let secure = match &self.options.alias {
                Some(a) if a.starts_with("https:") => "; Secure",
                _ => "",
            };
            r.headers.push((
                "Set-Cookie".into(),
                format!(
                    "seized_session={id}; Path=/{}; HttpOnly; SameSite=Lax{secure}",
                    self.options.app
                ),
            ));
        }
        r
    }

    fn page(&mut self, id: &str) -> Response {
        let o = &self.options;
        let s = self.sessions.get_mut(id).expect("checked");
        let messages = std::mem::take(&mut s.messages);
        // ECA-059: the session's generated files, linked under the download alias.
        let files = output_files(&s.state.config_base_dir().join("output"));
        let host = o.alias.clone().unwrap_or_default();
        let host = host.trim_end_matches('/');
        let links: String = files
            .iter()
            .map(|n| {
                format!(
                    "<li><a href=\"{}/{}/download/{}\">{}</a></li>",
                    escape(host),
                    escape(&o.app),
                    n.split('/').map(encode).collect::<Vec<_>>().join("/"),
                    escape(n)
                )
            })
            .collect();
        let extra = if links.is_empty() {
            String::new()
        } else {
            format!("<h2>Downloads</h2><ul>{links}</ul>")
        };
        let doc = match s.state.config_doc() {
            Some(d) => d,
            None => return Response::text(500, "The session's model is closed"),
        };
        match render_page(
            doc,
            s.instance,
            &o.form,
            &format!("/{}/main", o.app),
            &messages,
            &extra,
        ) {
            Ok(html) => Response::page(html),
            Err(e) => failure(&e),
        }
    }
}

/// The answer to a fault of the server: the reason goes to its log, as it may name files.
fn failure(reason: &str) -> Response {
    eprintln!("seized-schematic: web configurator: {reason}");
    Response::text(
        500,
        "The configurator cannot show this page. Its log says why.",
    )
}

/// The files below `dir` as paths relative to it with `/`, in order. Links are left out: they
/// could lead out of the folder.
fn output_files(dir: &Path) -> Vec<String> {
    fn collect(dir: &Path, below: &str, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let (Ok(ty), Ok(name)) = (e.file_type(), e.file_name().into_string()) else {
                continue;
            };
            if ty.is_dir() {
                collect(&e.path(), &format!("{below}{name}/"), out);
            } else if ty.is_file() {
                out.push(format!("{below}{name}"));
            }
        }
    }
    let mut out = Vec::new();
    collect(dir, "", &mut out);
    out.sort();
    out
}

/// The header saving a download under the last part of `path`. The plain name is for old
/// browsers and takes no character that could end it.
fn attachment(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let plain: String = name
        .chars()
        .map(|c| match c {
            ' '..='~' if c != '"' && c != '\\' => c,
            _ => '_',
        })
        .collect();
    format!(
        "attachment; filename=\"{plain}\"; filename*=UTF-8''{}",
        encode(name)
    )
}

/// Removes the session folders an earlier run left when it was stopped. The folder of the
/// session models belongs to one service; only folders named as sessions and holding a copy of
/// the model go.
fn remove_leftovers(o: &WebOptions) {
    let model = format!("{}.sscm", o.model);
    for e in std::fs::read_dir(&o.session_models)
        .into_iter()
        .flatten()
        .flatten()
    {
        let named = e
            .file_name()
            .to_str()
            .is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit()));
        if named && e.file_type().is_ok_and(|t| t.is_dir()) && e.path().join(&model).is_file() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// `%XX` and `+` decoded.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut k = 0;
    while k < bytes.len() {
        let hex = bytes
            .get(k + 1..k + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[k], hex) {
            (b'+', _) => out.push(b' '),
            (b'%', Some(b)) => {
                out.push(b);
                k += 2;
            }
            (b, _) => out.push(b),
        }
        k += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The fields of `application/x-www-form-urlencoded` text.
pub fn form_fields(text: &str) -> Vec<(String, String)> {
    text.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (decode(k), decode(v)),
            None => (decode(p), String::new()),
        })
        .collect()
}

/// The longest request line and headers together, and the longest body, a request may have:
/// they are read before anything is known about who sends them.
const MAX_HEAD: u64 = 64 << 10;
const MAX_BODY: usize = 16 << 20;

/// Reads one HTTP/1.1 request from `stream`.
pub fn read_request(stream: &mut impl Read) -> Result<Request, String> {
    let mut reader = BufReader::new(stream).take(MAX_HEAD);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    let mut parts = line.split_whitespace();
    let method = parts.next().ok_or("No request")?.to_string();
    let target = parts.next().ok_or("No request target")?.to_string();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).map_err(|e| e.to_string())? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = h.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    if reader.limit() == 0 {
        return Err("The request's headers are too long".into());
    }
    let header = |n: &str| {
        headers
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.as_str())
    };
    let length: usize = header("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let session = header("cookie").and_then(|c| {
        c.split(';')
            .filter_map(|c| c.trim().split_once('='))
            .find(|(k, _)| *k == "seized_session")
            .map(|(_, v)| v.to_string())
    });
    // Form fields come from the query and from a form body; other bodies are kept as sent.
    let form_body =
        header("content-type").is_none_or(|t| t.starts_with("application/x-www-form-urlencoded"));
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let mut fields = form_fields(query);
    if length > MAX_BODY {
        return Err(format!("A request holds at most {MAX_BODY} bytes"));
    }
    // Memory grows with what arrives, not with what the header promises.
    let mut body = Vec::new();
    reader.set_limit(length as u64);
    reader.read_to_end(&mut body).map_err(|e| e.to_string())?;
    if body.len() < length {
        return Err("The request ended early".into());
    }
    if form_body {
        fields.extend(form_fields(&String::from_utf8_lossy(&body)));
    }
    Ok(Request {
        method,
        path: decode(path),
        fields,
        session,
        headers,
        body,
    })
}

/// Writes `r` to `stream`.
pub fn write_response(stream: &mut impl Write, r: &Response) -> std::io::Result<()> {
    let reason = match r.status {
        200 => "OK",
        303 => "See Other",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        r.status,
        r.content_type,
        r.body.len()
    );
    for (k, v) in &r.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&r.body)
}

/// Serves `web` on `addr` until the process ends, one request at a time (ADR-0187).
pub fn serve(web: &mut WebConfigurator, addr: std::net::SocketAddr) -> Result<(), String> {
    let listener = Listener::bind(addr, Default::default()).map_err(|e| format!("{addr}: {e}"))?;
    eprintln!(
        "seized-schematic: web configurator on http://{addr}/{}/main",
        web.options.app
    );
    while let Some(mut incoming) = listener.wait() {
        let r = match &incoming.request {
            Ok(req) => web.handle(req, Instant::now()),
            Err(e) => Response::text(400, e),
        };
        let _ = write_response(&mut incoming.stream, &r);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::config_model::{self as cm, AssemblyKind};
    use seized_store::config_model_store::ModelDb;

    const FORM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis><form id="start" title="Motor &amp; drive">
  <label text="'Place: ' + $Place"/>
  <group title="Settings">
    <line><label>Place</label><input id="Place" receiver="parameter('Place')"/></line>
    <input type="toggle" id="On" text="Power" receiver="parameter('On')"/>
    <input type="combo" id="Dir" receiver="parameter('Dir')" values="North, East, South"/>
  </group>
  <action name="config.set_value" arguments="'P.M1', 'Place', 'Pressed'" type="button">Press</action>
  <progressBar type="both"/>
</form></uis>"#;

    /// A base model `<dir>/Plant.sscm`: class L.Motor with Place, On and Dir and the form,
    /// project P with motor M1.
    fn base_model(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        let mut m = ModelDb::create(&dir.join("Plant.sscm")).unwrap();
        let commit = |m: &mut ModelDb, cs| m.session.commit("t", cs).unwrap();
        let (l, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        commit(&mut m, cs);
        let (motor, c) = cc::add_class(&m.session.doc, l, "Motor", cc::MECHATRONIC, &[]).unwrap();
        commit(&mut m, vec![c]);
        let mut cs = cc::set_levels(motor, &[], true);
        for (n, ty, v) in [
            ("Place", "String", "Hall"),
            ("On", "Boolean", "false"),
            ("Dir", "String", "North"),
        ] {
            let doc = {
                let mut d = m.session.doc.clone();
                seized_core::command::apply_raw(&mut d, cs.clone());
                d
            };
            cs.push(cc::add_parameter(&doc, motor, n, ty, "", v).unwrap().1);
        }
        cs.push(cfm::set_form_ui(motor, FORM));
        commit(&mut m, cs);
        let (p, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        commit(&mut m, cs);
        let root = cm::mechatronic_root_of(&m.session.doc, p).unwrap();
        let (_, cs) = cc::instantiate(&m.session.doc, root, "L.Motor", "M1", None).unwrap();
        commit(&mut m, cs);
        m.save().unwrap();
    }

    fn web(tmp: &Path) -> WebConfigurator {
        base_model(&tmp.join("base"));
        WebConfigurator::new(WebOptions {
            app: "web".into(),
            base_models: tmp.join("base"),
            session_models: tmp.join("sessions"),
            model: "Plant".into(),
            component: "P.M1".into(),
            form: "start".into(),
            alias: Some("https://configurator.example.com".into()),
            idle: Duration::from_secs(60),
            max_sessions: 3,
            config: tmp.join("config"),
        })
        .unwrap()
    }

    fn get(path: &str, session: Option<&str>) -> Request {
        Request {
            method: "GET".into(),
            path: path.into(),
            fields: Vec::new(),
            session: session.map(String::from),
            ..Request::default()
        }
    }

    fn cookie(r: &Response) -> String {
        let c = &r.headers.iter().find(|(k, _)| k == "Set-Cookie").unwrap().1;
        c.trim_start_matches("seized_session=")
            .split(';')
            .next()
            .unwrap()
            .to_string()
    }

    #[test]
    fn a_browser_session_gets_its_model_and_the_initial_form() {
        // ECA-005 AC, ECA-008 AC: the call URL shows the configured initial form. ECA-006 AC:
        // a connecting browser creates a session file.
        let tmp = tempfile::tempdir().unwrap();
        let mut w = web(tmp.path());
        let t0 = Instant::now();
        let r = w.handle(&get("/web/main", None), t0);
        assert_eq!(r.status, 200, "{}", r.body_text());
        let html = r.body_text();
        assert!(html.contains("<h1>Motor &amp; drive</h1>"), "{html}");
        assert!(html.contains("Place: Hall"), "{html}");
        assert!(html.contains("value=\"Hall\""), "{html}");
        assert!(
            html.contains("<option value=\"0\" selected>North</option>"),
            "{html}"
        );
        assert!(html.contains(">Press</button>"), "{html}");
        assert!(
            html.contains("shown in the desktop program only"),
            "the progress bar"
        );
        let id = cookie(&r);
        let files = w.session_files();
        assert_eq!(files.len(), 1);
        assert!(files[0].starts_with(tmp.path().join("sessions")) && files[0].exists());
        // The same browser keeps its session; another gets its own.
        assert!(
            !w.handle(&get("/web/main", Some(&id)), t0)
                .headers
                .iter()
                .any(|(k, _)| k == "Set-Cookie")
        );
        w.handle(&get("/web/main", None), t0);
        assert_eq!(w.session_files().len(), 2);
        // Posting writes the inputs into the session's model only, and runs a pressed action.
        let post = |fields: &[(&str, &str)]| Request {
            method: "POST".into(),
            path: "/web/main".into(),
            fields: fields
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            session: Some(id.clone()),
            ..Request::default()
        };
        let r = w.handle(
            &post(&[
                ("i:1.0.1", "Lab"),
                ("i:1.1", "false"),
                ("i:1.1", "true"),
                ("i:1.2", "2"),
            ]),
            t0,
        );
        assert_eq!(r.status, 303);
        let html = w.handle(&get("/web/main", Some(&id)), t0).body_text();
        assert!(html.contains("Place: Lab"), "{html}");
        assert!(html.contains("checked"), "{html}");
        assert!(
            html.contains("<option value=\"2\" selected>South</option>"),
            "{html}"
        );
        w.handle(&post(&[("a:2", "")]), t0);
        let html = w.handle(&get("/web/main", Some(&id)), t0).body_text();
        assert!(html.contains("Place: Pressed"), "{html}");
        let base = ModelDb::open(&tmp.path().join("base/Plant.sscm"), true).unwrap();
        let m1 = seized_core::config_action::named(&base.session.doc, "P.M1")
            .unwrap()
            .id;
        assert_eq!(
            cc::value(&base.session.doc, m1, "Place").unwrap(),
            Datum::Str("Hall".into())
        );
        // A bad value is reported on the page, not lost.
        w.handle(&post(&[("i:1.2", "9")]), t0);
        assert!(
            w.handle(&get("/web/main", Some(&id)), t0)
                .body_text()
                .contains("9 is no choice")
        );
        // ECA-059 AC: download links carry the alias host.
        let out = files[0].parent().unwrap().join("output").join("P");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("order.pdf"), b"%PDF").unwrap();
        let html = w.handle(&get("/web/main", Some(&id)), t0).body_text();
        assert!(
            html.contains("href=\"https://configurator.example.com/web/download/P/order.pdf\""),
            "{html}"
        );
        let file = w.handle(&get("/web/download/P/order.pdf", Some(&id)), t0);
        assert_eq!(
            (file.status, file.body.as_slice()),
            (200, b"%PDF".as_slice())
        );
        assert_eq!(
            w.handle(&get("/web/download/../Plant.sscm", Some(&id)), t0)
                .status,
            404
        );
        assert_eq!(
            w.handle(&get("/web/download/P/order.pdf", None), t0).status,
            403
        );
        // Idle sessions end and their files go.
        w.handle(&get("/web/other", None), t0 + Duration::from_secs(120));
        assert!(w.session_files().is_empty());
        assert!(!files[0].exists());
    }

    /// A form whose elements a visitor must not reach, whatever the browser sends.
    const GUARDED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis><form id="start" title="Guarded">
  <input id="Free" receiver="parameter('Place')"/>
  <group title="Fixed" readonly="true"><input id="Fixed" receiver="parameter('Dir')"/></group>
  <group title="Hidden" visible="false">
    <input id="Hidden" receiver="parameter('Dir')"/>
    <action name="config.set_value" arguments="'P.M1', 'Dir', 'Pressed'" type="button">Press</action>
  </group>
  <action name="config.set_value" arguments="'P.M1', 'Dir', 'Pressed'" type="button" visible="false">Press</action>
  <input type="password" id="Secret" receiver="parameter('Place')"/>
  <browser url="=$Place"/>
</form></uis>"#;

    #[test]
    fn a_browser_changes_only_what_the_page_lets_it() {
        // T14.27, ADR-0293: posts are not limited to what the page drew.
        let tmp = tempfile::tempdir().unwrap();
        let mut w = web(tmp.path());
        let file = tmp.path().join("base/Plant.sscm");
        let mut m = ModelDb::open(&file, false).unwrap();
        let motor = seized_core::config_action::named(&m.session.doc, "L.Motor")
            .unwrap()
            .id;
        m.session
            .commit("t", vec![cfm::set_form_ui(motor, GUARDED)])
            .unwrap();
        m.save().unwrap();
        drop(m);
        let t0 = Instant::now();
        let r = w.handle(&get("/web/main", None), t0);
        let id = cookie(&r);
        let value = |w: &WebConfigurator, name: &str| {
            let s = &w.sessions[&id];
            cc::value(s.state.config_doc().unwrap(), s.instance, name).unwrap()
        };
        let post = |w: &mut WebConfigurator, k: &str, v: &str| {
            let r = w.handle(
                &Request {
                    method: "POST".into(),
                    path: "/web/main".into(),
                    fields: vec![(k.into(), v.into())],
                    session: Some(id.clone()),
                    ..Request::default()
                },
                t0,
            );
            assert_eq!(r.status, 303);
            w.handle(&get("/web/main", Some(&id)), t0).body_text()
        };
        for field in ["i:1.0", "i:2.0", "a:2.1", "a:3"] {
            post(&mut w, field, "South");
            assert_eq!(value(&w, "Dir"), Datum::Str("North".into()), "{field}");
        }
        // Typed text is a value, not a formula.
        let html = post(&mut w, "i:0", "=env('PATH')");
        assert_eq!(value(&w, "Place"), Datum::Str("=env('PATH')".into()));
        assert!(!html.contains("env('PATH')"), "escaped: {html}");
        // A password does not come back, and left alone it stays.
        assert!(
            html.contains("type=\"password\" name=\"i:4\" aria-label=\"Place\" placeholder=\"•")
        );
        post(&mut w, "i:4", "");
        assert_eq!(value(&w, "Place"), Datum::Str("=env('PATH')".into()));
        // An address a visitor typed is a link only when it leads to the web.
        let html = post(&mut w, "i:0", "javascript:alert(1)");
        assert!(
            html.contains("<span class=\"label\">javascript:alert(1)</span>"),
            "{html}"
        );
        let html = post(&mut w, "i:0", "https://example.com/a");
        assert!(html.contains("<a href=\"https://example.com/a\""), "{html}");
        // The page may run its own script only, and says so.
        let r = w.handle(&get("/web/main", Some(&id)), t0);
        let policy = &r
            .headers
            .iter()
            .find(|(k, _)| k == "Content-Security-Policy")
            .unwrap()
            .1;
        assert!(policy.contains(&script_hash()), "{policy}");
        assert_eq!(
            w.handle(
                &Request {
                    method: "PUT".into(),
                    ..get("/web/main", Some(&id))
                },
                t0
            )
            .status,
            405
        );
    }

    #[test]
    fn visitors_share_a_limited_number_of_sessions() {
        // T14.27, ADR-0293.
        let tmp = tempfile::tempdir().unwrap();
        // A folder an earlier run left goes; anything else in the folder stays.
        let left = tmp.path().join("sessions").join("0".repeat(32));
        let other = tmp.path().join("sessions").join("notes");
        std::fs::create_dir_all(&left).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(left.join("Plant.sscm"), "x").unwrap();
        let mut w = web(tmp.path());
        assert!(!left.exists() && other.exists());
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let post = |id: &str| Request {
            method: "POST".into(),
            ..get("/web/main", Some(id))
        };
        let first = cookie(&w.handle(&get("/web/main", None), t0));
        w.handle(&post(&first), at(1));
        let ids: Vec<String> = (2..6)
            .map(|n| cookie(&w.handle(&get("/web/main", None), at(n))))
            .collect();
        assert_eq!(w.session_files().len(), 3);
        assert!(w.sessions.contains_key(&first), "in use, so it stays");
        assert!(w.sessions.contains_key(&ids[3]) && !w.sessions.contains_key(&ids[0]));
        // All in use: the next visitor waits.
        for id in &ids[2..] {
            w.handle(&post(id), at(6));
        }
        assert_eq!(w.handle(&get("/web/main", None), at(7)).status, 503);
        // The cookie is the key to the session: https only behind an https address.
        w.end(&first);
        let r = w.handle(&get("/web/main", None), at(8));
        assert!(
            r.headers
                .iter()
                .any(|(k, v)| k == "Set-Cookie" && v.ends_with("; Secure"))
        );
    }

    #[test]
    fn a_fault_of_the_server_names_no_files() {
        let tmp = tempfile::tempdir().unwrap();
        let mut w = web(tmp.path());
        std::fs::remove_file(tmp.path().join("base/Plant.sscm")).unwrap();
        let r = w.handle(&get("/web/main", None), Instant::now());
        assert_eq!(r.status, 500);
        assert!(!r.body_text().contains("Plant"), "{}", r.body_text());
        assert_eq!(
            std::fs::read_dir(tmp.path().join("sessions"))
                .unwrap()
                .count(),
            0
        );
        assert_eq!(
            attachment("P/a\"b\n.pdf"),
            "attachment; filename=\"a_b_.pdf\"; filename*=UTF-8''a%22b%0A.pdf"
        );
    }

    #[test]
    fn a_converted_install_serves_from_its_startup_options() {
        // ECA-006 AC: the converted install creates a session file when a browser connects.
        let tmp = tempfile::tempdir().unwrap();
        base_model(&tmp.path().join("base"));
        let text = format!(
            "-vmargs\n-Dconfigurator.server_port=7171\n-Dconfigurator.base_models={0}/base\n-Dconfigurator.session_models={0}/sessions\n-Dconfigurator.web_model=Plant\n-Dconfigurator.web_component=P.M1\n-Dconfigurator.web_form=start\n",
            tmp.path().display()
        );
        let startup =
            seized_core::startup::Startup::of(&seized_core::startup::parse(&text), |_| None)
                .unwrap();
        let mut w = WebOptions::from_startup(&startup.web, tmp.path().join("config"))
            .and_then(WebConfigurator::new)
            .unwrap();
        assert_eq!(
            (w.options.app.as_str(), w.options.idle),
            ("web", Duration::from_secs(1800))
        );
        assert_eq!(
            w.handle(&get("/web/main", None), Instant::now()).status,
            200
        );
        assert!(w.session_files()[0].exists());
        // Missing options are named.
        let e = WebOptions::from_startup(
            &seized_core::startup::WebStartup::default(),
            tmp.path().into(),
        )
        .unwrap_err();
        assert!(e.contains("base_models"), "{e}");
    }

    #[test]
    fn the_html_renderer_shows_the_desktops_page_in_the_browser() {
        // ECU-002 AC: with the default renderer set to HTML no prompt appears and the page
        // renders in the browser; what the browser changes is the desktop's open model.
        let tmp = tempfile::tempdir().unwrap();
        base_model(tmp.path());
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                seized_core::value::Value::Text("empty".into()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("Plant.sscm"), false)
            .unwrap();
        let m1 = seized_core::config_action::named(s.config_doc().unwrap(), "P.M1")
            .unwrap()
            .id;
        s.settings
            .set(
                RENDERER_SETTING,
                seized_core::value::Value::Text("html".into()),
            )
            .unwrap();
        let tabs_before = crate::dock::config_form_tabs(&s.dock).len();
        s.open_config_form(m1, "start").unwrap();
        assert!(s.dialog.is_none(), "no prompt");
        assert_eq!(
            crate::dock::config_form_tabs(&s.dock).len(),
            tabs_before,
            "no tab"
        );
        let url = s.launch.clone().unwrap();
        assert!(url.starts_with("http://127.0.0.1:"), "{url}");
        let token = s.local_web.as_ref().unwrap().token.clone();
        let path = url.split_once("127.0.0.1:").unwrap().1;
        let path = &path[path.find('/').unwrap()..];
        let (p, q) = path.split_once('?').unwrap();
        let req = |method: &str, fields: Vec<(String, String)>| Request {
            method: method.into(),
            path: p.into(),
            fields,
            session: None,
            ..Request::default()
        };
        let html = s.handle_local(&req("GET", form_fields(q))).body_text();
        assert!(html.contains("Place: Hall"), "{html}");
        let mut f = form_fields(q);
        f.push(("i:1.0.1".into(), "Browser".into()));
        assert_eq!(s.handle_local(&req("POST", f)).status, 303);
        assert_eq!(
            cc::value(s.config_doc().unwrap(), m1, "Place").unwrap(),
            Datum::Str("Browser".into())
        );
        // Without the token, nothing.
        assert_eq!(s.handle_local(&req("GET", Vec::new())).status, 403);
        assert_eq!(token.len(), 32);
    }

    #[test]
    fn requests_are_read_from_http_and_answered() {
        let raw = b"POST /web/main?x=1 HTTP/1.1\r\nHost: h\r\nCookie: a=b; seized_session=abc\r\nContent-Length: 19\r\n\r\ni%3A0=a+b%26c&a%3A1";
        let r = read_request(&mut &raw[..]).unwrap();
        assert_eq!(r.method, "POST");
        assert_eq!(r.path, "/web/main");
        assert_eq!(r.session.as_deref(), Some("abc"));
        assert_eq!(
            r.fields,
            [
                ("x".into(), "1".into()),
                ("i:0".into(), "a b&c".into()),
                ("a:1".into(), String::new())
            ]
        );
        let mut out = Vec::new();
        write_response(&mut out, &Response::redirect("/web/main")).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 303 See Other\r\n"));
        assert!(text.contains("Location: /web/main\r\n"));
        assert_eq!(
            escape("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }
}
