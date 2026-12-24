// The parts catalog portal (T14.31; spec CLD-041 to CLD-050): finding parts and looking at
// them, the manufacturers' selection aids, the download list, feedback, and requests for parts
// the catalog lacks. Importing parts and inserting them is the desktop program's.
"use strict";

(() => {
  const { T, L, h, json, attempt, button, field, form, dialog } = Shell;
  const main = document.getElementById("main");
  const SIZES = [20, 50, 100, 200];
  const TABS = [["parts", L("Parts")], ["selectors", L("Selectors")], ["list", L("Download list")], ["requests", L("Part requests")]];
  const TYPES = [["CommercialData", L("Commercial data")], ["FunctionTemplate", L("Function template")], ["LogicMacro", L("Logic macro")],
    ["Graphics2d", L("2D graphics")], ["Graphics3d", L("3D graphics")], ["Dxf", L("DXF")],
    ["ConnectionPoints", L("Connection point pattern")], ["DrillingPattern", L("Drilling pattern")]];
  /** What feedback can be about; the desktop program offers the same. */
  const KINDS = [L("Wrong data"), L("Missing data"), L("Wrong graphics or macro"), L("Question"), L("Other")];

  /** What becomes of a request; the operator can set other words. */
  const STATUS = [L("Requested"), L("Forwarded"), L("In progress"), L("Delivered"), L("Declined")];

  let access = null, filters = null, tab = "parts", chosen = "", detail = null, cube = null;
  const everything = () => ({ query: "", manufacturer: "", product_group: "", catalog: "", class: "", data_types: [],
    conformant_only: false, page: 0, page_size: 20 });
  let query = everything(), found = { total: 0, rows: [] };
  let cart = [], marked = new Set();
  let selectors = [], guide = null;
  let requests = [], names = {}, wanted = "";

  const status = (r) => (STATUS.includes(r.status) ? T(r.status) : r.status);
  const nameOf = (p) => (p.variant && p.variant !== "1" ? p.number + " (" + p.variant + ")" : p.number);
  const inCart = (p) => cart.some((x) => x.id === p.id);

  function go(to, more) {
    const q = new URLSearchParams({ tab: to, ...more }).toString();
    if (location.hash.slice(1) === q) return attempt(locate);
    location.hash = q;
  }

  // ---- The download list (CLD-045) ----

  async function putCart(list) {
    await json("PUT", "/catalog/download-list", list.map((p) => p.id));
    cart = list;
    draw();
  }
  const add = (list) => attempt(async () => {
    const fresh = list.filter((p) => !inCart(p));
    await putCart([...cart, ...fresh]);
    Shell.toast(T("{} parts added to the download list", fresh.length));
  });

  // ---- Lists of parts ----

  let listPlace = null;
  /** The rows of `parts`, with a box each and one for all that are shown (CLD-045). */
  function rows(parts, none) {
    const tools = h("div", { className: "tools" });
    const all = Shell.check(T("Select all"), { checked: parts.length > 0 && parts.every((p) => marked.has(p.id)), onchange: (e) => {
      marked = new Set(e.target.checked ? parts.map((p) => p.id) : []);
      drawList();
    } });
    const fill = () => {
      const some = parts.filter((p) => marked.has(p.id));
      tools.replaceChildren(...(some.length ? [h("span", { role: "status" }, T("{} selected", some.length)), ...bulk(some)] : []));
    };
    fill();
    return h("div", { className: "stack" }, parts.length > 0 && all, tools, h("ul", { className: "list" }, parts.map((p) => h("li", {},
      h("input", { type: "checkbox", checked: marked.has(p.id), "aria-label": T("Select {}", nameOf(p)), onchange: (e) => {
        if (e.target.checked) marked.add(p.id);
        else marked.delete(p.id);
        fill();
      } }),
      h("button", { type: "button", "aria-current": p.id === chosen ? "true" : null, onclick: () => go(tab, { part: p.id }) }, nameOf(p),
        p.conformant && h("span", { className: "tag", title: T("The data set follows the open data standard. It is no certification of its content.") }, T("Standard")),
        h("small", {}, [p.manufacturer, p.designation, p.product_group].filter(Boolean).join(" · "))),
      tab !== "list" && button(inCart(p) ? "✓" : "+", () => (inCart(p) ? go("list") : add([p])), "icon"))),
    !parts.length && h("li", { className: "none" }, none)));
  }

  /** What is done with several parts at once. */
  function bulk(some) {
    const ids = encodeURIComponent(some.map((p) => p.id).join(";"));
    const drawings = some.some((p) => p.data_types.includes("Dxf"));
    return [
      tab === "list" ? button(T("Remove"), () => attempt(async () => {
        const gone = new Set(some.map((p) => p.id));
        marked = new Set();
        await putCart(cart.filter((p) => !gone.has(p.id)));
      })) : button(T("To the download list"), () => add(some), "main"),
      button(T("Commercial data (CSV)"), () => attempt(() => Shell.save("/catalog/commercial?parts=" + ids, "commercial-data.csv"))),
      drawings && button(T("DXF drawings (ZIP)"), () => attempt(() => Shell.save("/catalog/dxf?parts=" + ids, "dxf.zip"))),
    ].filter(Boolean);
  }

  function pages(total, page, size, turn) {
    const last = Math.max(0, Math.ceil(total / size) - 1);
    return h("div", { className: "tools" },
      h("span", { role: "status" }, T("{} parts", total)),
      last > 0 && page > 0 && button(T("Back"), () => turn(page - 1)),
      last > 0 && h("span", {}, T("Page {} of {}", page + 1, last + 1)),
      last > 0 && page < last && button(T("Next"), () => turn(page + 1)));
  }

  // ---- Finding (CLD-042) ----

  let asked = 0;
  async function search() {
    const mine = ++asked;
    const answer = await json("POST", "/catalog/search", query);
    if (mine !== asked) return;
    found = answer;
    marked = new Set();
  }
  const again = (change) => attempt(async () => {
    Object.assign(query, { page: 0 }, change);
    await search();
    drawList();
  });

  function finder() {
    const pick = (label, key, values) => field(label, { onchange: (e) => again({ [key]: e.target.value }) },
      Shell.choice("", T("All")), ...values.map((v) => Shell.choice(v, v, v === query[key])));
    const narrowed = query.manufacturer || query.product_group || query.catalog || query.class || query.data_types.length || query.conformant_only;
    return h("div", { className: "stack" },
      h("input", { type: "search", value: query.query, "aria-label": T("Search"), placeholder: T("Search"),
        title: T("+word must occur, -word must not, \"several words\" count more, other words may occur."),
        oninput: (e) => again({ query: e.target.value }) }),
      h("details", { open: !!narrowed || window.innerWidth > 760 }, h("summary", {}, T("Filter")),
        h("div", { className: "fields" }, pick(T("Manufacturer"), "manufacturer", filters.manufacturers),
          pick(T("Product group"), "product_group", filters.product_groups),
          pick(T("Manufacturer catalog"), "catalog", filters.catalogs),
          pick(T("Standard classification"), "class", filters.classes)),
        h("fieldset", {}, h("legend", { className: "muted" }, T("Data")), TYPES.map(([key, text]) => Shell.check(T(text), {
          checked: query.data_types.includes(key), onchange: (e) => again({
            data_types: e.target.checked ? [...query.data_types, key] : query.data_types.filter((k) => k !== key) }) })),
        Shell.check(T("Only data sets that follow the open data standard"), { checked: query.conformant_only,
          onchange: (e) => again({ conformant_only: e.target.checked }) })),
        h("div", { className: "actions" }, button(T("Reset"), () => attempt(async () => {
          query = everything();
          await search();
          draw();
        })))));
  }

  function partsList() {
    const words = query.query.trim();
    return h("div", { className: "stack" },
      pages(found.total, query.page, query.page_size, (page) => attempt(async () => {
        query.page = page;
        await search();
        drawList();
      })),
      rows(found.rows, T("Nothing found")),
      found.total > SIZES[0] && field(T("Rows on a page"), { onchange: (e) => again({ page_size: Number(e.target.value) }) },
        ...SIZES.map((n) => Shell.choice(n, n, n === query.page_size))),
      !found.total && words && access.requests && h("div", { className: "actions" },
        button(T("Request this part…"), () => request(plain(words)))));
  }

  /** The words of a search without its signs, as the start of a request (CLD-050). */
  const plain = (words) => words.split(/\s+/).filter((w) => !w.startsWith("-")).map((w) => w.replace(/^\+/, "").replaceAll('"', "")).join(" ").trim();

  // ---- One part (CLD-044) ----

  async function readDetail() {
    detail = null;
    if (!chosen) return;
    detail = await json("GET", "/catalog/parts/" + encodeURIComponent(chosen) + "?language=" + Shell.language());
    if (detail.drawn) detail.pictures = await json("GET", "/catalog/parts/" + detail.id + "/graphics");
  }

  /** A drawing as a picture: what is in the file is never part of the page. */
  const picture = (page) => h("img", { alt: page.name, src: "data:image/svg+xml;charset=utf-8," + encodeURIComponent(page.svg) });

  function detailView() {
    const p = detail;
    if (!p) return h("p", { className: "muted" }, T("Choose a part to see its data."));
    const has = (t) => p.data_types.includes(t);
    const seen = p.pictures && (p.pictures.pages.length || p.pictures.models.length);
    return h("div", {}, h("h2", {}, nameOf(p)), h("p", { className: "muted" }, [p.manufacturer, p.designation].filter(Boolean).join(" · ")),
      seen && h("button", { type: "button", className: "preview", onclick: () => attempt(() => viewer(p)), "aria-label": T("Open the viewer") },
        p.pictures.pages.length ? picture(p.pictures.pages[0]) : T("Open the 3D model")),
      h("div", { className: "actions" },
        inCart(p) ? button(T("In the download list"), () => go("list")) : button(T("To the download list"), () => add([p]), "main"),
        button(T("Commercial data (CSV)"), () => attempt(() => Shell.save("/catalog/commercial?parts=" + p.id, "commercial-data.csv"))),
        has("Dxf") && button(T("DXF drawings (ZIP)"), () => attempt(() => Shell.save("/catalog/dxf?parts=" + p.id, "dxf.zip"))),
        p.data_sheet && /^https?:/.test(p.data_sheet) && h("a", { href: p.data_sheet, target: "_blank", rel: "noopener noreferrer" }, T("Data sheet")),
        button(T("Feedback…"), () => feedback(p))),
      h("p", { className: "gap" }, TYPES.filter(([key]) => has(key)).map(([, text]) => h("span", { className: "tag" }, T(text))),
        p.conformant && h("span", { className: "tag" }, T("Standard"))),
      Shell.facts([[T("Manufacturer catalog"), p.catalog], [T("Standard classification"), p.classes.join(", ")]].filter(([, v]) => v)),
      Fields.show(p.fields),
      p.accessories.length > 0 && h("section", { className: "gap" }, h("h2", {}, T("Matching accessories")), h("ul", { className: "list" },
        p.matching.map((a) => h("li", {}, h("button", { type: "button", onclick: () => go(tab, { part: a.id }) }, nameOf(a),
          h("small", {}, [a.manufacturer, a.designation].filter(Boolean).join(" · "))))),
        p.accessories.filter((n) => !p.matching.some((a) => a.number === n)).map((n) => h("li", { className: "none" }, T("{} (not in the catalog)", n))))));
  }

  /** The pictures of a part, 2D and 3D, in a window that can fill the screen (CLD-044). */
  async function viewer(p) {
    const { pages: drawings, models } = p.pictures;
    if (models.length) cube ??= await json("GET", "/viewer/cube");
    let open3d = null;
    const place = h("div", { className: "macro-view" });
    const tabs = h("div", { className: "tabs", role: "tablist" });
    const items = [...drawings.map((d) => ({ name: d.name, show: () => place.replaceChildren(picture(d)) })),
      ...models.map((m) => ({ name: T("{}, 3D", m.name), show: () => {
        const canvas = h("canvas", { className: "view" }), turn = h("canvas", { className: "cube", width: 240, height: 240,
          title: T("Click a face, an edge or a corner") });
        place.replaceChildren(canvas, turn);
        open3d = Model3d.open(canvas, turn, m.gltf, cube);
      } }))];
    const show = (k) => {
      open3d?.close();
      open3d = null;
      tabs.replaceChildren(...items.map((it, n) => h("button", { type: "button", role: "tab", "aria-selected": n === k ? "true" : "false",
        onclick: () => attempt(async () => show(n)) }, it.name)));
      items[k].show();
    };
    await dialog(nameOf(p), () => {
      // Once the window is there: a drawing area takes its size from it.
      requestAnimationFrame(() => attempt(async () => show(0)));
      return [tabs, place, h("div", { className: "actions" }, models.length > 0 && button(T("Reset the view"), () => open3d?.reset()),
        button(T("Full screen"), () => attempt(() => place.requestFullscreen())))];
    }, { cancel: T("Close"), className: "wide" });
    open3d?.close();
  }

  const feedback = (p) => dialog(T("Feedback on {}", nameOf(p)), (close) => form({}, T("Submit"), async (values) => {
    await json("POST", "/catalog/parts/" + p.id + "/feedback", { kind: values.kind, text: values.text, consent: !!values.consent });
    close(true);
    Shell.toast(T("Thank you: your feedback is on its way."));
  }, Shell.facts([[T("Manufacturer"), p.manufacturer], [T("Part number"), nameOf(p)], [T("From"), sender()]]),
  field(T("Kind of feedback"), { name: "kind", required: true }, ...KINDS.map((k) => Shell.choice(k, T(k)))),
  h("label", {}, T("What should the manufacturer know?"), h("textarea", { name: "text", maxLength: 4000 })),
  consent(T("I agree that this and my contact data go to the manufacturer")))).then(() => undefined);

  /** Nothing is sent before this is ticked (CLD-049): the form's button stays off. */
  function consent(text) {
    const line = Shell.check(text, { name: "consent", required: true, onchange: (e) => {
      e.target.form.querySelector("button:not([type=button])").disabled = !e.target.checked;
    } });
    queueMicrotask(() => { line.querySelector("input").form.querySelector("button:not([type=button])").disabled = true; });
    return line;
  }

  /** Who the manufacturer hears from: the profile's name and address. */
  function sender() {
    const who = Shell.session()?.identity;
    return who ? who.name + ", " + who.email : "";
  }

  // ---- Selectors (CLD-043) ----

  async function narrow(page) {
    Object.assign(guide, { page, ...await json("POST", "/catalog/selectors/" + encodeURIComponent(guide.selector.id), { values: guide.values, page }) });
    marked = new Set();
  }

  function selectorsView() {
    if (!guide) {
      const aids = selectors.filter((s) => s.way.Guide);
      const outside = selectors.filter((s) => s.way.Configurator);
      return h("div", {}, h("div", { className: "tiles" }, aids.map((s) => h("a", { className: "tile", href: "#" + new URLSearchParams({ tab: "selectors", guide: s.id }) },
        h("strong", {}, s.name), h("small", {}, s.manufacturer), s.description && h("p", {}, s.description)))),
      !aids.length && h("p", { className: "muted" }, T("There are no selection aids.")),
      outside.length > 0 && h("p", { className: "muted" }, T("Configurators of the manufacturers open from the portal window of the desktop program: {}",
        outside.map((s) => s.manufacturer + " " + s.name).join(", "))));
    }
    return h("div", {}, h("p", {}, h("a", { href: "#tab=selectors" }, T("All selection aids")), " / " + guide.selector.manufacturer + " " + guide.selector.name),
      h("div", { className: "split" }, h("div", { className: "stack" },
        h("div", { className: "card" }, guide.questions.map((q) => field(T(q.name), { onchange: (e) => attempt(async () => {
          guide.values[q.property] = e.target.value;
          await narrow(0);
          draw();
        }) }, Shell.choice("", T("Any")), ...q.values.map((v) => Shell.choice(v, v, v === guide.values[q.property])))),
        h("div", { className: "actions" }, button(T("Reset"), () => attempt(async () => {
          guide.values = {};
          await narrow(0);
          draw();
        })))), listPlace), h("section", { className: "card", "aria-live": "polite" }, detailView())));
  }

  /** What a configurator found, taken over once it is confirmed: a link must not fill the list. */
  async function configured(numbers) {
    const parts = await json("GET", "/catalog/named?parts=" + encodeURIComponent(numbers));
    const lacking = numbers.split(";").map((n) => n.trim()).filter((n) => n && !parts.some((p) => p.number === n));
    const yes = await dialog(T("From the configurator"), (close) => [
      parts.length > 0 && h("ul", {}, parts.map((p) => h("li", {}, nameOf(p) + " · " + p.manufacturer + " " + p.designation))),
      lacking.length > 0 && h("p", {}, T("Not in the catalog: {}", lacking.join(", "))),
      h("div", { className: "actions" }, parts.length > 0 && button(T("To the download list"), () => close(true), "main"))]);
    if (yes) await add(parts);
    go("list");
  }

  // ---- Part requests (CLD-050) ----

  const request = (number) => dialog(T("Request a part"), (close) => {
    const numbers = [field(T("Part number"), { name: "part_number", maxLength: 200, value: number || "" }),
      field(T("Type number"), { name: "type_number", maxLength: 200 }), field(T("Order number"), { name: "order_number", maxLength: 200 })];
    const inputs = numbers.map((n) => n.querySelector("input"));
    const star = (line, on) => { line.firstChild.textContent = line.firstChild.textContent.replace(/ \*$/, "") + (on ? " *" : ""); };
    // One of the three numbers is enough.
    const need = () => {
      const filled = inputs.some((i) => i.value.trim());
      inputs.forEach((i, k) => {
        i.required = filled ? false : k === 0;
        star(numbers[k], i.required);
      });
    };
    inputs.forEach((i) => i.addEventListener("input", need));
    need();
    return form({}, T("Submit"), async (values) => {
      await json("POST", "/catalog/requests", { ...values, consent: !!values.consent });
      close(true);
      requests = await json("GET", "/catalog/requests");
      go("requests");
    }, field(T("Manufacturer") + " *", { name: "manufacturer", required: true, maxLength: 200, value: query.manufacturer }), ...numbers,
    h("label", {}, T("Anything else"), h("textarea", { name: "text", maxLength: 4000 })),
    Shell.facts([[T("From"), sender()]]),
    consent(T("Forward my contact data to the manufacturer")),
    h("p", { className: "muted" }, T("The manufacturer decides whether and when the data comes.")));
  });

  const requestsView = () => h("div", {}, h("div", { className: "tools" }, button(T("Request a part…"), () => request(""), "main"),
    h("input", { type: "search", value: wanted, "aria-label": T("Filter"), placeholder: T("Filter"), oninput: (e) => {
      wanted = e.target.value;
      drawList();
    } })), listPlace);

  function requestRows() {
    const text = wanted.trim().toLowerCase();
    const list = requests.filter((r) => !text
      || [...Object.values(r.request), names[r.requested_by], status(r)].join(" ").toLowerCase().includes(text));
    return h("div", { className: "card scroll" }, h("table", {}, h("thead", {}, h("tr", {}, [T("Part"), T("Manufacturer"), T("Requested by"), T("Date"), T("Status")]
      .map((t) => h("th", {}, t)))), h("tbody", {}, list.map((r) => h("tr", {},
      h("td", {}, button(r.request.part_number || r.request.type_number || r.request.order_number, () => requestDetail(r), "link")),
      h("td", {}, r.request.manufacturer), h("td", {}, names[r.requested_by] || T("somebody who left")),
      h("td", {}, Shell.date(r.created)), h("td", {}, status(r)))),
    !list.length && h("tr", {}, h("td", { colSpan: 5 }, T("There are no requests."))))));
  }

  const requestDetail = (r) => dialog(r.request.part_number || r.request.type_number || r.request.order_number, () => Shell.facts([
    [T("Manufacturer"), r.request.manufacturer], [T("Part number"), r.request.part_number], [T("Type number"), r.request.type_number],
    [T("Order number"), r.request.order_number], [T("Anything else"), r.request.text], [T("Requested by"), names[r.requested_by] || T("somebody who left")],
    [T("Date"), Shell.date(r.created, true)], [T("Status"), status(r)]].filter(([, v]) => v)), { cancel: T("Close") });

  // ---- The page ----

  function drawList() {
    const fresh = h("div", {}, { parts: partsList, selectors: guideList, list: cartList, requests: requestRows }[tab]());
    listPlace.replaceWith(fresh);
    listPlace = fresh;
  }
  const guideList = () => guide && h("div", { className: "stack" }, pages(guide.total, guide.page, 20, (page) => attempt(async () => {
    await narrow(page);
    drawList();
  })), rows(guide.rows, T("Nothing found")));
  const cartList = () => rows(cart, T("The download list is empty."));

  function draw() {
    listPlace = h("div", {});
    const split = (...left) => h("div", { className: "split" }, h("div", { className: "stack" }, ...left),
      h("section", { className: "card", "aria-live": "polite" }, detailView()));
    const body = {
      parts: () => split(finder(), listPlace),
      selectors: selectorsView,
      list: () => split(listPlace),
      requests: requestsView,
    }[tab]();
    const open = TABS.filter(([k]) => (k === "requests" ? access.requests : access.portal));
    main.replaceChildren(h("h1", {}, T("Parts catalog portal")), h("div", { className: "tabs", role: "tablist" }, open.map(([k, text]) =>
      h("button", { type: "button", role: "tab", "aria-selected": tab === k ? "true" : "false", onclick: () => go(k) },
        T(text) + (k === "list" && cart.length ? " (" + cart.length + ")" : "")))), body);
    drawList();
  }

  /** Shows what the address names: a tab, a part, a guide, or what comes from elsewhere. */
  async function locate() {
    const q = new URLSearchParams(location.hash.slice(1));
    const only = access.portal ? "parts" : "requests";
    const to = TABS.some(([k]) => k === q.get("tab")) ? q.get("tab") : q.has("request") ? "requests" : only;
    if (to !== tab) marked = new Set();
    tab = to === "requests" ? (access.requests ? to : only) : only === "parts" ? to : only;
    if (tab === "requests") {
      requests = await json("GET", "/catalog/requests");
    } else {
      if (tab === "selectors") {
        const s = selectors.find((x) => x.id === q.get("guide"));
        if (!q.get("part") || !guide) guide = s && s.way.Guide ? { selector: s, values: {}, page: 0 } : null;
        if (guide && !guide.rows) await narrow(0);
      }
      if (chosen !== (q.get("part") || "")) {
        chosen = q.get("part") || "";
        await readDetail();
      }
    }
    draw();
    if (q.has("request") && access.requests) await request(q.get("request"));
    else if (q.get("configured") && access.portal) await configured(q.get("configured"));
  }

  Shell.page(main, async () => {
    access = await json("GET", "/catalog/access");
    if (!access.portal && !access.requests) {
      return main.replaceChildren(h("h1", {}, T("Parts catalog portal")), h("p", {}, T("You have no access to the parts catalog portal. An administrator of your organization gives it.")));
    }
    for (const a of await json("GET", "/accounts").catch(() => [])) names[a.id] = a.name;
    if (access.portal) [filters, cart, selectors] = await Promise.all([json("GET", "/catalog/filters"), json("GET", "/catalog/download-list"), json("GET", "/catalog/selectors"), search()]);
    await locate();
    window.addEventListener("hashchange", () => attempt(locate));
    return undefined;
  });
})();
