// Data management (T14.31, ADR-0304; spec CLD-027 ... CLD-037): the organization's folders with
// their projects and files. What somebody may do with one is worked out by the server's own
// rules (access.js); the server checks it again.
"use strict";

(() => {
  const { T, L, h, json, attempt, button } = Shell;
  const main = document.getElementById("main");
  const PROJECT = ".sschbak";
  let me = null, folders = [], items = [], names = {}, here = null, chosen = null;

  const role = () => me.account.role || "Guest";
  const may = (item, op) => (ACCESS_BY_PERMISSION[role()][item.permission || "None"] || []).includes(op);
  const mayAnywhere = (op) => ACCESS_BY_ROLE[role()].includes(op);
  const folderOf = (id) => folders.find((f) => f.id === id) || null;
  const isProject = (item) => item.kind === "Project";

  function pathOf(id) {
    const out = [];
    for (let f = folderOf(id); f; f = folderOf(f.parent)) out.unshift(f);
    return out;
  }

  async function load() {
    [folders, items] = await Promise.all([json("GET", "/folders"), json("GET", "/items")]);
    if (here && !folderOf(here)) here = null;
    if (chosen && !(chosen.kind ? items : folders).some((x) => x.id === chosen.id)) chosen = null;
    draw();
  }

  /** Does something that changes what is shown. */
  const change = (what) => attempt(async () => {
    await what();
    await load();
  });

  // ---- Folders (CLD-035) ----

  function named(title, name, submit, run) {
    return Shell.dialog(title, (close) => Shell.form({}, submit, async (values) => {
      await run(values.name.trim());
      close(true);
      await load();
    }, Shell.field(T("Name"), { name: "name", value: name, required: true, maxLength: 200 })));
  }

  const newFolder = () => named(T("New folder"), "", T("Create"),
    (name) => json("POST", "/folders", { parent: here, name }));
  const rename = (f) => named(T("Rename folder"), f.name, T("Rename"),
    (name) => json("POST", "/folders/" + f.id + "/rename", { name }));

  function below(folder) {
    const all = [folder.id];
    for (const id of all) all.push(...folders.filter((f) => f.parent === id).map((f) => f.id));
    return all;
  }

  async function removeFolder(f) {
    const inside = below(f);
    const projects = items.filter((i) => isProject(i) && inside.includes(i.folder)).length;
    const text = T("The folder {} goes for everyone, with its folders and files and {} projects you see in it.", f.name, projects);
    if (await Shell.sure(T("Delete folder"), text, T("Delete"))) {
      await change(() => json("DELETE", "/folders/" + f.id));
    }
  }

  /** Asks for a folder to move `x` to: not itself, nor what lies in it. */
  function moveDialog(x) {
    const barred = x.kind ? [x.folder] : [...below(x), x.parent];
    const targets = folders.filter((f) => !barred.includes(f.id))
      .map((f) => [f.id, pathOf(f.id).map((p) => p.name).join(" / ")])
      .sort((a, b) => a[1].localeCompare(b[1]));
    if (!x.kind && x.parent !== null) targets.unshift(["", T("Internal")]);
    if (!targets.length) return Shell.toast(T("There is no other folder"));
    return Shell.dialog(T("Move {}", x.name), (close) => Shell.form({}, T("Move"), async (values) => {
      await move(x, values.target || null);
      close(true);
      await load();
    }, Shell.field(T("To folder"), { name: "target" }, ...targets.map(([id, name]) => Shell.choice(id, name)))));
  }

  const move = (x, target) => (x.kind
    ? json("POST", "/items/" + x.id + "/move", { folder: target })
    : json("POST", "/folders/" + x.id + "/move", { parent: target }));

  // ---- Drag and drop (CLD-035): onto a folder, or files from the computer into this one ----

  let dragged = null;
  function draggable(row, x, can) {
    if (!can) return row;
    row.draggable = true;
    row.addEventListener("dragstart", (e) => {
      dragged = x;
      e.dataTransfer.setData("text/plain", x.name);
      e.dataTransfer.effectAllowed = "move";
    });
    row.addEventListener("dragend", () => { dragged = null; });
    return row;
  }

  function target(element, id) {
    const fits = () => dragged && dragged.id !== id && (dragged.kind ? id && dragged.folder !== id
      : dragged.parent !== id);
    element.addEventListener("dragover", (e) => {
      if (!fits()) return;
      e.preventDefault();
      e.stopPropagation();
      element.classList.add("drop");
    });
    element.addEventListener("dragleave", () => element.classList.remove("drop"));
    element.addEventListener("drop", (e) => {
      element.classList.remove("drop");
      if (!fits()) return;
      e.preventDefault();
      e.stopPropagation();
      const x = dragged;
      change(() => move(x, id));
    });
    return element;
  }

  // ---- Uploads (CLD-030, CLD-036) ----

  async function sendFiles(files) {
    const list = [...files];
    const projects = list.filter((f) => f.name.toLowerCase().endsWith(PROJECT));
    const known = (f) => items.find((i) => i.folder === here && i.name === f.name
      && isProject(i) === projects.includes(f));
    const replaced = list.filter(known);
    let unpack = false;
    if (replaced.length || projects.length) {
      const go = await Shell.dialog(T("Upload"), (close) => Shell.form({}, T("Upload"), async (values) => {
        unpack = !!values.unpack;
        close(true);
      }, replaced.map((f) => {
        const old = known(f);
        return h("p", {}, T("{} is here already, from {} by {}. All of it is replaced.", f.name,
          Shell.date(old.modified, true), names[old.author] || T("somebody who left")));
      }), projects.length > 0 && Shell.check(T("Put the project's documents and images into folders, too"),
        { name: "unpack" })));
      if (!go) return;
    }
    const folder = here;
    for (const f of list) {
      const kind = projects.includes(f) ? "projects" : "files";
      const query = unpack && kind === "projects" ? "?unpack=true" : "";
      // One after another: each may be as large as the connection carries.
      await attempt(() => Shell.upload("/folders/" + folder + "/" + kind + "/" + encodeURIComponent(f.name) + query,
        f, f.name));
    }
    await attempt(load);
  }

  function choose() {
    const input = h("input", { type: "file", multiple: true });
    input.addEventListener("change", () => sendFiles(input.files));
    input.click();
  }

  main.addEventListener("dragover", (e) => {
    if (here && !dragged && mayAnywhere("Upload") && e.dataTransfer.types.includes("Files")) e.preventDefault();
  });
  main.addEventListener("drop", (e) => {
    if (!here || dragged || !mayAnywhere("Upload") || !e.dataTransfer.files.length) return;
    e.preventDefault();
    sendFiles(e.dataTransfer.files);
  });

  // ---- Projects and files ----

  /** Publishes `item` and waits until the server has drawn it (CLD-033). */
  async function publish(item) {
    const path = "/items/" + item.id + "/publish";
    await attempt(() => Shell.task(T("Publish {}", item.name), (async () => {
      let state = await json("POST", path);
      while (state === "Running") {
        await new Promise((done) => setTimeout(done, 1500));
        state = await json("GET", path);
      }
      if (state.Failed) throw new Error(Shell.said(state.Failed));
    })()));
    await attempt(load);
  }

  async function removeItem(item) {
    const text = T("{} goes for everybody it is shared with. This cannot be undone.", item.name);
    if (await Shell.sure(T("Delete"), text, T("Delete"))) {
      await change(() => json("DELETE", "/items/" + item.id));
    }
  }

  const view = (item) => attempt(() => Shell.view("/items/" + item.id + "/view", item.name));

  function itemActions(item) {
    const seen = isProject(item) && item.viewer;
    return [
      seen && may(item, "OpenInViewer") && h("a", { href: "/viewer/#item=" + item.id }, T("Open in viewer")),
      !isProject(item) && may(item, "ViewContent") && button(T("View"), () => view(item)),
      may(item, "Download") && button(T("Download"),
        () => attempt(() => Shell.save("/items/" + item.id + "/content", item.name))),
      isProject(item) && item.format === null && may(item, "Publish") && button(T("Publish"), () => publish(item)),
      (may(item, "Share") || may(item, "ViewSharedWith")) && button(may(item, "Share") ? T("Share…") : T("Shared with…"),
        async () => {
          const changes = may(item, "Share");
          await Share.open(item, { change: changes, outside: true, invite: changes && me.manages });
        }),
      may(item, "Move") && button(T("Move…"), () => moveDialog(item)),
      may(item, "Delete") && button(T("Delete…"), () => removeItem(item), "danger"),
    ].filter(Boolean);
  }

  function itemDetails(item) {
    const by = (id) => names[id] || T("somebody who left");
    const folder = pathOf(item.folder).map((f) => f.name).join(" / ");
    return [h("h2", {}, item.name), Shell.facts([
      [T("Type"), isProject(item) ? T("Project") : T("File")],
      [T("Size"), Shell.size(item.size)],
      [T("Changed"), Shell.date(item.modified, true)],
      [T("Uploaded by"), by(item.author)],
      [T("Owner"), by(item.owner)],
      mayAnywhere("ViewFolderName") && [T("Folder"), folder],
      item.format !== null && [T("Made for the older format"), item.format],
      isProject(item) && item.format === null && [T("Web viewer"), item.published ? T("published")
        : item.viewer ? T("an older state is published") : T("not published")],
      [T("Your permission"), item.permission ? T(PERMISSION[item.permission]) : T("none: you see it as an administrator")],
    ]), h("div", { className: "actions" }, itemActions(item))];
  }
  const PERMISSION = { View: L("View"), Limited: L("Limited"), Edit: L("Edit") };

  function folderDetails(f) {
    const can = mayAnywhere("ManageFolders");
    return [h("h2", {}, f.name), Shell.facts([[T("Type"), T("Folder")], [T("Owner"), names[f.owner] || T("somebody who left")]]),
      h("div", { className: "actions" }, button(T("Open"), () => go(f.id)), can && [
        button(T("Rename…"), () => rename(f)), button(T("Move…"), () => moveDialog(f)),
        button(T("Delete…"), () => removeFolder(f), "danger")])];
  }

  // ---- The page ----

  function go(id) {
    location.hash = id ? "folder=" + id : "";
  }

  function row(x) {
    const folder = !x.kind;
    const pick = () => {
      chosen = x;
      draw();
      main.querySelector(".list [aria-current]")?.focus();
    };
    const openIt = () => {
      if (folder) go(x.id);
      else if (!isProject(x) && may(x, "ViewContent")) view(x);
    };
    const li = h("li", {}, h("span", { className: "icon", "aria-hidden": "true" },
      folder ? "\u{1F4C1}" : isProject(x) ? "\u{1F5C2}" : "\u{1F4C4}"),
      h("button", { type: "button", "aria-current": chosen && chosen.id === x.id ? "true" : null, onclick: pick,
        ondblclick: openIt, onkeydown: (e) => { if (e.key === "Enter" && chosen?.id === x.id) openIt(); } },
        x.name, x.published && h("span", { className: "tag" }, T("published")),
        !folder && h("small", {}, Shell.size(x.size) + " · " + Shell.date(x.modified, true))));
    draggable(li, x, folder ? mayAnywhere("ManageFolders") : may(x, "Move"));
    return folder ? target(li, x.id) : li;
  }

  function draw() {
    const byName = (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true });
    const inside = folders.filter((f) => f.parent === here).sort(byName);
    const content = items.filter((i) => i.folder === here).sort(byName);
    const path = [h("strong", {}, target(button(T("Internal"), () => go(null)), null)),
      ...pathOf(here).flatMap((f) => ["/", target(button(f.name, () => go(f.id)), f.id)])];
    // Shared with somebody, whose folders they may not know their way through.
    const shared = !here && items.filter((i) => i.owner !== me.account.id && i.permission);
    main.replaceChildren(...[
      h("h1", {}, T("Data management")),
      h("nav", { className: "path", "aria-label": T("Folder") }, path),
      h("div", { className: "tools" },
        mayAnywhere("ManageFolders") && button(T("New folder…"), newFolder),
        mayAnywhere("Upload") && h("button", { type: "button", className: "main", disabled: !here, onclick: choose,
          title: here ? "" : T("Open a folder first") }, T("Upload…"))),
      h("div", { className: "split wide-left" },
        h("div", {},
          h("ul", { className: "list" }, inside.map(row), content.map(row),
            !inside.length && !content.length && h("li", { className: "none" }, T("There is nothing in this folder."))),
          shared && shared.length > 0 && [h("h2", { className: "gap" }, T("Shared with you")),
            h("ul", { className: "list" }, shared.sort(byName).map(row))]),
        h("section", { className: "card", "aria-live": "polite" },
          chosen ? (chosen.kind ? itemDetails(items.find((i) => i.id === chosen.id)) : folderDetails(folderOf(chosen.id)))
            : h("p", { className: "muted" }, T("Choose a folder, a project or a file.")))),
    ].filter(Boolean));
  }

  function locate() {
    const id = new URLSearchParams(location.hash.slice(1)).get("folder");
    here = folderOf(id) ? id : null;
    chosen = null;
    draw();
  }

  Shell.page(main, async () => {
    me = await json("GET", "/me");
    for (const a of await json("GET", "/accounts")) names[a.id] = a.name;
    here = new URLSearchParams(location.hash.slice(1)).get("folder");
    await load();
    window.addEventListener("hashchange", locate);
  });
})();
