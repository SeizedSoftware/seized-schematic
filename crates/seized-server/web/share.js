// What data management and the viewer do with projects alike (T14.31): the share dialog (spec
// CLD-029, CLD-037, CLD-075) and publishing (CLD-033, CLD-074).
"use strict";

const Share = (() => {
  const { T, L, h, json, attempt, button } = Shell;
  const PERMISSIONS = [["View", L("View")], ["Limited", L("Limited")], ["Edit", L("Edit")]];
  const ACCESS = [["View", L("View")], ["Download", L("Download")]];
  const DAY = 86400;

  /** The end of the day in an input, in seconds since 1970, as the desktop program sets it. */
  const endOf = (day) => (day ? Date.parse(day + "T00:00:00Z") / 1000 + DAY - 1 : null);
  const dayOf = (until) => (until === null ? "" : new Date(until * 1000).toISOString().slice(0, 10));

  function pick(options, value, onchange, label, disabled) {
    return h("select", { "aria-label": label, disabled, onchange: (e) => onchange(e.target.value) },
      options.map(([v, text]) => Shell.choice(v, T(text), v === value)));
  }

  /** The people and teams there are, and what they are called. */
  async function people() {
    const [accounts, teams] = await Promise.all([json("GET", "/accounts"), json("GET", "/teams")]);
    const names = new Map();
    for (const a of accounts) {
      names.set("Account:" + a.id, a.name === a.email ? a.email : a.name + " <" + a.email + ">");
    }
    for (const t of teams) names.set("Team:" + t.id, t.name);
    return names;
  }

  const keyOf = (subject) => Object.entries(subject)[0].join(":");
  const subjectOf = (key) => {
    const [kind, ...id] = key.split(":");
    return { [kind]: id.join(":") };
  };

  /**
   * Opens the dialog for `item`. Without `change` it only shows whom the item is shared with;
   * `outside` offers recipients who are no members; `invite` inviting somebody new.
   */
  async function open(item, { change, outside, invite }) {
    const [shares, names] = await Promise.all([json("GET", "/items/" + item.id + "/shares"), people()]);
    const nameOf = (key) => names.get(key)
      || shares.invited?.find((i) => "Account:" + i.account === key)?.email || key.split(":")[1];
    const links = new Map();

    return Shell.dialog(T("Share {}", item.name), (close) => {
      const lists = h("div", {});
      const error = h("p", { className: "error", role: "alert" });
      const run = async (what) => {
        error.textContent = "";
        try {
          await what();
          draw();
        } catch (e) {
          error.textContent = e.message;
        }
      };

      const until = (grant) => h("input", { type: "date", value: dayOf(grant.until), disabled: !change,
        "aria-label": T("Share until"), title: T("Share until"),
        onchange: (e) => { grant.until = endOf(e.target.value); } });
      const remove = (list, grant, name) => change && h("button", { type: "button", "aria-label": T("Remove {}", name),
        title: T("Remove {}", name), onclick: () => {
          list.splice(list.indexOf(grant), 1);
          draw();
        } }, "✕");
      const table = (rows) => h("div", { className: "scroll" }, h("table", {}, h("tbody", {}, rows)));

      function internal(kind) {
        const of = shares.internal.filter((g) => kind in g.subject);
        if (!of.length) return h("p", { className: "muted" }, T("Nobody"));
        return table(of.map((g) => {
          const key = keyOf(g.subject), name = nameOf(key);
          const waits = shares.invited?.some((i) => "Account:" + i.account === key);
          return h("tr", {}, h("td", {}, name, waits && h("span", { className: "tag" }, T("invited"))),
            h("td", {}, pick(PERMISSIONS, g.permission, (v) => { g.permission = v; }, T("Permission of {}", name), !change)),
            h("td", {}, until(g)), h("td", {}, remove(shares.internal, g, name)));
        }));
      }

      function external() {
        if (!shares.external.length) return h("p", { className: "muted" }, T("Nobody"));
        return table(shares.external.flatMap((g) => {
          const link = links.get(g.email);
          return [h("tr", {}, h("td", {}, g.email),
            h("td", {}, pick(ACCESS, g.access, (v) => { g.access = v; }, T("Permission of {}", g.email), !change)),
            h("td", {}, until(g)), h("td", {}, remove(shares.external, g, g.email))),
          link && h("tr", {}, h("td", { colSpan: 4 }, h("small", {}, T("Mailed to them. Copy the link now if they need it another way; it is not shown again.")),
            h("div", { className: "secret" }, link)))].filter(Boolean);
        }));
      }

      function adding() {
        const options = [...names].filter(([key]) => !shares.internal.some((g) => keyOf(g.subject) === key));
        const list = h("datalist", { id: "share-people" }, options.map(([, name]) => h("option", { value: name })));
        const input = h("input", { list: "share-people", autocomplete: "off", name: "who" });
        const find = () => {
          const typed = input.value.trim().toLowerCase();
          if (!typed) return null;
          const fits = options.filter(([, name]) => name.toLowerCase() === typed);
          const some = fits.length ? fits : options.filter(([, name]) => name.toLowerCase().includes(typed));
          return some.length === 1 ? some[0] : null;
        };
        const add = () => {
          const found = find();
          const email = input.value.trim();
          if (found) {
            shares.internal.push({ subject: subjectOf(found[0]), permission: "View", until: null });
          } else if (!email.includes("@")) {
            throw new Error(T("Choose one person or team of the organization, or type an e-mail address."));
          } else {
            throw new Error(invite || outside
              ? T("{} is no member. Invite them, or share with them as somebody outside.", email)
              : T("{} is no member.", email));
          }
        };
        const role = pick(PERMISSIONS, "View", () => {}, T("Permission of somebody invited"));
        return [
          h("label", {}, T("Name of a member or team, or an e-mail address"), input, list),
          invite && h("label", {}, T("Permission of somebody invited"), role),
          h("div", { className: "actions" },
            button(T("Add"), () => run(add)),
            outside && button(T("Add from outside"), () => run(() => {
              const email = input.value.trim().toLowerCase();
              if (!email.includes("@")) throw new Error(T("Type an e-mail address."));
              if (!shares.external.some((g) => g.email === email)) {
                shares.external.push({ email, access: "View", until: null });
              }
            })),
            invite && button(T("Invite into the organization"), () => run(async () => {
              const after = await json("POST", "/items/" + item.id + "/invite",
                { email: input.value.trim(), permission: role.value, until: null });
              // What was changed here and is not applied yet stays.
              const known = new Set(shares.internal.map((g) => keyOf(g.subject)));
              shares.internal.push(...after.internal.filter((g) => !known.has(keyOf(g.subject))
                && after.invited?.some((i) => i.account === g.subject.Account)));
              shares.invited = after.invited;
            }))),
        ];
      }

      function draw() {
        lists.replaceChildren(...[
          h("h3", {}, T("Members")), internal("Account"),
          h("h3", {}, T("Teams")), internal("Team"),
          outside && h("h3", {}, T("Outside the organization")), outside && external(),
          change && adding(),
        ].flat().filter(Boolean));
      }
      draw();
      return [error, lists, h("div", { className: "actions" }, change && button(T("Apply"), () => run(async () => {
        const applied = await json("PUT", "/items/" + item.id + "/shares",
          { internal: shares.internal, external: shares.external });
        links.clear();
        for (const g of applied.external) {
          if (g.link) links.set(g.email, location.origin + "/shared/#" + g.link);
        }
        Object.assign(shares, applied);
        Shell.toast(T("Shared"));
        if (!links.size) close(true);
      }), "main"))];
    }, { cancel: T("Close"), className: "wide" });
  }

  /** The ending of a project's archive. */
  const PROJECT = ".sschbak";

  /** Publishes project `item` and waits until the server has drawn it; fails with its reason. */
  function publish(item) {
    const path = "/items/" + item.id + "/publish";
    return Shell.task(T("Publish {}", item.name), (async () => {
      let state = await json("POST", path);
      while (state === "Running") {
        await new Promise((done) => setTimeout(done, 1500));
        state = await json("GET", path);
      }
      if (state.Failed) throw new Error(Shell.said(state.Failed));
    })());
  }

  return { open: (item, may) => attempt(() => open(item, may)), publish, PROJECT };
})();
