// Master data in the cloud (T14.31; spec CLD-040, MD-004): the organization's schemes, each a
// tree of directories, and uploads of files and folders into it. An upload adds and replaces;
// nothing is deleted here, since the desktop programs hold copies.
"use strict";

(() => {
  const { T, h, json, attempt, button } = Shell;
  const main = document.getElementById("main");
  const SUFFIX = " (cloud)";
  let changes = false, schemes = [], open = null, files = [], here = "";

  const base = () => "/schemes/" + open.id + "/files/";
  const encoded = (path) => path.split("/").map(encodeURIComponent).join("/");

  function go(scheme, folder) {
    location.hash = new URLSearchParams(scheme ? { scheme, ...(folder ? { folder } : {}) } : {}).toString();
  }

  async function read() {
    schemes = await json("GET", "/schemes");
    open = open && (schemes.find((s) => s.id === open.id || s.name === open.name) || null);
    files = open && open.id ? await json("GET", "/schemes/" + open.id + "/files") : [];
  }

  /** Uploads `list` into the folder shown; a folder comes with the paths below it. */
  async function send(list) {
    const sent = [...list].map((f) => [f, here + (f.webkitRelativePath || f.name)]);
    if (!sent.length) return;
    const there = new Set(files.map((f) => f.path.toLowerCase()));
    const replaced = sent.filter(([, path]) => there.has(path.toLowerCase())).length;
    if (replaced && !(await Shell.sure(T("Upload"), T("{} of the files are here already and are replaced for everybody.", replaced), T("Upload")))) return;
    const target = "/schemes/by-name/" + encodeURIComponent(open.name) + "/files/";
    for (const [file, path] of sent) {
      const done = await attempt(() => Shell.upload(target + encoded(path) + "?modified=" + Math.floor(file.lastModified / 1000),
        file, path));
      // One that is refused says why; the rest would mostly be refused for the same reason.
      if (!done) break;
    }
    await attempt(read);
    draw();
  }

  function choose(folder) {
    const input = h("input", { type: "file", multiple: true, webkitdirectory: folder });
    input.addEventListener("change", () => send(input.files));
    input.click();
  }

  /** A scheme is there with its first file; until then it is a name on this page. */
  const create = () => Shell.dialog(T("New master data scheme"), (close) => Shell.form({}, T("Create"), async (values) => {
    const name = values.name.trim();
    close(true);
    const full = name.endsWith(SUFFIX) ? name : name + SUFFIX;
    open = schemes.find((s) => s.name === full) || { id: null, name: full };
    files = [];
    here = "";
    if (open.id) return go(open.id);
    draw();
  }, Shell.field(T("Name"), { name: "name", required: true, maxLength: 190 }),
  h("p", { className: "muted" }, T("The scheme is stored with the first file you upload into it."))));

  function overview() {
    main.replaceChildren(...DataPages.head("/data/schemes/"),
      h("div", { className: "tools" }, changes && button(T("New scheme…"), create, "main")),
      h("ul", { className: "list" }, schemes.map((s) => h("li", {}, h("button", { type: "button", onclick: () => go(s.id) },
        s.name, h("small", {}, T("changed {}", Shell.date(s.modified, true)))))),
      !schemes.length && h("li", { className: "none" }, T("There is no master data scheme yet."))),
      h("p", { className: "muted gap" }, T("The desktop program uploads a whole directory scheme from its directory settings and uses these schemes from there.")));
  }

  function draw() {
    if (!open) return overview();
    const folders = new Map(), content = [];
    for (const f of files) {
      if (!f.path.startsWith(here)) continue;
      const rest = f.path.slice(here.length), cut = rest.indexOf("/");
      if (cut < 0) content.push([rest, f]);
      else folders.set(rest.slice(0, cut), (folders.get(rest.slice(0, cut)) || 0) + 1);
    }
    const byName = (a, b) => a[0].localeCompare(b[0], undefined, { numeric: true });
    const steps = here.split("/").filter(Boolean);
    main.replaceChildren(...[...DataPages.head("/data/schemes/"),
      h("nav", { className: "path", "aria-label": T("Folder") }, button(T("Master data"), () => { open = null; go(null); draw(); }), "/",
        h("strong", {}, button(open.name, () => go(open.id))),
        steps.flatMap((s, k) => ["/", button(s, () => go(open.id, steps.slice(0, k + 1).join("/")))])),
      changes && h("div", { className: "tools" }, button(T("Upload files…"), () => choose(false), "main"),
        button(T("Upload a folder…"), () => choose(true))),
      h("ul", { className: "list" },
        [...folders].sort(byName).map(([name, count]) => h("li", {}, h("span", { className: "icon", "aria-hidden": "true" }, "\u{1F4C1}"),
          h("button", { type: "button", onclick: () => go(open.id, here + name) }, name, h("small", {}, T("{} files", count))))),
        content.sort(byName).map(([name, f]) => h("li", {}, h("span", { className: "icon", "aria-hidden": "true" }, "\u{1F4C4}"),
          h("button", { type: "button", title: T("Download"), onclick: () => attempt(() => Shell.save(base() + encoded(f.path), name)) },
            name, h("small", {}, Shell.size(f.size) + " · " + Shell.date(f.modified, true))))),
        !folders.size && !content.length && h("li", { className: "none" }, T("There is nothing in this folder."))),
    ].flat().filter(Boolean));
  }

  async function locate() {
    const q = new URLSearchParams(location.hash.slice(1));
    const id = q.get("scheme");
    if (id && open?.id !== id) {
      open = schemes.find((s) => s.id === id) || null;
      await read();
    } else if (!id) {
      open = null;
    }
    here = q.get("folder") ? q.get("folder") + "/" : "";
    draw();
  }

  Shell.page(main, async () => {
    const me = await json("GET", "/me");
    changes = ACCESS_BY_ROLE[me.account.role || "Guest"].includes("Upload");
    await read();
    await locate();
    window.addEventListener("hashchange", () => attempt(locate));
  });
})();
