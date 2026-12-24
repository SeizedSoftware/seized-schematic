// The downloads (T14.5, ADR-0228; spec CLD-014).
"use strict";

(() => {
  const { T, L, h, ask, json, task, attempt } = Shell;
  const main = document.getElementById("main");
  const PATH = "/downloads/";
  /** Earlier releases that are offered. */
  const ARCHIVE = 3;
  const TABS = [["latest", L("Latest release")], ["tools", L("Tools")], ["addons", L("Add-ons")],
    ["archive", L("Archive")]];
  let list = null, tab = "latest";

  // The sign-in goes in a header, which a plain link cannot send.
  async function download(file) {
    const blob = await task(file.name, ask("GET", PATH + "files/" + encodeURIComponent(file.name)).then((r) => r.blob()));
    const url = URL.createObjectURL(blob);
    h("a", { href: url, download: file.name }).click();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  }

  /** `files` with those of the system chosen in the settings (CLD-013) first. */
  function ordered(files) {
    const session = Shell.session();
    const first = session && session.identity ? session.identity.settings.downloads_system : "";
    if (!first) return files;
    const rank = (f) => ((f.system || "").toLowerCase().startsWith(first) ? 0 : 1);
    return [...files].sort((a, b) => rank(a) - rank(b));
  }

  function table(files) {
    const get = (f) => async (e) => {
      const button = e.currentTarget;
      button.disabled = true;
      await attempt(() => download(f));
      button.disabled = false;
    };
    return h("div", { className: "scroll" }, h("table", {},
      h("thead", {}, h("tr", {}, [T("System"), T("File"), T("Size"), "SHA-256", ""].map((x) => h("th", {}, x)))),
      h("tbody", {}, ordered(files).map((f) => h("tr", {},
        h("td", {}, [f.system, f.arch].filter(Boolean).join(" ") || T("any")), h("td", {}, f.name),
        h("td", {}, Shell.size(f.size)), h("td", {}, h("code", { className: "sum" }, f.sha256)),
        h("td", {}, h("button", { type: "button", onclick: get(f) }, T("Download"))))))));
  }

  function entries() {
    const release = (r) => ({ title: r.version + " (" + r.date + ")", text: r.notes, files: r.files });
    // Newest first, as the server sends them; a pre-release says so in its number.
    return {
      latest: [list.releases.slice(0, 1).map(release), L("No release has been loaded.")],
      archive: [list.releases.slice(1, 1 + ARCHIVE).map(release), L("There is no earlier release.")],
      tools: [list.tools.map((t) => ({ title: t.name + " " + t.version, text: t.description, files: t.files })),
        L("There are no tools.")],
      addons: [list.addons.map((a) => ({ title: a.name + " " + a.version, text: a.description, files: [a.file] })),
        L("There are no add-ons.")],
    }[tab];
  }

  function draw() {
    const [shown, none] = entries();
    main.replaceChildren(h("h1", {}, T("Downloads")),
      h("div", { className: "tabs", role: "tablist" }, TABS.map(([k, label]) => h("button", { type: "button",
        role: "tab", "aria-selected": String(k === tab), onclick: () => {
          tab = k;
          draw();
        } }, T(label)))),
      ...(shown.length ? shown.map((e) => h("section", { className: "card" }, h("h2", {}, e.title),
        e.text && h("p", { className: "lines" }, e.text), table(e.files))) : [h("p", {}, T(none))]));
  }

  Shell.page(main, async () => {
    list = await json("GET", PATH + "releases.json");
    draw();
  });
})();
