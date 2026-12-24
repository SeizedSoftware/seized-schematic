// The job server's administration (T9.18, ADR-0199; spec ECC-040 ... ECC-045).
"use strict";

(() => {
  const { T, L, h, json, attempt } = Shell;
  const main = document.getElementById("main");
  const TABS = [["workers", L("Workers")], ["jobs", L("Jobs")], ["logs", L("Logs")]];
  const STATES = { queued: L("queued"), running: L("running"), succeeded: L("succeeded"), failed: L("failed"),
    unavailable: L("unavailable"), idle: L("idle"), working: L("working"), full: L("full") };
  const SEVERITIES = [["info", L("Information")], ["startstop", L("Start and stop")], ["error", L("Errors")],
    ["warning", L("Warnings")], ["detail", L("Details")]];
  /** How often the lists are read again. */
  const EVERY = 5000;
  const state = { tab: "workers", state: "", text: "", size: 25, page: 0, period: "today",
    severities: new Set(SEVERITIES.map(([k]) => k)), open: new Set() };
  let content = null;

  const word = (s) => T(STATES[s] || s);
  const row = (cells, props) => h("tr", props, cells.map((c) => h("td", {}, c)));
  const table = (heads, rows) => h("div", { className: "scroll" }, h("table", {},
    heads.length > 0 && h("thead", {}, h("tr", {}, heads.map((x) => h("th", {}, x)))), h("tbody", {}, rows)));

  /** A part that folds, and stays open when the list is read again. */
  function fold(key, title, props, ...parts) {
    return h("details", { ...props, open: state.open.has(key), ontoggle: (e) => {
      if (e.target.open) state.open.add(key);
      else state.open.delete(key);
    } }, h("summary", {}, title), ...parts);
  }

  async function workers() {
    const [list, definitions] = await Promise.all([json("GET", "/jobs/workers"), json("GET", "/jobs/definitions")]);
    return () => table([T("Status"), T("Worker"), T("Running"), T("Definitions")], list.map((w) => row([
      h("strong", {}, word(w.status)), w.alias, w.running + " / " + w.slots,
      definitions.filter((d) => d.worker === w.id).map((d) => fold(w.id + d.file, d.file,
        { className: "marker-" + d.marker, title: d.text || "" }, d.text && h("div", {}, d.text),
        Object.entries(d.details).map(([k, v]) => h("div", {}, k + ": " + v)))),
    ])));
  }

  function action(label, method, path) {
    return h("button", { type: "button", onclick: () => attempt(async () => {
      await json(method, path);
      await refresh();
    }) }, label);
  }

  function actions(j) {
    const at = "/jobs/" + j.id;
    return [
      j.state === "queued" && [action(T("Highest"), "POST", at + "?to=highestPriority"),
        action(T("Next highest"), "POST", at + "?to=nextHighest"), action(T("Lowest"), "POST", at + "?to=lowest")],
      j.state === "running" ? action(T("Stop"), "POST", at + "/stop") : action(T("Delete"), "DELETE", at),
      " ", h("a", { href: "/jobs/status/" + encodeURIComponent(j.id), target: "_blank", rel: "noopener" }, T("Progress")),
      fold(j.id, T("Log"), {}, h("pre", {}, j.log.join("\n"))),
    ];
  }

  async function jobs() {
    const [list, settings] = await Promise.all([json("GET", "/jobs"), json("GET", "/jobs/settings")]);
    const out = h("div", {});
    const fill = () => {
      const text = state.text.toLowerCase();
      const shown = list.filter((j) => (!state.state || j.state === state.state)
        && (!text || [j.name, j.definition, j.worker || ""].some((x) => x.toLowerCase().includes(text))));
      const pages = Math.max(1, Math.ceil(shown.length / state.size));
      state.page = Math.max(0, Math.min(state.page, pages - 1));
      const turn = (label, title, by) => h("button", { type: "button", title, "aria-label": title,
        disabled: state.page + by < 0 || state.page + by >= pages, onclick: () => {
          state.page += by;
          fill();
        } }, label);
      out.replaceChildren(table([T("Status"), T("Job"), T("Definition"), T("Priority"), T("Worker"), T("Actions")],
        shown.slice(state.page * state.size, (state.page + 1) * state.size).map((j) =>
          row([h("strong", {}, word(j.state)), j.name, j.definition, j.priority, j.worker || "", actions(j)]))),
      h("div", { className: "actions" }, turn("‹", T("Previous page"), -1),
        T("Page {} of {}", state.page + 1, pages), turn("›", T("Next page"), 1)),
      h("p", { className: "muted" }, T("Jobs older than {} days are removed.", settings.cleanup_days)));
    };
    const change = (key) => (e) => {
      state[key] = key === "size" ? Number(e.target.value) : e.target.value;
      state.page = 0;
      fill();
    };
    return () => {
      fill();
      const pick = (label, key, values) => h("label", {}, label, h("select", { onchange: change(key) },
        values.map(([v, text]) => h("option", { value: v, selected: String(state[key]) === String(v) }, text))));
      return [h("div", { className: "tools" },
        pick(T("Status"), "state", [["", T("Every status")],
          ...["queued", "running", "succeeded", "failed"].map((s) => [s, word(s)])]),
        h("label", {}, T("Name, definition or worker"),
          h("input", { type: "search", id: "find", value: state.text, oninput: change("text") })),
        pick(T("Rows"), "size", [10, 25, 50, 100].map((n) => [n, n]))), out];
    };
  }

  async function logs() {
    const lines = await json("GET", "/jobs/log");
    const today = new Date().setHours(0, 0, 0, 0);
    return () => {
      const body = h("div", {});
      const fill = () => body.replaceChildren(table([], lines
        .filter((l) => (state.period === "all" || l.time * 1000 >= today) && state.severities.has(l.severity))
        .map((l) => row([Shell.date(l.time, true), l.text], { className: "sev-" + l.severity }))));
      fill();
      return [h("div", { className: "tools" },
        // ECC-045: a severity's checkbox shows or hides its rows.
        SEVERITIES.map(([k, label]) => h("label", { className: "check" }, h("input", { type: "checkbox",
          checked: state.severities.has(k), onchange: (e) => {
            if (e.target.checked) state.severities.add(k);
            else state.severities.delete(k);
            fill();
          } }), T(label))),
        h("label", {}, T("Period"), h("select", { onchange: (e) => {
          state.period = e.target.value;
          fill();
        } }, [["today", T("Today")], ["all", T("All logs")]].map(([v, text]) =>
          h("option", { value: v, selected: v === state.period }, text))))), body];
    };
  }

  let turn = 0;
  async function refresh() {
    const mine = ++turn;
    const show = await { workers, jobs, logs }[state.tab]();
    // Another tab was chosen meanwhile, or somebody types: the next round shows it.
    if (mine !== turn || (content.childElementCount && document.activeElement?.id === "find")) return;
    content.replaceChildren(...[show()].flat());
  }

  function draw() {
    content = h("div", {});
    main.replaceChildren(h("h1", {}, T("Job server")),
      h("div", { className: "tabs", role: "tablist" }, TABS.map(([k, label]) => h("button", { type: "button",
        role: "tab", "aria-selected": String(k === state.tab), onclick: () => {
          state.tab = k;
          draw();
          attempt(refresh);
        } }, T(label)))), content);
  }

  Shell.page(main, async () => {
    draw();
    await refresh();
    setInterval(() => {
      // Not while a list is open for choosing: it would close.
      if (!document.hidden && document.activeElement?.tagName !== "SELECT") refresh().catch(Shell.lost);
    }, EVERY);
  });
})();
