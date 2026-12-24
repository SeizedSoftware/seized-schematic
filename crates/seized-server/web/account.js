// The account pages (T14.30): which one shows follows from how far the sign-in is and from
// the address after `#`.
"use strict";

const { T, L, h, json, attempt, toast, task, date } = Shell;
const main = document.getElementById("main");

let entrance = { providers: [], open: false, contact: "" };

/** What a mailed link asked for, kept while the person signs in: this tab only. */
const pending = { get: Shell.kept, set: Shell.keep };

function show(...parts) {
  main.replaceChildren(...parts.flat(Infinity).filter(Boolean));
  Shell.mount(document.getElementById("shell"));
}

/** Goes to page `to`, which is drawn anew even when it is the one that shows. */
function go(to) {
  if (location.hash === "#" + to) return draw();
  location.hash = to;
  return undefined;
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
 * with something that shows only once has no way to cancel it.
 */
function dialog(title, fill, only) {
  return new Promise((resolve) => {
    const d = h("dialog", { "aria-label": title });
    const close = (value) => {
      d.close();
      d.remove();
      resolve(value);
    };
    d.append(h("h2", {}, title), ...[fill(close)].flat(Infinity).filter(Boolean));
    if (!only) {
      const actions = d.querySelector(".actions") || d.appendChild(h("div", { className: "actions" }));
      actions.append(button(T("Cancel"), () => close(null)));
    }
    d.addEventListener("cancel", (e) => {
      e.preventDefault();
      if (!only) close(null);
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

function same(a, b) {
  if (a !== b) throw new Error(T("The two entries differ"));
}

function password(name, label, fresh) {
  return field(label, { name, type: "password", required: true, minLength: fresh ? 10 : 0,
    autocomplete: fresh ? "new-password" : "current-password" });
}

const code = (label) => field(label, { name: "code", required: true, autocomplete: "one-time-code",
  autocapitalize: "characters", spellcheck: false });

async function external(provider, purpose) {
  const { url } = await json("POST", "/identity/external",
    { provider, purpose, invitation: pending.get("invitation"),
      single: purpose === "SignIn" && pending.get("single") === "yes" });
  location.assign(url);
}

/** Has the person confirm who they are (CLD-010); true once they did. */
function prove() {
  const me = Shell.session().identity;
  return dialog(T("Confirm that it is you"), (close) => [
    me.native && form({}, T("Confirm"), async (v) => {
      await json("POST", "/identity/prove", { password: v.password, code: v.code || "" });
      close(true);
    }, password("password", T("Password")),
    me.two_factor && code(T("Code of your authenticator app, or a recovery code"))),
    me.external.length > 0 && h("div", { className: "stack" },
      me.external.map((e) => button(T("Confirm with {}", e.provider_name + " (" + e.label + ")"),
        () => attempt(() => external(e.provider, "Prove"))))),
  ]);
}

/** `json`, asking for the proof when the server wants one. */
async function proved(method, path, body) {
  try {
    return await json(method, path, body);
  } catch (e) {
    if (e.plain !== "Confirm your sign-in first") throw e;
    if (!(await prove())) throw new Error(T("Not confirmed"));
    return json(method, path, body);
  }
}

async function reload() {
  await Shell.load();
  await draw();
}

/** After a step of signing in: what the person came for, else the dashboard. */
async function arrived(session) {
  Shell.set(session);
  if (session.step === "Ready") {
    const next = Shell.next();
    if (next) return location.assign(next);
  }
  return go("home");
}

// ---- Signing in (CLD-002, CLD-003) ----

function narrow(...children) {
  return h("div", { className: "card narrow" }, ...children);
}

function providers(purpose, text) {
  return entrance.providers.map((p) =>
    button(T(text, p.name), () => attempt(() => external(p.key, purpose))));
}

function signInPage(problem) {
  const invited = pending.get("invitation"), connect = pending.get("connect");
  show(narrow(h("h1", {}, T("Sign in")),
    problem && h("p", { className: "error", role: "alert" }, problem),
    invited && h("p", {}, T("You are invited to an organization. Sign in or register to accept.")),
    connect && h("p", {}, T("Sign in to connect the program.")),
    form({}, T("Sign in"), async (v) => {
      const s = await json("POST", "/identity/sign-in", { email: v.email, password: v.password });
      await arrived(s.session);
    }, field(T("E-mail address"), { name: "email", type: "email", required: true, autocomplete: "username" }),
    password("password", T("Password"))),
    entrance.providers.length > 0 && [h("div", { className: "or" }, T("or")),
      h("div", { className: "stack" }, providers("SignIn", L("Sign in with {}")))],
    h("div", { className: "actions" }, h("a", { href: "#register" }, T("Register")),
      h("a", { href: "#reset" }, T("Forgot password")))));
}

function codePage() {
  show(narrow(h("h1", {}, T("Second factor")), form({}, T("Continue"), async (v) => {
    await arrived(await json("POST", "/identity/sign-in/code", { code: v.code }));
  }, code(T("Code of your authenticator app, or a recovery code"))),
  h("div", { className: "actions" }, button(T("Sign out"), signOut, "link"))));
}

const signOut = () => attempt(Shell.signOut);

/** Mails a code to `email`: the request it belongs to. */
async function sendCode(email) {
  return (await json("POST", "/identity/register", { email, language: document.documentElement.lang })).request;
}

/** Confirms an address with a mailed code; `then` gets the address and what came back. */
function confirmAddress(title, then) {
  const ask = () => show(narrow(h("h1", {}, title), form({}, T("Send the code"), async (v) => {
    enter(v.email, await sendCode(v.email));
  }, field(T("E-mail address"), { name: "email", type: "email", required: true, autocomplete: "username" })),
  h("div", { className: "actions" }, h("a", { href: "#sign-in" }, T("Back to signing in")))));
  const enter = (email, request) => show(narrow(h("h1", {}, title),
    h("p", {}, T("A code is on its way to {}.", email)),
    form({}, T("Continue"), async (v) => then(email, await json("POST", "/identity/confirm", { request, email, code: v.code })),
      code(T("Code"))),
    h("div", { className: "actions" }, button(T("Another address"), ask, "link"))));
  ask();
}

function registerPage() {
  confirmAddress(T("Register"), (email, { ticket, known }) => {
    if (known) return signInPage(T("This address has an account: sign in"));
    const more = h("div", {});
    const kinds = [];
    const invited = pending.get("invitation");
    kinds.push(["None", T("I am invited to an organization")]);
    kinds.push(["Company", T("A company organization, with its serial and customer number")]);
    if (entrance.open) kinds.push(["Free", T("A free organization of my own")]);
    const pick = (kind) => more.replaceChildren(...(kind === "Company"
      ? [field(T("Serial number"), { name: "serial", required: true }),
        field(T("Customer number"), { name: "customer", required: true })]
      : kind === "Free" ? [field(T("Name of the organization"), { name: "organization", required: true })] : []));
    show(h("div", { className: "card narrow wide" }, h("h1", {}, T("Register")), h("p", {}, email),
      form({}, T("Register"), async (v) => {
        same(v.password, v.again);
        const start = v.kind === "Company" ? { Company: { serial: v.serial, customer: v.customer } }
          : v.kind === "Free" ? { Free: { name: v.organization } } : "None";
        const profile = { first_name: v.first_name, last_name: v.last_name };
        const s = await json("POST", "/identity/create", { ticket, password: v.password, profile, start });
        await arrived(s.session);
      },
      h("fieldset", {}, h("legend", { className: "muted" }, T("Start with")),
        kinds.map(([k, text], i) => h("label", { className: "check" },
          h("input", { type: "radio", name: "kind", value: k, checked: i === 0, onchange: () => pick(k) }), text))),
      invited && h("p", { className: "muted" }, T("Your invitation is accepted after this step.")),
      more,
      h("div", { className: "fields" }, field(T("First name"), { name: "first_name", autocomplete: "given-name" }),
        field(T("Last name"), { name: "last_name", autocomplete: "family-name" })),
      h("div", { className: "fields" }, password("password", T("Password, at least 10 characters"), true),
        password("again", T("Password again"), true)))));
    return undefined;
  });
}

function resetPage() {
  confirmAddress(T("New password"), (email, { ticket }) => {
    show(narrow(h("h1", {}, T("New password")), h("p", {}, email), form({}, T("Save"), async (v) => {
      same(v.password, v.again);
      await json("POST", "/identity/reset", { ticket, password: v.password });
      toast(T("The password is changed"));
      go("sign-in");
    }, password("password", T("Password, at least 10 characters"), true),
    password("again", T("Password again"), true))));
  });
}

function choosePage(me) {
  const there = me.organizations.filter((o) => o.deleted === null);
  show(narrow(h("h1", {}, T("Select organization")),
    there.length ? h("div", { className: "stack" }, there.map((o) => button([o.name, " ", kindTag(o)],
      () => attempt(async () => arrived(await json("POST", "/identity/organization", { organization: o.organization }))))))
      : h("p", {}, T("You are in no organization yet.")),
    h("div", { className: "actions" }, h("a", { href: "#settings/organizations" }, T("Organizations and invitations")),
      button(T("Sign out"), signOut, "link"))));
}

function enrollPage(me) {
  const name = Shell.organization().name;
  show(narrow(h("h1", {}, T("Two factors")),
    h("p", {}, T("{} asks for two factors when you sign in with a password.", name)),
    me.native && h("div", { className: "actions" },
      button(T("Set up two factors"), () => attempt(async () => { if (await enroll()) await reload(); }), "main")),
    h("div", { className: "actions" }, button(T("Another organization"), () => choosePage(me), "link"),
      button(T("Sign out"), signOut, "link"))));
}

function directoryPage(me) {
  const name = Shell.organization().name;
  const entra = entrance.providers.filter((p) => p.kind === "Entra");
  show(narrow(h("h1", {}, T("Work or school account")),
    h("p", {}, T("{} takes the accounts of its directory only.", name)),
    h("div", { className: "stack" }, entra.map((p) =>
      button(T("Sign in with {}", p.name), () => attempt(() => external(p.key, "SignIn")), "main"))),
    !me.external.length && h("p", { className: "muted" },
      T("Link your work account in your settings first, so that it is known as yours.")),
    h("div", { className: "actions" }, h("a", { href: "#settings/sign-in" }, T("My settings")),
      button(T("Another organization"), () => choosePage(me), "link"),
      button(T("Sign out"), signOut, "link"))));
}

/**
 * Lets a program sign in as the person (CLD-003). They type the code themselves: a link could
 * carry the code of somebody else's program.
 */
function connectPage() {
  const cancel = () => {
    pending.set("connect", null);
    go("home");
  };
  const leave = () => h("div", { className: "actions" }, button(T("Cancel"), cancel, "link"));
  show(narrow(h("h1", {}, T("Connect a program")),
    form({}, T("Continue"), async (v) => {
      const path = "/identity/devices/" + encodeURIComponent(v.code.trim().toUpperCase());
      const { name } = await json("GET", path);
      show(narrow(h("h1", {}, T("Connect a program")),
        h("p", {}, T("{} will be signed in as you. Go on only if you just started this there.", name)),
        form({}, T("Connect"), async () => {
          await proved("POST", path);
          pending.set("connect", null);
          show(narrow(h("h1", {}, T("Connected")), h("p", {}, T("You can go back to the program."))));
        }), leave()));
    }, field(T("The code your program shows"), { name: "code", required: true, autocomplete: "off",
      autocapitalize: "characters", spellcheck: false })), leave()));
}

async function acceptInvitation(secret) {
  pending.set("invitation", null);
  await attempt(async () => {
    const before = Shell.session().identity.organizations.map((o) => o.organization);
    await json("POST", "/identity/invitations/accept", { Secret: secret });
    await Shell.load();
    const added = Shell.session().identity.organizations.find((o) => !before.includes(o.organization));
    if (added) {
      Shell.set(await json("POST", "/identity/organization", { organization: added.organization }));
      toast(T("You are in {} now", added.name));
    }
  });
}

// ---- Dashboard (CLD-007) ----

const ABOUT = {
  UserManagement: L("Members, roles, teams and the sign-in policy"),
  Downloads: L("The program, its tools and older releases"),
  DataManagement: L("Projects, parts and master data, in the desktop program"),
  Documentation: L("Machine documentation, in the desktop program"),
  Viewer: L("Published projects with markups, in the browser"),
  Library: L("The organization's own parts, in the desktop program"),
  Portal: L("Parts of the manufacturers, in the desktop program"),
  PartRequests: L("Ask for parts that are missing, in the desktop program"),
  Signing: L("Create access tokens for the signing service"),
  Typicals: L("Configure projects from typicals, in the desktop program"),
};

async function homePage() {
  const tiles = await json("GET", "/organization/tiles");
  const org = Shell.organization();
  show(h("h1", {}, org.name), h("div", { className: "tiles" }, tiles.map((t) => {
    const product = PRODUCTS.find((p) => p.key === t.product);
    return h(t.page ? "a" : "div", { className: "tile", href: t.page },
      h("strong", {}, T(product.label)), h("small", {}, T(ABOUT[t.product])));
  })), !tiles.length && h("p", {}, T("No product is assigned to you yet. Ask {}.", org.administrator_email)));
}

// ---- My settings (CLD-009 ... CLD-013, CLD-016) ----

function kindTag(o) {
  return h("span", { className: "tag" }, o.kind === "Company" ? T("Company") : T("Free"));
}

const SECTIONS = [["overview", L("Overview")], ["profile", L("Profile")], ["sign-in", L("Signing in")], ["privacy", L("Privacy")],
  ["interface", L("User interface")], ["products", L("Products")], ["organizations", L("Organizations")]];

function settingsPage(section) {
  const me = Shell.session().identity;
  const body = { overview, profile, "sign-in": signInSettings, privacy, interface: look, products, organizations }[section]
    || overview;
  const shown = SECTIONS.some(([k]) => k === section) ? section : "overview";
  return Promise.resolve(body(me)).then((parts) => show(h("h1", {}, T("My settings")),
    h("div", { className: "columns" }, h("nav", { className: "side" }, SECTIONS.map(([k, label]) =>
      h("a", { href: "#settings/" + k, "aria-current": k === shown ? "page" : null }, T(label)))),
    h("div", {}, parts))));
}

function card(title, ...children) {
  return h("section", { className: "card" }, h("h2", {}, title), ...children);
}

function portrait(me) {
  if (!me.picture) return h("span", { className: "portrait" }, Shell.initials(me.name));
  const img = h("img", { className: "portrait", alt: "" });
  Shell.picture().then((url) => { img.src = url; }).catch(() => {});
  return img;
}

function overview(me) {
  const file = h("input", { type: "file", accept: "image/png,image/jpeg", hidden: true,
    onchange: () => file.files[0] && attempt(() => crop(file.files[0])) });
  return [card(T("Profile picture"), h("div", { className: "row" }, portrait(me), h("div", {},
    h("strong", {}, me.name), h("br"), me.email, h("div", { className: "actions" }, file,
      button(T("Choose a picture…"), () => file.click()),
      me.picture && button(T("Remove"), () => attempt(() => savePicture(new Blob([]))))))),
  ), card(T("Quick access"), h("div", { className: "tiles" }, SECTIONS.slice(1).map(([k, label]) =>
    h("a", { className: "tile", href: "#settings/" + k }, h("strong", {}, T(label))))))];
}

async function savePicture(blob) {
  await Shell.ask("PUT", "/identity/picture", blob);
  await Shell.load();
  if (blob.size) await Shell.picture(true);
  await draw();
}

/** Has the person choose the section of picture `file` that shows. */
async function crop(file) {
  const picture = await createImageBitmap(file).catch(() => { throw new Error(T("This is no picture")); });
  const canvas = h("canvas", { id: "crop", width: 256, height: 256, tabIndex: 0 });
  const smallest = 256 / Math.min(picture.width, picture.height);
  let scale = smallest, x = picture.width / 2, y = picture.height / 2;
  const paint = () => {
    const half = 128 / scale;
    x = Math.min(Math.max(x, half), picture.width - half);
    y = Math.min(Math.max(y, half), picture.height - half);
    const c = canvas.getContext("2d");
    c.fillStyle = "#fff";
    c.fillRect(0, 0, 256, 256);
    c.drawImage(picture, x - half, y - half, 2 * half, 2 * half, 0, 0, 256, 256);
  };
  canvas.addEventListener("pointermove", (e) => {
    if (!e.buttons) return;
    x -= e.movementX / scale;
    y -= e.movementY / scale;
    paint();
  });
  canvas.addEventListener("pointerdown", (e) => canvas.setPointerCapture(e.pointerId));
  canvas.addEventListener("keydown", (e) => {
    const step = { ArrowLeft: [-8, 0], ArrowRight: [8, 0], ArrowUp: [0, -8], ArrowDown: [0, 8] }[e.key];
    if (!step) return;
    e.preventDefault();
    x += step[0] / scale;
    y += step[1] / scale;
    paint();
  });
  paint();
  const blob = await dialog(T("Choose the section"), (close) => [canvas,
    h("label", {}, T("Size"), h("input", { type: "range", min: 1, max: 4, step: 0.05, value: 1, oninput: (e) => {
        scale = smallest * Number(e.target.value);
        paint();
      } })),
    h("div", { className: "actions" },
      button(T("Apply"), () => canvas.toBlob(close, "image/jpeg", 0.9), "main"))]);
  if (blob) await savePicture(blob);
}

const PROFILE = [["first_name", L("First name")], ["last_name", L("Last name")], ["phone", L("Phone")], ["company", L("Company")],
  ["department", L("Department")], ["street", L("Street")], ["postal_code", L("Postal code")], ["city", L("City")],
  ["country", L("Country")]];

function profile(me) {
  const inputs = PROFILE.map(([k, label]) => field(T(label), { name: k, value: me.profile[k], maxLength: 200 }));
  return card(T("Profile"), h("p", { className: "muted" }, T("Requests for parts and feedback carry these data.")),
    form({}, T("Save"), async (v) => {
      await json("PUT", "/identity/profile", v);
      toast(T("Saved"));
      await reload();
    }, h("div", { className: "fields" }, inputs)));
}

/** Shows something once, such as a new secret. */
function once(title, text, secret) {
  return dialog(title, (close) => [h("p", {}, text), h("p", { className: "secret" }, secret),
    h("div", { className: "actions" }, button(T("Copy"), () => attempt(async () => {
      await navigator.clipboard.writeText(secret);
      toast(T("Copied"));
    })), button(T("I have stored it"), () => close(true), "main"))], true);
}

async function enroll() {
  const e = await proved("POST", "/identity/two-factor");
  const codes = await dialog(T("Two factors"), (close) => [
    h("p", {}, T("Scan this with an authenticator app on your phone, then enter the code it shows.")),
    h("img", { className: "qr", alt: T("QR code"), src: "data:image/svg+xml," + encodeURIComponent(e.svg) }),
    h("details", {}, h("summary", {}, T("Type it in instead")), h("p", { className: "secret" }, e.secret)),
    form({}, T("Switch on"), async (v) => close((await json("POST", "/identity/two-factor/confirm", { code: v.code })).codes),
      code(T("Code")))]);
  if (!codes) return false;
  await once(T("Recovery codes"),
    T("Store these codes apart from your phone. Each one works once in place of a code of the app, five in all. They are not shown again."),
    codes.join("\n"));
  return true;
}

async function changeAddress() {
  const sent = await dialog(T("New address"), (close) => form({}, T("Send the code"), async (v) => {
    same(v.email, v.again);
    const { request } = await proved("POST", "/identity/email", { email: v.email, language: document.documentElement.lang });
    close({ request, email: v.email });
  }, field(T("E-mail address"), { name: "email", type: "email", required: true }),
  field(T("The address again"), { name: "again", type: "email", required: true })));
  if (!sent) return;
  const { request, email } = sent;
  const done = await dialog(T("New address"), (close) => [
    h("p", {}, T("A code is on its way to {}.", email)),
    form({}, T("Save"), async (v) => {
      await proved("POST", "/identity/email/confirm", { request, email, code: v.code });
      close(true);
    }, code(T("Code")))]);
  if (done) await reload();
}

async function changePassword() {
  const done = await dialog(T("New password"), (close) => form({}, T("Save"), async (v) => {
    same(v.password, v.again);
    await proved("PUT", "/identity/password", { password: v.password });
    close(true);
  }, password("password", T("Password, at least 10 characters"), true), password("again", T("Password again"), true)));
  if (done) toast(T("The password is changed"));
}

async function createNative() {
  const sent = await dialog(T("Account with a password"), (close) => form({}, T("Send the code"), async (v) => {
    close({ request: await sendCode(v.email), email: v.email });
  }, field(T("E-mail address"), { name: "email", type: "email", required: true })));
  if (!sent) return;
  const { request, email } = sent;
  let ticket = null;
  const done = await dialog(T("Account with a password"), (close) => [
    h("p", {}, T("A code is on its way to {}.", email)),
    form({}, T("Save"), async (v) => {
      same(v.password, v.again);
      ticket = ticket || (await json("POST", "/identity/confirm", { request, email, code: v.code })).ticket;
      await proved("POST", "/identity/native", { ticket, password: v.password });
      close(true);
    }, code(T("Code")), password("password", T("Password, at least 10 characters"), true),
    password("again", T("Password again"), true))]);
  if (done) await reload();
}

async function newToken(me) {
  const usable = me.organizations.filter((o) => o.deleted === null);
  const made = await dialog(T("New access token"), (close) => {
    const product = h("select", { name: "product" });
    const offer = (id) => {
      const o = usable.find((x) => x.organization === id);
      const roles = { ...o.roles };
      if (o.manages) roles.UserManagement = "Manage";
      product.replaceChildren(...PRODUCTS.filter((p) => roles[p.key]).map((p) => choice(p.key, T(p.label))));
    };
    const here = Shell.organization() || usable[0];
    offer(here.organization);
    return form({}, T("Create"), async (v) => close(await proved("POST", "/identity/tokens",
      { name: v.name, organization: v.organization, product: v.product, days: Number(v.days) })),
    field(T("Name"), { name: "name", required: true, maxLength: 100 }),
    field(T("Organization"), { name: "organization", onchange: (e) => offer(e.target.value) },
      ...usable.map((o) => choice(o.organization, o.name, o === here))),
    h("label", {}, T("Product"), product),
    field(T("Valid for (days)"), { name: "days", type: "number", min: 1, max: 730, value: 90, required: true }));
  });
  if (!made) return;
  await once(T("New access token"), T("Copy the token now. It is not shown again."), made.secret);
  await draw();
}

async function signInSettings(me) {
  const tokens = await json("GET", "/identity/tokens");
  const own = Shell.session();
  return [
    card(T("Account with a password"), me.native ? [h("p", {}, me.email),
      h("div", { className: "actions" }, button(T("Change address…"), () => attempt(changeAddress)),
        button(T("Change password…"), () => attempt(changePassword)),
        button(T("Delete account…"), () => attempt(async () => {
          if (await sure(T("Delete account"), T("You sign in with your linked account only from now on."), T("Delete"))) {
            await proved("DELETE", "/identity/native");
            await reload();
          }
        }), "danger"))]
      : [h("p", {}, T("You sign in with linked accounts only.")),
        h("div", { className: "actions" }, button(T("Create…"), () => attempt(createNative)))]),
    me.native && card(T("Two factors"), h("p", {}, me.two_factor
      ? T("Signing in needs your password and a code of your authenticator app.")
      : T("Signing in needs your password only.")),
    h("div", { className: "actions" }, me.two_factor
      ? button(T("Switch off…"), () => attempt(async () => {
        const done = await dialog(T("Switch off two factors"), (close) => form({}, T("Switch off"), async (v) => {
          await json("POST", "/identity/two-factor/disable", { password: v.password, code: v.code });
          close(true);
        }, password("password", T("Password")), code(T("Code of your authenticator app, or a recovery code"))));
        if (done) await reload();
      }))
      : button(T("Set up two factors"), () => attempt(async () => { if (await enroll()) await reload(); }), "main"))),
    card(T("Linked accounts"), me.external.length
      ? h("table", {}, me.external.map((e) => h("tr", {}, h("td", {}, e.provider_name), h("td", {}, e.label),
        h("td", {}, button(T("Unlink"), () => attempt(async () => {
          if (await sure(T("Unlink"), T("You no longer sign in with {}.", e.label), T("Unlink"))) {
            await proved("DELETE", "/identity/external/" + e.id);
            await reload();
          }
        }))))))
      : h("p", {}, T("None")),
    entrance.providers.length > 0 && h("div", { className: "actions" }, entrance.providers.map((p) =>
      button(T("Link {}", p.name), () => attempt(async () => {
        if (own.proved || await prove()) await external(p.key, "Link");
      }))))),
    card(T("Access tokens"), h("p", { className: "muted" },
      T("For scripts and other programs: each opens one product of one organization.")),
    tokens.length > 0 && h("div", { className: "scroll" }, h("table", {}, h("tr", {},
      [T("Name"), T("Organization"), T("Product"), T("Ends"), ""].map((x) => h("th", {}, x))),
    tokens.map((t) => h("tr", {}, h("td", {}, t.name),
      h("td", {}, (me.organizations.find((o) => o.organization === t.organization) || { name: "" }).name),
      h("td", {}, T((PRODUCTS.find((p) => p.key === t.product) || { label: "" }).label)),
      h("td", {}, t.expires ? date(t.expires) : ""),
      h("td", {}, button(T("Delete"), () => attempt(async () => {
        if (await sure(T("Delete access token"), T("What uses {} stops working at once.", t.name), T("Delete"))) {
          await json("DELETE", "/identity/tokens/" + t.id);
          await draw();
        }
      }))))))),
    me.organizations.some((o) => o.deleted === null)
      && h("div", { className: "actions" }, button(T("New access token…"), () => attempt(() => newToken(me))))),
    card(T("Delete identity"), h("p", {},
      T("Deletes you with every way to sign in, for good. What you made in organizations stays there without your name.")),
    h("div", { className: "actions" }, button(T("Delete identity…"), () => attempt(async () => {
      if (await sure(T("Delete identity"), T("This cannot be undone."), T("Delete"))) {
        await proved("DELETE", "/identity");
        Shell.set(null);
        go("sign-in");
      }
    }), "danger"))),
  ];
}

/** Saves changed settings; the others stay. */
async function saveSettings(changed) {
  await json("PUT", "/identity/settings", { ...Shell.session().identity.settings, ...changed });
  await reload();
  toast(T("Saved"));
}

function privacy(me) {
  const s = me.settings;
  return [card(T("Notifications"), form({}, T("Save"), (v) => saveSettings({ news: v.news === "on" }),
    check(T("Mails about news of the program"), { name: "news", checked: s.news }))),
  card(T("Improvement program"), form({}, T("Save"), (v) => saveSettings({ improvement: v.improvement === "on" }),
    check(T("Take part in the improvement program"), { name: "improvement", checked: s.improvement },
      T("The desktop program sends anonymous figures about how it is used to this server when it closes: never names, texts, files or project data. What you choose in the program itself counts first."))))];
}

const REGIONS = ["de-AT", "de-CH", "de-DE", "en-GB", "en-IE", "en-US", "es-ES", "fr-FR", "it-IT", "nl-BE", "nl-NL",
  "pl-PL", "pt-PT", "sv-SE"];

function look(me) {
  const s = me.settings;
  const names = new Intl.DisplayNames([document.documentElement.lang], { type: "language", languageDisplay: "standard" });
  return card(T("User interface"), h("p", { className: "muted" },
    T("This changes the pages in the browser, not the desktop program.")),
  form({}, T("Save"), (v) => saveSettings(v),
    field(T("Language"), { name: "language" }, choice("", T("As the browser"), !s.language),
      choice("en", "English", s.language === "en"), choice("de", "Deutsch", s.language === "de")),
    field(T("Appearance"), { name: "theme" }, ["System", "Light", "Dark"].map((t) =>
      choice(t, T({ System: L("As the system"), Light: L("Light"), Dark: L("Dark") }[t]), s.theme === t))),
    field(T("Dates and numbers"), { name: "region" }, choice("", T("As the browser"), !s.region),
      REGIONS.map((r) => choice(r, names.of(r), s.region === r)))));
}

function products(me) {
  const s = me.settings;
  return [card(T("Web project viewer"), form({}, T("Save"),
    (v) => saveSettings({ viewer_uniform_lines: v.lines === "on", viewer_colors: v.colors }),
    check(T("Lines of one width"), { name: "lines", checked: s.viewer_uniform_lines }),
    field(T("Colours"), { name: "colors" }, choice("", T("Colour"), !s.viewer_colors),
      choice("grey", T("Grayscale"), s.viewer_colors === "grey"),
      choice("bw", T("Black and white"), s.viewer_colors === "bw")))),
  card(T("Downloads"), form({}, T("Save"), (v) => saveSettings({ downloads_system: v.system }),
    field(T("Show first"), { name: "system" }, choice("", T("All systems alike"), !s.downloads_system),
      [["windows", "Windows"], ["macos", "macOS"], ["linux", "Linux"]].map(([k, n]) =>
        choice(k, n, s.downloads_system === k)))))];
}

/** Asks for a name; null when cancelled. */
function named(title, submit, run, value) {
  return dialog(title, (close) => form({}, submit, async (v) => {
    await run(v.name);
    close(v.name);
  }, field(T("Name"), { name: "name", required: true, maxLength: 100, value: value || "" })));
}

function organizations(me) {
  const there = me.organizations.filter((o) => o.deleted === null);
  const deleted = me.organizations.filter((o) => o.deleted !== null);
  const actions = (o) => [
    o.main_administrator && o.kind === "Free" && button(T("Rename…"), () => attempt(async () => {
      if (await named(T("Rename {}", o.name), T("Save"),
        (name) => json("POST", `/organizations/${o.organization}/rename`, { name }), o.name)) await reload();
    })),
    o.main_administrator && o.kind === "Free" && button(T("Delete…"), () => attempt(async () => {
      if (await sure(T("Delete {}", o.name),
        T("Every member is signed out. You can restore the organization for 30 days."), T("Delete"))) {
        await proved("DELETE", "/organizations/" + o.organization);
        await reload();
      }
    }), "danger"),
    !o.main_administrator && button(T("Leave…"), () => attempt(async () => {
      if (await sure(T("Leave {}", o.name), T("You lose your access to {} and are signed out there.", o.name), T("Leave"))) {
        await json("POST", `/organizations/${o.organization}/leave`);
        await reload();
      }
    }), "danger"),
    !o.main_administrator && o.administrator_email
      && h("a", { href: "mailto:" + o.administrator_email }, T("Contact main administrator")),
    o.main_administrator && o.kind === "Company" && entrance.contact
      && h("a", { href: "mailto:" + entrance.contact }, T("Contact the operator to rename or delete it")),
  ];
  return [
    me.invitations.length > 0 && card(T("Invitations"), h("table", {}, me.invitations.map((i) => h("tr", {},
      h("td", {}, i.organization_name), h("td", {}, button(T("Accept"), () => attempt(async () => {
        await json("POST", "/identity/invitations/accept", { Id: i.id });
        await reload();
      }), "main")))))),
    card(T("My organizations"), there.length === 0 && h("p", {}, T("You are in no organization yet.")),
      there.map((o) => h("div", { className: "card" }, h("strong", {}, o.name), kindTag(o),
        o.main_administrator && h("span", { className: "tag" }, T("Main administrator")),
        h("div", {}, h("small", {}, T("Storage used: {}", Shell.size(o.storage)))),
        h("div", { className: "actions" }, actions(o)))),
      h("div", { className: "actions" },
        entrance.open && button(T("Create organization…"), () => attempt(async () => {
          if (await named(T("Create organization"), T("Create"), (name) => json("POST", "/organizations", { name }))) {
            await reload();
          }
        })),
        button(T("Join with serial number…"), () => attempt(async () => {
          const done = await dialog(T("Join a company organization"), (close) => form({}, T("Join"), async (v) => {
            await json("POST", "/organizations/join", v);
            close(true);
          }, field(T("Serial number"), { name: "serial", required: true }),
          field(T("Customer number"), { name: "customer", required: true })));
          if (done) await reload();
        })))),
    deleted.length > 0 && card(T("Deleted organizations"), h("table", {}, deleted.map((o) => h("tr", {},
      h("td", {}, o.name), h("td", {}, T("Can be restored until {}", date(o.deleted + 30 * 86400))),
      h("td", {}, button(T("Restore"), () => attempt(async () => {
        await json("POST", `/organizations/${o.organization}/restore`);
        await reload();
      }))))))),
  ];
}

// ---- User management (CLD-017 ... CLD-025) ----

const STATES = { Joined: L("Joined"), Open: L("Invitation open"), NotSent: L("Invitation not sent"), Expired: L("Invitation expired") };

/** The user list as the person left it: filter, order, selection. */
const view = { find: "", states: new Set(Object.keys(STATES)), sort: "name", many: false, chosen: new Set(),
  member: null, tab: "general", team: null, template: null };

function usersPage(section) {
  const parts = [["", L("Users")], ["teams", L("Teams")], ["templates", L("Role templates")],
    ["settings", L("Organization settings")]];
  const company = Shell.organization().kind === "Company";
  const body = { teams: teamsView, templates: templatesView, settings: policyView, directory: usersView }[section] || usersView;
  return body().then((content) => {
    show(h("h1", {}, T("User management")), h("nav", { className: "tabs" }, parts
      .filter(([k]) => company || k !== "teams")
      .map(([k, label]) => h("button", { type: "button", role: "tab",
        "aria-selected": String(k === (section === "directory" ? "" : section)),
        onclick: () => go("users" + (k && "/" + k)) }, T(label)))), content);
  });
}

async function invite() {
  const text = h("textarea", { name: "addresses", required: true,
    placeholder: "ada@example.com; ben@example.com" });
  const done = await dialog(T("Invite by e-mail"), (close) => form({}, T("Invite"), async (v) => {
    close(await task(T("Inviting"), json("POST", "/members/invite", { addresses: v.addresses })));
  }, h("label", {}, T("Addresses, separated by semicolon, comma, tab or a new line"), text), checked(text)));
  if (!done) return;
  if (done.members.length) toast(T("Members already: {}", done.members.join(", ")));
  await draw();
}

/** Lists what is no address among those typed into `text`, while it is typed (CLD-020). */
function checked(text) {
  const out = h("p", { className: "error", role: "status" });
  text.addEventListener("input", () => {
    const wrong = text.value.split(/[;,\t\n\r]/).map((a) => a.trim())
      .filter((a) => a && !/^[^\s@<>]+@[^\s@<>]+\.[^\s@<>.]+$/.test(a));
    out.textContent = wrong.length ? T("No e-mail address: {}", wrong.join(", ")) : "";
  });
  return out;
}

function roleTable(roles, many) {
  const company = Shell.organization().kind === "Company";
  const offered = PRODUCTS.filter((p) => company || !p.company);
  return h("table", {}, h("tr", {}, h("th", {}, T("Product")), h("th", {}, T("Role"))), offered.map((p) => h("tr", {},
    h("td", {}, T(p.label)), h("td", {}, h("select", { name: p.key, "aria-label": T(p.label) },
      many && choice("keep", T("(no change)"), true),
      choice("", T("Unassigned"), !many && !roles[p.key]),
      p.roles.map((r) => choice(r, T(r), !many && roles[p.key] === r)))))));
}

async function assign(members, values) {
  const roles = Object.fromEntries(Object.entries(values).filter(([, r]) => r !== "keep").map(([p, r]) => [p, r || null]));
  await json("POST", "/members/roles", { members, roles });
  toast(T("Saved"));
  await reload();
}

async function usersView() {
  const company = Shell.organization().kind === "Company";
  const [members, teams] = await Promise.all([json("GET", "/members"), json("GET", "/organization/teams")]);
  for (const id of view.chosen) if (!members.some((m) => m.id === id)) view.chosen.delete(id);
  const list = h("ul", { className: "list" }), detail = h("div", {});
  const visible = () => members.filter((m) => view.states.has(m.state)
    && (m.name + " " + m.email).toLowerCase().includes(view.find.toLowerCase()))
    .sort((a, b) => (view.sort === "since" ? (b.since || 0) - (a.since || 0)
      : a[view.sort].localeCompare(b[view.sort])) || a.email.localeCompare(b.email));
  const fill = () => {
    const rows = visible();
    list.replaceChildren(...rows.map((m) => h("li", {},
      view.many && h("input", { type: "checkbox", checked: view.chosen.has(m.id), "aria-label": m.name,
        onchange: (e) => {
          if (e.target.checked) view.chosen.add(m.id);
          else view.chosen.delete(m.id);
          paint();
        } }),
      h("button", { type: "button", "aria-current": !view.many && view.member === m.id ? "true" : null, onclick: () => {
        view.member = m.id;
        view.many = false;
        fill();
        paint();
      } }, m.name, m.main_administrator && h("span", { className: "tag" }, T("Main administrator")),
      m.source === "Directory" && h("span", { className: "tag" }, T("Directory")),
      m.state !== "Joined" && h("span", { className: "tag" + (m.state === "Open" ? "" : " bad") }, T(STATES[m.state])),
      h("small", {}, m.email)))));
    if (!rows.length) list.append(h("li", { className: "none" }, T("Nobody fits the filter")));
  };
  const paint = () => {
    if (view.many) {
      const ids = [...view.chosen];
      detail.replaceChildren(card(T("{} selected", ids.length), ids.length > 0
        && form({}, T("Save"), (v) => assign(ids, v), roleTable({}, true))));
      return;
    }
    const m = members.find((x) => x.id === view.member);
    detail.replaceChildren(m ? memberCard(m, teams, company) : h("p", { className: "muted" }, T("Choose a user.")));
  };
  fill();
  paint();
  const filter = h("details", {}, h("summary", {}, T("Invitation state")), Object.entries(STATES).map(([k, label]) =>
    check(T(label), { checked: view.states.has(k), onchange: (e) => {
      if (e.target.checked) view.states.add(k);
      else view.states.delete(k);
      fill();
    } })));
  return [h("div", { className: "tools" }, button(T("Invite…"), () => attempt(invite), "main"),
    entrance.providers.some((p) => p.kind === "Entra") && button(T("Add from directory…"), () => attempt(fromDirectory)),
    members.some((m) => m.source === "Directory") && button(T("Refresh from directory"), () => attempt(refresh)),
    button(view.many ? T("Select one") : T("Select several"), () => {
      view.many = !view.many;
      view.chosen.clear();
      draw();
    }),
    view.many && button(T("Select all"), () => {
      for (const m of visible()) view.chosen.add(m.id);
      fill();
      paint();
    })),
  h("div", { className: "split" }, h("div", {},
    field(T("Search"), { type: "search", value: view.find, oninput: (e) => {
      view.find = e.target.value;
      fill();
    } }),
    field(T("Sort by"), { onchange: (e) => {
      view.sort = e.target.value;
      fill();
    } }, choice("name", T("Name"), view.sort === "name"), choice("email", T("E-mail address"), view.sort === "email"),
    choice("state", T("Invitation state"), view.sort === "state"), choice("since", T("Joined last"), view.sort === "since")),
    filter, list), detail)];
}

function memberCard(m, teams, company) {
  const tabs = [["general", L("General")], ["roles", L("Roles")], ...(company ? [["teams", L("Teams")]] : [])];
  if (!tabs.some(([k]) => k === view.tab)) view.tab = "general";
  const here = m.source === "Here";
  const org = Shell.organization();
  const body = {
    general: () => [h("p", {}, m.email), h("p", {}, T(STATES[m.state]), m.since ? " · " + date(m.since) : ""),
      !here && h("p", { className: "muted" }, T("This member comes from the directory and is changed there.")),
      h("div", { className: "actions" },
        m.state !== "Joined" && button(T("Invite again"), () => attempt(async () => {
          await json("POST", `/members/${m.id}/invite`);
          await draw();
        })),
        org.main_administrator && !m.main_administrator && m.state === "Joined"
          && button(T("Hand over role…"), () => attempt(async () => {
            if (await sure(T("Hand over main administrator"),
              T("{} becomes the main administrator of {}, and you no longer are.", m.name, org.name), T("Hand over"))) {
              await proved("POST", `/members/${m.id}/hand-over`);
              await reload();
            }
          })),
        here && !m.main_administrator && button(T("Delete…"), () => attempt(async () => {
          if (await sure(T("Delete {}", m.name), T("{} loses every access to the organization.", m.name), T("Delete"))) {
            await json("DELETE", "/members/" + m.id);
            view.member = null;
            await draw();
          }
        }), "danger"))],
    roles: () => form({}, T("Save"), (v) => assign([m.id], v), roleTable(m.roles, false)),
    teams: () => form({}, T("Save"), async (v, f) => {
      const ids = [...f.querySelectorAll("input:checked")].map((i) => i.value);
      await json("PUT", `/members/${m.id}/teams`, { ids });
      toast(T("Saved"));
      await draw();
    }, teams.length ? teams.map((t) => check(t.name, { value: t.id, checked: m.teams.includes(t.id),
      disabled: t.source === "Directory" }, t.source === "Directory" ? T("Directory") : null))
      : h("p", {}, T("There are no teams."))),
  }[view.tab];
  return h("section", { className: "card" }, h("h2", {}, m.name),
    h("div", { className: "tabs", role: "tablist" }, tabs.map(([k, label]) => h("button", { type: "button", role: "tab",
      "aria-selected": String(k === view.tab), onclick: () => {
        view.tab = k;
        draw();
      } }, T(label)))), body());
}

async function refresh() {
  try {
    await json("POST", "/organization/directory/refresh");
  } catch (e) {
    if (e.plain !== "Reading the directory is not permitted") throw e;
    const { provider } = entrance.providers.filter((p) => p.kind === "Entra").map((p) => ({ provider: p.key }))[0];
    return external(provider, "Groups");
  }
  toast(T("The members are as in the directory"));
  return draw();
}

/** Adds users or invites groups of the directory, with the way to the permission (CLD-021). */
async function fromDirectory() {
  const chosen = new Map();
  let groups = false;
  const done = await dialog(T("Add from directory"), (close) => {
    const found = h("div", { className: "stack" });
    const picked = h("p", { className: "muted" });
    const team = h("div", { hidden: true }, check(T("Make each group a team as well"), { id: "as-team" }));
    const say = () => { picked.textContent = [...chosen.values()].map((e) => e.name).join(", "); };
    const search = field(T("Start of the name"), { type: "search", oninput: () => later(look) });
    let timer = 0;
    const later = (f) => {
      clearTimeout(timer);
      timer = setTimeout(() => attempt(f), 300);
    };
    const look = async () => {
      const q = search.querySelector("input").value.trim();
      if (!q) return found.replaceChildren();
      const answer = await json("GET", `/organization/directory/${groups ? "groups" : "users"}?q=` + encodeURIComponent(q));
      if (answer.Permission) {
        const { provider, purpose } = answer.Permission;
        return found.replaceChildren(h("p", {}, groups ? T("Reading groups is not permitted yet.")
          : T("Reading users is not permitted yet.")),
        button(T("Grant the permission…"), () => attempt(() => external(provider, purpose)), "main"),
        !groups && button(T("Grant it for groups, too…"), () => attempt(() => external(provider, "Groups"))),
        h("details", {}, h("summary", {}, T("I administer the directory: grant it for everyone")),
          form({}, T("Continue"), async (v) => {
            const { url } = await json("GET", "/organization/directory/consent?tenant=" + encodeURIComponent(v.tenant));
            location.assign(url);
          }, field(T("Id of the tenant"), { name: "tenant", required: true }))));
      }
      return found.replaceChildren(...answer.Found.map((e) => check(e.name, { checked: chosen.has(e.id), onchange: (x) => {
        if (x.target.checked) chosen.set(e.id, e);
        else chosen.delete(e.id);
        say();
      } }, e.email)), !answer.Found.length ? h("p", {}, T("Nothing found")) : "");
    };
    const kind = (label, value) => h("label", { className: "check" }, h("input", { type: "radio", name: "kind",
      checked: value === groups, onchange: () => {
        groups = value;
        chosen.clear();
        team.hidden = !groups;
        say();
        attempt(look);
      } }), label);
    return form({}, T("Add"), async (_, f) => {
      if (!chosen.size) throw new Error(T("Choose somebody first"));
      if (groups) {
        await json("POST", "/organization/directory/groups",
          { groups: [...chosen.values()], team: f.querySelector("#as-team").checked });
      } else {
        await json("POST", "/organization/directory/users", { users: [...chosen.keys()] });
      }
      close(true);
    }, kind(T("Users"), false), kind(T("Groups"), true), search, found, picked, team);
  });
  if (done) await draw();
}

function templatePicker(templates, chosen) {
  return field(T("Role template"), { name: "template" }, choice("", T("None"), !chosen),
    ...templates.map((t) => choice(t.id, t.name, t.id === chosen)));
}

function teamFields(t, templates) {
  const from = t.source === "Directory";
  return [field(T("Name"), { name: "name", required: true, maxLength: 100, value: t.name, readOnly: from }),
    field(T("Short name"), { name: "short", maxLength: 20, value: t.short, readOnly: from, placeholder: T("From the name") }),
    field(T("Description"), { name: "description", maxLength: 1000, value: t.description, readOnly: from }),
    templatePicker(templates, t.template)];
}

const teamOf = (v) => ({ name: v.name, short: v.short, description: v.description, template: v.template || null });

async function teamsView() {
  const [teams, templates, members] = await Promise.all([json("GET", "/organization/teams"),
    json("GET", "/organization/role-templates"), json("GET", "/members")]);
  const t = teams.find((x) => x.id === view.team);
  const order = (view.teamSort || "name");
  const sorted = [...teams].sort((a, b) => (order === "size" ? b.members.length - a.members.length : 0)
    || a.name.localeCompare(b.name));
  const find = h("input", { type: "search", placeholder: T("Search by name or address"), "aria-label": T("Search") });
  return [h("div", { className: "tools" }, button(T("New team…"), () => attempt(async () => {
    const made = await dialog(T("New team"), (close) => form({}, T("Create"),
      async (v) => close(await json("POST", "/organization/teams", teamOf(v))),
      teamFields({ name: "", short: "", description: "", template: null }, templates)));
    if (made) {
      view.team = made.id;
      await draw();
    }
  }), "main"), field(T("Sort by"), { onchange: (e) => {
    view.teamSort = e.target.value;
    draw();
  } }, choice("name", T("Name"), order === "name"), choice("size", T("Members"), order === "size"))),
  h("div", { className: "split" }, h("ul", { className: "list" }, sorted.length ? sorted.map((x) => h("li", {},
    h("button", { type: "button", "aria-current": x === t ? "true" : null, onclick: () => {
      view.team = x.id;
      draw();
    } }, x.name, x.source === "Directory" && h("span", { className: "tag" }, T("Directory")),
    h("small", {}, T("{} members", x.members.length))))) : h("li", { className: "none" }, T("There are no teams."))),
  t && h("div", {}, card(T("Team"), form({}, T("Save"), async (v) => {
    await json("PUT", "/organization/teams/" + t.id, teamOf(v));
    toast(T("Saved"));
    await draw();
  }, teamFields(t, templates)), t.source === "Here" && h("div", { className: "actions" },
    button(T("Delete…"), () => attempt(async () => {
      if (await sure(T("Delete {}", t.name), T("The members lose the roles that came through the team."), T("Delete"))) {
        await json("DELETE", "/organization/teams/" + t.id);
        view.team = null;
        await draw();
      }
    }), "danger"))),
  card(T("Members"), t.source === "Directory" ? [h("p", { className: "muted" },
    T("The members of this team follow the directory.")), h("ul", {}, t.members.map((id) =>
    h("li", {}, (members.find((m) => m.id === id) || { name: "" }).name)))]
    : form({}, T("Save"), async (_, f) => {
      const ids = [...f.querySelectorAll("input[type=checkbox]:checked")].map((i) => i.value);
      await json("PUT", `/organization/teams/${t.id}/members`, { ids });
      toast(T("Saved"));
      await draw();
    }, find, h("br"), h("div", {}, members.map((m) => {
      const row = check(m.name, { value: m.id, checked: t.members.includes(m.id) }, m.email);
      find.addEventListener("input", () => {
        row.hidden = !(m.name + " " + m.email).toLowerCase().includes(find.value.toLowerCase());
      });
      return row;
    })))))) ];
}

async function templatesView() {
  const templates = await json("GET", "/organization/role-templates");
  const t = templates.find((x) => x.id === view.template);
  const edit = (x) => [field(T("Name"), { name: "name", required: true, maxLength: 100, value: x.name }),
    check(T("Default for new users"), { name: "default", checked: x.default },
      T("Members you have already keep their roles."))];
  const of = (v, roles) => ({ name: v.name, default: v.default === "on", roles });
  return [h("div", { className: "tools" }, button(T("New role template…"), () => attempt(async () => {
    const made = await dialog(T("New role template"), (close) => form({}, T("Create"),
      async (v) => close(await json("POST", "/organization/role-templates", of(v, {}))),
      edit({ name: "", default: false })));
    if (made) {
      view.template = made.id;
      await draw();
    }
  }), "main")),
  h("div", { className: "split" }, h("ul", { className: "list" }, templates.length ? templates.map((x) => h("li", {},
    h("button", { type: "button", "aria-current": x === t ? "true" : null, onclick: () => {
      view.template = x.id;
      draw();
    } }, x.name, x.default && h("span", { className: "tag" }, T("Default")))))
    : h("li", { className: "none" }, T("There are no role templates."))),
  t && card(t.name, form({}, T("Save"), async (v) => {
    const roles = Object.fromEntries(PRODUCTS.filter((p) => v[p.key]).map((p) => [p.key, v[p.key]]));
    await json("PUT", "/organization/role-templates/" + t.id, of(v, roles));
    toast(T("Saved"));
    await draw();
  }, edit(t), roleTable(t.roles, false)), h("div", { className: "actions" },
    button(T("Delete…"), () => attempt(async () => {
      if (await sure(T("Delete {}", t.name), T("The roles that came with the template are taken back."), T("Delete"))) {
        await json("DELETE", "/organization/role-templates/" + t.id);
        view.template = null;
        await draw();
      }
    }), "danger"))))];
}

async function policyView() {
  const p = await json("GET", "/organization/policy");
  const company = Shell.organization().kind === "Company";
  return card(T("Signing in and joining"), form({}, T("Apply"), async (v) => {
    await json("PUT", "/organization/policy",
      { directory: v.directory === "on", two_factor: v.two_factor === "on", auto_join: v.auto_join === "on" });
    toast(T("Saved"));
    await draw();
  }, check(T("Accounts of the directory only"), { name: "directory", checked: p.directory },
    T("Members sign in with their work or school account. You can choose this while you are signed in with one yourself.")),
  check(T("Two factors with a password"), { name: "two_factor", checked: p.two_factor },
    T("Members who sign in with a password set up two factors before they go on.")),
  company && check(T("Joining with serial and customer number"), { name: "auto_join", checked: p.auto_join },
    T("Whoever registers with both numbers is a member at once, and the main administrator gets a mail."))));
}

// ---- Which page shows ----

let turn = 0;

async function draw() {
  const mine = ++turn;
  const hash = location.hash.slice(1);
  const at = hash.indexOf("=");
  if (at > 0) {
    // Mailed links and the way back from a provider: taken out of the address at once.
    const [key, value] = [hash.slice(0, at), decodeURIComponent(hash.slice(at + 1))];
    history.replaceState(null, "", location.pathname);
    if (key === "invitation") pending.set(key, value);
    if (key === "error") {
      if (!Shell.session()) return signInPage(Shell.said(value));
      toast(Shell.said(value), "error");
    }
  }
  const [page, section = ""] = location.hash.slice(1).split("/");
  const s = Shell.session();
  try {
    if (!s) {
      if (page === "connect") {
        pending.set("connect", "yes");
        // The program's network settings say whether to ask which account.
        pending.set("single", section === "single" ? "yes" : "no");
      }
      const pages = { register: registerPage, reset: resetPage };
      return (pages[page] || signInPage)();
    }
    if (s.step === "Code") return codePage();
    const invitation = pending.get("invitation"), connect = pending.get("connect");
    if (invitation) {
      await acceptInvitation(invitation);
      if (mine === turn) await draw();
      return undefined;
    }
    if (page === "connect") {
      history.replaceState(null, "", location.pathname);
      pending.set("connect", "yes");
      return connectPage();
    }
    if (connect) return connectPage();
    if (page === "settings") return await settingsPage(section || "overview");
    if (page === "sign-in") return await settingsPage("sign-in");
    if (page === "consent") {
      history.replaceState(null, "", "#users");
      toast(T("If you agreed, search the directory again now."));
      return await draw();
    }
    if (s.step === "Choose") return choosePage(s.identity);
    if (s.step === "Enroll") return enrollPage(s.identity);
    if (s.step === "Directory") return directoryPage(s.identity);
    if (page === "users" && Shell.organization().manages) {
      await usersPage(section);
      if (section === "directory" && mine === turn) {
        history.replaceState(null, "", "#users");
        await fromDirectory();
      }
      return undefined;
    }
    return await homePage();
  } catch (e) {
    if (e.status === 401) {
      Shell.set(null);
      return signInPage(T("Your sign-in has ended"));
    }
    return show(h("p", { className: "error", role: "alert" }, e.message),
      button(T("Try again"), () => attempt(reload)));
  }
}

window.addEventListener("hashchange", () => {
  draw();
  main.focus();
});

(async () => {
  try {
    [entrance] = await Promise.all([json("GET", "/identity/entrance"), Shell.load()]);
    await draw();
  } catch (e) {
    show(h("p", { className: "error", role: "alert" }, e.message));
  }
})();
