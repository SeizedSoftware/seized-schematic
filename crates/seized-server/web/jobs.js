// The job server's administration (T9.18, ADR-0199; spec ECC-040 ... ECC-045).
"use strict";

(() => {
  const { T, L, h, json, attempt } = Shell;
  const main = document.getElementById("main");
  const TABS = [["workers", L("Workers")], ["jobs", L("Jobs")], ["logs", L("Logs")]];
  const STATES = { queued: L("queued"), running: L("running"), succeeded: L("finished successfully"),
    failed: L("finished in error"), cancelled: L("cancelled"), unavailable: L("unavailable"), idle: L("idle"), working: L("working"), full: L("full") };
  const PRIORITIES = { highest: L("Highest"), high: L("High"), normal: L("Normal"), low: L("Low") };
  const SEVERITIES = [["info", L("Information")], ["startstop", L("Start and stop")], ["error", L("Errors")],
    ["warning", L("Warnings")], ["detail", L("Details")]];
  /** How often the lists are read again. */
  const EVERY = 5000;
  const DAY = 86400;
  /** The job whose log this window shows: /jobs/admin#log=<id>. */
  const logOf = location.hash.startsWith("#log=") ? decodeURIComponent(location.hash.slice(5)) : "";
  const state = { tab: "workers", state: "", priority: "", name: "", definition: "", worker: "",
    size: 25, page: 0, period: "today",
    severities: new Set(SEVERITIES.map(([k]) => k)), open: new Set() };
  let content = null;
  /** The workers' names, by id. */
  let names = {};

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
    // ECC-043: a differing value is marked, its tooltip the one of the reference.
    const detail = (d) => [...new Set([...Object.keys(d.details), ...Object.keys(d.expected)])].map((k) => {
      const differs = k in d.expected && { className: "expected", title: T("Expected: {}", d.expected[k] || "—") };
      return h("div", {}, k + ": ",
        h(k in d.links ? "a" : "span", { href: d.links[k], ...differs }, k in d.details ? d.details[k] : "—"));
    });
    return () => table([T("Status"), T("Worker"), T("Running"), T("Definitions")], list.map((w) => row([
      h("strong", {}, word(w.status)), w.alias, w.running + " / " + w.slots,
      definitions.filter((d) => d.worker === w.id).map((d) => fold(w.id + d.file, d.file,
        { className: "marker-" + d.marker, title: d.text || "" }, d.text && h("div", {}, d.text),
        detail(d))),
    ])));
  }

  function button(label, run) {
    return h("button", { type: "button", onclick: () => attempt(async () => {
      await run();
      await refresh();
    }) }, label);
  }
  const action = (label, method, path) => button(label, () => json(method, path));

  function actions(j) {
    const id = encodeURIComponent(j.id), at = "/jobs/" + id;
    const over = j.state !== "queued" && j.state !== "running";
    return [
      j.state === "queued" && [action(T("Highest"), "POST", at + "?to=highestPriority"),
        action(T("Next highest"), "POST", at + "?to=nextHighest"), action(T("Lowest"), "POST", at + "?to=lowest")],
      j.state === "running" && action(T("Stop"), "POST", at + "/stop"),
      over ? action(T("Delete"), "DELETE", at) : action(T("Cancel"), "POST", at + "/cancel"),
      button(T("Note"), async () => {
        const text = prompt(T("Note"), j.note);
        if (text !== null) await json("PUT", at + "/note", text);
      }),
      // Opened by the page itself, so that the window gets a copy of the tab's token.
      h("button", { type: "button", onclick: () =>
        window.open("/jobs/admin#log=" + id, "log-" + j.id, "width=800,height=600") }, T("Log")),
      " ", h("a", { href: "/jobs/status/" + id, target: "_blank", rel: "noopener" }, T("Progress")),
    ];
  }

  function job(j) {
    return [j.name, j.message && h("div", {}, j.message), j.note && h("div", {}, T("Note: {}", j.note)),
      Object.keys(j.result).length > 0
        && fold("result " + j.id, T("Result data"), {}, h("pre", {}, JSON.stringify(j.result, null, 2)))];
  }

  async function jobs() {
    const [list, settings, all] = await Promise.all([json("GET", "/jobs"), json("GET", "/jobs/settings"),
      json("GET", "/jobs/workers")]);
    names = Object.fromEntries(all.map((w) => [w.id, w.alias]));
    const worker = (j) => (j.worker ? names[j.worker] || j.worker : "");
    const out = h("div", {});
    const fill = () => {
      const has = (value, key) => value.toLowerCase().includes(state[key].trim().toLowerCase());
      const shown = list.filter((j) => (!state.state || j.state === state.state)
        && (!state.priority || j.priority === state.priority)
        && has(j.name, "name") && has(j.definition, "definition") && has(worker(j), "worker"));
      const pages = Math.max(1, Math.ceil(shown.length / state.size));
      state.page = Math.max(0, Math.min(state.page, pages - 1));
      const turn = (label, title, by) => h("button", { type: "button", title, "aria-label": title,
        disabled: state.page + by < 0 || state.page + by >= pages, onclick: () => {
          state.page += by;
          fill();
        } }, label);
      out.replaceChildren(table([T("Status"), T("Job"), T("Definition"), T("Priority"), T("Worker"), T("Actions")],
        shown.slice(state.page * state.size, (state.page + 1) * state.size).map((j) =>
          row([h("strong", {}, word(j.state)), job(j), j.definition, T(PRIORITIES[j.priority] || j.priority),
            worker(j), actions(j)]))),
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
          ...["queued", "running", "succeeded", "failed", "cancelled"].map((s) => [s, word(s)])]),
        pick(T("Priority"), "priority", [["", T("Every priority")],
          ...Object.entries(PRIORITIES).map(([k, text]) => [k, T(text)])]),
        [["name", T("Name")], ["definition", T("Definition")], ["worker", T("Worker")]].map(([key, label]) =>
          h("label", {}, label, h("input", { type: "search", value: state[key], oninput: change(key) }))),
        pick(T("Rows"), "size", [10, 25, 50, 100].map((n) => [n, n]))), out];
    };
  }

  const line = (l, ...cells) => row([...cells, l.text], { className: "sev-" + l.severity });

  /** ECC-045: a severity's checkbox shows or hides its rows. */
  function severities(fill) {
    return SEVERITIES.map(([k, label]) => h("label", { className: "check" }, h("input", { type: "checkbox",
      checked: state.severities.has(k), onchange: (e) => {
        if (e.target.checked) state.severities.add(k);
        else state.severities.delete(k);
        fill();
      } }), T(label)));
  }

  async function logs() {
    const [lines, settings] = await Promise.all([json("GET", "/jobs/log"), json("GET", "/jobs/settings")]);
    // ECC-045: in groups by age, as LogAge has them.
    const today = new Date().setHours(0, 0, 0, 0) / 1000, week = Date.now() / 1000 - 7 * DAY;
    const groups = [[T("Today"), (t) => t >= today], [T("This week"), (t) => t < today && t > week],
      [T("Older than a week"), (t) => t < today && t <= week]];
    return () => {
      const body = h("div", {});
      const fill = () => body.replaceChildren(...groups.slice(0, state.period === "all" ? 3 : 1)
        .map(([title, within]) => [title, lines.filter((l) => within(l.time) && state.severities.has(l.severity))])
        .filter(([, shown]) => shown.length > 0)
        .flatMap(([title, shown]) => [h("h2", {}, title),
          table([], shown.map((l) => line(l, Shell.date(l.time, true))))]),
      h("p", { className: "muted" }, T("Jobs older than {} days are removed.", settings.cleanup_days)));
      fill();
      return [h("div", { className: "tools" }, severities(fill),
        h("label", {}, T("Period"), h("select", { onchange: (e) => {
          state.period = e.target.value;
          fill();
        } }, [["today", T("Today")], ["all", T("All logs")]].map(([v, text]) =>
          h("option", { value: v, selected: v === state.period }, text))))), body];
    };
  }

  /** One job's log, in a window of its own. */
  async function log() {
    const at = "/jobs/" + encodeURIComponent(logOf);
    const [j, lines] = await Promise.all([json("GET", at), json("GET", at + "/log")]);
    document.title = j.name;
    return () => {
      const body = h("div", {});
      const fill = () => body.replaceChildren(lines.length
        ? table([], lines.filter((l) => state.severities.has(l.severity)).map((l) => line(l)))
        : h("p", {}, T("The log comes with the end of the job")));
      fill();
      return [h("h2", {}, j.name), h("div", { className: "tools" }, severities(fill)), body];
    };
  }

  let turn = 0;
  async function refresh() {
    const mine = ++turn;
    const show = await (logOf ? log : { workers, jobs, logs }[state.tab])();
    // Another tab was chosen meanwhile, or somebody types: the next round shows it.
    if (mine !== turn || (content.childElementCount && document.activeElement?.type === "search")) return;
    content.replaceChildren(...[show()].flat());
  }

  function draw() {
    content = h("div", {});
    main.replaceChildren(h("h1", {}, T("Job server")), logOf ? "" : h("div", { className: "tabs", role: "tablist" }, TABS.map(([k, label]) => h("button", { type: "button",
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
