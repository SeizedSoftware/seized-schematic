// The parts catalog portal and the parts library in the browser (CLD-041 to CLD-050, CLD-060 to
// CLD-069).
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const { test, expect } = require("./server");

const dialog = (page) => page.locator("dialog[open]");
const row = (page, name) => page.locator(".list button", { hasText: name }).first();

/** Loads once a catalog of 25 valves, the first with drawings, and two ways to them. */
function stock(server) {
  if (server.stocked) return;
  server.stocked = true;
  const macros = server.macros();
  const parts = Array.from({ length: 25 }, (_, k) => `<part part_number="ACME.V${String(k + 1).padStart(2, "0")}" variant="1" `
    + `manufacturer="ACME" type_number="${k % 2 ? "10 bar" : "9 bar"}" description="Valve ${k + 1}"/>`);
  const write = (name, data) => {
    const file = path.join(server.dir, name);
    fs.writeFileSync(file, typeof data === "string" ? data : JSON.stringify(data));
    return file;
  };
  server.command("catalog", "--package", write("acme.xml", `<parts-package length_unit="mm">${parts.join("")}</parts-package>`),
    "--extras", write("extras.json", [{ number: "ACME.V01", variant: "1", graphics: macros, dxf_file: write("v1.dxf", "0\nEOF\n"), catalog: "Valves 2026", macro_file: macros[0] }]));
  server.command("catalog", "--selectors", write("selectors.json", [
    { id: "valves", manufacturer: "ACME", name: "Find a valve", way: { Guide: [{ name: "Pressure", property: "part.type_number" }] } },
    { id: "shop", manufacturer: "ACME", name: "Valve builder", way: { Configurator: "https://acme.example/?p={part}&back={return}" } }]));
}

test("parts of the catalog are found, seen and gathered", async ({ server, page, context }) => {
  stock(server);
  await server.company(context, "Acme", "ada@example.com", ["Portal", "PartRequests", "Library"]);
  await page.goto(server.url + "/account/#home");
  await page.getByRole("link", { name: /Parts catalog portal/ }).click();

  // Select all takes the 20 rows shown of the 25 (CLD-045).
  await expect(page.getByText("25 parts")).toBeVisible();
  await page.getByLabel("Select all").check();
  await expect(page.getByText("20 selected")).toBeVisible();
  await page.getByRole("button", { name: "To the download list" }).click();
  await expect(page.getByRole("tab", { name: "Download list (20)" })).toBeVisible();

  // The detail view with its pictures (CLD-044).
  await page.getByRole("searchbox").fill("+V01");
  await expect(page.getByText("1 parts")).toBeVisible();
  await row(page, "ACME.V01").click();
  const card = page.locator("section.card");
  await expect(card.locator(".preview img")).toBeVisible();
  expect(await card.locator(".preview img").evaluate((i) => i.naturalWidth)).toBeGreaterThan(0);
  await page.screenshot({ path: test.info().outputPath("detail.png") });
  await card.getByRole("button", { name: "Open the viewer" }).click();
  await expect(dialog(page).locator(".macro-view img")).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("viewer.png") });
  await dialog(page).getByRole("button", { name: "Close" }).click();

  // The files (CLD-048).
  const [csv] = await Promise.all([page.waitForEvent("download"), card.getByRole("button", { name: "Commercial data (CSV)" }).click()]);
  expect(fs.readFileSync(await csv.path(), "utf8")).toContain("ACME,ACME.V01,1,9 bar");
  const [zip] = await Promise.all([page.waitForEvent("download"), card.getByRole("button", { name: "DXF drawings (ZIP)" }).click()]);
  expect(fs.readFileSync(await zip.path()).subarray(0, 2).toString()).toBe("PK");

  // Feedback goes only with the consent (CLD-049).
  await card.getByRole("button", { name: "Feedback…" }).click();
  await expect(dialog(page).getByRole("button", { name: "Submit" })).toBeDisabled();
  await dialog(page).getByRole("checkbox").check();
  await dialog(page).getByRole("button", { name: "Submit" }).click();
  await expect(dialog(page)).toHaveCount(0);

  // A search that finds nothing offers a request with its words (CLD-050).
  await page.getByRole("searchbox").fill("+ZX-9000");
  await page.getByRole("button", { name: "Request this part…" }).click();
  await expect(dialog(page).getByLabel("Part number")).toHaveValue("ZX-9000");
  await dialog(page).getByRole("textbox", { name: "Manufacturer" }).fill("ACME");
  await dialog(page).getByRole("checkbox").check();
  await dialog(page).getByRole("button", { name: "Submit" }).click();
  await expect(page.getByRole("cell", { name: "ZX-9000" })).toBeVisible();
  await expect(page.getByRole("cell", { name: "Requested" })).toBeVisible();
});

test("selection aids and configurators lead to the download list", async ({ server, page, context }) => {
  stock(server);
  await server.company(context, "Bolt", "bea@example.com", ["Portal", "PartRequests", "Library"]);
  await page.goto(server.url + "/catalog/#tab=selectors");
  await expect(page.getByText("ACME Valve builder")).toBeVisible();
  await page.getByRole("link", { name: /Find a valve/ }).click();
  await expect(page.getByText("25 parts")).toBeVisible();
  await page.getByLabel("Pressure").selectOption("10 bar");
  await expect(page.getByText("12 parts")).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("guide.png") });

  // What a configurator sends is confirmed first (CLD-043).
  await page.goto(server.url + "/catalog/#configured=ACME.V02;NONE.1");
  await page.reload();
  await expect(dialog(page).getByText("Not in the catalog: NONE.1")).toBeVisible();
  await dialog(page).getByRole("button", { name: "To the download list" }).click();
  await expect(page.getByRole("tab", { name: "Download list (1)" })).toBeVisible();
  await expect(row(page, "ACME.V02")).toBeVisible();
});

test("the parts library takes parts, edits and releases them", async ({ server, page, context }) => {
  stock(server);
  await server.company(context, "Cam", "cid@example.com", ["Portal", "PartRequests", "Library"]);
  await page.goto(server.url + "/library/");
  await page.getByRole("button", { name: "New part…" }).click();
  await dialog(page).getByLabel("Part number").fill("CAM.1");
  await dialog(page).getByRole("button", { name: "Create" }).click();
  await expect(row(page, "CAM.1")).toContainText("Draft");
  const card = page.locator("section.card");
  await page.screenshot({ path: test.info().outputPath("library.png") });
  await card.getByRole("button", { name: "Release" }).first().click();
  await expect(row(page, "CAM.1")).not.toContainText("Draft");

  // The catalog's hits below the library's, from five characters on (CLD-061), imported.
  await page.getByRole("searchbox").first().fill("ACME.V01");
  await expect(page.getByRole("heading", { name: "In the catalog portal" })).toBeVisible();
  await row(page, "ACME.V01").click();
  await page.screenshot({ path: test.info().outputPath("import.png") });
  await dialog(page).getByRole("button", { name: "Import" }).click();
  await expect(row(page, "ACME.V01")).toContainText("Draft");
  // Its macro comes along as a document that says where it is from (CLD-068).
  await page.getByRole("tab", { name: "Documents" }).click();
  await expect(page.getByText("from the catalog")).toBeVisible();
});
