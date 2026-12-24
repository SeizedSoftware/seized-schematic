// The viewer's markups (T9.15, ADR-0152; spec CLD-078 ... CLD-081): red-linings of several
// elements with their status workflow, green-linings, read marks, the status overview, text
// templates, personal defaults and the project's notification routing. Every rule is the
// server's; this draws and asks. Element points are in the page's SVG millimetres (y down).
"use strict";

const Markup = (() => {
  const { T, L } = Shell;
  const NS = "http://www.w3.org/2000/svg";
  /** The statuses as the server names them, and as they are shown. */
  const STATUSES = [L("Draft"), L("Review"), L("Approved"), L("Done"), L("Rejected")];
  const TOOLS = [["Sketch", L("Sketch")], ["Line", L("Line")], ["Rectangle", L("Rectangle")],
    ["Polygon", L("Polygon")], ["Text", L("Text")], ["Attachment", L("Attachment")], ["Check", L("Check mark")]];
  const KINDS = { Description: L("Description"), Comment: L("Comment") };
  let ctx = null; // { api, project, version, page(), goPage(n), me, el(id) }
  let data = { redlinings: [], greenlinings: [] };
  let settings = { pen: "None", templates: false, green_private: false };
  let templates = [];
  let pen = "None", tool = null, active = null, shown = true, drawing = null;

  const $ = (id) => document.getElementById(id);
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  /** `text` in the page's language, for HTML. */
  const t9n = (text, ...values) => esc(T(text, ...values));
  const base = () => "/viewer/projects/" + ctx.project + "/versions/" + ctx.version;
  const name = (id) => (ctx.names[id] || (id ? id.slice(0, 8) : T("(left)")));
  const mine = (m) => m.creator === ctx.me.id;

  async function reload() {
    if (!ctx) return;
    data = await ctx.api(base() + "/markups");
    if (active && !data.redlinings.some((r) => r.id === active && r.status === "Draft" && mine(r))) active = null;
    list();
    draw();
  }

  /** Starts markups for the open version. */
  async function start(c) {
    ctx = c;
    active = null;
    try { settings = await ctx.api("/viewer/settings"); } catch { /* defaults */ }
    try { templates = await ctx.api("/viewer/templates"); } catch { templates = []; }
    tools();
    await reload();
  }

  // --- the tool bar: pens and tools (CLD-078, CLD-081) ---
  function tools() {
    const bar = $("markup-tools");
    const b = (label, on, click, title) => {
      const x = document.createElement("button");
      x.textContent = label; x.title = title || label; x.className = on ? "on" : ""; x.onclick = click;
      return x;
    };
    const items = [
      b(T("Red pen"), pen === "Red", () => { pen = pen === "Red" ? "None" : "Red"; tools(); }, T("Red-lining (R)")),
      b(T("Green pen"), pen === "Green", () => { pen = pen === "Green" ? "None" : "Green"; tools(); }, T("Green-lining")),
    ];
    const allowed = pen === "Green" ? ["Sketch", "Check"] : TOOLS.map((t) => t[0]).filter((t) => t !== "Check");
    for (const [t, label] of TOOLS) {
      if (!allowed.includes(t) && pen !== "None") continue;
      items.push(b(T(label), tool === t, () => {
        // CLD-080: a tool clicked without a pen takes the default pen, red when none is set.
        if (pen === "None") pen = settings.pen === "Green" ? "Green" : "Red";
        if (pen === "Green" && !["Sketch", "Check"].includes(t)) pen = "Red";
        tool = tool === t ? null : t;
        tools();
      }));
    }
    if (active) items.push(b(T("Complete"), false, () => { active = null; tools(); list(); }, T("Close the active red-lining")));
    items.push(b(shown ? T("Hide markups") : T("Show markups"), false, () => { shown = !shown; tools(); draw(); }));
    const act = data.redlinings.find((r) => r.id === active);
    const label = document.createElement("span");
    label.className = "muted";
    label.textContent = act ? T("Active: {}", act.description) : "";
    items.push(label);
    bar.replaceChildren(...items);
  }

  // --- the list in the side bar (CLD-078) ---
  function list() {
    const box = $("markups");
    const rows = [];
    const me = ctx.me.id;
    for (const r of data.redlinings) {
      const row = document.createElement("div");
      row.className = "mk" + (r.id === active ? " on" : "");
      const dot = document.createElement("span");
      const unread = !r.read_by.includes(me);
      dot.className = "dot" + (unread ? " unread" : "");
      dot.title = unread ? T("Unread") : T("Mark unread");
      dot.onclick = async (e) => {
        e.stopPropagation();
        await ctx.api(base() + "/redlinings/" + r.id + "/read", "POST", { read: unread });
        reload();
      };
      const text = document.createElement("span");
      text.innerHTML = "<b class='red'>" + t9n(r.status) + "</b> " + esc(r.description);
      row.append(dot, text);
      row.onclick = () => select(r);
      rows.push(row);
    }
    for (const g of data.greenlinings) {
      const row = document.createElement("div");
      row.className = "mk";
      row.innerHTML = "<b class='green'>" + (g.private ? t9n("Private") : t9n("Public")) + "</b> " + esc(name(g.creator));
      row.onclick = () => greenProperties(g);
      rows.push(row);
    }
    if (!rows.length) rows.push(Object.assign(document.createElement("div"), { className: "muted", textContent: T("No markups") }));
    box.replaceChildren(...rows);
  }

  async function select(r) {
    if (!r.read_by.includes(ctx.me.id)) {
      await ctx.api(base() + "/redlinings/" + r.id + "/read", "POST", { read: true });
    }
    // Selecting another closes the active one; an own Draft becomes the active one.
    active = r.status === "Draft" && mine(r) ? r.id : null;
    if (r.elements.length) ctx.goPage(r.elements[0].page);
    shown = true;
    await reload();
    tools();
    redProperties(data.redlinings.find((x) => x.id === r.id) || r);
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
        n.onclick = (ev) => { if (!tool) { ev.stopPropagation(); select(r); } };
      }
    }
    for (const gl of data.greenlinings) {
      for (const e of gl.elements.filter((x) => x.page === page)) {
        const n = shape(e, "#16a34a", g);
        n.onclick = (ev) => { if (!tool) { ev.stopPropagation(); greenProperties(gl); } };
      }
    }
    if (drawing) shape(drawing, pen === "Green" ? "#16a34a" : "#dc2626", g);
    attach(s);
  }
  function attach(s) {
    if (s.dataset.mk) return;
    s.dataset.mk = "1";
    s.addEventListener("pointerdown", (ev) => {
      if (!tool) return;
      ev.preventDefault();
      const p = toPage(ev);
      if (tool === "Text" || tool === "Attachment") {
        const text = prompt(tool === "Text" ? T("Text") : T("Name of the attachment"));
        if (text) finish({ shape: tool, page: ctx.page(), points: [p], text });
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
      if (d.shape === "Check" && d.points[0].join() === d.points[1].join()) d.points.length = 1;
      finish(d);
    });
    s.addEventListener("dblclick", () => {
      if (drawing?.shape === "Polygon" && drawing.points.length >= 3) {
        const d = drawing;
        drawing = null;
        finish(d);
      }
    });
  }

  async function finish(element) {
    try {
      if (pen === "Green") {
        await ctx.api(base() + "/greenlinings", "POST", { elements: [element] });
      } else if (active) {
        const r = data.redlinings.find((x) => x.id === active);
        await ctx.api(base() + "/redlinings/" + active, "PUT", { elements: r.elements.concat([element]) });
      } else {
        const description = await describe();
        if (description === null) { draw(); return; }
        const r = await ctx.api(base() + "/redlinings", "POST", { description, elements: [element] });
        active = r.id;
      }
    } catch (e) {
      Shell.lost(e);
    }
    shown = true;
    await reload();
    tools();
  }

  // --- texts and templates (CLD-080) ---
  function templateOptions(kind, chosen) {
    if (!settings.templates) return "";
    const own = templates.filter((t) => t.kind === kind);
    return "<select data-template><option value=''>" + t9n("Template…") + "</option>" + own.map((t) =>
      "<option value='" + esc(t.id) + "'" + (t.id === chosen ? " selected" : "") + ">" + esc(t.text.slice(0, 60)) + "</option>").join("") + "</select>";
  }
  function fillFromTemplate(dlg, area) {
    const s = dlg.querySelector("[data-template]");
    if (s) s.onchange = () => { const t = templates.find((x) => x.id === s.value); if (t) area.value = t.text; };
  }
  function ask(html) {
    const dlg = $("markup-dialog");
    dlg.innerHTML = "<form method='dialog'>" + html + "<p class='actions'><button value='cancel'>" + t9n("Cancel") +
      "</button> <button value='ok'>OK</button></p></form>";
    dlg.showModal();
    return dlg;
  }
  function closed(dlg) { return new Promise((ok) => dlg.addEventListener("close", () => ok(dlg.returnValue), { once: true })); }

  async function describe() {
    const def = settings.description_template;
    const text = templates.find((t) => t.id === def)?.text || "";
    const dlg = ask("<h3>" + t9n("New red-lining") + "</h3>" + templateOptions("Description", def) +
      "<p><textarea id='mk-desc' rows='4' cols='48' placeholder='" + t9n("Description") + "'>" + esc(text) + "</textarea></p>");
    fillFromTemplate(dlg, $("mk-desc"));
    return (await closed(dlg)) === "ok" ? $("mk-desc").value : null;
  }

  // --- properties (CLD-078, CLD-079) ---
  async function redProperties(r) {
    const editable = mine(r) && r.status === "Draft";
    const history = r.history.map((h) => "<li>" + esc(Shell.date(h.at, true)) + " " +
      esc(h.by ? name(h.by) : "") + ": " + t9n(h.status) + (h.comment ? " — " + esc(h.comment) : "") + "</li>").join("");
    const options = STATUSES.map((s) => "<option value='" + s + "'" + (s === r.status ? " selected" : "") + ">" + t9n(s) + "</option>").join("");
    const members = Object.entries(ctx.names).map(([id, n]) => "<option value='" + esc(id) + "'" +
      (id === r.assignee ? " selected" : "") + ">" + esc(n) + "</option>").join("");
    const dlg = ask("<h3>" + t9n("Red-lining") + "</h3>" +
      "<p><textarea id='mk-desc' rows='3' cols='48'" + (editable ? "" : " readonly") + ">" + esc(r.description) + "</textarea></p>" +
      "<p>" + t9n("Created by {}, {} elements", name(r.creator), r.elements.length) + "</p>" +
      (editable ? "<p><label>" + t9n("Assignee") + " <select id='mk-assignee'><option value=''>" + t9n("(none)") + "</option>" + members + "</select></label></p>" : "") +
      "<p><label>" + t9n("Status") + " <select id='mk-status'>" + options + "</select></label></p>" +
      templateOptions("Comment", settings.comment_template) +
      "<p><textarea id='mk-comment' rows='2' cols='48' placeholder='" + t9n("Comment on the status change") + "'></textarea></p>" +
      "<details><summary>" + t9n("History") + "</summary><ul>" + history + "</ul></details>" +
      (editable ? "<p><button value='delete' class='danger'>" + t9n("Delete") + "</button></p>" : ""));
    fillFromTemplate(dlg, $("mk-comment"));
    const def = templates.find((t) => t.id === settings.comment_template);
    if (def && settings.templates) $("mk-comment").value = def.text;
    const answer = await closed(dlg);
    try {
      if (answer === "delete") {
        if (confirm(T("Delete this red-lining?"))) await ctx.api(base() + "/redlinings/" + r.id, "DELETE");
      } else if (answer === "ok") {
        if (editable) {
          const assignee = $("mk-assignee").value || null;
          if ($("mk-desc").value !== r.description || assignee !== (r.assignee || null)) {
            await ctx.api(base() + "/redlinings/" + r.id, "PUT", { description: $("mk-desc").value, assignee });
          }
        }
        const status = $("mk-status").value;
        if (status !== r.status) {
          await ctx.api(base() + "/redlinings/" + r.id + "/status", "POST", { status, comment: $("mk-comment").value });
          // CLD-078: setting Review completes the active red-lining.
          if (active === r.id) active = null;
        }
      }
    } catch (e) {
      Shell.lost(e);
    }
    await reload();
    tools();
  }

  async function greenProperties(g) {
    const own = mine(g);
    const dlg = ask("<h3>" + t9n("Green-lining") + "</h3>" +
      "<p>" + t9n("Created by {}, {}", name(g.creator), Shell.date(g.created, true)) + "</p>" +
      "<p>" + t9n("Changed by {}, {}", name(g.editor), Shell.date(g.modified, true)) + "</p>" +
      "<p><label><input type='checkbox' id='mk-private'" + (g.private ? " checked" : "") + (own ? "" : " disabled") +
      "> " + t9n("Private: for you and administrators") + "</label></p>" +
      (own ? "<p><button value='delete' class='danger'>" + t9n("Delete") + "</button></p>" : ""));
    const answer = await closed(dlg);
    try {
      if (answer === "delete") {
        await ctx.api(base() + "/greenlinings/" + g.id, "DELETE");
      } else if (answer === "ok" && own && $("mk-private").checked !== g.private) {
        await ctx.api(base() + "/greenlinings/" + g.id, "PUT", { private: $("mk-private").checked });
      }
    } catch (e) {
      Shell.lost(e);
    }
    reload();
  }

  // --- the status overview: drag a red-lining between columns (CLD-079) ---
  function overview() {
    const dlg = ask("<h3>" + t9n("Red-linings by status") + "</h3><div class='board'>" + STATUSES.map((s) =>
      "<div class='col' data-status='" + s + "'><h4>" + t9n(s) + "</h4>" + data.redlinings.filter((r) => r.status === s).map((r) =>
        "<div class='ticket' draggable='true' data-id='" + esc(r.id) + "'>" + esc(r.description) + "</div>").join("") +
      "</div>").join("") + "</div>");
    dlg.querySelectorAll(".ticket").forEach((c) => {
      c.ondragstart = (e) => e.dataTransfer.setData("text/plain", c.dataset.id);
    });
    dlg.querySelectorAll(".col").forEach((col) => {
      col.ondragover = (e) => e.preventDefault();
      col.ondrop = async (e) => {
        e.preventDefault();
        const id = e.dataTransfer.getData("text/plain");
        const r = data.redlinings.find((x) => x.id === id);
        if (!r || r.status === col.dataset.status) return;
        const comment = prompt(T("Comment on the status change"), "") ?? "";
        try {
          await ctx.api(base() + "/redlinings/" + id + "/status", "POST", { status: col.dataset.status, comment });
        } catch (err) {
          Shell.lost(err);
        }
        dlg.close();
        await reload();
        overview();
      };
    });
  }

  // --- personal defaults and the template library (CLD-080, CLD-081) ---
  async function settingsDialog() {
    const opt = (kind, chosen) => "<option value=''>" + t9n("(none)") + "</option>" + templates.filter((t) => t.kind === kind).map((t) =>
      "<option value='" + esc(t.id) + "'" + (t.id === chosen ? " selected" : "") + ">" + esc(t.text.slice(0, 60)) + "</option>").join("");
    const dlg = ask("<h3>" + t9n("Markup settings") + "</h3>" +
      "<p>" + t9n("Default pen") + " <select id='st-pen'>" + [["None", L("None")], ["Red", L("Red")], ["Green", L("Green")]].map(([p, label]) =>
        "<option value='" + p + "'" + (p === settings.pen ? " selected" : "") + ">" + t9n(label) + "</option>").join("") + "</select></p>" +
      "<p><label><input type='checkbox' id='st-tpl'" + (settings.templates ? " checked" : "") + "> " + t9n("Use text templates") + "</label></p>" +
      "<p>" + t9n("Default description") + " <select id='st-desc'>" + opt("Description", settings.description_template) + "</select></p>" +
      "<p>" + t9n("Default comment on a status") + " <select id='st-comm'>" + opt("Comment", settings.comment_template) + "</select></p>" +
      "<p><label><input type='checkbox' id='st-green'" + (settings.green_private ? " checked" : "") + "> " + t9n("New green-linings are private") + "</label></p>" +
      "<h4>" + t9n("Templates of the organization") + "</h4><ul>" + templates.map((t) => "<li>" + t9n(KINDS[t.kind]) + ": " + esc(t.text) +
        " <button value='del:" + esc(t.id) + "'>" + t9n("Delete") + "</button></li>").join("") + "</ul>" +
      "<p><select id='st-kind'>" + Object.entries(KINDS).map(([k, label]) =>
        "<option value='" + k + "'>" + t9n(label) + "</option>").join("") + "</select> " +
      "<input id='st-new' size='36' placeholder='" + t9n("Text of a new template") + "'> <button value='add'>" + t9n("Add") + "</button></p>");
    const answer = await closed(dlg);
    try {
      if (answer === "add" && $("st-new").value.trim()) {
        await ctx.api("/viewer/templates", "POST", { kind: $("st-kind").value, text: $("st-new").value });
      } else if (answer.startsWith("del:")) {
        await ctx.api("/viewer/templates/" + answer.slice(4), "DELETE");
      } else if (answer === "ok") {
        settings = await ctx.api("/viewer/settings", "PUT", {
          pen: $("st-pen").value, templates: $("st-tpl").checked,
          description_template: $("st-desc").value || null, comment_template: $("st-comm").value || null,
          green_private: $("st-green").checked,
        });
        return;
      } else {
        return;
      }
    } catch (e) {
      Shell.lost(e);
    }
    templates = await ctx.api("/viewer/templates");
    settingsDialog();
  }

  // --- the project's notification routing (CLD-080) ---
  async function notifyDialog() {
    const path = "/viewer/projects/" + ctx.project;
    let n;
    try { n = await ctx.api(path + "/notifiers"); } catch (e) { Shell.lost(e); return; }
    let teams = [];
    try { teams = await ctx.api("/teams"); } catch { /* not listed for this role */ }
    const teamName = (id) => teams.find((t) => t.id === id)?.name || id;
    const dlg = ask("<h3>" + t9n("Notifications") + "</h3><p class='muted'>" +
      t9n("These get a mail when a red-lining comes to review.") + "</p><ul>" +
      n.accounts.map((a) => "<li>" + esc(name(a)) + " <button value='rma:" + esc(a) + "'>" + t9n("Remove") + "</button></li>").join("") +
      n.teams.map((t) => "<li>" + t9n("Team {}", teamName(t)) + " <button value='rmt:" + esc(t) + "'>" + t9n("Remove") + "</button></li>").join("") +
      "</ul><p><select id='nt-add'>" +
      Object.entries(ctx.names).map(([id, nm]) => "<option value='a:" + esc(id) + "'>" + esc(nm) + "</option>").join("") +
      teams.map((t) => "<option value='t:" + esc(t.id) + "'>" + t9n("Team {}", t.name) + " (" + t.members.length + ")</option>").join("") +
      "</select> <button value='add'>" + t9n("Add") + "</button></p>" +
      "<h4>" + t9n("Blocked") + "</h4><ul>" + n.blocked.map((a) => "<li>" + esc(name(a)) + " <button value='unb:" + esc(a) + "'>" + t9n("Unblock") + "</button></li>").join("") + "</ul>" +
      (n.blocked.includes(ctx.me.id) ? "" : "<p><button value='block'>" + t9n("Block notifications for me") + "</button></p>"));
    const answer = await closed(dlg);
    const subject = (v) => (v.startsWith("a:") || v.startsWith("rma:") ? { Account: v.split(":")[1] } : { Team: v.split(":")[1] });
    try {
      if (answer === "add") await ctx.api(path + "/notifiers", "POST", subject($("nt-add").value));
      else if (answer.startsWith("rm")) await ctx.api(path + "/notifiers/remove", "POST", subject(answer));
      else if (answer.startsWith("unb:")) await ctx.api(path + "/unblock/" + answer.slice(4), "POST", {});
      else if (answer === "block") await ctx.api(path + "/block", "POST", {});
      else return;
    } catch (e) {
      Shell.lost(e);
    }
    notifyDialog();
  }

  // --- delete all (administrators; CLD-078, CLD-081) ---
  async function deleteAll() {
    const dlg = ask("<h3>" + t9n("Delete the markups of this version") + "</h3>" +
      "<p><label><input type='checkbox' id='da-red' checked> " + t9n("Red-linings") + "</label></p>" +
      "<p><label><input type='checkbox' id='da-green'> " + t9n("Green-linings") + "</label></p>");
    if ((await closed(dlg)) !== "ok") return;
    try {
      const n = await ctx.api(base() + "/delete-markups", "POST", { redlinings: $("da-red").checked, greenlinings: $("da-green").checked });
      Shell.toast(T("{} markups deleted", n));
    } catch (e) {
      Shell.lost(e);
    }
    reload();
  }

  async function markAllRead() {
    await ctx.api(base() + "/read", "POST", {});
    reload();
  }

  return { start, draw, overview, settingsDialog, notifyDialog, deleteAll, markAllRead,
    redPen() { pen = "Red"; tool = tool || "Sketch"; tools(); },
    greenPen() { pen = "Green"; tool = "Sketch"; tools(); },
    toggle() { shown = !shown; tools(); draw(); } };
})();
