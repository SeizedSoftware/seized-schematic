// The machine documentation (T14.31, ADR-0305; spec CLD-051 to CLD-059): locations,
// documentations with their folders and files, templates, the inbox, sharing and sending. What
// somebody may do the server tells and checks.
"use strict";

(() => {
  const { T, L, h, json, attempt, button, field, form, dialog } = Shell;
  const main = document.getElementById("main");
  const ROOT = "/documentations";
  const TABS = [["machines", L("Machines")], ["table", L("Management")], ["inbox", L("Inbox")], ["templates", L("Templates")]];
  const KINDS = [["Text", L("Text")], ["Number", L("Number")], ["Date", L("Date")], ["Address", L("Web address")]];
  /** What happened, with what it happened to. */
  const ACTIVITIES = {
    Created: L("Documentation added"), Renamed: L("Renamed to {}"), Moved: L("Moved to another location"),
    Information: L("Machine information changed"), EnclosureAdded: L("Enclosure linked: {}"),
    EnclosureRemoved: L("Enclosure removed: {}"), ComponentAdded: L("Component listed: {}"),
    ComponentRemoved: L("Component removed: {}"), FolderAdded: L("Folder added: {}"),
    FolderChanged: L("Folder changed: {}"), FolderDeleted: L("Folder deleted: {}"), FileAdded: L("File added: {}"),
    FileMoved: L("File moved: {}"), FileDeleted: L("File deleted: {}"), VersionAdded: L("New version of {}"),
    VersionDeleted: L("Version deleted of {}"), Commented: L("Comment on {}"), Shared: L("Shared with {}"),
    Unshared: L("No longer shared with {}"), Sent: L("Copy sent to {}"), Recalled: L("Copy recalled from {}"),
    Received: L("Received from {}"), CodeReplaced: L("New QR code: the sticker went to another organization"),
  };
  /** What a documentation takes; the server refuses the rest. */
  const ACCEPT = ".xls,.xlsx,.doc,.docx,.txt,.jpg,.jpeg,.png,.gif,.bmp,.svg,.ppt,.pptx,.pdf,.zip,.sschbak,.aml,.aasx,.xml,.dwg,.dsf,.dxf,.msg,.sql,.csv,.md";

  let all = { documentations: [], locations: [], may_change: false, may_read: false };
  let tab = "machines", details = null, folder = null, place = null;
  let inbox = [], templates = [], filter = "", many = false, marked = new Set();

  const locationOf = (id) => all.locations.find((l) => l.id === id);
  const rowOf = (id) => all.documentations.find((d) => d.id === id);
  const own = (...parts) => [ROOT, details.id, ...parts].join("/");
  const byName = (a, b) => a.name.localeCompare(b.name);

  /** The names of location `id` and those above it. */
  function chain(id) {
    const out = [];
    for (let l = locationOf(id); l; l = locationOf(l.parent)) out.unshift(l.name);
    return out;
  }

  function go(more) {
    const q = new URLSearchParams(Object.entries(more).filter(([, v]) => v)).toString();
    if (location.hash.slice(1) === q) return attempt(locate);
    location.hash = q;
  }
  const open = (id, at) => go({ doc: id, folder: at });

  async function lists() {
    all = await json("GET", ROOT);
    for (const id of [...marked]) if (!rowOf(id)) marked.delete(id);
    if (place && !locationOf(place)) place = null;
  }

  /** Does something that answers with the documentation as it is then. */
  const change = (what) => attempt(async () => {
    details = await what();
    await lists();
    draw();
  });

  // ---- Dialogs that ask for a name and a place ----

  const placeChoice = (value) => field(T("Location"), { name: "location" }, Shell.choice("", T("No location"), !value),
    ...all.locations.map((l) => [l.id, chain(l.id).join(" / ")]).sort((a, b) => a[1].localeCompare(b[1]))
      .map(([id, name]) => Shell.choice(id, name, id === value)));

  const addLocation = (parent) => dialog(T("New location"), (close) => form({}, T("Save"), async (v) => {
    const made = await json("POST", ROOT + "/locations", { name: v.name, parent: v.location || null });
    place = made.id;
    await lists();
    close(made);
    draw();
  }, field(T("Name"), { name: "name", required: true, maxLength: 200 }), placeChoice(parent || "")));

  const renameLocation = (l) => dialog(T("Rename location"), (close) => form({}, T("Rename"), async (v) => {
    await json("PUT", ROOT + "/locations/" + l.id, v.name);
    close(true);
    await lists();
    draw();
  }, field(T("Name"), { name: "name", value: l.name, required: true, maxLength: 200 })));

  function within(id) {
    const ids = [id];
    for (const x of ids) ids.push(...all.locations.filter((l) => l.parent === x).map((l) => l.id));
    return ids;
  }

  const deleteLocation = (l) => attempt(async () => {
    const ids = within(l.id);
    const held = all.documentations.filter((d) => ids.includes(d.location)).length;
    if (await Shell.sure(T("Delete location"), T("{} goes for everyone, with the locations and the {} documentations in it.", l.name, held), T("Delete"))) {
      await json("DELETE", ROOT + "/locations/" + l.id);
      place = null;
      if (details && ids.includes(details.location)) return go({});
      await lists();
      draw();
    }
  });

  const rename = (d) => dialog(T("Name and location"), (close) => form({}, T("Save"), async (v) => {
    const now = await json("PUT", ROOT + "/" + d.id, { name: v.name, location: v.location || null });
    if (details && details.id === d.id) details = now;
    await lists();
    close(true);
    draw();
  }, field(T("Name"), { name: "name", value: d.name, required: true, maxLength: 200 }), placeChoice(d.location)));

  const remove = (d) => attempt(async () => {
    if (await Shell.sure(T("Delete documentation"), T("{} goes for everyone, with its files. This cannot be undone. Projects no other documentation has go from data management and the web viewer, too.", d.name), T("Delete"))) {
      await json("DELETE", ROOT + "/" + d.id);
      if (details && details.id === d.id) details = null;
      if (tab === "machines") return go({});
      await lists();
      draw();
    }
  });

  // ---- Type plates (CLD-052) ----

  /** The fields of a plate; `read` fills them from a code. */
  function plateFields(p) {
    const input = (label, key) => field(label, { name: key, value: p[key], maxLength: 200, oninput: () => { p.code = ""; } });
    const fields = [input(T("Series"), "series"), input(T("Part number"), "part"), input(T("Serial number"), "serial")];
    const scan = button(T("Scan a code…"), () => attempt(async () => {
      const text = await Sticker.scan(T("Scan the type plate"));
      if (!text) return;
      const { plate, documentations } = await json("POST", ROOT + "/scan", text);
      if (!plate) throw new Error(T("This is the code of a documentation, not that of a type plate"));
      Object.assign(p, plate);
      for (const f of fields) f.querySelector("input").value = p[f.querySelector("input").name];
      if (documentations.length) Shell.toast(T("This enclosure is in {} already", documentations.map((d) => d.name).join(", ")));
    }));
    return [scan, ...fields];
  }
  const plateOf = (p, v) => ({ code: p.code, series: v.series, part: v.part, serial: v.serial });
  const empty = () => ({ series: "", part: "", serial: "", code: "" });
  const plateName = (p) => [p.series, p.part, p.serial].filter(Boolean).join(" · ");

  function askPlate(title, submit, run) {
    const p = empty();
    return dialog(title, (close) => form({}, submit, async (v) => {
      const now = await run(plateOf(p, v));
      close(true);
      await change(async () => now);
    }, ...plateFields(p)));
  }

  // ---- The wizard (CLD-054) ----

  function wizard(from) {
    const p = Object.assign(empty(), from);
    const w = { way: "plate", archive: null, name: "", location: place || (details && details.location) || "", folder: [], template: "" };
    return dialog(T("Add documentation"), (close) => {
      const body = h("div", {});
      const step = (n, title, ...what) => body.replaceChildren(h("div", {}, h("p", { className: "muted" }, T("Step {} of 3: {}", n, title)), what));
      const radio = (value, label) => h("label", { className: "check" }, h("input", { type: "radio", name: "way", value, checked: w.way === value,
        onchange: () => { w.way = value; first(); } }), h("span", {}, label));

      function first() {
        const typed = w.way === "plate";
        step(1, T("Register the enclosure"), h("div", {}, radio("plate", T("With the data of its type plate")),
          radio("archive", T("With the ZIP archive of a documentation"))),
        form({}, T("Next"), (v, f) => {
          if (typed) {
            Object.assign(p, plateOf(p, v));
            if (!p.part.trim() && !p.serial.trim()) throw new Error(T("A part number or a serial number is needed"));
          } else {
            w.archive = f.elements.archive.files[0];
          }
          second();
        }, ...(typed ? plateFields(p) : [field(T("Archive"), { name: "archive", type: "file", accept: ".zip", required: true })])));
      }

      function second() {
        const typed = w.way === "plate";
        const picks = "webkitdirectory" in document.createElement("input");
        const name = field(T("Name"), { name: "name", value: w.name, required: true, maxLength: 200 });
        const template = field(T("Template"), { name: "template", onchange: (e) => { w.template = e.target.value; bar(); } },
          Shell.choice("", T("None"), !w.template), ...templates.map((t) => Shell.choice(t.id, t.name, t.id === w.template)));
        const files = h("input", { type: "file", multiple: true, webkitdirectory: true, onchange: (e) => {
          w.folder = [...e.target.files];
          // The folder's name takes the place of a typed one.
          if (w.folder.length) name.querySelector("input").value = w.folder[0].webkitRelativePath.split("/")[0];
          bar();
        } });
        // One of the two: a folder brings its own folders.
        function bar() {
          template.querySelector("select").disabled = w.folder.length > 0;
          files.disabled = Boolean(w.template);
          name.querySelector("input").readOnly = w.folder.length > 0;
        }
        const where = h("div", {}, placeChoice(w.location));
        w.folder = [];
        bar();
        step(2, T("Content"), form({}, T("Next"), (v) => {
          if (typed) w.name = v.name.trim();
          w.location = v.location;
          third();
        }, typed && name, where, button(T("New location…"), () => attempt(async () => {
          const made = await addLocation(where.querySelector("select").value);
          if (made) where.replaceChildren(placeChoice(made.id));
        })), typed && h("fieldset", { className: "gap" }, h("legend", {}, T("Begin with")), template,
          picks ? h("label", {}, T("Or import a folder"), files) : h("p", { className: "muted" }, T("This browser cannot import folders.")))),
        button(T("Back"), first));
      }

      function third() {
        const typed = w.way === "plate";
        const chosen = templates.find((t) => t.id === w.template);
        step(3, T("Summary"), Shell.facts([
          typed && [T("Name"), w.name], typed ? [T("Enclosure"), plateName(p)] : [T("Archive"), w.archive.name],
          [T("Location"), chain(w.location).join(" / ") || T("No location")],
          typed && w.folder.length > 0 && [T("Folder"), T("{} files", w.folder.length)], typed && chosen && [T("Template"), chosen.name]]),
        typed && Sticker.preview({ name: w.name, qr: "", sticker: [] }),
        h("p", { className: "muted" }, T("The QR code is made when the documentation is added. The sticker is changed in its details.")),
        form({}, T("Add documentation"), async () => done(await make())), button(T("Back"), second));
      }

      async function make() {
        if (w.way !== "plate") {
          const q = w.location ? "?location=" + encodeURIComponent(w.location) : "";
          return { made: await Shell.upload(ROOT + "/import" + q, w.archive, w.archive.name), left: [] };
        }
        const made = await json("POST", ROOT, { name: w.name, enclosure: p, location: w.location || null, template: w.template || null });
        return { made, left: await bring(made, w.folder) };
      }

      async function done({ made, left }) {
        details = made;
        await lists();
        open(made.id);
        body.replaceChildren(h("div", {}, h("p", { role: "status" }, T("{} is added.", made.name)),
          left.length > 0 && h("p", { className: "error" }, T("Not taken over: {}", left.join(", "))),
          Sticker.preview(made), h("div", { className: "tools" }, Sticker.buttons(made),
            button(T("Share…"), () => { close(true); share([made]); }), button(T("Add another one"), () => {
              Object.assign(p, empty());
              Object.assign(w, { name: "", archive: null, folder: [], template: "" });
              first();
            }), button(T("Open"), () => close(true), "main"))));
      }
      first();
      // The steps change their own buttons; the one that closes stays.
      return body;
    }, { cancel: T("Close") });
  }

  /** Puts the files of a folder of the computer into documentation `d`: what was not taken. */
  async function bring(d, files) {
    const ids = new Map([["", null]]), left = [];
    const base = ROOT + "/" + d.id;
    const takes = ACCEPT.split(",");
    for (const f of files) {
      const steps = f.webkitRelativePath.split("/").slice(1, -1);
      let path = "";
      try {
        if (!takes.some((e) => f.name.toLowerCase().endsWith(e))) throw new Error(f.name);
        for (const name of steps) {
          const parent = ids.get(path);
          path += "/" + name;
          if (ids.has(path)) continue;
          const now = await json("POST", base + "/folders", { name, parent });
          ids.set(path, now.folders.find((x) => x.name === name && x.parent === parent).id);
        }
        await put(d.id, f, ids.get(path));
      } catch {
        left.push([...steps, f.name].join("/"));
      }
    }
    return left;
  }

  const put = (id, file, at) => Shell.upload(ROOT + "/" + id + "/files?" + new URLSearchParams({ name: file.name, ...(at && { folder: at }) }), file, file.name);

  // ---- Folders and files (CLD-053, CLD-058) ----

  const addFolder = () => dialog(T("New folder"), (close) => form({}, T("Save"), async (v) => {
    const now = await json("POST", own("folders"), { name: v.name, parent: folder });
    close(true);
    await change(async () => now);
  }, field(T("Name"), { name: "name", required: true, maxLength: 200 })));

  const addFiles = () => dialog(T("Add files"), (close) => form({}, T("Add"), async (v, f) => {
    const chosen = [...f.elements.files.files];
    close(true);
    await send(chosen);
  }, field(T("Files"), { name: "files", type: "file", multiple: true, required: true, accept: ACCEPT }),
  h("p", { className: "muted" }, T("A project archive goes to data management as well, and opens in the web viewer. It gets the name of the project in it."))));

  const send = (files) => attempt(async () => {
    let wrong = null;
    for (const f of files) await put(details.id, f, folder).catch((e) => { wrong = e; });
    await change(() => json("GET", own()));
    if (wrong) throw wrong;
  });

  /** The folders of the documentation as [id, path], without `barred` and what is in it. */
  function targets(barred) {
    const out = [];
    const walk = (parent, path) => {
      for (const f of details.folders.filter((x) => x.parent === parent && x.id !== barred)) {
        out.push([f.id, path + f.name]);
        walk(f.id, path + f.name + " / ");
      }
    };
    walk(null, "");
    return out;
  }
  const folderChoice = (value, barred) => field(T("Folder"), { name: "folder" }, Shell.choice("", details.name, !value),
    ...targets(barred).map(([id, name]) => Shell.choice(id, name, id === value)));

  const changeFolder = (f) => dialog(T("Rename or move folder"), (close) => form({}, T("Save"), async (v) => {
    const now = await json("PUT", own("folders", f.id), { name: v.name, parent: v.folder || null });
    close(true);
    await change(async () => now);
  }, field(T("Name"), { name: "name", value: f.name, required: true, maxLength: 200 }), folderChoice(f.parent, f.id)));

  const deleteFolder = (f) => attempt(async () => {
    if (await Shell.sure(T("Delete folder"), T("{} goes for everyone, with all folders and files in it.", f.name), T("Delete"))) {
      const now = await json("DELETE", own("folders", f.id));
      await change(async () => now);
    }
  });

  /** Opens a project in the web viewer, which is published when it is opened first (CLD-059). */
  const view = (f) => attempt(async () => {
    const path = own("files", f.id, "open");
    let now = await json("POST", path);
    if (!now.ready) {
      now = await Shell.task(T("Prepare {} for the web viewer", f.name), (async () => {
        while (!now.ready) {
          await new Promise((next) => { setTimeout(next, 1500); });
          now = await json("POST", path);
          if (now.progress.Failed) throw new Error(now.progress.Failed);
        }
        return now;
      })());
    }
    location.assign("/viewer/#item=" + encodeURIComponent(now.item));
  });

  const SHOWN = [".jpg", ".jpeg", ".png", ".gif", ".bmp", ".svg", ".pdf", ".txt", ".xml", ".csv", ".md"];
  const shown = (f) => SHOWN.some((e) => f.name.toLowerCase().endsWith(e));

  const fileDialog = (f) => attempt(async () => {
    const path = own("files", f.id);
    let past = await json("GET", path);
    const content = (n) => path + "/versions/" + n;
    await dialog(f.name, (close) => {
      const body = h("div", {}), error = h("p", { className: "error", role: "alert" });
      const act = (what) => async () => {
        error.textContent = "";
        try {
          await what();
        } catch (e) {
          error.textContent = e.message;
        }
      };
      /** Something changed the documentation: what the dialog shows as well. */
      const again = (now) => act(async () => {
        details = await now();
        f = details.files.find((x) => x.id === f.id);
        past = await json("GET", path);
        await lists();
        draw();
        fill();
      });
      const upload = h("input", { type: "file", hidden: true, accept: "." + f.name.split(".").pop(), onchange: (e) => {
        if (e.target.files[0]) again(() => Shell.upload(path + "/versions", e.target.files[0], e.target.files[0].name))();
      } });
      function fill() {
        body.replaceChildren(h("div", {},
          h("div", { className: "tools" },
            f.project ? button(T("Open in the web viewer"), () => { close(true); view(f); }, "main")
              : shown(f) && button(T("Show"), act(() => Shell.view(content(f.version), f.name)), "main"),
            button(T("Download"), act(() => Shell.save(content(f.version), f.name))),
            all.may_change && button(T("New version…"), () => upload.click()),
            all.may_change && button(T("Move…"), () => dialog(T("Move {}", f.name), (shut) => form({}, T("Move"), async (v) => {
              const now = await json("PUT", path, v.folder || null);
              shut(true);
              await again(async () => now)();
            }, folderChoice(f.folder)))),
            all.may_change && button(T("Delete…"), act(async () => {
              const text = f.project && f.copies < 2
                ? T("{} goes for everyone, from data management and the web viewer, too. This cannot be undone.", f.name)
                : T("{} goes for everyone, with its versions. This cannot be undone.", f.name);
              if (await Shell.sure(T("Delete file"), text, T("Delete"))) {
                const now = await json("DELETE", path);
                close(true);
                await change(async () => now);
              }
            }), "danger"), upload),
          f.copies > 1 && h("p", { className: "muted" }, T("The same project is in {} files. What is changed in one, a red-lining as well, shows in all of them.", f.copies),
            past.also_in.length > 0 && " " + T("Also in: {}", past.also_in.join(", "))),
          h("h2", {}, T("Versions")),
          h("div", { className: "scroll" }, h("table", {}, h("tbody", {}, past.versions.map((v) => h("tr", {}, h("td", {}, v.number),
            h("td", {}, Shell.date(v.created, true)), h("td", {}, v.author), h("td", {}, Shell.size(v.size)),
            h("td", {}, button(T("Download"), act(() => Shell.save(content(v.number), f.name)), "link"), " ",
              all.may_change && past.versions.length > 1 && button(T("Delete"), act(async () => {
                if (await Shell.sure(T("Delete version"), T("Version {} goes for everyone.", v.number), T("Delete"))) {
                  await again(() => json("DELETE", content(v.number)))();
                }
              }), "link"))))))),
          h("h2", { className: "gap" }, T("Comments")),
          past.comments.map((c) => h("p", { className: "lines" }, h("strong", {}, c.author), " ", h("small", {}, Shell.date(c.at, true)), h("br"), c.text)),
          !past.comments.length && h("p", { className: "muted" }, T("There are none."))));
      }
      fill();
      return [error, body, all.may_change && form({}, T("Add comment"), async (v, f) => {
        past = await json("POST", path + "/comments", v.text);
        f.reset();
        fill();
      }, h("textarea", { name: "text", required: true, maxLength: 10000, "aria-label": T("Comment") }))];
    }, { cancel: T("Close"), className: "wide" });
    await change(() => json("GET", own()));
  });

  // ---- Machine information and the sticker (CLD-052, CLD-053) ----

  const editInformation = () => {
    const now = structuredClone(details.information);
    return dialog(T("Machine information"), (close) => {
      const rows = h("div", {});
      const TYPES = { Number: "number", Date: "date", Address: "url" };
      const fill = () => rows.replaceChildren(...now.fields.map((f, i) => h("div", { className: "tools custom" },
        field(T("Name"), { value: f.name, required: true, maxLength: 100, oninput: (e) => { f.name = e.target.value; } }),
        field(T("Kind"), { onchange: (e) => { Object.assign(f, { kind: e.target.value, value: "" }); fill(); } },
          ...KINDS.map(([k, name]) => Shell.choice(k, T(name), k === f.kind))),
        field(T("Value"), { type: TYPES[f.kind] || "text", step: "any", value: f.value, maxLength: 1000, oninput: (e) => { f.value = e.target.value; } }),
        button("✕", () => { now.fields.splice(i, 1); fill(); }, "icon"))));
      fill();
      return form({}, T("Save"), async (v) => {
        const next = await json("PUT", own("information"), { ...v, fields: now.fields });
        close(true);
        await change(async () => next);
      }, h("label", {}, T("Contacts"), h("textarea", { name: "contacts", value: now.contacts, maxLength: 2000 })),
      h("div", { className: "fields" }, ["delivered", "installed", "operated"].map((k) =>
        field(Sticker.labelOf(k), { name: k, type: "date", value: now[k] }))),
      h("h2", {}, T("Own fields")), rows, button(T("Add field"), () => {
        now.fields.push({ name: "", kind: "Text", value: "" });
        fill();
      }));
    }, { className: "wide" });
  };

  /** The items of the machine information that have a value, as their keys and values. */
  function filled(i) {
    const out = Object.keys(Sticker.GENERAL).map((k) => [k, i[k]]);
    out.push(...i.fields.map((f) => ["field:" + f.name, f.value]));
    return out.filter(([, v]) => v);
  }

  const editSticker = () => dialog(T("Sticker"), (close) => {
    const there = filled(details.information);
    let chosen = details.sticker.map((s) => s.key);
    const shows = h("div", {});
    const boxes = there.map(([key, value]) => Shell.check(Sticker.labelOf(key), { value: key, checked: chosen.includes(key),
      onchange: (e) => {
        chosen = e.target.checked ? [...chosen, key] : chosen.filter((k) => k !== key);
        fill();
      } }, value));
    function fill() {
      const sticker = chosen.map((key) => ({ key, value: there.find(([k]) => k === key)[1] }));
      shows.replaceChildren(Sticker.preview({ ...details, sticker }));
      for (const b of boxes) {
        const input = b.querySelector("input");
        input.disabled = chosen.length > 1 && !input.checked;
      }
    }
    fill();
    return [shows, h("p", {}, there.length ? T("Up to two items of the machine information go beside the code.")
      : T("Fill in the machine information to put some of it on the sticker.")),
    form({}, T("Save"), async () => {
      const next = await json("PUT", own("sticker"), chosen);
      close(true);
      await change(async () => next);
    }, boxes)];
  });

  const copyLink = (d) => attempt(async () => {
    const { link } = d.link ? d : await json("GET", ROOT + "/" + d.id);
    await navigator.clipboard.writeText(link);
    Shell.toast(T("Link copied"));
  });

  function information() {
    const i = details.information;
    const show = (f) => (f.kind === "Date" && f.value ? Shell.date(Date.parse(f.value) / 1000)
      : f.kind === "Address" ? h("a", { href: f.value, target: "_blank", rel: "noopener noreferrer" }, f.value) : f.value);
    const rows = Object.keys(Sticker.GENERAL).filter((k) => i[k])
      .map((k) => [Sticker.labelOf(k), show({ kind: k === "contacts" ? "Text" : "Date", value: i[k] })]);
    return h("section", { className: "card" }, h("h2", {}, T("Machine information")),
      h("div", { className: "lines" }, Shell.facts([...rows, ...i.fields.filter((f) => f.value).map((f) => [f.name, show(f)]),
        [T("Owner"), details.owner], [T("Added"), Shell.date(details.created)]])),
      all.may_change && button(T("Edit…"), () => attempt(editInformation)));
  }

  function enclosures() {
    const drop = (path, text) => attempt(async () => {
      if (await Shell.sure(T("Remove"), T("Remove {} from this documentation?", text), T("Remove"))) {
        const now = await json("DELETE", path);
        await change(async () => now);
      }
    });
    return h("section", { className: "card" }, h("h2", {}, T("Enclosures")), details.enclosures.map((e) => {
      const at = own("enclosures", e.id);
      return h("div", { className: "enclosure" }, h("div", { className: "tools" }, h("strong", {}, plateName(e)),
        all.may_change && details.enclosures.length > 1 && button(T("Remove"), () => drop(at, plateName(e)), "link")),
      h("details", {}, h("summary", {}, T("Components ({})", e.components.length)),
        h("ul", {}, e.components.map((c) => h("li", {}, plateName(c), " ",
          all.may_change && button(T("Remove"), () => drop(at + "/components/" + c.id, plateName(c)), "link")))),
        all.may_change && button(T("Scan or enter a component…"), () => askPlate(T("New component"), T("Add"), (p) => json("POST", at + "/components", p)))));
    }), all.may_change && button(T("Link another enclosure…"), () => askPlate(T("Link an enclosure"), T("Add"), (p) => json("POST", own("enclosures"), p))));
  }

  const code = () => h("section", { className: "card" }, h("h2", {}, T("QR code")), Sticker.preview(details),
    h("p", { className: "muted" }, T("Drag the picture out of the page to save it, or print the PDF and attach it to the machine. Whoever scans it opens this documentation.")),
    h("div", { className: "tools" }, all.may_change && button(T("Change sticker…"), () => attempt(editSticker)), Sticker.buttons(details),
      button(T("Copy link"), () => copyLink(details))));

  const activities = () => h("section", { className: "card" }, h("h2", {}, T("Recent activities")),
    h("ul", { className: "activities" }, details.activities.slice(0, 15).map((a) => h("li", {}, T(ACTIVITIES[a.kind] || "{}", a.detail),
      h("small", {}, a.author + ", " + Shell.date(a.at, true))))));

  // ---- Sharing (CLD-057) ----

  /** Shares `docs` with members, or stops it: who is ticked gets what is chosen for all. */
  const share = (docs) => attempt(async () => {
    const members = await json("GET", ROOT + "/" + docs[0].id + "/shares");
    const one = docs.length === 1;
    const wanted = new Map(members.map((m) => [m.id, one ? String(m.shared) : ""]));
    const ticked = new Set();
    let words = "";
    await dialog(one ? T("Share {}", docs[0].name) : T("Share {} documentations", docs.length), (close) => {
      const list = h("div", { className: "scroll long" });
      const options = (value) => [!one && Shell.choice("", T("As it is"), value === ""), Shell.choice("true", T("Share"), value === "true"),
        Shell.choice("false", T("Do not share"), value === "false")].filter(Boolean);
      const seen = () => members.filter((m) => (m.name + " " + m.email).toLowerCase().includes(words.toLowerCase()));
      function fill() {
        list.replaceChildren(h("table", {}, h("tbody", {}, seen().map((m) => h("tr", {},
          h("td", {}, h("input", { type: "checkbox", checked: ticked.has(m.id), "aria-label": T("Select {}", m.name), onchange: (e) => {
            if (e.target.checked) ticked.add(m.id);
            else ticked.delete(m.id);
          } })),
          h("td", {}, m.name, m.name !== m.email && h("small", {}, h("br"), m.email),
            !m.role && h("small", {}, h("br"), T("Has no role in the machine documentation and does not see it"))),
          h("td", {}, h("select", { "aria-label": T("Sharing with {}", m.name), onchange: (e) => wanted.set(m.id, e.target.value) },
            options(wanted.get(m.id)))))))));
      }
      fill();
      return [h("input", { type: "search", placeholder: T("Name or e-mail address"), "aria-label": T("Search members"),
        oninput: (e) => { words = e.target.value; fill(); } }),
      h("div", { className: "tools gap" }, Shell.check(T("Select all"), { onchange: (e) => {
        for (const m of seen()) {
          if (e.target.checked) ticked.add(m.id);
          else ticked.delete(m.id);
        }
        fill();
      } }), h("select", { "aria-label": T("For the selected members"), onchange: (e) => {
        for (const id of ticked) wanted.set(id, e.target.value);
        e.target.value = "";
        fill();
      } }, Shell.choice("", T("For the selected members")), Shell.choice("true", T("Share")), Shell.choice("false", T("Do not share")))),
      form({}, T("Apply"), async () => {
        for (const on of [true, false]) {
          const who = members.filter((m) => wanted.get(m.id) === String(on) && !(one && m.shared === on)).map((m) => m.id);
          if (who.length) await json("POST", ROOT + "/shares", { documentations: docs.map((d) => d.id), members: who, share: on });
        }
        close(true);
        Shell.toast(T("Sharing is changed"));
        if (details) await change(() => json("GET", own()));
      }, list)];
    }, { className: "wide" });
  });

  // ---- Sending outside (CLD-056) ----

  const sendCopy = (d) => attempt(async () => {
    let waiting = await json("GET", ROOT + "/" + d.id + "/recipients");
    const path = ROOT + "/" + d.id + "/recipients";
    await dialog(T("Send a copy of {}", d.name), (close) => {
      const list = h("div", {});
      const fill = () => list.replaceChildren(waiting.length ? h("table", {}, h("tbody", {}, waiting.map((r) => h("tr", {},
        h("td", {}, r.email, h("small", {}, h("br"), T("Waits until {}", Shell.date(r.until)), r.sticker && ", " + T("with the sticker"))),
        h("td", {}, button(T("Recall"), () => attempt(async () => {
          if (await Shell.sure(T("Recall"), T("The copy goes from the inbox of {}.", r.email), T("Recall"))) {
            waiting = await json("DELETE", path + "/" + r.id);
            fill();
          }
        }))))))) : h("p", { className: "muted" }, T("No copy waits for anybody.")));
      fill();
      return [form({}, T("Send"), async (v, f) => {
        waiting = await json("POST", path, { email: v.email, message: v.message, sticker: Boolean(v.sticker) });
        f.reset();
        fill();
        Shell.toast(T("The copy is sent"));
      }, h("p", { className: "muted" }, T("For people outside the organization. The copy waits in their inbox for 30 days.")),
      field(T("E-mail address"), { name: "email", type: "email", required: true }),
      h("label", {}, T("Message"), h("textarea", { name: "message", maxLength: 5000 })),
      Shell.check(T("Pass the sticker on"), { name: "sticker" }, T("The recipient's documentation takes over the QR code, a printed sticker as well. This documentation gets a new code once they import the copy."))),
      h("h2", { className: "gap" }, T("Recipients")), list];
    }, { cancel: T("Close"), className: "wide" });
    if (details && details.id === d.id) await change(() => json("GET", own()));
  });

  // ---- The inbox ----

  const importReceived = (r) => attempt(async () => {
    if (!all.may_change) {
      throw new Error(T("To import it you need the role Designer or Admin here. Choose another organization in the menu at your name."));
    }
    await dialog(T("Import {}", r.name), (close) => form({}, T("Import"), async (v) => {
      const made = await json("POST", ROOT + "/inbox/" + r.id, { location: v.location || null });
      close(true);
      open(made.id);
    }, h("p", {}, T("It goes into the organization {}. Choose another one in the menu at your name.", Shell.organization().name)), placeChoice("")));
  });

  const inboxView = () => h("div", { className: "stack" }, inbox.map((r) => h("section", { className: "card" }, h("h2", {}, r.name),
    Shell.facts([[T("From"), r.person + ", " + r.organization], [T("Sent"), Shell.date(r.sent, true)], [T("Waits until"), Shell.date(r.until)],
      [T("Files"), r.files], r.message && [T("Message"), h("span", { className: "lines" }, r.message)]]),
    r.qr && Sticker.preview({ ...r, sticker: [] }),
    r.qr && h("p", { className: "muted" }, T("The sticker leads to your documentation once you import it.")),
    h("div", { className: "tools" }, button(T("Import…"), () => importReceived(r), "main"),
      r.qr && Sticker.buttons({ ...r, sticker: [] }), button(T("Reject…"), () => attempt(async () => {
        if (await Shell.sure(T("Reject"), T("{} goes from your inbox. This cannot be undone.", r.name), T("Reject"))) {
          await json("DELETE", ROOT + "/inbox/" + r.id);
          await locate();
        }
      }), "danger")))),
  !inbox.length && h("p", { className: "muted" }, T("Nothing waits here. What people of other organizations send you appears here for 30 days.")));

  // ---- Templates (CLD-055) ----

  /** Folders as lines, each level indented by two spaces, and back. */
  const written = (folders, depth = 0) => folders.flatMap((f) => ["  ".repeat(depth) + f.name, ...written(f.folders, depth + 1)]);
  function folders(text) {
    const top = [], levels = [{ indent: -1, folders: top }];
    for (const line of text.replace(/\t/g, "  ").split("\n")) {
      if (!line.trim()) continue;
      const indent = line.length - line.trimStart().length;
      while (levels[levels.length - 1].indent >= indent) levels.pop();
      const f = { name: line.trim(), folders: [] };
      levels[levels.length - 1].folders.push(f);
      levels.push({ indent, folders: f.folders });
    }
    return top;
  }

  const editTemplate = (t) => dialog(t.id ? T("Edit template") : T("New template"), (close) => form({}, T("Save"), async (v) => {
    templates = await json("PUT", ROOT + "/templates", { id: t.id, name: v.name, description: v.description, folders: folders(v.folders) });
    close(true);
    draw();
  }, field(T("Name"), { name: "name", value: t.name, required: true, maxLength: 200 }),
  field(T("Description"), { name: "description", value: t.description, maxLength: 2000 }),
  h("label", {}, T("Folders, one a line; indent those in another folder"),
    h("textarea", { name: "folders", rows: 10, spellcheck: false, value: written(t.folders).join("\n") }))));

  const templatesView = () => h("div", {}, h("div", { className: "tools" }, button(T("New template…"), () => attempt(() => editTemplate({ id: "", name: "", description: "", folders: [] })), "main")),
    templates.map((t) => h("section", { className: "card" }, h("h2", {}, t.name), t.description && h("p", {}, t.description),
      h("pre", {}, written(t.folders).join("\n")), h("div", { className: "tools" }, button(T("Edit…"), () => attempt(() => editTemplate(t))),
        button(T("Delete…"), () => attempt(async () => {
          if (await Shell.sure(T("Delete template"), T("{} goes. Documentations made with it stay as they are.", t.name), T("Delete"))) {
            await json("DELETE", ROOT + "/templates/" + t.id);
            templates = await json("GET", ROOT + "/templates");
            draw();
          }
        }), "danger")))),
    !templates.length && h("p", { className: "muted" }, T("There are no templates. A template gives a new documentation its folders.")));

  // ---- The management table (CLD-055) ----

  const actions = (d) => h("select", { "aria-label": T("Actions for {}", d.name), onchange: (e) => {
    const run = { open: () => open(d.id), rename: () => attempt(() => rename(d)), share: () => share([d]), link: () => copyLink(d),
      send: () => sendCopy(d), download: () => attempt(() => Shell.save(ROOT + "/" + d.id + "/archive", d.name + ".zip")), delete: () => remove(d) }[e.target.value];
    e.target.value = "";
    run();
  } }, [["", T("Actions")], ["open", T("Show details")], all.may_change && ["rename", T("Name and location…")], all.may_change && ["share", T("Share…")],
    ["link", T("Copy link")], all.may_change && ["send", T("Send…")], all.may_read && ["download", T("Download (ZIP)")], all.may_change && ["delete", T("Delete…")]]
    .filter(Boolean).map(([v, text]) => Shell.choice(v, text)));

  function tableView() {
    const rows = all.documentations.filter((d) => (d.name + " " + d.place.join(" ") + " " + d.owner).toLowerCase().includes(filter.toLowerCase()));
    const chosen = rows.filter((d) => marked.has(d.id));
    return h("div", {}, h("div", { className: "tools" }, h("input", { type: "search", id: "filter", value: filter, placeholder: T("Search documentations"),
      "aria-label": T("Search documentations"), oninput: (e) => { filter = e.target.value; draw(); } }),
    all.may_change && button(many ? T("One at a time") : T("Select several"), () => { many = !many; marked.clear(); draw(); }),
    many && button(T("Share {} documentations…", chosen.length), () => chosen.length && share(chosen), "main")),
    h("div", { className: "scroll card" }, h("table", {}, h("thead", {}, h("tr", {},
      many && h("th", {}, h("input", { type: "checkbox", "aria-label": T("Select all"), checked: rows.length > 0 && chosen.length === rows.length,
        onchange: (e) => { marked = new Set(e.target.checked ? rows.map((d) => d.id) : []); draw(); } })),
      [T("Location"), T("Name"), T("Owner"), T("Added"), T("Changed"), ""].map((x) => h("th", {}, x)))),
    h("tbody", {}, rows.map((d) => h("tr", {}, many && h("td", {}, h("input", { type: "checkbox", checked: marked.has(d.id), "aria-label": T("Select {}", d.name),
      onchange: (e) => { if (e.target.checked) marked.add(d.id); else marked.delete(d.id); draw(); } })),
    h("td", {}, d.place.join(" / ") || d.name), h("td", {}, h("a", { href: "#doc=" + d.id }, d.name)), h("td", {}, d.owner),
    h("td", {}, Shell.date(d.created)), h("td", {}, Shell.date(d.modified)), h("td", {}, actions(d))))),
    )), !rows.length && h("p", { className: "muted" }, T("There are no documentations.")));
  }

  // ---- Locations and documentations ----

  function tree() {
    const line = (d) => h("li", {}, h("button", { type: "button", "aria-current": details && details.id === d.id ? "true" : null, onclick: () => open(d.id) }, d.name));
    const level = (parent) => {
      const locations = all.locations.filter((l) => l.parent === parent).sort(byName);
      const docs = all.documentations.filter((d) => d.location === parent);
      return h("ul", {}, locations.map((l) => h("li", {}, h("button", { type: "button", className: "place", "aria-pressed": String(place === l.id),
        onclick: () => { place = place === l.id ? null : l.id; draw(); } }, l.name),
      place === l.id && all.may_change && h("span", { className: "tools" }, button(T("Rename"), () => attempt(() => renameLocation(l)), "link"),
        button(T("Delete"), () => deleteLocation(l), "link")), level(l.id))), docs.map(line));
    };
    return h("nav", { className: "card tree", "aria-label": T("Locations") }, level(null),
      !all.documentations.length && !all.locations.length && h("p", { className: "muted" },
        all.may_change ? T("There are no documentations. Add one, or scan the code on a machine.") : T("Nobody has shared a documentation with you.")));
  }

  function contentView() {
    if (!details) return h("section", { className: "card" }, h("p", { className: "muted" }, T("Choose a documentation, or scan the QR code on a machine.")));
    const path = [];
    for (let f = details.folders.find((x) => x.id === folder); f; f = details.folders.find((x) => x.id === f.parent)) path.unshift(f);
    const inside = details.folders.filter((f) => f.parent === folder);
    const files = details.files.filter((f) => f.folder === folder);
    const box = h("section", { className: "card" }, h("h1", {}, details.name), details.place.length > 0 && h("p", { className: "muted" }, details.place.join(" / ")),
      h("div", { className: "tools" }, all.may_change && [button(T("Share…"), () => share([details])), button(T("Send…"), () => sendCopy(details)),
        button(T("Name and location…"), () => attempt(() => rename(details)))],
      all.may_read && button(T("Download (ZIP)"), () => attempt(() => Shell.save(own("archive"), details.name + ".zip"))),
      all.may_change && button(T("Delete…"), () => remove(details), "danger")),
      h("nav", { className: "path", "aria-label": T("Folder") }, button(details.name, () => open(details.id)), path.map((f) => ["/", button(f.name, () => open(details.id, f.id))])),
      h("ul", { className: "list" }, inside.map((f) => h("li", {}, h("button", { type: "button", onclick: () => open(details.id, f.id) }, "📁 " + f.name),
        all.may_change && [button(T("Change…"), () => attempt(() => changeFolder(f)), "link"), button(T("Delete…"), () => deleteFolder(f), "link")])),
      files.map((f) => h("li", {}, h("button", { type: "button", disabled: !all.may_read, onclick: () => fileDialog(f) }, f.name,
        f.copies > 1 && h("span", { className: "tag" }, T("{} copies", f.copies)),
        h("small", {}, [Shell.size(f.size), Shell.date(f.modified), T("Version {}", f.version)].join(" · "))))),
      !inside.length && !files.length && h("li", { className: "none" }, T("Nothing is in here."))));
    if (all.may_change) {
      box.addEventListener("dragover", (e) => {
        if (![...e.dataTransfer.types].includes("Files")) return;
        e.preventDefault();
        box.classList.add("drop");
      });
      box.addEventListener("dragleave", () => box.classList.remove("drop"));
      box.addEventListener("drop", (e) => {
        e.preventDefault();
        box.classList.remove("drop");
        send([...e.dataTransfer.files]);
      });
    }
    return h("div", {}, box, h("div", { className: "panels" }, information(), code(), enclosures(), activities()));
  }

  const adder = () => h("select", { "aria-label": T("Add"), className: "adder", onchange: (e) => {
    const run = { location: () => addLocation(place), documentation: () => wizard(), folder: addFolder, file: addFiles }[e.target.value];
    e.target.value = "";
    attempt(run);
  } }, Shell.choice("", T("+ Add")), Shell.choice("location", T("Location")), Shell.choice("documentation", T("Documentation")),
  h("option", { value: "folder", disabled: !details }, T("Folder")), h("option", { value: "file", disabled: !details }, T("File")));

  function draw() {
    const had = document.activeElement && document.activeElement.id === "filter";
    const view = { machines: () => h("div", { className: "split" }, tree(), contentView()), table: tableView, inbox: inboxView, templates: templatesView }[tab];
    main.replaceChildren(h("div", { className: "tools" }, h("h1", { className: "grow" }, T("Machine documentation")),
      button(T("Scan a code…"), () => scan()), all.may_change && adder()),
    h("div", { className: "tabs", role: "tablist" }, TABS.filter(([k]) => k !== "templates" || all.may_change).map(([k, name]) => h("button", { type: "button", role: "tab",
      "aria-selected": String(k === tab), onclick: () => go(k === "machines" ? { doc: details && details.id } : { tab: k }) },
    k === "inbox" && inbox.length ? T(name) + " (" + inbox.length + ")" : T(name)))), view());
    if (had) {
      const f = document.getElementById("filter");
      f.focus();
      f.setSelectionRange(filter.length, filter.length);
    }
  }

  // ---- Where a code leads (CLD-052) ----

  const scan = () => attempt(async () => {
    const text = await Sticker.scan(T("Scan a code"));
    if (text) await follow(text);
  });

  async function follow(text) {
    const found = await json("POST", ROOT + "/scan", text);
    if (found.documentations.length === 1) return open(found.documentations[0].id);
    if (found.documentations.length) {
      return dialog(T("The enclosure is in several documentations"), (close) => h("ul", { className: "list" }, found.documentations.map((d) =>
        h("li", {}, h("button", { type: "button", onclick: () => { close(true); open(d.id); } }, d.name, h("small", {}, d.place.join(" / ")))))));
    }
    if (found.received) return go({ tab: "inbox" });
    if (found.organization) throw new Error(T("The documentation is in your organization {}: choose it in the menu at your name", found.organization));
    if (found.code) throw new Error(T("The code leads to a documentation that is not shared with you, or no longer there"));
    if (!all.may_change) throw new Error(T("This enclosure has no documentation you can see"));
    return wizard(found.plate);
  }

  async function locate() {
    const q = new URLSearchParams(location.hash.slice(1));
    // The mail about a received copy leads to #inbox.
    tab = q.get("tab") || (q.has("inbox") ? "inbox" : "machines");
    await lists();
    // An access token shows no inbox: it is that of the person, not of the organization.
    inbox = await json("GET", ROOT + "/inbox").catch(() => []);
    if (all.may_change) templates = await json("GET", ROOT + "/templates");
    if (tab === "machines") {
      details = q.get("doc") ? await json("GET", ROOT + "/" + encodeURIComponent(q.get("doc"))) : null;
      folder = details && details.folders.some((f) => f.id === q.get("folder")) ? q.get("folder") : null;
    }
    draw();
    if (q.get("code")) {
      const link = location.href;
      history.replaceState(null, "", location.pathname);
      await follow(link);
    }
  }

  Shell.page(main, async () => {
    window.addEventListener("hashchange", () => attempt(locate));
    await locate();
  });
})();
