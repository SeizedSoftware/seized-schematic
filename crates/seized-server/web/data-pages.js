// The head of the three pages of data management (T14.31).
"use strict";

const DataPages = (() => {
  const { T, L, h } = Shell;
  const PAGES = [["/data/", L("Projects and files")], ["/data/parts/", L("Parts databases")],
    ["/data/schemes/", L("Master data")]];

  return {
    head: (here) => [h("h1", {}, T("Data management")),
      h("nav", { className: "tabs", "aria-label": T("Data management") }, PAGES.map(([href, text]) =>
        h("a", { href, "aria-current": href === here ? "page" : null }, T(text))))],
  };
})();
