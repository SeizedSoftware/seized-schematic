// Cloud parts databases (T14.31; spec CLD-038, CLD-039, PART-038): made, uploaded and
// downloaded, and their parts edited tab by tab. Every change is one revision of the database;
// a change made on one that somebody has changed since is refused.
"use strict";

(() => {
  const { T, L, h, json, attempt, button } = Shell;
  const main = document.getElementById("main");
  const MOST = 300;
  const TABS = [["Properties", L("Properties")], ["Templates", L("Function templates")],
    ["Accessories", L("Accessories")], ["Drilling", L("Manufacturing")]];
  let changes = false, databases = [], open = null, parts = [], placements = [], find = "";
  let sheet = null, tab = "Properties", editing = false, saving = null;

  const path = () => "/parts-databases/" + open.id;
  const nameOf = (p) => (p.variant ? p.number + " (" + p.variant + ")" : p.number);
  const which = (p) => "number=" + encodeURIComponent(p.number) + "&variant=" + encodeURIComponent(p.variant)
    + "&language=" + Shell.language();

  // ---- Databases (CLD-038) ----

  async function list() {
    databases = await json("GET", "/parts-databases");
  }

  const create = () => Shell.dialog(T("New parts database"), (close) => Shell.form({}, T("Create"), async (values) => {
    const made = await json("POST", "/parts-databases", { name: values.name.trim(), description: values.description.trim() });
    close(true);
    go(made.id);
  }, Shell.field(T("Name"), { name: "name", required: true, maxLength: 200 }),
  Shell.field(T("Description"), { name: "description", maxLength: 1000 })));

  /** A database file of the computer into a new database or over one that is there. */
  function send() {
    const input = h("input", { type: "file", accept: ".spdb" });
    input.addEventListener("change", () => {
      const file = input.files[0];
      if (!file) return;
      const name = Shell.field(T("Name"), { name: "name", value: file.name.replace(/\.spdb$/i, ""), required: true, maxLength: 200 });
      const target = Shell.field(T("Into"), { name: "target" }, Shell.choice("", T("a new database")),
        ...databases.map((d) => Shell.choice(d.id, d.name)));
      const warning = h("p", { hidden: true }, T("All parts of the database are replaced by those of the file."));
      target.querySelector("select").addEventListener("change", (e) => {
        name.hidden = !!e.target.value;
        name.querySelector("input").required = !e.target.value;
        warning.hidden = !e.target.value;
      });
      Shell.dialog(T("Upload {}", file.name), (close) => Shell.form({}, T("Upload"), async (values) => {
        const into = databases.find((d) => d.id === values.target)
          || await json("POST", "/parts-databases", { name: values.name.trim(), description: "" });
        try {
          await Shell.upload("/parts-databases/" + into.id + "/content?base=" + into.revision, file, file.name);
        } finally {
          await list();
        }
        close(true);
        go(into.id);
      }, target, name, warning));
    });
    input.click();
  }

  function overview() {
    main.replaceChildren(...DataPages.head("/data/parts/"),
      h("div", { className: "tools" }, changes && [button(T("New database…"), create, "main"), button(T("Upload a file…"), send)]),
      h("ul", { className: "list" }, databases.map((d) => h("li", {}, h("button", { type: "button", onclick: () => go(d.id) },
        d.name, h("small", {}, [d.description, Shell.size(d.size), Shell.date(d.modified, true)].filter(Boolean).join(" · "))))),
      !databases.length && h("li", { className: "none" }, T("There is no parts database yet."))),
      h("p", { className: "muted gap" }, T("The desktop program uses one of them when it is chosen as parts source in its settings.")));
  }

  // ---- One database ----

  function go(id, part) {
    const q = new URLSearchParams(id ? { db: id } : {});
    if (part) {
      q.set("part", part.number);
      q.set("variant", part.variant);
    }
    location.hash = q.toString();
  }

  async function reload() {
    await list();
    open = databases.find((d) => d.id === open.id) || null;
    if (!open) return go(null);
    [parts, placements] = await Promise.all([json("GET", path() + "/parts"),
      json("GET", path() + "/placements?language=" + Shell.language())]);
  }

  /** Sends a change and shows the database after it. */
  async function put(method, where, body) {
    await json(method, path() + where, body);
    editing = false;
    await reload();
  }

  const newPart = () => Shell.dialog(T("New part"), (close) => Shell.form({}, T("Create"), async (values) => {
    const part = { number: values.number.trim(), variant: values.variant.trim() || "1" };
    await put("POST", "/parts", { ...part, properties: {}, language: Shell.language() });
    close(true);
    go(open.id, part);
  }, Shell.field(T("Part number"), { name: "number", required: true, maxLength: 96 }),
  Shell.field(T("Variant"), { name: "variant", value: "1", maxLength: 3 })));

  async function removePart(part) {
    if (await Shell.sure(T("Delete part"), T("{} goes from the database for everybody.", nameOf(part)), T("Delete"))) {
      await attempt(async () => {
        await put("DELETE", "/parts?" + which(part));
        go(open.id);
      });
    }
  }

  /** The chosen part's sheet, read again. */
  async function readSheet(part) {
    sheet = await json("GET", path() + "/sheet?" + which(part));
  }

  const change = (steps, target) => target.placement !== undefined
    ? put("PUT", "/placements", { name: target.placement, language: Shell.language(), revision: target.revision, steps })
    : put("PUT", "/sheet", { number: target.number, variant: target.variant, language: Shell.language(),
      revision: target.revision, steps });

  // ---- Rows: function templates, accessories, drilling patterns, a placement's parts ----

  /** Asks for a function definition: a template needs an exact one (CLD-039). */
  function chooseDefinition() {
    return Shell.dialog(T("Function definition"), (close) => {
      const found = h("ul", { className: "list long" });
      const input = h("input", { type: "search", "aria-label": T("Search"), placeholder: T("Search") });
      let asked = 0;
      const search = async () => {
        const mine = ++asked;
        const list = await json("GET", "/function-definitions?find=" + encodeURIComponent(input.value) + "&language=" + Shell.language());
        if (mine !== asked) return;
        found.replaceChildren(...list.map((d) => h("li", {}, h("button", { type: "button", onclick: () => close(d) },
          d.name, h("small", {}, d.path)))), ...(list.length ? [] : [h("li", { className: "none" }, T("Nothing found"))]));
      };
      input.addEventListener("input", () => attempt(search));
      attempt(search);
      return [h("div", { className: "stack" }, input, found)];
    }, { className: "wide" });
  }

  /**
   * The rows of `table`, shown or edited; `target` is what they belong to. The page keeps the
   * steps and sends them together when Save is pressed.
   */
  function rowsView(table, target, title) {
    const place = h("div", {});
    if (!editing) {
      place.append(table.rows.length ? h("ol", {}, table.rows.map((r) => h("li", {}, h("strong", {}, r.label || T("(empty)")),
        Fields.show(r.fields)))) : h("p", { className: "muted" }, T("There are none.")),
      changes && h("div", { className: "actions" }, button(T("Edit"), () => { editing = true; draw(); }, "main")));
      return place;
    }
    let count = 0;
    const steps = [];
    const rows = table.rows.map((r) => ({ ...r, editor: Fields.edit(r.fields) }));
    const error = h("p", { className: "error", role: "alert" });
    const holder = h("div", {});
    const shift = (k, up) => {
      steps.push({ Move: { row: rows[k].id, up } });
      const [r] = rows.splice(k, 1);
      rows.splice(k + (up ? -1 : 1), 0, r);
      drawRows();
    };
    const add = () => attempt(async () => {
      const definition = table.tab === "Templates" ? await chooseDefinition() : null;
      if (table.tab === "Templates" && !definition) return;
      const row = { id: "new-" + ++count, label: definition ? definition.name : T("New row"), editor: Fields.edit(table.blank) };
      steps.push({ Add: { tab: table.tab, row: row.id, definition: definition ? definition.key : "" } });
      rows.push(row);
      drawRows(rows.length - 1);
    });
    function drawRows(shown) {
      holder.replaceChildren(...rows.map((r, k) => h("details", { open: k === shown || rows.length === 1, className: "card" },
        h("summary", {}, k + 1 + ". " + (r.label || T("(empty)"))),
        h("div", { className: "tools gap" },
          h("button", { type: "button", disabled: k === 0, onclick: () => shift(k, true) }, T("Up")),
          h("button", { type: "button", disabled: k === rows.length - 1, onclick: () => shift(k, false) }, T("Down")),
          button(T("Remove"), () => {
            steps.push({ Remove: { row: r.id } });
            rows.splice(k, 1);
            drawRows();
          }, "danger")),
        r.editor.element)));
    }
    drawRows();
    const save = async () => {
      error.textContent = "";
      try {
        await store([...steps, ...rows.flatMap((r) => r.editor.steps(r.id))], target);
      } catch (e) {
        error.textContent = e.message;
      }
    };
    place.append(error, holder, h("div", { className: "actions" }, button(T("Add"), add), button(T("Save"), save, "main"),
      button(T("Cancel"), () => { editing = false; draw(); })));
    place.setAttribute("aria-label", title);
    return place;
  }

  /** The sheet shown is read again after it was changed. */
  async function after() {
    if (sheet && !sheet.placement) await readSheet(sheet);
    else if (sheet) sheet = placementSheet(sheet.placement);
    draw();
  }

  /** Saves what was edited and shows it; `saving` lasts until both are done. */
  async function store(steps, target) {
    saving = change(steps, target).then(after);
    try {
      await saving;
    } finally {
      saving = null;
    }
  }

  function propertiesView(fields, target) {
    if (!editing) {
      return [Fields.show(fields), changes && h("div", { className: "actions" },
        button(T("Edit"), () => { editing = true; draw(); }, "main"))];
    }
    const editor = Fields.edit(fields);
    return Shell.form({}, T("Save"), async () => {
      await store(editor.steps(""), target);
    }, editor.element, h("div", { className: "actions" }, button(T("Cancel"), () => { editing = false; draw(); })));
  }

  // ---- Accessory placements: records of the database (CLD-039) ----

  const placementSheet = (name) => {
    const p = placements.find((x) => x.name === name);
    return p ? { placement: name, revision: open.revision, properties: p.properties, table: p.table } : null;
  };

  const newPlacement = () => Shell.dialog(T("New accessory placement"), (close) => Shell.form({}, T("Create"), async (values) => {
    const name = values.name.trim();
    await put("POST", "/placements", { name });
    close(true);
    sheet = placementSheet(name);
    draw();
  }, Shell.field(T("Name"), { name: "name", required: true, maxLength: 200 })));

  async function removePlacement(name) {
    if (await Shell.sure(T("Delete accessory placement"), T("{} goes from the database for everybody.", name), T("Delete"))) {
      await attempt(async () => {
        await put("DELETE", "/placements?name=" + encodeURIComponent(name));
        sheet = null;
        draw();
      });
    }
  }

  function details() {
    if (!sheet) return h("p", { className: "muted" }, T("Choose a part."));
    if (sheet.placement) {
      const name = sheet.placement;
      return [h("h2", {}, name), h("p", { className: "muted" }, T("Positions of accessories, measured from a reference point of the main part.")),
        h("div", { className: "tabs", role: "tablist" }, [["Properties", T("Properties")], ["Placement", T("Accessories")]].map(tabButton)),
        tab === "Placement" ? rowsView(sheet.table, sheet, T("Accessories")) : propertiesView(sheet.properties, sheet),
        changes && !editing && h("div", { className: "actions" }, button(T("Delete…"), () => removePlacement(name), "danger"))];
    }
    const table = sheet.tables.find((t) => t.tab === tab);
    return [h("h2", {}, nameOf(sheet), sheet.accessory && h("span", { className: "tag" }, T("accessory"))),
      sheet.problems.map((p) => h("p", { className: "error" }, p)),
      h("div", { className: "tabs", role: "tablist" }, TABS.map(([k, text]) => tabButton([k, T(text)]))),
      table ? (sheet.accessory && tab === "Accessories"
        ? h("p", { className: "muted" }, T("A part that is an accessory has no accessories of its own."))
        : rowsView(table, sheet, T(TABS.find(([k]) => k === tab)[1]))) : propertiesView(sheet.properties, sheet),
      changes && !editing && h("div", { className: "actions" }, button(T("Delete…"), () => removePart(sheet), "danger"))];
  }

  function tabButton([k, text]) {
    return h("button", { type: "button", role: "tab", "aria-selected": tab === k ? "true" : "false", onclick: async () => {
      // What is on its way to the server is not unsaved; when it is refused, it is again.
      await saving?.catch(() => {});
      if (editing && !(await Shell.sure(T("Leave without saving"), T("What you changed here is not saved."), T("Leave")))) return;
      editing = false;
      tab = k;
      draw();
    } }, text);
  }

  function partList() {
    const words = find.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = parts.filter((p) => words.every((w) => nameOf(p).toLowerCase().includes(w)));
    const chosen = sheet && !sheet.placement;
    return h("ul", { className: "list long" }, fits.slice(0, MOST).map((p) => h("li", {}, h("button", { type: "button",
      "aria-current": chosen && sheet.number === p.number && sheet.variant === p.variant ? "true" : null,
      onclick: () => go(open.id, p) }, nameOf(p), p.accessory && h("span", { className: "tag" }, T("accessory"))))),
    fits.length > MOST && h("li", { className: "none" }, T("{} more: search for the one you want.", fits.length - MOST)),
    !fits.length && h("li", { className: "none" }, parts.length ? T("Nothing found") : T("There are no parts yet.")));
  }

  function draw() {
    if (!open) return overview();
    let listed = partList();
    const search = h("input", { type: "search", value: find, "aria-label": T("Search parts"), placeholder: T("Search parts"), oninput: (e) => {
      find = e.target.value;
      const fresh = partList();
      listed.replaceWith(fresh);
      listed = fresh;
    } });
    main.replaceChildren(...[...DataPages.head("/data/parts/"),
      h("nav", { className: "path", "aria-label": T("Parts databases") }, button(T("Parts databases"), () => go(null)), "/",
        h("strong", {}, open.name)),
      h("div", { className: "tools" }, changes && button(T("New part…"), newPart, "main"),
        button(T("Download"), () => attempt(() => Shell.save(path() + "/content?revision=" + open.revision, open.name + ".spdb")))),
      h("div", { className: "split" },
        h("div", {}, h("div", { className: "stack" }, search, listed),
          h("h2", { className: "gap" }, T("Accessory placements")),
          h("ul", { className: "list" }, placements.map((p) => h("li", {}, h("button", { type: "button",
            "aria-current": sheet?.placement === p.name ? "true" : null, onclick: () => {
              sheet = placementSheet(p.name);
              tab = "Placement";
              editing = false;
              draw();
            } }, p.name))), !placements.length && h("li", { className: "none" }, T("There are none."))),
          changes && h("div", { className: "actions" }, button(T("New accessory placement…"), newPlacement))),
        h("section", { className: "card", "aria-live": "polite" }, details())),
    ].flat().filter(Boolean));
  }

  /** Shows what the address names. */
  async function locate() {
    const q = new URLSearchParams(location.hash.slice(1));
    const named = () => databases.find((d) => d.id === q.get("db")) || null;
    if (q.has("db") && !named()) await list();
    const db = named();
    if (db?.id !== open?.id) {
      open = db;
      find = "";
      sheet = null;
      if (open) await reload();
    }
    editing = false;
    if (open && q.has("part")) {
      if (tab === "Placement") tab = "Properties";
      await readSheet({ number: q.get("part"), variant: q.get("variant") || "" });
    } else {
      sheet = null;
    }
    draw();
  }

  Shell.page(main, async () => {
    const me = await json("GET", "/me");
    changes = ACCESS_BY_ROLE[me.account.role || "Guest"].includes("Upload");
    await list();
    await locate();
    window.addEventListener("hashchange", () => attempt(locate));
  });
})();
