// The project generator in the browser (T14.31, ADR-0309; spec BLD-001, BLD-023, BLD-024):
// library, project, configurator, questions. The server works the questions out; the page keeps
// the answers, for this tab.
"use strict";

(() => {
  const { T, L, h, json, attempt, button, check, choice, field, form, dialog } = Shell;
  const main = document.getElementById("main");
  const ROOT = "/generator/libraries";
  const STEPS = [L("Library"), L("Project"), L("Configurator"), L("Configuration")];
  /** The structure identifiers of macros. */
  const BLOCKS = {
    page_object_identifier: L("Object identifier"),
    functional_assignment: L("Functional assignment"), function_designation: L("Function designation"),
    installation_site: L("Installation site"), location_designation: L("Location designation"),
    document_type: L("Document type"), user_defined_structure: L("User-defined structure"),
  };

  let libraries = [], folders = [], items = [], configurators = [];
  let step = 0, library = null, version = null, target = null, configurator = null;
  /** The questionnaire with the answers it is for. */
  let asked = null;
  let mandatoryOnly = false, messages = [], run = { progress: "Idle", last: null };
  /** Forms and lists of macros the person closed or opened, by their place. */
  const folded = new Map();

  const stores = () => Boolean(Shell.organization()?.roles.DataManagement);
  const designs = () => Shell.organization()?.roles.Typicals === "Designer";
  const nameOf = (v) => v.number === null ? T("Editing version")
    : v.published ? T("Version {}", v.number) : T("Version {} (not published)", v.number);

  /** The path of folder `id`. */
  function pathOf(id) {
    const out = [];
    for (let f = folders.find((x) => x.id === id); f; f = folders.find((x) => x.id === f.parent)) out.unshift(f.name);
    return out.join(" / ");
  }
  const stem = (name) => name.replace(/\.[^.]+$/, "");
  const targetName = () => !target ? "" : target.item ? stem(items.find((i) => i.id === target.item)?.name || "") : target.new.name;

  function keep() {
    Shell.keep("generator", library && JSON.stringify({ library: library.id, version, target, configurator, answers: asked && asked.answers }));
  }

  /** How far one can go: each step needs the one before. */
  const reached = () => !library ? 0 : !target ? 1 : !asked ? 2 : 3;

  function go(to) {
    step = Math.min(to, reached());
    keep();
    draw();
    main.focus();
  }

  // ---- Step 1: the library ----

  function libraryStep() {
    return [libraries.map((l) => h("section", { className: "card" }, h("h2", {}, l.name),
      l.description && h("p", { className: "lines" }, l.description),
      h("div", { className: "tools" }, l.versions.map((v) => button(nameOf(v), () => attempt(async () => {
        const found = await json("GET", ROOT + "/" + l.id + "/configurators?language=" + Shell.language() + (v.number === null ? "" : "&version=" + v.number));
        if (library !== l || version !== v.number) [asked, configurator, messages] = [null, null, []];
        [library, version, configurators] = [l, v.number, found];
        go(1);
      }), library === l && version === v.number ? "main" : "")),
      designs() && button(T("Stop sharing…"), () => attempt(async () => {
        if (!(await Shell.sure(T("Stop sharing"), T("{} goes from the server for everyone. The library in the desktop program stays.", l.name), T("Stop sharing")))) return;
        await json("DELETE", ROOT + "/" + l.id);
        if (library === l) [library, asked, configurator] = [null, null, null];
        await lists();
        go(0);
      }), "danger")))),
    !libraries.length && h("p", { className: "muted" }, designs()
      ? T("Nobody shares a library yet. Write one in the project generator of the desktop program and share it there.")
      : T("There is no published library yet."))];
  }

  // ---- Step 2: the project ----

  function projectStep() {
    if (!stores()) return h("p", {}, T("The projects are in data management, where you have no role. An administrator of your organization gives it."));
    const byPath = (a, b) => (pathOf(a.folder) + a.name).localeCompare(pathOf(b.folder) + b.name);
    const projects = items.filter((i) => i.kind === "Project" && !i.format).sort(byPath);
    const templates = items.filter((i) => i.kind === "File" && /\.sschb$/i.test(i.name)).sort(byPath);
    const option = (i) => choice(i.id, pathOf(i.folder) + " / " + stem(i.name));
    const now = target && target.new;
    return h("div", { className: "columns even" },
      h("section", { className: "card" }, h("h2", {}, T("A project there is")),
        projects.length ? form({}, T("Continue"), (v) => { target = { item: v.item }; go(2); },
          field(T("Project"), { name: "item" }, ...projects.map((i) => choice(i.id, pathOf(i.folder) + " / " + stem(i.name), target?.item === i.id))))
          : h("p", { className: "muted" }, T("There are no projects."))),
      h("section", { className: "card" }, h("h2", {}, T("A new project")),
        folders.length ? form({}, T("Continue"), (v) => { target = { new: { name: v.name.trim(), folder: v.folder, template: v.template || null } }; go(2); },
          field(T("Name"), { name: "name", required: true, maxLength: 200, value: now ? now.name : "" }),
          field(T("Folder"), { name: "folder" }, ...folders.map((f) => [pathOf(f.id), f.id]).sort().map(([path, id]) => choice(id, path, now?.folder === id))),
          field(T("Template"), { name: "template" }, choice("", T("Empty project")), ...templates.map(option)),
          h("p", { className: "muted" }, T("Templates are the basic projects (.sschb) in data management.")))
          : h("p", { className: "muted" }, T("There is no folder yet. Add one in data management."))));
  }

  // ---- Step 3: the configurator ----

  function configuratorStep() {
    return h("ul", { className: "list" }, configurators.map((c) => h("li", {},
      h("button", { type: "button", disabled: c.desktop_only, "aria-current": c.name === configurator ? "true" : undefined, onclick: () => attempt(async () => {
        if (configurator !== c.name || !asked) {
          asked = await questions({ configurator: c.name });
          messages = [];
        }
        configurator = c.name;
        go(3);
      }) }, c.label, c.desktop_only && h("small", {}, T("Makes layout spaces or runs scripts: only in the desktop program"))))),
    !configurators.length && h("li", { className: "none" }, T("The library has no configurator.")));
  }

  // ---- Step 4: the questions ----

  const questions = (more) => json("POST", ROOT + "/" + library.id + "/questions",
    { version, configurator, language: Shell.language(), mandatory_only: mandatoryOnly, ...more });

  let turn = Promise.resolve();
  /** Changes the answers, one after the other: each builds on the one before. */
  function change(more) {
    turn = turn.then(() => attempt(async () => {
      try {
        asked = await questions({ answers: asked.answers, ...more });
        if (more.file) messages = asked.messages.length ? asked.messages : [T("All answers of {} are taken over.", more.file.name)];
        keep();
      } finally {
        draw();
      }
    }));
  }

  /** An input that tells what was typed once, when it is left or Enter is pressed. */
  function typed(key, value, props, tell) {
    const input = h("input", { ...props, value, "data-key": key, onblur: () => send(), onkeydown: (e) => { if (e.key === "Enter") send(); } });
    input.dataset.told = value;
    function send() {
      if (input.value === input.dataset.told || !input.isConnected) return;
      input.dataset.told = input.value;
      tell(input.value);
    }
    return input;
  }

  function count(key, element, have, tell) {
    return h("span", { className: "instances" }, typed(key, String(have), { type: "number", min: 1, step: 1, "aria-label": T("Instances of {}", element) },
      (v) => { if (/^[1-9]\d*$/.test(v)) tell(Number(v)); else draw(); }),
    button("+", () => tell(have + 1), "small"), have > 1 && button("−", () => tell(have - 1), "small"));
  }

  /** A part to open and close, which stays so when the questions are drawn again. */
  function part(key, open, title, ...what) {
    return h("details", { open: folded.get(key) ?? open, ontoggle: (e) => folded.set(key, e.target.open) }, h("summary", {}, title), ...what);
  }

  function question(spot, at, f) {
    const key = at + "/v/" + f.name, value = f.value || "";
    const tell = (text) => change({ change: { Value: { spot, name: f.name, text } } });
    return h("label", {}, f.label + (f.mandatory ? " *" : ""), f.selection.length
      ? h("select", { "data-key": key, onchange: (e) => tell(e.target.value) }, !f.selection.includes(value) && choice(value, value, true),
        f.selection.map((s) => choice(s, s, s === value)))
      : typed(key, value, {}, tell));
  }

  function macros(spot, at, list) {
    const blocks = asked.blocks;
    return part(at + "/m", false, T("Macros"), h("div", { className: "scroll" }, h("table", {},
      h("thead", {}, h("tr", {}, h("th", {}, T("Macro")), blocks.map((block) => h("th", {}, T(BLOCKS[block]))))),
      h("tbody", {}, list.map((m) => h("tr", {},
        h("td", {}, check(m.file, { "data-key": at + "/m/" + m.key, checked: Boolean(m.included), disabled: !m.toggle,
          onchange: (e) => change({ change: { Macro: { spot, key: m.key, include: e.target.checked } } }) })),
        blocks.map((block) => h("td", {}, m.fixed.includes(block) ? h("small", {}, T("fixed"))
          : typed(at + "/m/" + m.key + "/" + block, m.structure[block] || "", { "aria-label": m.file + ": " + T(BLOCKS[block]), size: 8 },
            (text) => change({ change: { Structure: { spot, key: m.key, block, text } } }))))))))));
  }

  function instances(element, many, all) {
    return all.map((f, n) => {
      const at = JSON.stringify(f.spot);
      const what = [f.fields.length > 0 && h("div", { className: "fields" }, f.fields.map((q) => question(f.spot, at, q))),
        f.macros.length > 0 && macros(f.spot, at, f.macros),
        f.nested.map((e) => h("div", { className: "nested" }, h("div", { className: "tools" }, h("strong", {}, e.element),
          count(at + "/n/" + e.path, e.element, e.instances.length, (k) => change({ change: { Nested: { spot: f.spot, path: e.path, count: k } } }))),
        instances(e.element, true, e.instances)))];
      return many ? part(at, true, element + " " + (n + 1), ...what) : h("div", {}, ...what);
    });
  }

  function configurationStep() {
    const file = h("input", { type: "file", accept: ".xml,.xlsx", hidden: true, onchange: (e) => attempt(async () => {
      const f = e.target.files[0];
      if (!f) return;
      const url = await new Promise((resolve, reject) => {
        const r = new FileReader();
        r.onload = () => resolve(r.result);
        r.onerror = () => reject(r.error);
        r.readAsDataURL(f);
      });
      change({ file: { name: f.name, data: url.slice(url.indexOf(",") + 1) } });
    }) });
    const save = (xml) => attempt(() => Shell.save(ROOT + "/" + library.id + "/export", configurator + (xml ? ".xml" : ".xlsx"),
      { version, answers: asked.answers, language: Shell.language(), xml }));
    const busy = run.progress === "Running";
    return [h("div", { className: "tools" },
      check(T("Mandatory only"), { "data-key": "mandatory", checked: mandatoryOnly, onchange: (e) => { mandatoryOnly = e.target.checked; change({}); } }),
      button(T("Import answers…"), () => file.click()), file,
      button(T("Export answers (Excel)"), () => save(false)), button(T("Export answers (XML)"), () => save(true))),
    asked.form.map((e) => h("section", { className: "card" }, h("div", { className: "tools" },
      e.toggle ? check(e.element, { "data-key": "e/" + e.index, checked: e.included,
        onchange: (x) => change({ change: { Element: { element: e.index, include: x.target.checked } } }) }) : h("h2", {}, e.element),
      e.instantiable && count("i/" + e.index, e.element, e.instances.length, (k) => change({ change: { Instances: { element: e.index, count: k } } }))),
    instances(e.element, e.instantiable, e.instances))),
    !asked.form.length && h("p", { className: "muted" }, T("There is nothing to answer.")),
    h("div", { className: "actions" }, h("button", { type: "button", id: "generate", className: "main", disabled: busy, onclick: () => attempt(generate) },
      busy ? T("The project is being generated…") : T("Generate")))];
  }

  // ---- Generating ----

  async function generate() {
    await turn;
    messages = [];
    await json("POST", ROOT + "/" + library.id + "/generate", { version, answers: asked.answers, project: target });
    run.progress = "Running";
    draw();
    await follow();
  }

  /** Waits until the project is made and says how that went. */
  async function follow() {
    do {
      await new Promise((r) => setTimeout(r, 1000));
      run = await json("GET", "/generator/run");
    } while (run.progress === "Running");
    if (run.progress !== "Idle") {
      draw();
      throw new Error(run.progress.Failed);
    }
    await lists();
    // Generated again, it goes into the project there is now.
    target = { item: run.last.item };
    messages = run.last.messages;
    keep();
    draw();
    const item = items.find((i) => i.id === run.last.item);
    await dialog(T("{} is generated", run.last.project), (close) => [
      messages.length > 0 && h("ul", {}, messages.map((m) => h("li", {}, Shell.said(m)))),
      h("p", {}, h("a", { href: "/data/" + (item ? "#folder=" + item.folder : ""), onclick: () => close(true) }, T("Show it in data management")))],
    { cancel: T("Close") });
  }

  // ---- The page ----

  function draw() {
    // What is being typed while an answer comes back stays, and so does its place.
    const had = document.activeElement, key = main.contains(had) && had.dataset.key;
    const typing = key && had.matches("input:not([type=checkbox])") ? { value: had.value === had.dataset.told ? null : had.value, from: had.selectionStart, to: had.selectionEnd } : null;
    main.replaceChildren(h("h1", {}, T("Project generator")),
      h("div", { className: "tabs", role: "tablist" }, STEPS.map((s, n) => h("button", { type: "button", role: "tab", disabled: n > reached(),
        "aria-selected": String(n === step), onclick: () => go(n) }, n + 1 + ". " + T(s)))),
      h("p", { className: "muted" }, [library && T("Library") + ": " + library.name, target && T("Project") + ": " + targetName(),
        configurator && asked && T("Configurator") + ": " + (configurators.find((c) => c.name === configurator)?.label || configurator),
        T("Your role: {}", T(designs() ? "Designer" : "User"))].filter(Boolean).join(" · ")),
      h("div", { className: "stack" }, [libraryStep, projectStep, configuratorStep, configurationStep][step](),
        step === 3 && messages.length > 0 && h("section", { className: "card", role: "status" }, h("h2", {}, T("Messages")),
          h("ul", {}, messages.map((m) => h("li", {}, Shell.said(m)))))));
    const now = key && [...main.querySelectorAll("[data-key]")].find((e) => e.dataset.key === key);
    if (!now) return;
    now.focus();
    if (typing) {
      if (typing.value !== null) now.value = typing.value;
      if (typing.from !== null) now.setSelectionRange(typing.from, typing.to);
    }
  }

  async function lists() {
    libraries = await json("GET", ROOT);
    if (library) library = libraries.find((l) => l.id === library.id) || null;
    if (stores()) [folders, items] = await Promise.all([json("GET", "/folders"), json("GET", "/items")]);
  }

  /** Goes on where the tab was, as far as it is still there. */
  async function restore() {
    const was = JSON.parse(Shell.kept("generator") || "null");
    const l = was && libraries.find((x) => x.id === was.library);
    if (!l || !l.versions.some((v) => v.number === was.version)) return;
    configurators = await json("GET", ROOT + "/" + l.id + "/configurators?language=" + Shell.language() + (was.version === null ? "" : "&version=" + was.version));
    [library, version] = [l, was.version];
    if (was.target && (was.target.new ? folders.some((f) => f.id === was.target.new.folder) : items.some((i) => i.id === was.target.item))) target = was.target;
    if (was.answers) {
      configurator = was.configurator;
      // A library that changed meanwhile asks other questions.
      asked = await questions({ answers: was.answers }).catch(() => null);
      if (!asked) configurator = null;
    }
    step = reached();
  }

  Shell.page(main, async () => {
    await lists();
    run = await json("GET", "/generator/run");
    await restore();
    draw();
    if (run.progress === "Running") attempt(follow);
  });
})();
