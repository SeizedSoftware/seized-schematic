// The page of exported harness 3D documents (HPRJ-051): chooses one of the documents it
// holds, shows it as it was exported, in its saved views and in the steps of its work
// instructions (HPRJ-068), and names what is clicked. `DATA` is what
// `seized_io::html3d::page` puts into the file; the model is drawn by model3d.js.
"use strict";

(() => {
  const $ = (id) => document.getElementById(id);
  const T = (text) => DATA.texts[text] ?? text;
  const h = (tag, props, ...children) => {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...children.filter((c) => c != null && c !== false));
    return e;
  };

  // --- what the browser keeps: the settings of the page and the steps marked done ---
  // A file opened from the disk may have no storage; the page then only forgets.
  const store = {
    get(key, otherwise) {
      try { return JSON.parse(localStorage.getItem("harness." + key)) ?? otherwise; } catch { return otherwise; }
    },
    set(key, value) {
      try { localStorage.setItem("harness." + key, JSON.stringify(value)); } catch { /* nothing to keep it in */ }
    },
  };

  const SCHEMES = { light: [0.95, 0.96, 0.97], dark: [0.12, 0.14, 0.18] };
  const QUALITY = { low: 0.5, normal: 1, high: Math.max(2, window.devicePixelRatio || 1) };
  let view = null, model = null, shown = null, playing = null;

  function dress() {
    const scheme = store.get("scheme", "light"), quality = store.get("quality", "normal");
    document.documentElement.dataset.scheme = scheme;
    view?.draw({ ground: SCHEMES[scheme] ?? SCHEMES.light, ratio: QUALITY[quality] ?? 1 });
  }

  /** The numbers of the drawn bodies of `objects`, which are numbers in the model's list. */
  const bodies = (objects) => {
    const want = new Set(objects);
    return model.owner.flatMap((o, k) => (want.has(o) ? [k] : []));
  };

  /** Shows what `scene` holds and leaves the rest as it is. */
  function show(scene) {
    if (scene.camera) view.look(scene.camera);
    if (scene.hidden) view.hide(bodies(scene.hidden));
    if (scene.lit) view.highlight(bodies(scene.lit));
    if (scene.planes) view.cut(scene.planes, bodies(model.whole));
  }

  function asExported() {
    if (!model.now.camera) view.reset();
    show(model.now);
  }

  function pick(_, k) {
    const o = model.objects[model.owner[k]];
    $("props").replaceChildren(o
      ? h("div", {}, h("strong", {}, o.name), h("table", {}, h("tbody", {},
        ...o.rows.map(([a, b]) => h("tr", {}, h("td", {}, a), h("td", {}, b))))))
      : h("p", {}, T("Click an object to see its properties.")));
  }

  // --- work instructions ---
  const markKey = () => `done.${DATA.title}.${model.group}.${model.name}`;
  const marks = () => store.get(markKey(), {});
  const isDone = (s, k) => marks()[`${s}.${k}`] ?? model.scenarios[s].steps[k].done;
  function mark(s, k, on) {
    store.set(markKey(), { ...marks(), [`${s}.${k}`]: on });
    instructions();
  }
  function formatted(lines) {
    const out = [];
    for (const l of lines) {
      const runs = l.runs.map((r) => {
        let e = document.createTextNode(r.text);
        for (const [on, tag] of [[r.bold, "strong"], [r.italic, "em"], [r.underline, "u"]]) if (on) e = h(tag, {}, e);
        return e;
      });
      if (!l.item) out.push(h("p", {}, ...runs));
      else if (out.at(-1)?.tagName === "UL") out.at(-1).append(h("li", {}, ...runs));
      else out.push(h("ul", {}, h("li", {}, ...runs)));
    }
    return out;
  }
  function play(s, k) {
    playing = [s, k];
    show(model.scenarios[s].steps[k].scene);
    instructions();
  }
  function instructions() {
    const box = $("instructions");
    box.replaceChildren();
    if (!model.scenarios.length) return;
    box.append(h("h2", {}, T("Work instructions")));
    model.scenarios.forEach((sc, s) => {
      const done = sc.steps.filter((_, k) => isDone(s, k)).length;
      const open = shown === s;
      box.append(h("div", {}, h("button", { ariaExpanded: String(open), onclick: () => {
        shown = open ? null : s;
        playing = null;
        instructions();
      } }, `${sc.name} (${done}/${sc.steps.length})`)));
      if (!open) return;
      if (sc.text.length) box.append(h("div", { className: "details" }, ...formatted(sc.text)));
      box.append(h("ol", { className: "steps" }, ...sc.steps.map((st, k) => {
        const b = h("button", { className: isDone(s, k) ? "done" : "", onclick: () => play(s, k) }, st.scene.name || T("Work step"));
        if (playing?.[1] === k) b.setAttribute("aria-current", "true");
        return h("li", {}, b);
      })));
      if (playing) {
        const k = playing[1], st = sc.steps[k];
        if (st.text.length) box.append(h("div", { className: "details" }, ...formatted(st.text)));
        box.append(
          h("label", {}, h("input", { type: "checkbox", checked: isDone(s, k), onchange: (e) => mark(s, k, e.target.checked) }), " ", T("Done")),
          h("button", { disabled: k === 0, onclick: () => play(s, k - 1) }, T("Previous step")),
          h("button", { disabled: k + 1 === sc.steps.length, onclick: () => play(s, k + 1) }, T("Next step")));
      } else if (sc.steps.length) box.append(h("button", { onclick: () => play(s, 0) }, T("First step")));
      box.append(h("button", { onclick: () => {
        store.set(markKey(), { ...marks(), ...Object.fromEntries(sc.steps.map((_, k) => [`${s}.${k}`, false])) });
        instructions();
      } }, T("Reset")));
    });
  }

  // --- the document shown ---
  const SIDES = [["Isometric", [-1, -1, 1]], ["Top", [0, 0, 1]], ["Bottom", [0, 0, -1]], ["Front", [0, -1, 0]],
    ["Rear", [0, 1, 0]], ["Left", [-1, 0, 0]], ["Right", [1, 0, 0]]];
  function views() {
    const box = $("views");
    box.replaceChildren(h("h2", {}, T("Views")),
      h("button", { onclick: asExported }, T("As exported")),
      h("button", { onclick: () => view.fit() }, T("Fit")),
      ...SIDES.map(([name, dir]) => {
        const l = Math.hypot(...dir);
        return h("button", { onclick: () => view.turnTo(dir.map((v) => v / l)) }, T(name));
      }));
    if (model.views.length) box.append(h("h2", {}, T("Saved views")),
      ...model.views.map((v) => h("button", { onclick: () => show(v) }, v.name)));
  }
  function open(k) {
    view?.close();
    model = DATA.models[k];
    shown = playing = null;
    const canvas = h("canvas", { className: "view" });
    const cube = h("canvas", { className: "cube", width: 240, height: 240, title: T("Click a face, an edge or a corner") });
    $("view").replaceChildren(canvas, cube);
    try {
      view = Model3d.open(canvas, cube, model.gltf, DATA.cube, pick, DATA.flat);
    } catch (e) {
      view = null;
      $("view").replaceChildren(h("p", {}, T(e.message)));
      return;
    }
    view.setHideMode($("hide").checked);
    dress();
    pick(null, -1);
    views();
    instructions();
    asExported();
  }

  for (const [side, name] of Object.entries({ "1,0,0": "Right", "-1,0,0": "Left", "0,1,0": "Rear", "0,-1,0": "Front", "0,0,1": "Top", "0,0,-1": "Bottom" })) {
    Model3d.labels[side] = T(name);
  }
  const choose = (key, otherwise, names) => {
    const now = store.get(key, otherwise);
    return h("select", { onchange: (e) => { store.set(key, e.target.value); dress(); } },
      ...names.map(([value, name]) => h("option", { value, selected: value === now }, T(name))));
  };
  const many = DATA.models.length > 1;
  $("side").append(
    h("h1", {}, DATA.title),
    many && h("label", {}, T("Document"), " ", h("select", { id: "document", onchange: (e) => open(Number(e.target.value)) },
      ...DATA.models.map((m, k) => h("option", { value: k }, `${m.group} / ${m.name}`)))),
    h("div", { id: "views" }),
    h("h2", {}, T("Properties")),
    h("div", { id: "props" }),
    h("label", {}, h("input", { type: "checkbox", id: "hide", onchange: (e) => view?.setHideMode(e.target.checked) }), " ", T("Hide on click")),
    h("button", { id: "all", onclick: () => view?.showAll() }, T("Show all")),
    h("div", { id: "instructions" }),
    h("h2", {}, T("Display")),
    h("label", {}, T("Quality"), " ", choose("quality", "normal", [["low", "Low"], ["normal", "Normal"], ["high", "High"]])),
    h("label", {}, T("Color scheme"), " ", choose("scheme", "light", [["light", "Light colors"], ["dark", "Dark colors"]])));
  open(0);
})();
