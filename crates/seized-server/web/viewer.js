// The web project viewer (T9.14, T14.31; spec CLD-070 ... CLD-077, CLD-082). The address may name
// what to show: item (the project's, in data management), version, redlining; and with client the
// page stands in the desktop program, which keeps nothing offline and draws no markups.
"use strict";

(() => {
  const { T, L, h, json, attempt } = Shell;
  const API = "/api/v1";
  const $ = (id) => document.getElementById(id);
  let projects = [], project = null, form = null, pageIndex = 0, zoom = 1;
  let hits = [], hit = -1;
  let me = null, names = {}, cube = [], view3d = null, hideMode = false, marked = -1;
  let items = [], adds = false;
  let language = "", device = null, listed = false;

  const address = () => new URLSearchParams(location.hash.slice(1));
  const client = address().has("client");

  function button(text, click, on) {
    return h("button", { type: "button", className: on ? "on" : "", onclick: click }, text);
  }

  // ---- Projects kept for offline viewing (CLD-077) ----

  /** Which are kept, and for whom: another person at this browser does not see them. */
  function offline() {
    try {
      const kept = JSON.parse(localStorage.getItem("seized-offline"));
      if (kept && Array.isArray(kept.projects)) return kept;
    } catch { /* none */ }
    return { account: "", projects: [] };
  }
  const isOffline = (id) => offline().projects.some((p) => p.id === id);
  const formPath = (id, number) => API + "/viewer/projects/" + id + "/versions/" + number + "/form";

  async function toggleOffline() {
    if (!project || !me || !("caches" in window)) return;
    const on = isOffline(project.id);
    if (!await Shell.sure(project.name, on ? T("View this project online again?")
      : T("Keep this project for offline viewing?"), on ? T("View online") : T("Keep"))) return;
    const chosen = project;
    const change = async () => {
      const cache = await caches.open(Shell.KEPT);
      for (const v of chosen.versions) {
        const path = formPath(chosen.id, v.number);
        if (on) await cache.delete(path);
        else await cache.put(path, await Shell.ask("GET", path.slice(API.length)));
      }
    };
    // CLD-007: a large project takes a while, so the notification list follows it.
    await Shell.task(T("Offline") + ": " + chosen.name, change());
    const others = offline().projects.filter((p) => p.id !== chosen.id);
    localStorage.setItem("seized-offline", JSON.stringify({ account: me.account.id,
      projects: on ? others : [...others, chosen] }));
    listProjects();
  }

  // ---- Projects and pages ----

  function listProjects() {
    const open = projects.find((p) => p.id === project?.id);
    $("projects").replaceChildren(...[
      ...projects.map((p) => button(p.name + (isOffline(p.id) ? " ⬇" : ""),
        () => attempt(() => show(p)), p === open)),
      me && !client && h("div", { className: "small" }, open && projectTools(open),
        button(T("Add project…"), () => attempt(addProject))),
    ].flat(Infinity).filter(Boolean));
  }

  // ---- Adding, sharing and deleting (CLD-074 ... CLD-076) ----

  /** Whether the caller may do `op` with `item`: in data management, or as the viewer sees them. */
  function may(item, op, product) {
    const role = (product === "Viewer" && Shell.organization()?.roles.Viewer) || me.account.role || "Guest";
    return (ACCESS_BY_PERMISSION[role]?.[item.permission || "None"] || []).includes(op);
  }

  function projectTools(p) {
    const item = items.find((i) => i.id === p.item);
    if (!item) return [];
    const change = may(item, "Share");
    const latest = p.versions[0]?.number, version = Number($("version").value);
    return [
      (change || may(item, "ViewSharedWith")) && button(change ? T("Share…") : T("Shared with…"),
        () => Share.open(item, { change, outside: true, invite: change && me.manages })),
      adds && may(item, "Publish") && button(T("New version…"), () => attempt(() => addVersion(item))),
      may(item, "Delete", "Viewer") && version > 0 && button(version === latest ? T("Delete current version…")
        : T("Delete version {}…", version), () => attempt(() => removeVersion(p, version))),
      may(item, "Delete", "Viewer") && button(T("Remove from the viewer…"), () => attempt(() => removeProject(p))),
    ];
  }

  const archive = (props) => Shell.field(T("Project archive ({})", Share.PROJECT),
    { type: "file", name: "file", accept: Share.PROJECT, required: true, ...props });

  /** Uploads `file` as project `name` of `folder` and publishes it; the viewer then shows it. */
  async function publish(folder, name, file) {
    const item = await Shell.upload("/folders/" + folder + "/projects/" + encodeURIComponent(name), file, name);
    await Share.publish(item);
    await reload();
    const p = projects.find((x) => x.item === item.id);
    if (p) await show(p);
  }

  async function addProject() {
    if (!adds) return Shell.toast(T("In the demo tier no projects are added"));
    const folders = await json("GET", "/folders");
    const path = (f) => (f.parent ? path(folders.find((x) => x.id === f.parent) || { name: "…" }) + " / " : "") + f.name;
    if (!ACCESS_BY_ROLE[me.account.role || "Guest"].includes("Upload")) {
      return Shell.toast(T("Your role adds no projects"));
    }
    if (!folders.length) return Shell.toast(T("Create a folder in data management first"));
    return Shell.dialog(T("Add a project"), (close) => [
      h("p", {}, T("The archive goes to data management; the viewer shows the pages and 3D layouts drawn from it.")),
      Shell.form({}, T("Add"), async ({ file, folder }) => {
        const there = items.find((i) => i.folder === folder && i.name === file.name && i.kind === "Project");
        if (there && !await Shell.sure(file.name,
          T("There is a project of this name in the folder. Its archive is replaced, and it gets a new version here."),
          T("Replace"))) return;
        close(true);
        await attempt(() => publish(folder, file.name, file));
      }, archive(), Shell.field(T("Folder"), { name: "folder" },
        ...folders.map((f) => [f.id, path(f)]).sort((a, b) => a[1].localeCompare(b[1]))
          .map(([id, name]) => Shell.choice(id, name))))]);
  }

  function addVersion(item) {
    return Shell.dialog(T("New version of {}", item.name), (close) => [
      h("p", {}, T("Everybody the project is shared with gets a mail. Versions there are stay, with their markups.")),
      Shell.form({}, T("Add"), async ({ file }) => {
        close(true);
        await attempt(() => publish(item.folder, item.name, file));
      }, archive())]);
  }

  async function removeVersion(p, number) {
    if (!await Shell.sure(T("Delete version {}", number),
      T("The version goes from the viewer with its markups. The other versions stay."), T("Delete"))) return;
    const left = await json("DELETE", "/viewer/projects/" + p.id + "/versions/" + number);
    await reload();
    if (left.versions.length) await show(projects.find((x) => x.id === p.id));
  }

  async function removeProject(p) {
    if (!await Shell.sure(p.name,
      T("All its versions and their markups go from the viewer. The archive stays in data management."),
      T("Remove"))) return;
    await json("DELETE", "/viewer/projects/" + p.id);
    project = null;
    await reload();
    if (projects.length) await show(projects[0]);
    else clear();
  }

  /** Empties the page: no project is open. */
  function clear() {
    project = form = null;
    close3d();
    Markup.stop();
    $("device").hidden = $("language").hidden = true;
    for (const id of ["version", "pages", "models", "devices", "hits"]) $(id).replaceChildren();
    $("state").textContent = "";
    $("page").replaceChildren(h("p", { className: "muted" }, T("There is no project here yet.")));
  }

  async function reload() {
    [projects, items] = await Promise.all([json("GET", "/viewer/projects"), json("GET", "/items").catch(() => [])]);
    listProjects();
  }

  async function load() {
    try {
      me = await json("GET", "/me");
    } catch (e) {
      // The server did not answer at all: what was kept is shown.
      if (e.status) throw e;
      projects = offline().projects;
      if (!projects.length) throw new Error(T("There is no connection, and no project was kept for offline viewing"));
      fill();
      return show(projects[0]);
    }
    if (offline().account && offline().account !== me.account.id) await Shell.forget();
    for (const a of await json("GET", "/accounts").catch(() => [])) names[a.id] = a.name;
    // CLD-070: in the demo tier nothing is added.
    adds = await json("GET", "/viewer/tier") !== "Demo";
    fill();
    await reload();
    if (!projects.length) return clear();
    return (await follow()) || show(projects[0]);
  }

  /** Shows what the address names; false when it names no project there is. */
  async function follow() {
    const to = address();
    const p = projects.find((x) => x.item === to.get("item"));
    if (!p) return false;
    const number = Number(to.get("version"));
    await show(p, p.versions.some((v) => v.number === number) ? number : undefined);
    if (me && to.get("redlining")) await Markup.show(to.get("redlining"));
    return true;
  }

  async function show(p, number) {
    project = p;
    const versions = p.versions;
    if (!versions.length) {
      $("version").replaceChildren();
      listProjects();
      return;
    }
    const v = number || versions[0].number;
    // CLD-074: the current version first, the older ones below it.
    $("version").replaceChildren(...versions.map((x, k) => h("option", { value: x.number, selected: x.number === v },
      k === 0 ? T("Version {} (current)", x.number) : T("Version {}", x.number))));
    listProjects();
    form = await formOf(p.id, v);
    pageIndex = 0;
    device = null;
    showLanguages();
    hits = [];
    hit = -1;
    $("hits").textContent = "";
    close3d();
    showPages();
    showDevices();
    showModels();
    showPage();
    // Offline, markups wait for the connection.
    if (me) {
      await Markup.start({ api: (path, method, body) => json(method || "GET", path, body), project: p.id, version: v,
        me: me.account, names, client, item: p.item, page: () => pageIndex, goPage: (n) => { if (n !== pageIndex) goPage(n); } });
    }
  }

  async function formOf(id, number) {
    const path = formPath(id, number);
    // CLD-077: an offline project comes from the cache first.
    if ("caches" in window) {
      const cached = await (await caches.open(Shell.KEPT)).match(path);
      if (cached) return cached.json();
    }
    return json("GET", path.slice(API.length));
  }

  function goPage(n) {
    pageIndex = n;
    showPage();
    showPages();
  }

  // ---- The languages of the pages (CLD-074) ----

  function languageName(code) {
    try {
      return new Intl.DisplayNames([document.documentElement.lang || "en"], { type: "language" })
        .of(code.replace("_", "-"));
    } catch {
      return code;
    }
  }

  /** Offers the languages the version was drawn in; the chosen one stays where it has it. */
  function showLanguages() {
    const more = (form.translations || []).map((t) => t.language);
    if (!more.includes(language)) language = "";
    const published = (form.languages || []).map(languageName).join(", ");
    $("language").replaceChildren(...["", ...more].map((code) => h("option", { value: code, selected: code === language },
      code ? languageName(code) : published || T("As published"))));
    $("language").hidden = !more.length;
  }

  function chooseLanguage(code) {
    language = code;
    hits = [];
    delete $("find").dataset.q;
    $("hits").replaceChildren();
    showPage();
  }

  /** Page `k` in the chosen language; one that is the same in all is there once. */
  function pageOf(k) {
    const other = (form.translations || []).find((t) => t.language === language);
    return other?.pages.find(([at]) => at === k)?.[1] || form.pages[k];
  }

  // ---- The devices and where they are represented (CLD-073) ----

  function showDevices() {
    const all = form.devices || [];
    const wanted = $("device").value.trim().toLowerCase();
    const found = all.map((d, k) => [d, k]).filter(([d]) => d.name.toLowerCase().includes(wanted));
    // A plant has thousands: the box above the list narrows it.
    const most = 200;
    $("device").hidden = all.length < 10;
    $("devices").replaceChildren(...found.slice(0, most).flatMap(([d, k]) => [
      button(d.name, () => choose(k), k === device),
      ...(k === device ? places(d) : []),
    ]), ...(found.length > most ? [T("{} more", found.length - most)] : []), ...(found.length ? [] : [T("No devices")]));
  }

  function places(d) {
    return [h("div", { className: "places small" },
      button(T("Representations ({})", d.places.length), representations),
      ...(listed ? d.places.map((p) => button("↪ " + form.pages[p.page].name, () => goPlace(p))) : []))];
  }

  function choose(k) {
    if (k !== device) listed = false;
    device = k;
    goPlace(form.devices[k].places[0]);
    showDevices();
  }

  function representations() {
    if (device === null) return;
    listed = !listed;
    showDevices();
    $("devices").querySelector(".places")?.scrollIntoView({ block: "nearest" });
  }

  function goPlace(p) {
    goPage(p.page);
    $("page").querySelector("#place .on")?.scrollIntoView({ block: "center", inline: "center" });
  }

  /** Frames the chosen device on the page; a click on a device there chooses it. */
  function markPlaces() {
    const svg = $("page").querySelector("svg");
    if (!svg) return;
    const NS = "http://www.w3.org/2000/svg";
    const g = document.createElementNS(NS, "g");
    g.id = "place";
    (form.devices || []).forEach((d, k) => d.places.filter((p) => p.page === pageIndex).forEach((p) => {
      const r = document.createElementNS(NS, "rect");
      // Room around it, so that a thin symbol can be clicked.
      for (const [name, value] of Object.entries({ x: p.x - 1, y: p.y - 1, width: p.width + 2, height: p.height + 2 })) {
        r.setAttribute(name, value);
      }
      if (k === device) r.classList.add("on");
      r.append(Object.assign(document.createElementNS(NS, "title"), { textContent: d.name }));
      r.addEventListener("click", () => { if (!Markup.busy()) attempt(() => choose(k)); });
      g.append(r);
    }));
    // The large ones first, so that what stands in a box is clicked and not the box.
    const area = (r) => r.getAttribute("width") * r.getAttribute("height");
    g.replaceChildren(...[...g.children].sort((a, b) => area(b) - area(a)));
    svg.append(g);
  }

  function showPages() {
    $("pages").replaceChildren(...form.pages.map((p, k) => button(p.name, () => goPage(k), k === pageIndex)));
  }

  function showPage() {
    const p = form && pageOf(pageIndex);
    close3d();
    // The drawing is what somebody published: the page's policy keeps scripts in it from running.
    if (p) $("page").innerHTML = p.svg;
    else $("page").replaceChildren(h("p", { className: "muted" }, T("No pages")));
    if (p) markPlaces();
    Markup.draw();
    $("page").style.width = (zoom * 100) + "%";
    $("state").textContent = [!me && T("Offline"), p && (pageIndex + 1) + " / " + form.pages.length]
      .filter(Boolean).join(" · ");
  }

  // ---- The 3D area (CLD-082) ----

  function showModels() {
    const models = form.models || [];
    $("models").replaceChildren(...(models.length ? models.map((m, k) => button(m.name || T("Layout space {}", k + 1),
      () => attempt(() => open3d(k)))) : [T("No 3D layout")]));
  }

  const SIDES = { "1,0,0": L("Right"), "-1,0,0": L("Left"), "0,1,0": L("Back"), "0,-1,0": L("Front"),
    "0,0,1": L("Top"), "0,0,-1": L("Bottom") };

  async function open3d(k) {
    const m = form && (form.models || [])[k];
    if (!m) return;
    if (!cube.length) cube = await (await fetch(API + "/viewer/cube")).json();
    for (const side of Object.keys(Model3d.labels)) Model3d.labels[side] = T(SIDES[side]);
    close3d();
    document.body.classList.add("three");
    const box = $("model");
    try {
      const count = () => { $("state").textContent = T("{}: {} objects", m.name, view3d.count); };
      // A click marks an object and names it; one beside them, or on it again, ends that.
      view3d = Model3d.open(box.querySelector(".view"), box.querySelector(".cube"), m.gltf, cube, (name, k) => {
        marked = k === marked ? -1 : k;
        view3d.mark(marked);
        if (marked < 0) count();
        else $("state").textContent = name;
      });
      marked = -1;
      count();
    } catch (e) {
      $("state").textContent = e.message;
    }
  }

  function hideOnClick(on) {
    hideMode = on;
    $("m-hide").classList.toggle("on", on);
    view3d?.setHideMode(on);
  }

  function close3d() {
    view3d?.close();
    view3d = null;
    hideOnClick(false);
    document.body.classList.remove("three");
  }

  // ---- Search (CLD-072): substring, case-insensitive, pages only ----

  async function search() {
    const q = $("find").value.trim();
    if (!q || !project) return;
    // Searching again goes to the next page.
    if (hits.length && $("find").dataset.q === q) {
      hit = (hit + 1) % hits.length;
    } else {
      hits = await json("GET", "/viewer/projects/" + project.id + "/search?q=" + encodeURIComponent(q)
        + "&version=" + $("version").value + (language && "&language=" + encodeURIComponent(language)));
      hit = hits.length ? 0 : -1;
      $("find").dataset.q = q;
      $("hits").replaceChildren(...(hits.length ? hits.map((x, k) => button(x.name + ": " + x.texts.join(", "), () => {
        hit = k;
        goPage(hits[hit].page);
      })) : [T("Nothing found")]));
    }
    if (hit >= 0) goPage(hits[hit].page);
  }

  // ---- The frame of the page ----

  function colors(mode) {
    document.body.classList.remove("grey", "bw");
    if (mode) document.body.classList.add(mode);
  }

  /** Puts the tools and the side bar into the page, as the person's settings say (CLD-013). */
  function fill() {
    const settings = Shell.session()?.identity?.settings;
    const mode = settings?.viewer_colors || "";
    document.body.classList.toggle("uniform", !!settings?.viewer_uniform_lines);
    colors(mode);
    $("tools").replaceChildren(
      h("select", { id: "version", title: T("Version"), "aria-label": T("Version"),
        onchange: (e) => project && attempt(() => show(project, Number(e.target.value))) }),
      h("select", { id: "language", title: T("Language"), "aria-label": T("Language"), hidden: true,
        onchange: (e) => form && chooseLanguage(e.target.value) }),
      h("input", { id: "find", size: 22, placeholder: T("Search pages (Alt+S)"), "aria-label": T("Search pages (Alt+S)"),
        onkeydown: (e) => { if (e.key === "Enter") attempt(search); } }),
      h("button", { type: "button", title: T("Uniform or real line width (W)"),
        onclick: () => document.body.classList.toggle("uniform") }, T("Line width")),
      h("select", { title: T("Colours"), "aria-label": T("Colours"), onchange: (e) => colors(e.target.value) },
        [["", T("Colour")], ["grey", T("Grayscale")], ["bw", T("Black and white")]].map(([v, text]) =>
          h("option", { value: v, selected: v === mode }, text))),
      !client && h("button", { type: "button", title: T("Keep this project for offline viewing"),
        onclick: () => attempt(toggleOffline) }, T("Offline")) || "");
    document.body.classList.toggle("client", client);
    // A program's token has one role, a person one in each product.
    const administers = me && (Shell.organization()?.roles.Viewer || me.account.role) === "Admin";
    const markups = [
      button(T("Status overview"), () => attempt(Markup.overview)),
      button(T("Mark all read"), () => attempt(Markup.markAllRead)),
      button(T("Notifications"), () => attempt(Markup.notifyDialog)),
      button(T("Markup settings"), () => attempt(Markup.settingsDialog)),
      administers && button(T("Delete all markups"), () => attempt(Markup.deleteAll)),
    ];
    const part = (title, id, ...more) => [h("h3", {}, title), ...more, h("div", { id })];
    $("side").replaceChildren(...[part(T("Projects"), "projects"), part(T("Pages"), "pages"), part("3D", "models"),
      part(T("Devices"), "devices", h("input", { id: "device", placeholder: T("Filter"), "aria-label": T("Filter devices"),
        oninput: () => form && showDevices() })),
      part(T("Search results"), "hits"), part(T("Markups"), "markups", me && markups)].flat(Infinity).filter(Boolean));
    $("model").querySelector(".cube").title = T("Click a face, an edge or a corner");
    $("model-tools").replaceChildren(button(T("Pages"), showPage), button(T("Reset view"), () => view3d?.reset()),
      h("button", { type: "button", id: "m-hide", onclick: () => hideOnClick(!hideMode) }, T("Hide on click")),
      button(T("Show all"), () => view3d?.showAll()));
  }

  const commands = {
    Projects: () => $("projects").querySelector("button")?.focus(),
    Pages: () => $("pages").querySelector("button")?.focus(),
    NextPage: () => { if (form && pageIndex + 1 < form.pages.length) goPage(pageIndex + 1); },
    PreviousPage: () => { if (pageIndex > 0) goPage(pageIndex - 1); },
    Devices: () => ($("devices").querySelector("button.on") || $("devices").querySelector("button"))?.focus(),
    Representations: representations,
    Search: () => $("find").focus(),
    ToggleLineWidth: () => document.body.classList.toggle("uniform"),
    ZoomIn: () => { zoom = Math.min(zoom * 1.25, 8); showPage(); },
    ZoomOut: () => { zoom = Math.max(zoom / 1.25, 0.25); showPage(); },
    Zoom100: () => { zoom = 1; showPage(); },
    Model3d: () => (view3d ? showPage() : attempt(() => open3d(0))),
    RedLinings: () => $("markups").querySelector(".mk")?.click(),
    GreenLinings: () => [...$("markups").querySelectorAll(".mk")].find((m) => m.querySelector(".green"))?.click(),
    ToggleMarkups: () => Markup.toggle(),
    RedArea: () => Markup.redPen(),
    GreenArea: () => Markup.greenPen(),
    CloseSelection: () => {
      // The keys no longer go to a button that is not seen.
      if ($("side").contains(document.activeElement)) document.activeElement.blur();
      document.body.classList.add("closed");
    },
    OpenSelection: () => document.body.classList.remove("closed"),
    Undo: () => attempt(Markup.undo),
    Redo: () => attempt(Markup.redo),
    Cut: () => attempt(() => Markup.copy(true)),
    Copy: () => attempt(() => Markup.copy(false)),
    Paste: () => attempt(Markup.paste),
    FullScreen: () => (document.fullscreenElement ? document.exitFullscreen()
      : document.documentElement.requestFullscreen()),
  };

  async function keys() {
    // CLD-073: the shortcut table is the server's, one list for every client.
    const table = await (await fetch(API + "/viewer/shortcuts")).json();
    document.addEventListener("keydown", (e) => {
      if (["INPUT", "TEXTAREA", "SELECT"].includes(e.target.tagName) || document.querySelector("dialog[open]")) return;
      // Enter on a button presses it.
      if (e.key === "Enter" && e.target.tagName === "BUTTON") return;
      if (!e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && Markup.key(e.key)) return e.preventDefault();
      const s = table.find((x) => x.key.toLowerCase() === e.key.toLowerCase()
        && !!x.alt === e.altKey && !!x.ctrl === (e.ctrlKey || e.metaKey)
        // A sign like + may need Shift on the keyboard; for a letter it is another command.
        && (!/^[a-z]$/i.test(e.key) || !!x.shift === e.shiftKey));
      // Texts marked on the page are copied as anywhere.
      if (s?.command === "Copy" && !getSelection().isCollapsed) return;
      const run = s && commands[s.command];
      if (run) {
        e.preventDefault();
        run();
      }
    });
  }

  window.addEventListener("hashchange", () => {
    if (me) attempt(async () => {
      await reload();
      await follow();
    });
  });
  if ("serviceWorker" in navigator) navigator.serviceWorker.register("sw.js").catch(() => {});
  Shell.page($("entry"), async () => {
    document.body.classList.add("ready");
    $("entry").replaceChildren();
    try {
      await load();
      await keys();
    } catch (e) {
      document.body.classList.remove("ready");
      throw e;
    }
  });
})();
