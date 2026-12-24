// The web project viewer (T9.14; spec CLD-070 ... CLD-077, CLD-082).
"use strict";

(() => {
  const { T, h, json, attempt } = Shell;
  const API = "/api/v1";
  const $ = (id) => document.getElementById(id);
  let projects = [], project = null, form = null, pageIndex = 0, zoom = 1;
  let hits = [], hit = -1;
  let me = null, names = {}, cube = [], view3d = null, hideMode = false;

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
    if (!confirm(on ? T("View this project online again?") : T("Keep this project for offline viewing?"))) return;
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
    $("projects").replaceChildren(...projects.map((p) => button(p.name + (isOffline(p.id) ? " ⬇" : ""),
      () => attempt(() => open(p)), project && p.id === project.id)));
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
      return open(projects[0]);
    }
    if (offline().account && offline().account !== me.account.id) await Shell.forget();
    for (const a of await json("GET", "/accounts").catch(() => [])) names[a.id] = a.name;
    projects = await json("GET", "/viewer/projects");
    fill();
    listProjects();
    return projects.length ? open(asked() || projects[0]) : undefined;
  }

  /** The project of the data management item the address names. */
  function asked() {
    const item = new URLSearchParams(location.hash.slice(1)).get("item");
    return projects.find((p) => p.item === item);
  }

  async function open(p, number) {
    project = p;
    const versions = p.versions;
    listProjects();
    if (!versions.length) return;
    const v = number || versions[0].number;
    // CLD-074: the current version first, the older ones below it.
    $("version").replaceChildren(...versions.map((x, k) => h("option", { value: x.number, selected: x.number === v },
      k === 0 ? T("Version {} (current)", x.number) : T("Version {}", x.number))));
    form = await formOf(p.id, v);
    pageIndex = 0;
    hits = [];
    hit = -1;
    $("hits").textContent = "";
    close3d();
    showPages();
    showModels();
    showPage();
    // Offline, markups wait for the connection.
    if (me) {
      await Markup.start({ api: (path, method, body) => json(method || "GET", path, body), project: p.id, version: v,
        me: me.account, names, page: () => pageIndex, goPage: (n) => { if (n !== pageIndex) goPage(n); } });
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

  function showPages() {
    $("pages").replaceChildren(...form.pages.map((p, k) => button(p.name, () => goPage(k), k === pageIndex)));
  }

  function showPage() {
    const p = form && form.pages[pageIndex];
    close3d();
    // The drawing is what somebody published: the page's policy keeps scripts in it from running.
    if (p) $("page").innerHTML = p.svg;
    else $("page").replaceChildren(h("p", { className: "muted" }, T("No pages")));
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

  async function open3d(k) {
    const m = form && (form.models || [])[k];
    if (!m) return;
    if (!cube.length) cube = await (await fetch(API + "/viewer/cube")).json();
    close3d();
    document.body.classList.add("three");
    const box = $("model");
    try {
      view3d = Model3d.open(box.querySelector(".view"), box.querySelector(".cube"), m.gltf, cube);
      $("state").textContent = T("{}: {} objects", m.name, view3d.count);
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
        + "&version=" + $("version").value);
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
        onchange: (e) => project && attempt(() => open(project, Number(e.target.value))) }),
      h("input", { id: "find", size: 22, placeholder: T("Search pages (Alt+S)"), "aria-label": T("Search pages (Alt+S)"),
        onkeydown: (e) => { if (e.key === "Enter") attempt(search); } }),
      h("button", { type: "button", title: T("Uniform or real line width (W)"),
        onclick: () => document.body.classList.toggle("uniform") }, T("Line width")),
      h("select", { title: T("Colours"), "aria-label": T("Colours"), onchange: (e) => colors(e.target.value) },
        [["", T("Colour")], ["grey", T("Grayscale")], ["bw", T("Black and white")]].map(([v, text]) =>
          h("option", { value: v, selected: v === mode }, text))),
      h("button", { type: "button", title: T("Keep this project for offline viewing"),
        onclick: () => attempt(toggleOffline) }, T("Offline")));
    // A program's token has one role, a person one in each product.
    const administers = me && (Shell.organization()?.roles.Viewer || me.account.role) === "Admin";
    const markups = [
      button(T("Status overview"), () => Markup.overview()),
      button(T("Mark all read"), () => attempt(Markup.markAllRead)),
      button(T("Notifications"), () => attempt(Markup.notifyDialog)),
      button(T("Markup settings"), () => Markup.settingsDialog()),
      administers && button(T("Delete all markups"), () => Markup.deleteAll()),
    ];
    const part = (title, id, ...more) => [h("h3", {}, title), ...more, h("div", { id })];
    $("side").replaceChildren(...[part(T("Projects"), "projects"), part(T("Pages"), "pages"), part("3D", "models"),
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
    FullScreen: () => (document.fullscreenElement ? document.exitFullscreen()
      : document.documentElement.requestFullscreen()),
  };

  async function keys() {
    // CLD-073: the shortcut table is the server's, one list for every client.
    const table = await (await fetch(API + "/viewer/shortcuts")).json();
    document.addEventListener("keydown", (e) => {
      if (["INPUT", "TEXTAREA", "SELECT"].includes(e.target.tagName) || document.querySelector("dialog[open]")) return;
      const s = table.find((x) => x.key.toLowerCase() === e.key.toLowerCase()
        && !!x.alt === e.altKey && !!x.ctrl === (e.ctrlKey || e.metaKey));
      const run = s && commands[s.command];
      if (run) {
        e.preventDefault();
        run();
      }
    });
  }

  window.addEventListener("hashchange", () => {
    const p = asked();
    if (p) attempt(() => open(p));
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
