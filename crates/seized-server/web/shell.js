// What every page of the server shares (T14.30, ADR-0301): asking the API as the signed-in
// person, the language, and the header with the cloud menu and the notification list
// (CLD-007). Texts are put into the page as text, never as HTML.
"use strict";

const Shell = (() => {
  const API = "/api/v1";
  const texts = window.SEIZED_DE || {};
  // Messages of the server with something filled in, such as "Hand over the main
  // administrator of {} first".
  const patterns = Object.entries(texts).filter(([k]) => k.includes("{}")).map(([k, v]) => {
    const parts = k.split("{}").map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    return [new RegExp("^" + parts.join("([^]*)") + "$"), v];
  });
  let session = null, language = "", region = "";
  /** The access token of somebody without a sign-in; empty while there is one. */
  let token = "";
  const tasks = [];

  function pick(settings) {
    const own = (navigator.language || "en").slice(0, 2);
    language = (settings && settings.language) || (own === "de" ? "de" : "en");
    region = (settings && settings.region) || navigator.language || language;
    document.documentElement.lang = language;
    const theme = settings ? settings.theme : "System";
    if (theme === "System") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = theme.toLowerCase();
  }

  /** `text` in the page's language, each `{}` replaced by one of `values`. */
  function T(text, ...values) {
    let out = language === "de" && Object.hasOwn(texts, text) ? texts[text] : text;
    for (const v of values) out = out.replace("{}", () => String(v));
    return out;
  }

  /** Marks a text that is translated where it is shown. */
  const L = (text) => text;

  /** A message of the server in the page's language. */
  function said(message) {
    if (language !== "de" || Object.hasOwn(texts, message)) return T(message);
    for (const [pattern, to] of patterns) {
      const m = message.match(pattern);
      if (m) return m.slice(1).reduce((s, v) => s.replace("{}", () => T(v)), to);
    }
    return message;
  }

  /** An element: `h("button", {onclick, class}, "text", child)`. */
  function h(tag, props, ...children) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(props || {})) {
      if (v === undefined || v === null || v === false) continue;
      if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
      else if (k in e && k !== "list" && k !== "form") e[k] = v;
      else e.setAttribute(k, v);
    }
    e.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false));
    return e;
  }

  class ServerError extends Error {
    constructor(status, message) {
      super(said(message));
      this.status = status;
      this.plain = message;
    }
  }

  /**
   * Asks the API. The browser adds the cookie; the header says that a page of this server
   * asks, without which the cookie does not count.
   */
  async function ask(method, path, body) {
    const headers = token ? { Authorization: "Bearer " + token } : { "seized-page": "1" };
    const raw = body instanceof Blob;
    if (body !== undefined && !raw) headers["Content-Type"] = "application/json";
    const r = await fetch(API + path, {
      method, headers, body: body === undefined || raw ? body : JSON.stringify(body),
    });
    if (!r.ok) {
      const b = await r.json().catch(() => ({}));
      throw new ServerError(r.status, b.error || r.statusText);
    }
    return r;
  }

  async function json(method, path, body) {
    const r = await ask(method, path, body);
    const text = await r.text();
    return text ? JSON.parse(text) : null;
  }

  /** Reads the sign-in again; `null` when nobody is signed in. */
  async function load() {
    try {
      session = await json("GET", "/identity");
    } catch (e) {
      if (e.status !== 401) throw e;
      session = null;
    }
    pick(session && session.identity && session.identity.settings);
    return session;
  }

  function organization() {
    if (!session || !session.identity) return null;
    return session.identity.organizations.find((o) => o.organization === session.organization) || null;
  }

  function date(seconds, time) {
    const options = time ? { dateStyle: "medium", timeStyle: "short" } : { dateStyle: "medium" };
    try {
      return new Intl.DateTimeFormat(region, options).format(new Date(seconds * 1000));
    } catch {
      return new Intl.DateTimeFormat(language, options).format(new Date(seconds * 1000));
    }
  }

  function size(bytes) {
    const units = ["B", "KB", "MB", "GB", "TB"];
    let n = bytes, u = 0;
    while (n >= 1000 && u < units.length - 1) {
      n /= 1000;
      u += 1;
    }
    return n.toLocaleString(region, { maximumFractionDigits: 1 }) + " " + units[u];
  }

  /** A short message at the edge of the page; one that shows already is not repeated. */
  function toast(text, kind) {
    let box = document.getElementById("toasts");
    if (!box) {
      box = h("div", { id: "toasts", role: "status" });
      document.body.append(box);
    }
    for (const old of box.children) if (old.textContent === text) old.remove();
    const t = h("div", { className: "toast " + (kind || "") }, text);
    box.append(t);
    if (kind !== "busy") setTimeout(() => t.remove(), kind === "error" ? 8000 : 4000);
    return t;
  }

  /**
   * Shows how `work`, a promise, goes (CLD-007): in progress, done or failed, as a message
   * and in the notification list.
   */
  async function task(text, work) {
    const line = { text, state: "busy" };
    tasks.unshift(line);
    const t = toast(text + " …", "busy");
    try {
      const out = await work;
      line.state = "ok";
      toast(T("{}: done", text));
      return out;
    } catch (e) {
      line.state = "error";
      line.text = text + ": " + e.message;
      toast(line.text, "error");
      throw e;
    } finally {
      t.remove();
    }
  }

  /** `run` with its failure shown. */
  async function attempt(run) {
    try {
      return await run();
    } catch (e) {
      lost(e);
      return undefined;
    }
  }

  const NOTICES = {
    Published: L("{} is published"),
    OlderVersion: L("{} is ready for the older version"),
    Joined: L("{} joined the organization"),
    RolesChanged: L("Your roles in {} changed"),
    MainAdministrator: L("You are the main administrator of {}"),
  };

  function menu(button, fill) {
    const box = h("div", { className: "menu", hidden: true });
    const close = (e) => {
      if (e && (box.contains(e.target) || button.contains(e.target))) return;
      box.hidden = true;
      button.setAttribute("aria-expanded", "false");
      document.removeEventListener("click", close);
    };
    button.setAttribute("aria-expanded", "false");
    button.addEventListener("click", async () => {
      if (!box.hidden) return close();
      box.replaceChildren();
      box.hidden = false;
      button.setAttribute("aria-expanded", "true");
      document.addEventListener("click", close);
      await attempt(() => fill(box));
    });
    box.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        close();
        button.focus();
      }
    });
    return h("div", { className: "menu-place" }, button, box);
  }

  function initials(name) {
    return name.split(/[\s@.]+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join("").toUpperCase();
  }

  async function choose(org) {
    session = await json("POST", "/identity/organization", { organization: org });
    location.assign("/account/#home");
    location.reload();
  }

  /** Signs out, and forgets what this browser kept of the person's projects. */
  async function signOut() {
    await json("POST", "/identity/sign-out");
    await forget();
    location.assign("/account/#sign-in");
    location.reload();
  }

  const KEPT = "seized-viewer";
  /** Deletes the projects kept for offline viewing (CLD-077). */
  async function forget() {
    if ("caches" in window) await caches.delete(KEPT);
    try { localStorage.removeItem("seized-offline"); } catch { /* nothing was kept */ }
  }

  /** Puts the notification list and the cloud menu into `place`. */
  function mount(place) {
    place.classList.add("shell");
    if (!session || !session.identity) {
      place.replaceChildren(h("a", { href: "/account/", onclick: remember }, T("Sign in")));
      return;
    }
    const me = session.identity, org = organization();
    const parts = [];
    if (session.step === "Ready") {
      const helper = h("a", { href: "/assistant/", className: "icon", hidden: true, title: T("Assistant"),
        "aria-label": T("Assistant") }, "\u2728\uFE0E");
      json("GET", "/assistant").then(({ availability, manages }) => {
        helper.hidden = !(availability === "Ready" || (availability === "NoKey" && manages));
      }).catch(() => {});
      parts.push(helper);
      const count = h("span", { className: "count", hidden: true });
      const bell = h("button", { type: "button", className: "icon", title: T("Notifications"),
        "aria-label": T("Notifications") }, "\u{1F514}\uFE0E", count);
      json("GET", "/notices").then((list) => {
        const unread = list.filter((n) => !n.read).length;
        count.textContent = unread;
        count.hidden = unread === 0;
      }).catch(() => {});
      parts.push(menu(bell, async (box) => {
        const list = await json("GET", "/notices");
        box.append(h("strong", {}, T("Notifications")));
        for (const t of tasks) {
          const state = { busy: L("in progress"), ok: L("done"), error: L("failed") }[t.state];
          box.append(h("p", {}, t.text, h("small", {}, T(state))));
        }
        for (const n of list) {
          box.append(h("p", { className: n.read ? "" : "unread" }, T(NOTICES[n.kind], n.subject),
            h("small", {}, date(n.created, true))));
        }
        if (!list.length && !tasks.length) box.append(h("p", {}, T("Nothing new")));
        await json("POST", "/notices/read");
        count.hidden = true;
      }));
    }
    const face = me.picture
      ? h("img", { src: "", alt: "", className: "face" })
      : h("span", { className: "face" }, initials(me.name));
    if (me.picture) picture().then((url) => { face.src = url; }).catch(() => {});
    const button = h("button", { type: "button", className: "person", title: T("Cloud menu") }, face,
      h("span", {}, me.name, h("small", {}, org ? org.name : "")));
    parts.push(menu(button, async (box) => {
      const link = (href, text) => h("a", { href }, text);
      box.append(link("/account/#home", T("Dashboard")), link("/account/#settings", T("My settings")));
      const others = me.organizations.filter((o) => o.deleted === null);
      box.append(h("strong", {}, T("Organization")));
      for (const o of others) {
        const here = org && o.organization === org.organization;
        box.append(h("button", { type: "button", "aria-current": here ? "true" : null,
          onclick: () => attempt(() => choose(o.organization)) }, (here ? "✓ " : "") + o.name));
      }
      if (org && (org.roles.Downloads) && org.kind === "Company") box.append(link("/downloads", T("Downloads")));
      if (org && org.manages) box.append(link("/account/#users", T("User management")));
      const { contact } = await json("GET", "/identity/entrance");
      if (contact) box.append(link("mailto:" + encodeURIComponent(contact).replace("%40", "@"), T("Contact the operator")));
      box.append(h("button", { type: "button", onclick: () => attempt(signOut) }, T("Sign out")));
    }));
    place.replaceChildren(...parts);
  }

  function field(label, props, ...options) {
    const input = h(options.length ? "select" : "input", props, ...options);
    return h("label", {}, label, input);
  }

  function check(label, props, note) {
    return h("label", { className: "check" }, h("input", { type: "checkbox", ...props }),
      h("span", {}, label, note && h("small", {}, h("br"), note)));
  }

  function choice(value, label, selected) {
    return h("option", { value, selected }, label);
  }

  function button(label, onclick, className) {
    return h("button", { type: "button", onclick, className }, label);
  }

  /** A form whose button waits for `run`, which gets the fields by name; its failure shows above. */
  function form(props, submit, run, ...children) {
    const error = h("p", { className: "error", role: "alert" });
    const send = h("button", { className: "main" }, submit);
    const f = h("form", props, error, ...children, h("div", { className: "actions" }, send));
    f.addEventListener("submit", async (e) => {
      e.preventDefault();
      error.textContent = "";
      send.disabled = true;
      try {
        await run(Object.fromEntries(new FormData(f)), f);
      } catch (x) {
        error.textContent = x.message;
      } finally {
        send.disabled = false;
      }
    });
    return f;
  }

  /**
   * Opens a dialog; `fill` gets its close function. Resolves with what it is closed with. One
   * with something that shows only once (`once`) has no way to cancel it; `cancel` is another
   * name for that button.
   */
  function dialog(title, fill, { once, cancel, className } = {}) {
    return new Promise((resolve) => {
      const d = h("dialog", { "aria-label": title, className });
      const close = (value) => {
        d.close();
        d.remove();
        resolve(value);
      };
      d.append(h("h2", {}, title), ...[fill(close)].flat(Infinity).filter(Boolean));
      if (!once) {
        // Not into a part of the dialog, which may draw itself again.
        const actions = [...d.querySelectorAll(":scope > .actions, :scope > form > .actions")].at(-1) || d.appendChild(h("div", { className: "actions" }));
        actions.append(button(cancel || T("Cancel"), () => close(null)));
      }
      d.addEventListener("cancel", (e) => {
        e.preventDefault();
        if (!once) close(null);
      });
      document.body.append(d);
      d.showModal();
    });
  }

  /** Asks before something that is not undone. */
  function sure(title, text, yes) {
    return dialog(title, (close) => [h("p", {}, text),
      h("div", { className: "actions" }, button(yes, () => close(true), "main danger"))]);
  }

  /** Rows of names and values; what is not there is left out. */
  function facts(rows) {
    return h("dl", { className: "facts" }, rows.filter(Boolean).map(([name, value]) =>
      [h("dt", {}, name), h("dd", {}, value)]));
  }

  /** Saves what `path` answers with as file `name`: the sign-in is in a header, which a plain
   * link cannot send. With a `body`, what it answers that with. */
  async function save(path, name, body) {
    const blob = await task(name, ask(body === undefined ? "GET" : "POST", path, body).then((r) => r.blob()));
    const url = URL.createObjectURL(blob);
    h("a", { href: url, download: name }).click();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  }

  /** Shows the file `path` answers with (CLD-036); the server says what kind it is. */
  async function view(path, name) {
    const answer = await ask("GET", path);
    const kind = (answer.headers.get("Content-Type") || "").split(";")[0];
    const blob = await answer.blob();
    const url = URL.createObjectURL(blob);
    let shown;
    if (kind.startsWith("image/")) shown = h("img", { src: url, alt: name });
    else if (kind === "application/pdf") shown = h("iframe", { src: url, title: name });
    else shown = h("pre", {}, await blob.text());
    await dialog(name, () => h("div", { className: "shown" }, shown), { cancel: T("Close"), className: "wide" });
    URL.revokeObjectURL(url);
  }

  /** Sends `file` to `path`, showing how far it is; what the server answers. */
  function upload(path, file, text) {
    const line = { text, state: "busy" };
    tasks.unshift(line);
    const note = toast(text + " …", "busy");
    return new Promise((resolve, reject) => {
      const r = new XMLHttpRequest();
      r.open("PUT", API + path);
      if (token) r.setRequestHeader("Authorization", "Bearer " + token);
      else r.setRequestHeader("seized-page", "1");
      r.upload.onprogress = (e) => {
        if (e.lengthComputable) note.textContent = text + " " + Math.floor((e.loaded / e.total) * 100) + " %";
      };
      r.onload = () => {
        let answer = {};
        try { answer = JSON.parse(r.responseText); } catch { /* no JSON: the status says enough */ }
        if (r.status >= 200 && r.status < 300) resolve(answer);
        else reject(new ServerError(r.status, answer.error || r.statusText));
      };
      r.onerror = () => reject(new Error(T("The connection to the server broke off")));
      r.send(file);
    }).then((answer) => {
      line.state = "ok";
      toast(T("{}: done", text));
      return answer;
    }, (e) => {
      line.state = "error";
      line.text = text + ": " + e.message;
      throw e;
    }).finally(() => note.remove());
  }

  let face = null;
  /** The address of the person's picture, read once. */
  function picture(again) {
    if (!face || again) {
      face = ask("GET", "/identity/picture").then((r) => r.blob()).then((b) => URL.createObjectURL(b));
    }
    return face;
  }

  /** Where to go after signing in: one of the server's own pages only. */
  const PAGES = ["/viewer/", "/data/", "/data/parts/", "/data/schemes/", "/library/", "/generator/", "/documentation/", "/catalog/", "/downloads", "/jobs/admin", "/assistant/"];
  function remember() {
    if (PAGES.includes(location.pathname)) keep("next", location.pathname + location.hash);
  }

  /** Keeps `value` for this tab; none forgets it. */
  function keep(key, value) {
    try {
      if (value) sessionStorage.setItem("seized-" + key, value);
      else sessionStorage.removeItem("seized-" + key);
    } catch { /* then it is asked for again */ }
  }
  function kept(key) {
    try { return sessionStorage.getItem("seized-" + key) || ""; } catch { return ""; }
  }

  /**
   * Runs a page beside the account pages: `run`, once there is a sign-in to ask with. Without
   * one, `place` offers signing in, or an access token for those who have no account.
   */
  async function page(place, run) {
    const start = async () => {
      mount(document.getElementById("shell"));
      try {
        await run();
      } catch (e) {
        if (e.status === 401) return entry(e.message);
        place.replaceChildren(h("p", { className: "error", role: "alert" }, e.message),
          h("button", { type: "button", onclick: () => location.reload() }, T("Try again")));
      }
      return undefined;
    };
    const entry = (problem) => {
      token = "";
      keep("token", "");
      mount(document.getElementById("shell"));
      const input = h("input", { type: "password", required: true, autocomplete: "off" });
      place.replaceChildren(h("div", { className: "entry" }, h("h1", {}, T("Sign in")),
        problem && h("p", { role: "alert" }, problem),
        h("a", { href: "/account/", onclick: remember }, T("Sign in with your account")),
        h("form", { onsubmit: (e) => {
          e.preventDefault();
          token = input.value.trim();
          keep("token", token);
          start();
        } }, h("label", {}, T("Or an access token, for this tab"), input), h("button", {}, T("Use the token")))));
    };
    try {
      await load();
    } catch (e) {
      // Without a connection a page may still have something to show.
      if (e instanceof ServerError) return entry(e.message);
      return start();
    }
    if (session && session.step !== "Ready") {
      remember();
      return location.assign("/account/");
    }
    if (!session) token = kept("token");
    return session || token ? start() : entry("");
  }

  /** What goes wrong later on a page: a sign-in that ended starts the page anew. */
  function lost(e) {
    if (e.status === 401) return location.reload();
    return toast(e.message, "error");
  }

  function next() {
    const to = kept("next");
    keep("next", "");
    return PAGES.includes(to.split("#")[0]) ? to : null;
  }

  pick(null);
  return {
    T, L, h, said, ask, json, load, mount, toast, task, attempt, date, size, next, organization, picture, initials,
    keep, kept, page, lost, signOut, forget, KEPT, field, check, choice, button, form, dialog, sure,
    facts, save, view, upload,
    /** Asks with `secret` in the place of a sign-in from now on. */
    use: (secret) => { token = secret; },
    language: () => language, session: () => session, set: (s) => { session = s; pick(s && s.identity && s.identity.settings); },
  };
})();
