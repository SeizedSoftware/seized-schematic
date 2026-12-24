// The properties of a part, a row or a library element as the server describes them (a
// `Field` each), shown and edited (T14.31; spec CLD-039, CLD-060).
"use strict";

const Fields = (() => {
  const { T, h } = Shell;

  /** The fields by category, in the order they come. */
  function grouped(fields) {
    const out = new Map();
    for (const f of fields) {
      if (!out.has(f.category)) out.set(f.category, []);
      out.get(f.category).push(f);
    }
    return out;
  }

  function shownValue(f) {
    if (f.yes_no) return f.value ? T("Yes") : T("No");
    return f.choices.find((c) => c.value === f.value)?.name || f.value;
  }

  /** What is filled in, category by category. */
  function show(fields) {
    const filled = fields.filter((f) => f.value);
    if (!filled.length) return h("p", { className: "muted" }, T("Nothing is filled in."));
    return h("div", { className: "sheet" }, [...grouped(filled)].map(([category, list]) =>
      h("details", { open: true }, h("summary", {}, category),
        Shell.facts(list.map((f) => [f.name, shownValue(f)])))));
  }

  let lists = 0;
  function input(f, value) {
    const common = { "data-key": f.key, disabled: f.read_only, "aria-label": f.name };
    if (f.yes_no) {
      return h("select", common, Shell.choice("", T("No"), !value), Shell.choice("yes", T("Yes"), !!value));
    }
    if (f.choices.length && !f.free) {
      const known = f.choices.some((c) => c.value === value);
      return h("select", common, f.choices.some((c) => c.value === "") ? null : Shell.choice("", "", !value),
        !known && value ? Shell.choice(value, value, true) : null,
        f.choices.map((c) => Shell.choice(c.value, c.name, c.value === value)));
    }
    if (f.date) return h("input", { ...common, type: "date", value });
    if (value.includes("\n")) return h("textarea", { ...common, value });
    const box = h("input", { ...common, value, autocomplete: "off" });
    if (!f.choices.length) return box;
    const list = h("datalist", { id: "choices-" + ++lists }, f.choices.map((c) => h("option", { value: c.value }, c.name)));
    box.setAttribute("list", list.id);
    return h("span", {}, box, list);
  }
  const box = (element) => (element.matches("span") ? element.firstChild : element);

  /**
   * An editor of `fields`: its element and `steps(row)`, the steps (`PartStep`) that make
   * the stored values of `row` what the editor shows. Values of one property can be moved
   * among themselves; the properties cannot (CLD-039).
   */
  function edit(fields) {
    const properties = new Map();
    for (const f of fields) {
      if (!properties.has(f.key)) properties.set(f.key, { field: f, values: [] });
      const stored = f.value !== "" || f.slots === 0;
      properties.get(f.key).values.push({ from: stored ? f.slot : 0, old: f.value, element: input(f, f.value) });
    }

    function several(p) {
      const place = h("div", { className: "several", role: "group", "aria-label": p.field.name });
      const move = (k, by) => {
        const [v] = p.values.splice(k, 1);
        p.values.splice(k + by, 0, v);
        draw();
      };
      function draw() {
        place.replaceChildren(h("small", {}, p.field.name), ...p.values.map((v, k) => h("div", {}, v.element,
          p.values.length > 1 && !p.field.read_only && [
            h("button", { type: "button", disabled: k === 0, "aria-label": T("Up"), title: T("Up"),
              onclick: () => move(k, -1) }, "↑"),
            h("button", { type: "button", disabled: k === p.values.length - 1, "aria-label": T("Down"), title: T("Down"),
              onclick: () => move(k, 1) }, "↓")],
          k === p.values.length - 1 && !p.field.read_only && p.values.length < p.field.slots
            && h("button", { type: "button", "aria-label": T("Another value"), title: T("Another value"), onclick: () => {
              p.values.push({ from: 0, old: "", element: input(p.field, "") });
              draw();
            } }, "+"))));
      }
      draw();
      return place;
    }

    const find = h("input", { type: "search", "aria-label": T("Find a property"), placeholder: T("Find a property") });
    const groups = [...grouped([...properties.values()].map((p) => p.field))].map(([category, list], n) => {
      const items = list.map((f) => {
        const p = properties.get(f.key);
        return [f.name.toLowerCase(), f.slots ? several(p) : h("label", {}, f.name, p.values[0].element)];
      });
      const filled = list.some((f) => properties.get(f.key).values.some((v) => v.old));
      return { items, element: h("details", { open: n === 0 || filled }, h("summary", {}, category),
        h("div", { className: "fields" }, items.map(([, e]) => e))) };
    });
    find.addEventListener("input", () => {
      const wanted = find.value.trim().toLowerCase();
      for (const g of groups) {
        for (const [name, e] of g.items) e.hidden = !name.includes(wanted);
        g.element.hidden = g.items.every(([, e]) => e.hidden);
        if (wanted) g.element.open = true;
      }
    });

    function steps(row) {
      const out = [], values = {};
      for (const [key, { field, values: list }] of properties) {
        if (field.read_only) continue;
        if (!field.slots) {
          const text = box(list[0].element).value;
          if (text !== list[0].old) values[key] = text;
          continue;
        }
        // The places the values go to: those there were, then the ones after them.
        const places = list.map((v) => v.from).filter(Boolean).sort((a, b) => a - b);
        while (places.length < list.length) places.push((places.at(-1) || 0) + 1);
        const moved = list.some((v, k) => v.from && v.from !== places[k]);
        if (moved) out.push({ Order: { row, key, slots: list.map((v) => v.from) } });
        list.forEach((v, k) => {
          const text = box(v.element).value;
          if (text !== v.old) values[key + "[" + places[k] + "]"] = text;
        });
      }
      if (Object.keys(values).length) out.push({ Set: { row, values } });
      return out;
    }
    return { element: h("div", { className: "sheet" }, properties.size > 12 && find, groups.map((g) => g.element)), steps };
  }

  return { show, edit };
})();
