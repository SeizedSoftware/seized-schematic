// The viewer's markups (T9.15, ADR-0152; spec CLD-078 ... CLD-081): red-linings of several
// elements with their status workflow, green-linings, read marks, the status overview, text
// templates, personal defaults and the project's notification routing. Every rule is the
// server's; this draws and asks. Element points are in the page's SVG millimetres (y down).
// In the desktop program red-linings are read and get a status, and nothing is drawn.
"use strict";

const Markup = (() => {
  const { T, L, h, attempt, button, dialog } = Shell;
  const NS = "http://www.w3.org/2000/svg";
  /** The statuses as the server names them, and as they are shown. */
  const STATUSES = [L("Draft"), L("Review"), L("Approved"), L("Done"), L("Rejected")];
  const TOOLS = [["Sketch", L("Sketch")], ["Line", L("Line")], ["Rectangle", L("Rectangle")],
    ["Polygon", L("Polygon")], ["Text", L("Text")], ["Attachment", L("Attachment")], ["Check", L("Check mark")]];
  /** What a page shows itself; the rest is saved. */
  const SHOWN = /\.(bmp|csv|gif|jpe?g|json|log|md|pdf|png|svg|txt|webp|xml)$/i;
  const KINDS = { Description: L("Description"), Comment: L("Comment") };
  let ctx = null; // { api, project, version, item, names, client, page(), goPage(n), me }
  let data = { redlinings: [], greenlinings: [] };
  let settings = { pen: "None", templates: false, green_private: false };
  let templates = [];
  let pen = "None", tool = null, active = null, shown = true, drawing = null, undone = [], copied = [];

  const $ = (id) => document.getElementById(id);
  const base = () => "/viewer/projects/" + ctx.project + "/versions/" + ctx.version;
  const name = (id) => (ctx.names[id] || (id ? id.slice(0, 8) : T("(left)")));
  const mine = (m) => m.creator === ctx.me.id;

  async function reload() {
    if (!ctx) return;
    data = await ctx.api(base() + "/markups");
    // CLD-081: the desktop program shows no green-linings.
    if (ctx.client) data.greenlinings = [];
    if (active && !data.redlinings.some((r) => r.id === active && r.status === "Draft" && mine(r))) active = null;
    list();
    draw();
  }

  /** Starts markups for the open version. */
  async function start(c) {
    ctx = c;
    active = drawing = tool = null;
    undone = [];
    shown = true;
    try { settings = await ctx.api("/viewer/settings"); } catch { /* defaults */ }
    try { templates = await ctx.api("/viewer/templates"); } catch { templates = []; }
    tools();
    await reload();
  }

  /** No version is open any more. */
  function stop() {
    ctx = null;
    active = drawing = tool = null;
    data = { redlinings: [], greenlinings: [] };
    $("markup-tools").replaceChildren();
    $("markups").replaceChildren();
  }

  const activeOne = () => data.redlinings.find((r) => r.id === active);
  const allowed = () => (pen === "Green" ? ["Sketch", "Check"]
    : TOOLS.map(([t]) => t).filter((t) => pen === "None" || t !== "Check"));

  function choose(t) {
    // CLD-080: a tool clicked without a pen takes the default pen, red when none is set.
    if (pen === "None") pen = settings.pen === "Green" ? "Green" : "Red";
    if (!allowed().includes(t)) pen = t === "Check" ? "Green" : "Red";
    tool = tool === t ? null : t;
    tools();
  }

  function setPen(to) {
    pen = to;
    if (tool && !allowed().includes(tool)) tool = null;
    tools();
  }

  /** The toggle of the page: what is hidden comes back with a new markup or a choice in the list. */
  function toggle() {
    shown = !shown;
    tools();
    draw();
  }

  // --- the tool bar: pens and tools (CLD-078, CLD-081) ---
  function tools() {
    const act = activeOne();
    const pressed = (label, on, click, title) => h("button", { type: "button", className: on ? "on" : "",
      "aria-pressed": String(on), title: title || label, onclick: click }, label);
    $("markup-tools").replaceChildren(...[
      !ctx.client && [
        pressed(T("Red pen"), pen === "Red", () => setPen(pen === "Red" ? "None" : "Red"), T("Red-lining (Alt+R)")),
        pressed(T("Green pen"), pen === "Green", () => setPen(pen === "Green" ? "None" : "Green"),
          T("Green-lining (Alt+G)")),
        TOOLS.filter(([t]) => allowed().includes(t)).map(([t, label]) => pressed(T(label), tool === t, () => choose(t))),
        act && button(T("Undo"), () => attempt(undo)),
        act && undone.length > 0 && button(T("Redo"), () => attempt(redo)),
        act && h("button", { type: "button", title: T("Close the active red-lining"), onclick: () => {
          active = null;
          tools();
          list();
        } }, T("Complete")),
      ],
      button(shown ? T("Hide markups") : T("Show markups"), toggle),
      act && h("span", { className: "muted" }, T("Active: {}", act.description)),
    ].flat(2).filter(Boolean));
  }

  /** A key without a modifier while a pen is chosen (CLD-073); true when it chose a tool. */
  function key(k) {
    const keys = pen === "Red" ? { s: "Sketch", l: "Line", r: "Rectangle", p: "Polygon", t: "Text", a: "Attachment" }
      : pen === "Green" ? { s: "Sketch", c: "Check" } : {};
    const t = ctx && !ctx.client && keys[k.toLowerCase()];
    if (t) choose(t);
    return !!t;
  }

  // --- the list in the side bar (CLD-078) ---
  function list() {
    const me = ctx.me.id;
    const rows = data.redlinings.map((r) => {
      const unread = !r.read_by.includes(me);
      return h("div", { className: "mk" + (r.id === active ? " on" : "") },
        h("button", { type: "button", className: "dot" + (unread ? " unread" : ""),
          title: unread ? T("Unread") : T("Mark unread"), "aria-label": unread ? T("Unread") : T("Mark unread"),
          onclick: () => attempt(async () => {
            await ctx.api(base() + "/redlinings/" + r.id + "/read", "POST", { read: unread });
            await reload();
          }) }),
        h("button", { type: "button", onclick: () => attempt(() => select(r)) },
          h("b", { className: "red" }, T(r.status)), " ", r.description || T("(no description)")));
    });
    rows.push(...data.greenlinings.map((g) => h("div", { className: "mk" },
      h("button", { type: "button", onclick: () => attempt(() => greenProperties(g)) },
        h("b", { className: "green" }, g.private ? T("Private") : T("Public")), " ", name(g.creator)))));
    if (!rows.length) rows.push(h("div", { className: "muted" }, T("No markups")));
    $("markups").replaceChildren(...rows);
  }

  async function select(r) {
    if (!r.read_by.includes(ctx.me.id)) {
      await ctx.api(base() + "/redlinings/" + r.id + "/read", "POST", { read: true });
    }
    // Selecting another closes the active one; an own Draft becomes the active one.
    active = !ctx.client && r.status === "Draft" && mine(r) ? r.id : null;
    undone = [];
    if (r.elements.length) ctx.goPage(r.elements[0].page);
    shown = true;
    await reload();
    tools();
    // Who joined since the project was opened can be the assignee, too.
    for (const a of await ctx.api("/accounts").catch(() => [])) ctx.names[a.id] = a.name;
    await redProperties(data.redlinings.find((x) => x.id === r.id) || r);
  }

  /** Shows red-lining `id`, which the address names. */
  function show(id) {
    const r = data.redlinings.find((x) => x.id === id);
    return r ? select(r) : Shell.toast(T("That red-lining is not in this version"));
  }

  // --- drawing on the page ---
  function svg() { return document.querySelector("#page svg"); }
  function toPage(e) {
    const s = svg();
    const p = s.createSVGPoint();
    p.x = e.clientX; p.y = e.clientY;
    const q = p.matrixTransform(s.getScreenCTM().inverse());
    return [Math.round(q.x * 100) / 100, Math.round(q.y * 100) / 100];
  }
  function shape(e, color, g) {
    const pts = e.points;
    let n;
    const set = (el, a) => { for (const k in a) el.setAttribute(k, a[k]); return el; };
    const line = { stroke: color, "stroke-width": 0.6, fill: "none", "stroke-linecap": "round", "stroke-linejoin": "round" };
    switch (e.shape) {
      case "Rectangle": {
        const [[x1, y1], [x2, y2]] = pts;
        n = set(document.createElementNS(NS, "rect"), { ...line, x: Math.min(x1, x2), y: Math.min(y1, y2),
          width: Math.abs(x2 - x1), height: Math.abs(y2 - y1) });
        break;
      }
      case "Polygon":
        n = set(document.createElementNS(NS, "polygon"), { ...line, points: pts.map((p) => p.join(",")).join(" ") });
        break;
      case "Text": case "Attachment": {
        n = set(document.createElementNS(NS, "text"), { x: pts[0][0], y: pts[0][1], fill: color, "font-size": 3.5,
          "font-family": "sans-serif" });
        n.textContent = (e.shape === "Attachment" ? "📎 " : "") + e.text;
        break;
      }
      case "Check": {
        const [x, y] = pts[0], s = pts[1] ? Math.max(2, Math.hypot(pts[1][0] - x, pts[1][1] - y)) : 4;
        n = set(document.createElementNS(NS, "polyline"), { ...line, "stroke-width": s / 8,
          points: `${x - s / 2},${y} ${x - s / 6},${y + s / 2} ${x + s / 2},${y - s / 2}` });
        break;
      }
      default:
        n = set(document.createElementNS(NS, "polyline"), { ...line, points: pts.map((p) => p.join(",")).join(" ") });
    }
    g.append(n);
    return n;
  }
  function draw() {
    const s = svg();
    if (!s || !ctx) return;
    s.querySelector("#mk")?.remove();
    const g = document.createElementNS(NS, "g");
    g.id = "mk";
    s.append(g);
    if (!shown) return;
    const page = ctx.page();
    for (const r of data.redlinings) {
      for (const e of r.elements.filter((x) => x.page === page)) {
        const n = shape(e, r.id === active ? "#dc2626" : "#ef4444", g);
        n.style.cursor = "pointer";
        n.onclick = (ev) => { if (!tool) { ev.stopPropagation(); attempt(() => select(r)); } };
      }
    }
    for (const gl of data.greenlinings) {
      for (const e of gl.elements.filter((x) => x.page === page)) {
        const n = shape(e, "#16a34a", g);
        n.onclick = (ev) => { if (!tool) { ev.stopPropagation(); attempt(() => greenProperties(gl)); } };
      }
    }
    if (drawing) shape(drawing, pen === "Green" ? "#16a34a" : "#dc2626", g);
    listen(s);
  }
  function listen(s) {
    if (s.dataset.mk) return;
    s.dataset.mk = "1";
    s.addEventListener("pointerdown", (ev) => {
      if (!tool) return;
      ev.preventDefault();
      const p = toPage(ev);
      if (tool === "Text" || tool === "Attachment") {
        attempt(() => (tool === "Text" ? write(p) : attach(p)));
        return;
      }
      if (tool === "Polygon") {
        if (!drawing) drawing = { shape: "Polygon", page: ctx.page(), points: [p], text: "" };
        else drawing.points.push(p);
        draw();
        return;
      }
      drawing = { shape: tool, page: ctx.page(), points: [p, p], text: "" };
      s.setPointerCapture(ev.pointerId);
    });
    s.addEventListener("pointermove", (ev) => {
      if (!drawing || drawing.shape === "Polygon") return;
      const p = toPage(ev);
      if (drawing.shape === "Sketch") drawing.points.push(p);
      else drawing.points[1] = p;
      draw();
    });
    s.addEventListener("pointerup", () => {
      if (!drawing || drawing.shape === "Polygon") return;
      const d = drawing;
      drawing = null;
      // A click is no line; only a check mark needs no second point.
      if (["Line", "Rectangle"].includes(d.shape) && d.points[0].join() === d.points[1].join()) return draw();
      if (d.shape === "Check" && d.points[0].join() === d.points[1].join()) d.points.length = 1;
      return finish(d);
    });
    s.addEventListener("dblclick", () => {
      if (drawing?.shape === "Polygon" && drawing.points.length >= 3) {
        const d = drawing;
        drawing = null;
        finish(d);
      }
    });
  }

  let turn = Promise.resolve();
  /** Runs `change` after the changes before it: each builds on the elements the last one left. */
  function inTurn(change) {
    const done = turn.then(change);
    turn = done.catch(() => {});
    return done;
  }

  /** The active red-lining, or a new one once it is described; none when that is given up. */
  async function open() {
    if (active) return activeOne();
    const description = await describe();
    if (description === null) return null;
    const r = await ctx.api(base() + "/redlinings", "POST", { description, elements: [] });
    active = r.id;
    undone = [];
    return r;
  }

  const setElements = (r, elements) => ctx.api(base() + "/redlinings/" + r.id, "PUT", { elements });

  function finish(element) {
    const green = pen === "Green";
    return inTurn(async () => {
      try {
        if (green) {
          await ctx.api(base() + "/greenlinings", "POST", { elements: [element] });
        } else {
          const r = await open();
          if (!r) return;
          await setElements(r, r.elements.concat([element]));
          undone = [];
        }
      } catch (e) {
        Shell.lost(e);
      } finally {
        shown = true;
        await attempt(reload);
        tools();
      }
    });
  }

  /** Takes the last element of the active red-lining away, and puts it back (CLD-073). */
  function undo() {
    return inTurn(async () => {
      const r = activeOne();
      if (!r?.elements.length) return;
      const last = r.elements.at(-1);
      await setElements(r, r.elements.slice(0, -1));
      // A file goes with its element.
      if (!last.attachment) undone.push(last);
      await reload();
      tools();
    });
  }
  function redo() {
    return inTurn(async () => {
      const r = activeOne();
      if (!r || !undone.length) return;
      await setElements(r, r.elements.concat([undone.pop()]));
      await reload();
      tools();
    });
  }

  /** Takes the elements of the active red-lining along (CLD-073), `away` from it; its files stay. */
  function copy(away) {
    return inTurn(async () => {
      const r = activeOne();
      const taken = r?.elements.filter((e) => !e.attachment) || [];
      if (!taken.length) return;
      copied = taken;
      if (!away) return;
      await setElements(r, r.elements.filter((e) => e.attachment));
      undone = [];
      await reload();
      tools();
    });
  }

  /** Puts them on the open page, into the active red-lining or a new one. */
  function paste() {
    return inTurn(async () => {
      if (!ctx || ctx.client || !copied.length) return;
      const r = await open();
      if (!r) return;
      const page = ctx.page();
      // On the page they come from they would lie on each other.
      const by = r.elements.some((e) => e.page === page && copied.some((c) => c.points.join() === e.points.join())) ? 5 : 0;
      copied = copied.map((e) => ({ ...e, page, points: e.points.map(([x, y]) => [x + by, y + by]) }));
      await setElements(r, r.elements.concat(copied));
      undone = [];
      shown = true;
      await reload();
      tools();
    });
  }

  function write(point) {
    return dialog(T("Text"), (close) => Shell.form({}, T("Add"), async ({ text }) => {
      close(true);
      await finish({ shape: "Text", page: ctx.page(), points: [point], text });
    }, h("textarea", { name: "text", rows: 3, required: true, maxLength: 4000, "aria-label": T("Text") })));
  }

  /** Attaches a file at `point` (CLD-078). */
  async function attach(point) {
    const page = ctx.page();
    const file = await dialog(T("Attachment"), (close) => Shell.form({}, T("Attach"), async (values) => {
      close(values.file);
    }, Shell.field(T("File"), { type: "file", name: "file", required: true })));
    if (!file) return;
    await inTurn(async () => {
      const r = await open();
      if (!r) return;
      try {
        const kept = await Shell.upload(base() + "/redlinings/" + r.id + "/attachments/" + encodeURIComponent(file.name),
          file, file.name);
        await setElements(r, r.elements.concat([{ shape: "Attachment", page, points: [point], text: kept.name,
          attachment: kept.id }]));
      } finally {
        shown = true;
        await reload();
        tools();
      }
    });
  }

  function openAttachment(r, e) {
    const path = base() + "/redlinings/" + r.id + "/attachments/" + e.attachment;
    return SHOWN.test(e.text) ? Shell.view(path, e.text) : Shell.save(path, e.text);
  }

  // --- texts and templates (CLD-080) ---
  const ofKind = (kind) => templates.filter((t) => t.kind === kind);
  const short = (t) => (t.text.length > 60 ? t.text.slice(0, 60) + "…" : t.text);

  /** A text field named `name`, with the templates of `kind` above it where the member uses them. */
  function text(name, label, kind, value, chosen, props) {
    const area = h("textarea", { name, rows: 3, maxLength: 4000, ...props }, value);
    const own = settings.templates ? ofKind(kind) : [];
    return [own.length > 0 && Shell.field(T("Template"), { onchange: (e) => {
      const t = own.find((x) => x.id === e.target.value);
      if (t) area.value = t.text;
    } }, Shell.choice("", T("Template…")), ...own.map((t) => Shell.choice(t.id, short(t), t.id === chosen))),
    h("label", {}, label, area)];
  }
  const preset = (id) => (settings.templates && templates.find((t) => t.id === id)?.text) || "";

  function describe() {
    const chosen = settings.description_template;
    return dialog(T("New red-lining"), (close) => Shell.form({}, T("Create"),
      async ({ description }) => close(description),
      text("description", T("Description"), "Description", preset(chosen), chosen)));
  }

  // --- properties (CLD-078, CLD-079) ---
  function redProperties(r) {
    const editable = !ctx.client && mine(r) && r.status === "Draft";
    const members = Object.entries(ctx.names).sort((a, b) => a[1].localeCompare(b[1]));
    const chosen = settings.comment_template;
    let elements = r.elements;
    const parts = h("ul", { className: "elements" });
    const label = (e) => T(TOOLS.find(([t]) => t === e.shape)[1]) + (e.text ? ": " + e.text : "");
    const drawParts = () => parts.replaceChildren(...elements.map((e) => h("li", {},
      e.attachment ? button(label(e), () => attempt(() => openAttachment(r, e)), "link") : label(e), " ",
      h("small", {}, T("Page {}", e.page + 1)), " ",
      editable && button(T("Remove"), () => {
        elements = elements.filter((x) => x !== e);
        drawParts();
      }, "link"))));
    drawParts();
    return dialog(T("Red-lining"), (close) => [
      Shell.form({}, T("Save"), async (values, f) => {
        const path = base() + "/redlinings/" + r.id;
        if (editable) {
          await ctx.api(path, "PUT", { description: values.description, elements, assignee: values.assignee || null,
            notify: new FormData(f).getAll("notify") });
        }
        if (values.status !== r.status) {
          await ctx.api(path + "/status", "POST", { status: values.status, comment: values.comment });
          // CLD-078: setting Review completes the active red-lining.
          if (active === r.id) active = null;
        }
        close(true);
        await reload();
        tools();
      },
      editable ? text("description", T("Description"), "Description", r.description, null)
        : h("p", {}, r.description || T("(no description)")),
      h("p", { className: "muted" }, T("Created by {}", name(r.creator))),
      elements.length > 0 && [h("h3", {}, T("Elements")), parts],
      editable && Shell.field(T("Assignee"), { name: "assignee" }, Shell.choice("", T("(none)")),
        ...members.map(([id, n]) => Shell.choice(id, n, id === r.assignee))),
      editable && members.length > 0 && h("details", { open: r.notify.length > 0 },
        h("summary", {}, T("Mail these as well when it comes to review")),
        members.map(([id, n]) => Shell.check(n, { name: "notify", value: id, checked: r.notify.includes(id) }))),
      Shell.field(T("Status"), { name: "status" }, ...STATUSES.map((s) => Shell.choice(s, T(s), s === r.status))),
      text("comment", T("Comment on the status change"), "Comment", preset(chosen), chosen),
      h("details", {}, h("summary", {}, T("History")), h("ul", {}, r.history.map((e) => h("li", {},
        Shell.date(e.at, true) + " " + (e.by ? name(e.by) : "") + ": " + T(e.status)
        + (e.comment ? " (" + e.comment + ")" : "")))))),
      editable && button(T("Delete this red-lining…"), () => attempt(async () => {
        if (!await Shell.sure(T("Red-lining"), T("Delete this red-lining?"), T("Delete"))) return;
        await ctx.api(base() + "/redlinings/" + r.id, "DELETE");
        close(true);
        await reload();
        tools();
      }), "danger"),
    ], { cancel: T("Close"), className: "wide" });
  }

  function greenProperties(g) {
    const own = mine(g);
    return dialog(T("Green-lining"), (close) => [
      Shell.facts([[T("Created by"), name(g.creator) + ", " + Shell.date(g.created, true)],
        [T("Changed by"), name(g.editor) + ", " + Shell.date(g.modified, true)]]),
      Shell.check(T("Private: for you and administrators"), { checked: g.private, disabled: !own,
        onchange: (e) => attempt(async () => {
          await ctx.api(base() + "/greenlinings/" + g.id, "PUT", { private: e.target.checked });
          await reload();
        }) }),
      own && h("div", { className: "actions" }, button(T("Delete"), () => attempt(async () => {
        await ctx.api(base() + "/greenlinings/" + g.id, "DELETE");
        close(true);
        await reload();
      }), "danger")),
    ], { cancel: T("Close") });
  }

  // --- the status overview: drag a red-lining between columns (CLD-079) ---
  function overview() {
    const board = h("div", { className: "board" });
    const move = (r, status) => dialog(T("{}: {}", r.description, T(status)), (close) => Shell.form({}, T("Save"),
      async ({ comment }) => {
        await ctx.api(base() + "/redlinings/" + r.id + "/status", "POST", { status, comment });
        close(true);
        if (active === r.id) active = null;
        await reload();
        tools();
        fill();
      }, text("comment", T("Comment on the status change"), "Comment", preset(settings.comment_template),
        settings.comment_template)));
    const fill = () => board.replaceChildren(...STATUSES.map((s) => h("div", { className: "col",
      "data-status": s, ondragover: (e) => e.preventDefault(), ondrop: (e) => {
        e.preventDefault();
        const r = data.redlinings.find((x) => x.id === e.dataTransfer.getData("text/plain"));
        if (r && r.status !== s) attempt(() => move(r, s));
      } }, h("h4", {}, T(s)), data.redlinings.filter((r) => r.status === s).map((r) => h("div", { className: "ticket",
      draggable: true, ondragstart: (e) => e.dataTransfer.setData("text/plain", r.id) },
    r.description || T("(no description)"))))));
    fill();
    return dialog(T("Red-linings by status"), () => board, { cancel: T("Close"), className: "wide" });
  }

  // --- personal defaults and the template library (CLD-080, CLD-081) ---
  function settingsDialog() {
    const pick = (label, field, kind) => Shell.field(label, { name: field }, Shell.choice("", T("(none)")),
      ...ofKind(kind).map((t) => Shell.choice(t.id, short(t), t.id === settings[field])));
    const library = h("div", {});
    const defaults = h("div", {});
    const change = (what) => attempt(async () => {
      await what();
      templates = await ctx.api("/viewer/templates");
      fill();
    });
    const edit = (t) => dialog(T("Template"), (close) => Shell.form({}, T("Save"), async (values) => {
      close(true);
      await change(() => (t ? ctx.api("/viewer/templates/" + t.id, "PUT", values)
        : ctx.api("/viewer/templates", "POST", values)));
    }, Shell.field(T("For"), { name: "kind" },
      ...Object.entries(KINDS).map(([k, label]) => Shell.choice(k, T(label), k === t?.kind))),
    h("label", {}, T("Text"), h("textarea", { name: "text", rows: 5, required: true, maxLength: 4000 }, t?.text || ""))));
    const fill = () => {
      defaults.replaceChildren(pick(T("Default description"), "description_template", "Description"),
        pick(T("Default comment on a status"), "comment_template", "Comment"));
      library.replaceChildren(templates.length ? h("ul", {}, templates.map((t) => h("li", {}, T(KINDS[t.kind]) + ": " + short(t),
        " ", button(T("Edit"), () => edit(t), "link"), " ",
        button(T("Delete"), () => change(() => ctx.api("/viewer/templates/" + t.id, "DELETE")), "link"))))
        : h("p", { className: "muted" }, T("There are none.")), button(T("New template…"), () => edit(null)));
    };
    fill();
    return dialog(T("Markup settings"), (close) => [
      h("h3", {}, T("Templates of the organization")), library,
      Shell.form({}, T("Save"), async (values) => {
        settings = await ctx.api("/viewer/settings", "PUT", { pen: values.pen, templates: !!values.templates,
          description_template: values.description_template || null, comment_template: values.comment_template || null,
          green_private: !!values.green_private });
        close(true);
      }, h("h3", {}, T("For you")), Shell.field(T("Default pen"), { name: "pen" },
        ...[["None", L("None")], ["Red", L("Red")], ["Green", L("Green")]].map(([p, label]) =>
          Shell.choice(p, T(label), p === settings.pen))),
      Shell.check(T("Use text templates"), { name: "templates", checked: settings.templates }), defaults,
      Shell.check(T("New green-linings are private"), { name: "green_private", checked: settings.green_private })),
    ], { cancel: T("Close"), className: "wide" });
  }

  // --- the project's notification routing (CLD-080) ---
  async function notifyDialog() {
    const path = "/viewer/projects/" + ctx.project;
    let n = await ctx.api(path + "/notifiers");
    // Not listed for every role.
    const teams = await ctx.api("/teams").catch(() => []);
    const teamName = (id) => T("Team {}", teams.find((t) => t.id === id)?.name || id);
    const body = h("div", {});
    const change = (to, value) => attempt(async () => {
      await ctx.api(path + to, "POST", value);
      n = await ctx.api(path + "/notifiers");
      fill();
    });
    const row = (label, subject) => h("li", {}, label, " ",
      button(T("Remove"), () => change("/notifiers/remove", subject), "link"));
    const fill = () => {
      const others = [...Object.entries(ctx.names).filter(([id]) => !n.accounts.includes(id))
        .map(([id, label]) => [{ Account: id }, label]),
      ...teams.filter((t) => !n.teams.includes(t.id))
        .map((t) => [{ Team: t.id }, T("Team {}", t.name) + " (" + t.members.length + ")"])];
      body.replaceChildren(...[
        h("p", { className: "muted" }, T("These get a mail when a red-lining comes to review.")),
        h("ul", {}, n.accounts.map((a) => row(name(a), { Account: a })), n.teams.map((t) => row(teamName(t), { Team: t })),
          !n.accounts.length && !n.teams.length && h("li", {}, T("Nobody"))),
        others.length > 0 && Shell.form({}, T("Add"), async ({ who }) => change("/notifiers", others[Number(who)][0]),
          Shell.field(T("Member or team"), { name: "who" }, ...others.map(([, label], k) => Shell.choice(k, label)))),
        n.blocked.length > 0 && [h("h3", {}, T("Blocked")), h("ul", {}, n.blocked.map((a) => h("li", {}, name(a), " ",
          button(T("Unblock"), () => change("/unblock/" + a, {}), "link"))))],
        !n.blocked.includes(ctx.me.id) && button(T("Block notifications for me"), () => change("/block", {})),
      ].flat().filter(Boolean));
    };
    fill();
    return dialog(T("Notifications"), () => body, { cancel: T("Close"), className: "wide" });
  }

  // --- delete all (administrators; CLD-078, CLD-081) ---
  function deleteAll() {
    return dialog(T("Delete the markups of this version"), (close) => Shell.form({}, T("Delete"), async (values) => {
      const n = await ctx.api(base() + "/delete-markups", "POST",
        { redlinings: !!values.red, greenlinings: !!values.green });
      close(true);
      Shell.toast(T("{} markups deleted", n));
      await reload();
      tools();
    }, Shell.check(T("Red-linings"), { name: "red", checked: true }),
    !ctx.client && Shell.check(T("Green-linings"), { name: "green" })));
  }

  async function markAllRead() {
    await ctx.api(base() + "/read", "POST", {});
    await reload();
  }

  const area = (color) => {
    if (!ctx || ctx.client) return;
    tool = "Sketch";
    setPen(color);
  };
  /** Whether a tool is chosen, so that a click on the page draws. */
  const busy = () => !!tool;

  return { start, stop, show, draw, key, busy, undo, redo, copy, paste, overview, settingsDialog, notifyDialog, deleteAll, markAllRead,
    toggle, redPen: () => area("Red"), greenPen: () => area("Green") };
})();
