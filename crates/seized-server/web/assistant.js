// The assistant (CLD-008, ADR-0323). The address after `#` names the chat that is open. What
// the assistant writes is shown as text: a link or picture in it could carry data away.
"use strict";

(() => {
  const { T, h, json, attempt, date, button, field, form, choice, dialog, sure } = Shell;
  const main = document.getElementById("main");
  /** How often a chat is read again while the assistant answers. */
  const EVERY = 1000;
  let overview = null, chat = null, timer = 0;
  /** What was typed into a chat and not sent, by the chat's id. */
  const drafts = new Map();

  const opened = () => location.hash.slice(1);
  const at = (id) => "/assistant/chats/" + encodeURIComponent(id);

  function prompts(input) {
    const areas = [...new Set(PROMPTS.map((p) => p.area))];
    return h("div", { className: "prompts" }, areas.map((area) => h("div", {}, h("h2", {}, T(area)),
      PROMPTS.filter((p) => p.area === area).map((p) => button(T(p.title), () => {
        input.value = T(p.text);
        input.focus();
      })))));
  }

  function writer(send) {
    const id = opened();
    const input = h("textarea", { "aria-label": T("Message"), placeholder: T("Ask the assistant"), rows: 3,
      value: drafts.get(id) || "", oninput: () => drafts.set(id, input.value) });
    const go = h("button", { className: "main" }, T("Send"));
    const f = h("form", { className: "writer", onsubmit: (e) => {
      e.preventDefault();
      if (!input.value.trim() || go.disabled) return;
      go.disabled = true;
      attempt(async () => {
        await send(input.value);
        drafts.delete(id);
      }).finally(() => { go.disabled = false; });
    } }, input, h("div", { className: "actions" }, go,
      h("small", {}, T("Enter sends, Shift+Enter begins a new line."))));
    // Enter that ends the composing of a character does not send.
    input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
      e.preventDefault();
      f.requestSubmit();
    });
    return [f, input];
  }

  const disclaimer = () => h("p", { className: "muted" },
    T("The assistant can be wrong: check what it says. Your messages, and what it reads for you, go to the AI service your organization chose."));

  function entry(e) {
    const [kind, text] = Object.entries(e)[0];
    if (kind === "Tool") return h("p", { className: "used" }, T("Looked up: {}", text.replaceAll("_", " ")));
    return h("div", { className: "said " + kind.toLowerCase() },
      h("small", {}, kind === "Person" ? T("You") : T("Assistant")), h("div", {}, text));
  }

  function conversation() {
    const busy = chat.waits === "Assistant";
    const elsewhere = typeof chat.waits === "object";
    const [f] = writer(async (text) => {
      await json("POST", at(chat.id) + "/messages", { text });
      await load();
    });
    return [h("div", { className: "row title" }, h("h1", {}, chat.title),
      button(T("Rename…"), rename), button(T("Delete…"), remove, "danger")),
    h("div", { className: "talk", role: "log", "aria-live": "polite" }, chat.entries.map(entry),
      busy && h("p", { className: "used" }, T("The assistant is working …")),
      elsewhere && h("p", { className: "used" },
        T("The assistant waits for the desktop program this chat was begun in."))),
    chat.error && h("p", { className: "error", role: "alert" }, Shell.said(chat.error)),
    (busy || elsewhere) && button(T("Stop"), () => attempt(async () => {
      await json("POST", at(chat.id) + "/stop");
      await load();
    })),
    !busy && f, disclaimer()];
  }

  function beginning() {
    const [f, input] = writer(async (text) => {
      const made = await json("POST", "/assistant/chats", { text, program: false });
      location.hash = made.id;
    });
    return [h("h1", {}, T("New chat")), f, disclaimer(), prompts(input)];
  }

  async function rename() {
    const title = await dialog(T("Rename the chat"), (close) => form({}, T("Rename"), async (v) => {
      await json("PUT", at(chat.id), { title: v.title });
      close(v.title);
    }, field(T("Title"), { name: "title", value: chat.title, required: true, maxLength: 100 })));
    if (title) await attempt(load);
  }

  async function remove() {
    const yes = await sure(T("Delete the chat"), T("“{}” and all its messages are deleted.", chat.title), T("Delete"));
    if (!yes) return;
    await attempt(async () => {
      await json("DELETE", at(chat.id));
      drafts.delete(chat.id);
      location.hash = "";
    });
  }

  async function settings() {
    const now = await attempt(() => json("GET", "/assistant/settings"));
    if (!now) return;
    const saved = await dialog(T("Settings of the assistant"), (close) => [
      h("p", {}, T("The organization uses an AI service with a key of its own. The service bills the organization, and gets the messages of the members and what the assistant reads for them.")),
      form({}, T("Save"), async (v) => {
        await json("PUT", "/assistant/settings", { service: v.service, model: v.model.trim(),
          per_day: Number(v.per_day), key: v.key || null });
        close(true);
      }, field(T("AI service"), { name: "service" }, ...now.services.map((s) => choice(s, s, s === now.service))),
      field(T("Model"), { name: "model", value: now.model, required: true, spellcheck: false }),
      field(now.has_key ? T("Key (one is stored; leave empty to keep it)") : T("Key"),
        { name: "key", type: "password", autocomplete: "off" }),
      field(T("Messages a day for each member"),
        { name: "per_day", type: "number", min: 1, max: 100000, value: now.per_day, required: true })),
      now.has_key && h("p", {}, button(T("Remove the key"), () => attempt(async () => {
        await json("PUT", "/assistant/settings",
          { service: now.service, model: now.model, per_day: now.per_day, key: "" });
        close(true);
      }), "danger"))]);
    if (saved) await attempt(load);
  }

  const REASONS = {
    CompanyOnly: Shell.L("The assistant works in company organizations."),
    NotOffered: Shell.L("This server has no assistant."),
    NoKey: Shell.L("The assistant needs a key of an AI service, which an administrator of the organization enters."),
  };

  function draw() {
    const ready = overview.availability === "Ready";
    const id = opened();
    const content = chat ? conversation() : ready ? beginning()
      : [h("h1", {}, T("Assistant")), h("p", {}, T(REASONS[overview.availability]))];
    const typing = document.activeElement?.tagName === "TEXTAREA";
    main.replaceChildren(h("div", { className: "columns" }, h("nav", { className: "side", "aria-label": T("Chats") },
      ready && h("a", { href: "#", "aria-current": id ? null : "page" }, "+ " + T("New chat")),
      overview.chats.map((c) => h("a", { href: "#" + c.id, "aria-current": c.id === id ? "page" : null },
        c.title, h("small", {}, h("br"), date(c.changed, true)))),
      overview.manages && button(T("Settings…"), settings)),
    h("section", { className: "chat" }, ...content.flat().filter(Boolean))));
    if (typing || !chat) main.querySelector("textarea")?.focus();
    main.querySelector(".talk")?.lastElementChild?.scrollIntoView({ block: "nearest" });
  }

  /** Reads the list and the open chat again, and goes on while the assistant answers. */
  async function load() {
    clearTimeout(timer);
    const id = opened();
    const [list, one] = await Promise.all([json("GET", "/assistant"),
      id ? json("GET", at(id)).catch((e) => {
        if (e.status !== 404) throw e;
        return null;
      }) : null]);
    if (id !== opened()) return;
    overview = list;
    chat = one;
    if (id && !one) {
      location.hash = "";
      return;
    }
    draw();
    if (chat && chat.waits === "Assistant") timer = setTimeout(follow, EVERY);
  }

  /** The answer so far; drawn only when there is more of it. */
  async function follow() {
    const id = opened();
    if (!chat || chat.id !== id) return;
    try {
      const now = await json("GET", at(id));
      if (id !== opened()) return;
      if (now.waits !== "Assistant") return void await load();
      if (now.entries.length !== chat.entries.length) {
        chat = now;
        draw();
      }
    } catch (e) {
      Shell.lost(e);
    }
    timer = setTimeout(follow, EVERY);
  }

  Shell.page(main, async () => {
    await load();
    window.addEventListener("hashchange", () => attempt(load));
  });
})();
