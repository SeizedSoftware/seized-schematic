// The parts library (T14.31; spec CLD-060 to CLD-069): parts with their variants, accessory
// lists, placements and documents as drafts and releases, collections of parts, and imports
// from packages and the catalog portal. Designers change it; users see what is released.
"use strict";

(() => {
  const { T, L, h, json, attempt, button, field, form, dialog, sure } = Shell;
  const main = document.getElementById("main");
  const MOST = 300;
  const TABS = [["Part", L("Parts")], ["Collections", L("Collections")], ["Document", L("Documents")],
    ["AccessoryList", L("Accessory lists")], ["Placement", L("Accessory placements")], ["Settings", L("Settings")]];
  const DESCRIPTION = "library.description", ORIGIN = "library.origin", ACCESSORY = "part.part_is_accessory";
  /** What is known of the part when it is made (CLD-062). */
  const FIRST = ["part.generic_product_group", "part.record_type", "part.manufacturer", "part.designation_1", "part.description"];

  let designs = false, portal = null, settings = null, filters = [], collections = [];
  let tab = "Part", chosen = "", variant = "", editing = false, found = [], hits = null, marked = new Set();
  const everything = () => ({ text: "", manufacturer: "", product_group: "", record_type: "", valid: null,
    collection: null, sort: "Name", descending: false });
  let query = everything();
  /** The chosen element: its sheet, history and message about what is not released. */
  let sheet = null;

  const element = (id) => "/library/elements/" + id;
  const nameOf = (e) => (e.variant && e.variant !== "1" ? e.key + " (" + e.variant + ")" : e.key);

  /** A number of a value as the member wants to read it (CLD-060). */
  function number(text) {
    return text.replace(/^(-?\d+)\.(\d+)(?=\s|$)/, (all, whole, rest) => {
      const n = Number(whole + "." + rest).toFixed(settings.places);
      return settings.comma ? n.replace(".", ",") : n;
    });
  }

  // ---- Finding (CLD-061) ----

  let asked = 0;
  /** Reads what the tab lists; of answers that overtake each other only the last counts. */
  async function search() {
    const mine = ++asked;
    const wanted = tab === "Part" ? query : { text: query.text, sort: query.sort, descending: query.descending };
    const [list, more] = await Promise.all([json("POST", "/library/search", { ...wanted, kind: tab }),
      tab === "Part" ? json("GET", "/library/portal?text=" + encodeURIComponent(query.text)) : null]);
    if (mine !== asked) return;
    found = list;
    hits = more;
  }

  async function readCollections() {
    collections = await json("GET", "/library/collections");
  }

  /** The elements by part number: a part is all its variants (CLD-062). */
  function grouped() {
    const out = new Map();
    for (const e of found) out.set(e.key, [...(out.get(e.key) || []), e]);
    return [...out];
  }

  const refresh = async () => {
    await search();
    drawList();
  };

  function finder() {
    const set = (key) => (e) => {
      query[key] = e.target.value;
      attempt(refresh);
    };
    const valid = field(T("Status"), { onchange: (e) => {
      query.valid = { valid: true, invalid: false }[e.target.value] ?? null;
      attempt(refresh);
    } }, Shell.choice("", T("All")), Shell.choice("valid", T("Valid"), query.valid === true),
    Shell.choice("invalid", T("Invalid"), query.valid === false));
    const saved = filters.length > 0 && h("select", { "aria-label": T("Saved filters"), onchange: (e) => {
      const f = filters.find((x) => x.name === e.target.value);
      if (f) Object.assign(query, everything(), f.search);
      attempt(async () => { await search(); draw(); });
    } }, Shell.choice("", T("Saved filters")), filters.map((f) => Shell.choice(f.name, f.name)));
    return h("div", { className: "stack" },
      h("input", { type: "search", value: query.text, "aria-label": T("Search"), placeholder: T("Search"), oninput: set("text") }),
      h("div", { className: "tools" },
        h("select", { "aria-label": T("Sort by"), onchange: (e) => { [query.sort, query.descending] = JSON.parse(e.target.value); attempt(refresh); } },
          [["Name", false, T("Name, A to Z")], ["Name", true, T("Name, Z to A")], ["Modified", true, T("Changed last")],
            ["Modified", false, T("Changed first")], ["Created", true, T("Newest")], ["Created", false, T("Oldest")]].map(([sort, down, text]) =>
            Shell.choice(JSON.stringify([sort, down]), text, query.sort === sort && query.descending === down))), saved),
      tab === "Part" && h("details", { open: !!(query.manufacturer || query.product_group || query.record_type || query.collection || query.valid !== null) },
        h("summary", {}, T("Filter")),
        h("div", { className: "fields" }, field(T("Manufacturer"), { value: query.manufacturer, onchange: set("manufacturer") }),
          field(T("Product group"), { value: query.product_group, onchange: set("product_group") }),
          field(T("Record type"), { value: query.record_type, onchange: set("record_type") }), valid,
          field(T("Collection"), { onchange: (e) => { query.collection = e.target.value || null; attempt(refresh); } },
            Shell.choice("", T("All")), ...collections.map((k) => Shell.choice(k.id, k.name, k.id === query.collection)))),
        h("div", { className: "actions" }, button(T("Save filter…"), saveFilter), button(T("Reset"), () => {
          query = everything();
          attempt(async () => { await search(); draw(); });
        }))));
  }

  const saveFilter = () => dialog(T("Save filter"), (close) => form({}, T("Save"), async (values) => {
    const { text, manufacturer, product_group, record_type, valid, collection, sort, descending } = query;
    await json("PUT", "/library/filters", { name: values.name.trim(),
      search: { text, manufacturer, product_group, record_type, valid, collection, sort, descending } });
    filters = await json("GET", "/library/filters");
    close(true);
    draw();
  }, field(T("Name"), { name: "name", required: true, maxLength: 200 })));

  function rows() {
    if (tab === "Collections") {
      return collections.map((k) => ({ key: k.id, name: k.name, note: [k.description, T("{} parts", k.parts.length)], tags: [k.shared && T("shared")] }));
    }
    return grouped().map(([key, list]) => {
      const bad = list.some((e) => e.problems.length);
      const shown = settings.columns.map((c) => list[0].content.properties[c]).filter(Boolean).map(number);
      return { key, name: key, mark: true, bad,
        note: tab === "Part" ? [...shown, list.length > 1 && T("{} variants", list.length)] : [list[0].content.properties[DESCRIPTION]],
        tags: [list.some((e) => e.state === "Draft") && T("Draft"), list[0].content.properties[ORIGIN] === "catalog" && T("from the catalog")] };
    });
  }

  let listPlace = h("div", {});
  function drawList() {
    const list = rows();
    const none = { Part: T("There are no parts."), Collections: T("There are no collections.") }[tab] || T("There are none.");
    const mark = designs && tab === "Part";
    const boxes = [];
    const fresh = h("div", {},
      mark && list.length > 0 && Shell.check(T("Select all"), { checked: list.every((r) => marked.has(r.key)), onchange: (e) => {
        marked = new Set(e.target.checked ? list.slice(0, MOST).map((r) => r.key) : []);
        draw();
      } }),
      h("ul", { className: "list long" }, list.slice(0, MOST).map((r) => {
        const box = mark && h("input", { type: "checkbox", checked: marked.has(r.key), "aria-label": T("Select {}", r.name), onchange: (e) => {
          if (e.target.checked) marked.add(r.key);
          else marked.delete(r.key);
          drawMarked();
        } });
        boxes.push(box);
        return h("li", {}, box, h("button", { type: "button", "aria-current": r.key === chosen ? "true" : null, onclick: () => go(tab, r.key) },
          r.name, r.tags.filter(Boolean).map((t) => h("span", { className: "tag" }, t)),
          r.bad && h("span", { className: "tag bad" }, T("Invalid")), h("small", {}, r.note.filter(Boolean).join(" · "))));
      }), list.length > MOST && h("li", { className: "none" }, T("{} more: search for the one you want.", list.length - MOST)),
      !list.length && h("li", { className: "none" }, none)),
      tab === "Part" && portalHits());
    listPlace.replaceWith(fresh);
    listPlace = fresh;
  }

  /** What the catalog portal has for the same words, from five characters on (CLD-061). */
  function portalHits() {
    if (!portal.portal || query.text.trim().length < 5 || !hits) return null;
    return h("section", { className: "gap" }, h("h2", {}, T("In the catalog portal")),
      h("ul", { className: "list" }, hits.rows.map((p) => h("li", {},
        h("button", { type: "button", onclick: () => (designs ? importPart(p.id) : location.assign("/catalog/#part=" + p.id)) }, p.number,
          h("small", {}, [p.manufacturer, p.designation].filter(Boolean).join(" · "))),
        h("a", { href: "/catalog/#part=" + p.id }, T("Open")))),
      !hits.rows.length && h("li", { className: "none" }, T("Nothing found"))),
      !hits.rows.length && portal.requests && h("div", { className: "actions" },
        h("a", { href: "/catalog/#request=" + encodeURIComponent(query.text.trim()) }, T("Request this part…"))));
  }

  // ---- One element ----

  function go(to, key, of) {
    const q = new URLSearchParams({ tab: to });
    if (key) q.set("key", key);
    if (of) q.set("variant", of);
    if (location.hash.slice(1) === q.toString()) return attempt(locate);
    location.hash = q.toString();
  }

  const variants = () => found.filter((e) => e.key === chosen);
  const current = () => variants().find((e) => e.variant === variant) || null;

  async function readSheet() {
    sheet = null;
    const list = variants();
    if (!list.length) return;
    const one = current();
    const has = tab === "Part" || tab === "Placement";
    const read = (e) => json("GET", element(e.id) + "/sheet?language=" + Shell.language());
    if (!one) {
      // All variants together: a property on which they differ shows every value (CLD-062).
      const all = await Promise.all(list.map(read));
      const fields = all[0].fields.map((f, n) => {
        const values = [...new Set(all.map((s) => (s.fields[n]?.key === f.key ? s.fields[n].value : "")))].filter(Boolean);
        return { ...f, value: values.length > 1 ? values.join(" / ") : values[0] || "" };
      });
      sheet = { fields, together: true };
      return;
    }
    const [read1, history] = await Promise.all([has ? read(one) : {}, json("GET", element(one.id) + "/history")]);
    sheet = { ...read1, history };
  }

  /** After a change: everything the page shows is read again. */
  async function after() {
    editing = false;
    await Promise.all([search(), readCollections()]);
    if (!variants().some((e) => e.variant === variant)) variant = variants().length === 1 ? variants()[0].variant : "";
    if (tab !== "Collections") await readSheet();
    draw();
  }
  const act = (run) => () => attempt(async () => {
    await run();
    await after();
  });

  /** Releases; what it refers to and is not released is named with links, and can go along. */
  async function release(e) {
    const open = await json("GET", element(e.id) + "/unreleased");
    if (open.length) {
      const all = await json("POST", "/library/search", { kind: "Part" });
      const yes = await dialog(T("Release {}", nameOf(e)), (close) => [
        h("p", {}, T("It refers to parts that are not released:")),
        h("ul", {}, all.filter((x) => open.includes(x.id)).map((x) => h("li", {}, h("a", { href: "#", onclick: (click) => {
          click.preventDefault();
          close(null);
          go("Part", x.key, x.variant);
        } }, nameOf(x))))),
        h("div", { className: "actions" }, button(T("Release all"), () => close(true), "main"))]);
      if (!yes) return;
    }
    await json("POST", element(e.id) + "/release", { all: open.length > 0 });
  }

  async function remove(list) {
    const names = [...new Set(list.map((e) => (tab === "Part" ? nameOf(e) : e.key)))].join(", ");
    if (!(await sure(T("Delete"), T("{} goes from the library for everybody. What refers to it keeps the name.", names), T("Delete")))) return;
    for (const e of list) await json("DELETE", element(e.id));
    marked = new Set();
  }

  const duplicate = (e) => dialog(T("Duplicate {}", nameOf(e)), (close) => form({}, T("Duplicate"), async (values) => {
    await json("POST", element(e.id) + "/duplicate", { key: values.key.trim(), keep_collections: !!values.keep });
    close(true);
    await search();
    go(tab, values.key.trim());
  }, field(tab === "Part" ? T("Part number") : T("Name"), { name: "key", required: true, maxLength: 200 }),
  tab === "Part" && Shell.check(T("Into the same collections"), { name: "keep" })));

  const newVariant = () => dialog(T("New variant"), (close) => form({}, T("Create"), async (values) => {
    const from = current() || variants()[0];
    await json("POST", "/library/elements", { kind: "Part", key: chosen, variant: values.variant.trim(), content: { ...from.content, document: null } });
    close(true);
    await search();
    go(tab, chosen, values.variant.trim());
  }, field(T("Variant"), { name: "variant", required: true, maxLength: 3 }),
  h("p", { className: "muted" }, T("It begins with the values of the variant shown."))));

  const create = () => attempt(async () => {
    const part = tab === "Part";
    const hint = h("p", { className: "muted", role: "status" });
    const blank = part ? (await blankFields()).filter((f) => FIRST.includes(f.key)) : [];
    const editor = part && Fields.edit(blank);
    const name = field(part ? T("Part number") : T("Name"), { name: "key", required: true, maxLength: part ? 96 : 200, onchange: async (e) => {
      if (!part || !portal.portal || e.target.value.trim().length < 5) return;
      const there = await json("GET", "/library/portal?text=" + encodeURIComponent('"' + e.target.value.trim() + '"'));
      const same = there.rows.find((p) => p.number.toLowerCase() === e.target.value.trim().toLowerCase());
      hint.textContent = same ? T("The catalog portal has this part: import it from there to get its data.") : "";
    } });
    await dialog({ Part: T("New part"), AccessoryList: T("New accessory list"), Placement: T("New accessory placement") }[tab], (close) =>
      form({}, T("Create"), async (values, f) => {
        const made = await json("POST", "/library/elements", { kind: tab, key: values.key.trim(),
          content: { properties: part ? {} : { ...(tab === "AccessoryList" && { [DESCRIPTION]: values.description }) } } });
        const steps = part ? editor.steps("") : [];
        if (steps.length) {
          const { stamp } = await json("GET", element(made.id) + "/sheet");
          await json("PUT", element(made.id) + "/sheet", { language: Shell.language(), stamp, steps });
        }
        close(true);
        await search();
        go(tab, values.key.trim());
      }, name, hint, editor && editor.element, tab === "AccessoryList" && field(T("Description"), { name: "description", maxLength: 1000 })));
  });

  let blankSheet = null;
  /** The fields of a part without values: those of any part, emptied. */
  async function blankFields() {
    blankSheet ??= json("GET", "/library/fields?language=" + Shell.language());
    return blankSheet;
  }

  const addDocuments = () => {
    const input = h("input", { type: "file", multiple: true });
    input.addEventListener("change", () => attempt(async () => {
      for (const file of input.files) {
        await Shell.upload("/library/documents/" + encodeURIComponent(file.name), file, T("Upload {}", file.name));
      }
      await after();
    }));
    input.click();
  };

  function propertiesView(e) {
    if (!editing) return [Fields.show(sheet.fields.map((f) => ({ ...f, value: number(f.value) }))),
      sheet.table && h("ol", {}, sheet.table.rows.map((r) => h("li", {}, Fields.show(r.fields))))];
    const editor = Fields.edit(sheet.fields);
    const table = sheet.table && rowsEditor(sheet.table);
    return form({}, T("Save"), async () => {
      await json("PUT", element(e.id) + "/sheet", { language: Shell.language(), stamp: sheet.stamp,
        steps: [...editor.steps(""), ...(table ? table.steps() : [])] });
      await after();
    }, editor.element, table && table.element, h("div", { className: "actions" }, button(T("Stop editing"), () => { editing = false; draw(); })));
  }

  /** The rows of an accessory placement (CLD-069). */
  function rowsEditor(table) {
    const list = table.rows.map((r) => ({ id: r.id, editor: Fields.edit(r.fields) }));
    const made = [], place = h("div", {});
    let count = 0;
    const show = () => place.replaceChildren(...list.map((r, k) => h("div", { className: "card" }, h("strong", {}, k + 1 + "."), r.editor.element,
      button(T("Remove"), () => { made.push({ Remove: { row: r.id } }); list.splice(k, 1); show(); }, "danger"))),
    button(T("Add a position"), () => {
      const row = { id: "new-" + ++count, editor: Fields.edit(table.blank) };
      made.push({ Add: { tab: table.tab, row: row.id, definition: "" } });
      list.push(row);
      show();
    }));
    show();
    return { element: place, steps: () => [...made, ...list.flatMap((r) => r.editor.steps(r.id))] };
  }

  /** Accessories of a part, or the parts of an accessory list. */
  function entriesView(e) {
    const list = e.content.entries;
    const put = (entries) => act(() => json("PUT", element(e.id), { ...e.content, entries }))();
    const accessory = ["yes", "true", "1"].includes((e.content.properties[ACCESSORY] || "").toLowerCase());
    if (accessory) return h("p", { className: "muted" }, T("A part that is an accessory has no accessories of its own."));
    return [h("h2", { className: "gap" }, tab === "Part" ? T("Accessories") : T("Parts")),
      h("ul", { className: "list" }, list.map((x, k) => h("li", {},
        h("button", { type: "button", onclick: () => go("Part", x.part, x.variant) }, x.variant && x.variant !== "1" ? x.part + " (" + x.variant + ")" : x.part),
        designs && button(T("Remove"), () => put(list.filter((_, n) => n !== k))))),
      !list.length && h("li", { className: "none" }, T("There are none."))),
      designs && h("div", { className: "actions" }, button(T("Add accessories…"), async () => {
        const more = await chooseParts(T("Add accessories"), true);
        if (more) put([...list, ...more.map((p) => ({ part: p.key, variant: p.variant })).filter((p) =>
          !list.some((x) => x.part === p.part && x.variant === p.variant))]);
      }))];
  }

  /** Asks for parts of the library; `accessories` offers only those that are one. */
  function chooseParts(title, accessories) {
    return dialog(title, (close) => {
      const picked = new Map(), place = h("ul", { className: "list long" });
      let last = 0;
      const look = (text) => attempt(async () => {
        const mine = ++last;
        const all = await json("POST", "/library/search", { kind: "Part", text });
        if (mine !== last) return;
        const fits = all.filter((e) => !accessories || ["yes", "true", "1"].includes((e.content.properties[ACCESSORY] || "").toLowerCase()));
        place.replaceChildren(...fits.slice(0, MOST).map((e) => h("li", {}, h("label", { className: "check" },
          h("input", { type: "checkbox", checked: picked.has(e.id), onchange: (x) => (x.target.checked ? picked.set(e.id, e) : picked.delete(e.id)) }),
          h("span", {}, nameOf(e))))), !fits.length && h("li", { className: "none" }, accessories
          ? T("No part of the library is marked as accessory.") : T("Nothing found")) || "");
      });
      look("");
      return h("div", { className: "stack" }, h("input", { type: "search", "aria-label": T("Search"), placeholder: T("Search"),
        oninput: (e) => look(e.target.value) }), place, h("div", { className: "actions" }, button(T("Add"), () => close([...picked.values()]), "main")));
    }, { className: "wide" });
  }

  function historyView() {
    return sheet.history?.length > 0 && h("details", { className: "gap" }, h("summary", {}, T("Versions")),
      h("table", {}, h("tr", {}, h("th", {}, T("Version")), h("th", {}, T("State")), h("th", {}, T("Changed")), h("th", {}, T("By"))),
        sheet.history.map((v) => h("tr", {}, h("td", {}, v.version), h("td", {}, v.draft ? T("Draft") : T("Released")),
          h("td", {}, Shell.date(v.at, true)), h("td", {}, v.by)))));
  }

  function elementView() {
    const list = variants();
    if (!list.length || !sheet) return h("p", { className: "muted" }, T("Choose an entry."));
    const e = current();
    const draft = e?.state === "Draft";
    const document = tab === "Document" && e;
    return [h("h2", {}, chosen, e && h("span", { className: "tag" }, (draft ? T("Draft") : T("Released")) + " " + e.version)),
      tab === "Part" && h("div", { className: "tools" },
        list.length > 1 && button(T("All variants"), () => go(tab, chosen), variant ? "" : "main"),
        [...list].sort((a, b) => a.variant.localeCompare(b.variant)).map((x) => list.length > 1
          && button(T("Variant {}", x.variant), () => go(tab, chosen, x.variant), x.variant === variant ? "main" : "")),
        designs && button(T("New variant…"), newVariant)),
      e?.problems.map((p) => h("p", { className: "error" }, p)),
      document && h("div", { className: "tools" }, button(T("Show"), () => attempt(() => Shell.view(element(e.id) + "/document", e.key))),
        button(T("Download"), () => attempt(() => Shell.save(element(e.id) + "/document", e.key.split("/").pop())))),
      e && designs && !editing && h("div", { className: "tools" },
        sheet.fields && button(T("Edit"), () => { editing = true; draw(); }, "main"),
        (tab === "AccessoryList" || document) && button(T("Description…"), () => describe(e)),
        draft && button(T("Release"), act(() => release(e))),
        draft && e.released && button(T("Discard draft"), act(async () => {
          if (await sure(T("Discard draft"), T("The last release comes back; what was changed since is lost."), T("Discard draft"))) {
            await json("POST", element(e.id) + "/discard");
          }
        })),
        tab !== "Document" && button(T("Duplicate…"), () => duplicate(e)),
        button(T("Delete…"), act(() => remove([e])), "danger")),
      e?.content.properties[DESCRIPTION] && h("p", {}, e.content.properties[DESCRIPTION]),
      sheet.fields && (e ? propertiesView(e) : Fields.show(sheet.fields.map((f) => ({ ...f, value: f.value.split(" / ").map(number).join(" / ") })))),
      e && !editing && (tab === "Part" || tab === "AccessoryList") && entriesView(e),
      e && historyView()];
  }

  const describe = (e) => dialog(T("Description"), (close) => form({}, T("Save"), async (values) => {
    await json("PUT", element(e.id), { ...e.content, properties: { ...e.content.properties, [DESCRIPTION]: values.text.trim() } });
    close(true);
    await after();
  }, field(T("Description"), { name: "text", value: e.content.properties[DESCRIPTION] || "", maxLength: 1000 })));

  // ---- Collections (CLD-066) ----

  const editCollection = (k) => dialog(k ? T("Edit collection") : T("New collection"), (close) => form({}, k ? T("Save") : T("Create"), async (values) => {
    const body = { name: values.name.trim(), description: values.description.trim(), shared: !!values.shared,
      parts: k ? k.parts : [...marked] };
    const made = await (k ? json("PUT", "/library/collections/" + k.id, body) : json("POST", "/library/collections", body));
    close(true);
    marked = new Set();
    await readCollections();
    go("Collections", made.id);
  }, field(T("Name"), { name: "name", value: k?.name || "", required: true, maxLength: 200 }),
  field(T("Description"), { name: "description", value: k?.description || "", maxLength: 1000 }),
  Shell.check(T("Shared with all users"), { name: "shared", checked: k?.shared }, T("Users see its released parts only."))));

  function collectionView() {
    const k = collections.find((x) => x.id === chosen);
    if (!k) return h("p", { className: "muted" }, T("Choose an entry."));
    const put = (parts) => act(() => json("PUT", "/library/collections/" + k.id, { name: k.name, description: k.description, shared: k.shared, parts }))();
    return [h("h2", {}, k.name, k.shared && h("span", { className: "tag" }, T("shared"))), k.description && h("p", {}, k.description),
      designs && h("div", { className: "tools" }, button(T("Edit…"), () => editCollection(k)),
        button(T("Add parts…"), async () => {
          const more = await chooseParts(T("Add parts"));
          if (more?.length) put([...new Set([...k.parts, ...more.map((p) => p.key)])]);
        }),
        button(T("Import a package…"), () => importPackage(k)),
        button(T("Release all parts"), act(() => json("POST", "/library/collections/" + k.id + "/release"))),
        button(T("Delete…"), act(async () => {
          if (await sure(T("Delete collection"), T("{} is deleted; its parts stay in the library.", k.name), T("Delete"))) {
            await json("DELETE", "/library/collections/" + k.id);
          }
        }), "danger")),
      h("ul", { className: "list" }, k.parts.map((p) => h("li", {}, h("button", { type: "button", onclick: () => go("Part", p) }, p),
        designs && button(T("Remove"), () => put(k.parts.filter((x) => x !== p))))),
      !k.parts.length && h("li", { className: "none" }, T("There are no parts.")))];
  }

  // ---- Imports (CLD-064) ----

  function told(done) {
    const text = [T("{} parts imported.", done.parts)];
    if (done.invalid.length) return dialog(T("Import"), () => [h("p", {}, ...text), h("p", {}, T("These are Invalid and must be corrected before their release:")),
      h("ul", {}, done.invalid.map((t) => h("li", {}, t)))], { cancel: T("Close") });
    return Shell.toast(text[0]);
  }

  function importPackage(into) {
    const input = h("input", { type: "file", accept: ".xml,.spa" });
    input.addEventListener("change", () => {
      const file = input.files[0];
      if (!file) return;
      dialog(T("Import {}", file.name), (close) => form({}, T("Import"), async (values) => {
        const q = new URLSearchParams({ release: !!values.release, ...(into ? { collection: into.id } : { name: values.name.trim() }) });
        const answer = await Shell.ask("POST", "/library/packages?" + q, file).then((r) => r.json());
        close(true);
        await after();
        go("Collections", answer.collection.id);
        await told(answer);
      }, into ? h("p", {}, T("The parts go into the collection {}.", into.name))
        : field(T("New collection"), { name: "name", value: file.name.replace(/\.\w+$/, ""), required: true, maxLength: 200 }),
      Shell.check(T("Release all imported parts"), { name: "release" }, T("Invalid ones stay drafts."))));
    });
    input.click();
  }

  /** Quick import takes all of it; the choice below narrows it. What it overwrites is named. */
  const importPart = (id) => attempt(async () => {
    const offer = await json("GET", "/library/catalog/" + id);
    const overwritten = offer.parts.filter((p) => p.overwrites.length);
    const row = (p) => Shell.check(p.number + (p.accessory ? " · " + T("accessory") : ""), { name: "part", value: p.number, checked: true, disabled: p.required },
      p.required ? T("always imported") : p.designation);
    const done = await dialog(T("Import {}", offer.part.number), (close) => {
      const own = h("details", {}, h("summary", {}, T("Choose what comes along")), offer.parts.map(row),
        offer.has_macro && Shell.check(T("Macro"), { name: "macros", checked: true }),
        Shell.check(T("Manufacturer and supplier"), { name: "manufacturer", checked: true }));
      return form({}, T("Import"), async (_, f) => {
        const on = (name) => [...f.querySelectorAll("[name=" + name + "]")].filter((x) => x.checked).map((x) => x.value);
        close(await json("POST", "/library/catalog/" + id, { parts: on("part"), macros: on("macros").length > 0,
          manufacturer: on("manufacturer").length > 0, collection: query.collection || "" }));
      }, h("p", {}, [offer.part.manufacturer, offer.part.designation].filter(Boolean).join(" · ")),
      overwritten.length > 0 && [h("p", {}, T("The library has these parts. The catalog's values replace theirs:")),
        h("ul", {}, overwritten.map((p) => h("li", {}, p.number, h("ul", {}, p.overwrites.map((t) => h("li", {}, t))))))], own);
    }, { className: "wide" });
    if (!done) return;
    await after();
    go("Part", offer.part.number);
    await told(done);
  });

  // ---- Settings (CLD-060) ----

  function settingsView() {
    const put = async (s) => {
      settings = await json("PUT", "/library/settings", s);
      draw();
      Shell.toast(T("Saved"));
    };
    const place = h("div", {});
    attempt(async () => {
      const fields = (await blankFields()).filter((f) => f.slot === 0 && !f.read_only);
      place.replaceChildren(form({}, T("Save"), (values, f) => put({ comma: values.separator === "comma", places: Number(values.places),
        columns: [...f.querySelectorAll("[name=column]")].filter((x) => x.checked).map((x) => x.value) }),
      field(T("Decimal separator"), { name: "separator" }, Shell.choice("point", T("Point: {}", "1.5"), !settings.comma),
        Shell.choice("comma", T("Comma: {}", "1,5"), settings.comma)),
      field(T("Decimal places"), { name: "places", type: "number", min: 0, max: 6, value: settings.places }),
      h("details", { open: settings.columns.length > 0 }, h("summary", {}, T("Properties shown in the list of parts")),
        h("div", { className: "fields" }, fields.map((f) => Shell.check(f.name, { name: "column", value: f.key, checked: settings.columns.includes(f.key) }, f.category)))),
      h("div", { className: "actions" }, button(T("Reset the shown properties"), () => attempt(() => put({ ...settings, columns: [] }))))));
    });
    return h("section", { className: "card" }, place, h("h2", { className: "gap" }, T("Saved filters")),
      h("ul", { className: "list" }, filters.map((f) => h("li", {}, h("button", { type: "button", onclick: () => {
        query = { ...everything(), ...f.search };
        go("Part");
      } }, f.name), button(T("Delete"), () => attempt(async () => {
        await json("DELETE", "/library/filters?name=" + encodeURIComponent(f.name));
        filters = await json("GET", "/library/filters");
        draw();
      })))), !filters.length && h("li", { className: "none" }, T("There are none."))));
  }

  // ---- The page ----

  let markedPlace = h("div", {});
  /** What can be done with the parts selected in the list. */
  function drawMarked() {
    const list = () => found.filter((e) => marked.has(e.key));
    const fresh = h("div", { className: "tools" }, tab === "Part" && marked.size > 0 && [
      h("span", {}, T("{} selected", marked.size)),
      button(T("Into a collection…"), intoCollection),
      button(T("Release"), act(async () => {
        for (const e of list().filter((x) => x.state === "Draft")) await json("POST", element(e.id) + "/release", { all: true });
      })),
      button(T("Delete…"), act(() => remove(list())), "danger")]);
    markedPlace.replaceWith(fresh);
    markedPlace = fresh;
  }

  const intoCollection = () => dialog(T("Into a collection"), (close) => [
    h("ul", { className: "list" }, collections.map((k) => h("li", {}, h("button", { type: "button", onclick: () => {
      close(true);
      act(async () => {
        await json("PUT", "/library/collections/" + k.id, { name: k.name, description: k.description, shared: k.shared,
          parts: [...new Set([...k.parts, ...marked])] });
        marked = new Set();
      })();
    } }, k.name)))), h("div", { className: "actions" }, button(T("New collection…"), () => { close(true); editCollection(); }, "main"))]);

  function draw() {
    const tools = designs && {
      Part: [button(T("New part…"), create, "main"), button(T("Import a package…"), () => importPackage())],
      Collections: [button(T("New collection…"), () => { marked = new Set(); editCollection(); }, "main"), button(T("Import a package…"), () => importPackage())],
      Document: [button(T("Add documents…"), addDocuments, "main")],
      AccessoryList: [button(T("New accessory list…"), create, "main")],
      Placement: [button(T("New accessory placement…"), create, "main")],
    }[tab];
    main.replaceChildren(h("h1", {}, T("Parts library")),
      h("div", { className: "tabs", role: "tablist" }, TABS.map(([k, text]) => h("button", { type: "button", role: "tab",
        "aria-selected": tab === k ? "true" : "false", onclick: () => go(k) }, T(text)))),
      ...(tab === "Settings" ? [settingsView()] : [tools && h("div", { className: "tools" }, tools), markedPlace,
        h("div", { className: "split" }, h("div", { className: "stack" }, tab !== "Collections" && finder(), listPlace),
          h("section", { className: "card", "aria-live": "polite" }, tab === "Collections" ? collectionView() : elementView()))].filter(Boolean)));
    if (tab !== "Settings") {
      drawList();
      drawMarked();
    }
  }

  /** Shows what the address names. */
  async function locate() {
    const q = new URLSearchParams(location.hash.slice(1));
    const to = TABS.some(([k]) => k === q.get("tab")) ? q.get("tab") : "Part";
    const other = to !== tab;
    tab = to;
    editing = false;
    chosen = q.get("key") || "";
    variant = q.get("variant") || "";
    sheet = null;
    if (other) marked = new Set();
    if (tab === "Settings") return draw();
    if (tab === "Collections") {
      await readCollections();
      return draw();
    }
    if (other || !found.length || (chosen && !variants().length)) await search();
    if (chosen && !variants().length && tab === "Part") {
      // The filters hide what a link names.
      query = everything();
      await search();
    }
    if (!variant && variants().length === 1) variant = variants()[0].variant;
    await readSheet();
    draw();
  }

  Shell.page(main, async () => {
    const tiles = await json("GET", "/organization/tiles");
    designs = ["Designer", "Admin"].includes(tiles.find((t) => t.product === "Library")?.role);
    [portal, settings, filters] = await Promise.all([json("GET", "/catalog/access"), json("GET", "/library/settings"), json("GET", "/library/filters")]);
    await readCollections();
    await locate();
    window.addEventListener("hashchange", () => attempt(locate));
  });
})();
