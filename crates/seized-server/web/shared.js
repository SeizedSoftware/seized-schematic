// What a link opens for somebody outside the organization (T14.31; spec CLD-029, CLD-037).
"use strict";

(() => {
  const { T, h, json, attempt, button } = Shell;
  const main = document.getElementById("main");

  async function draw() {
    // Behind the "#", so that no server and no log ever gets the secret with an address.
    const secret = location.hash.slice(1);
    if (!secret) throw new Error(T("This link is not complete. Copy all of it from the mail."));
    Shell.use(secret);
    const link = await json("GET", "/link");
    const actions = [
      link.kind === "File" && button(T("View"), () => attempt(() => Shell.view("/link/view", link.name))),
      link.access === "Download" && button(T("Download"),
        () => attempt(() => Shell.save("/link/content", link.name)), "main"),
    ];
    main.replaceChildren(h("section", { className: "card narrow wide" }, h("h1", {}, link.name),
      h("p", {}, T("{} shares this with you.", link.organization)),
      Shell.facts([[T("Type"), link.kind === "Project" ? T("Project") : T("File")],
        [T("Size"), Shell.size(link.size)], [T("Changed"), Shell.date(link.modified, true)],
        link.until && [T("You have access until"), Shell.date(link.until)]]),
      h("div", { className: "actions" }, actions.filter(Boolean)),
      link.kind === "Project" && link.access === "Download"
        && h("p", { className: "muted" }, T("Open the project in the desktop program with Restore from backup."))));
  }

  const show = () => draw().catch((e) => main.replaceChildren(h("section", { className: "card narrow" },
    h("p", { className: "error", role: "alert" }, e.message))));
  window.addEventListener("hashchange", show);
  show();
})();
