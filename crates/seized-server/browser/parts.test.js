// The online part editor and master data in the browser (CLD-038, CLD-039, CLD-040).
"use strict";
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { test, expect } = require("./server");

const dialog = (page) => page.locator("dialog[open]");
const row = (page, name) => page.locator(".list button", { hasText: name }).first();

test("parts are created and edited tab by tab", async ({ server, page, context }) => {
  await server.company(context, "Parts", "pia@example.com");
  await page.goto(server.url + "/data/parts/");
  await page.getByRole("button", { name: "New database…" }).click();
  await dialog(page).getByLabel("Name").fill("Company");
  await dialog(page).getByRole("button", { name: "Create" }).click();
  for (const number of ["SIE.CLIP", "SIE.3RT2015"]) {
    await page.getByRole("button", { name: "New part…" }).click();
    await dialog(page).getByLabel("Part number").fill(number);
    await dialog(page).getByRole("button", { name: "Create" }).click();
    await expect(page.getByRole("heading", { name: number })).toBeVisible();
  }

  // Properties, values under one property sorted.
  const card = page.locator("section.card");
  await card.getByRole("button", { name: "Edit" }).click();
  await card.getByRole("searchbox").fill("ERP");
  const erp = card.getByRole("group", { name: /^ERP\/PDM number \d*/ }).or(card.locator(".several").first()).first();
  await erp.locator("input").first().fill("second");
  await erp.getByRole("button", { name: "Another value" }).click();
  await erp.locator("input").nth(1).fill("first");
  await erp.getByRole("button", { name: "Down" }).first().click();
  await card.getByRole("button", { name: "Save" }).click();
  await expect(card.locator(".facts dd").filter({ hasText: /^first$/ })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("properties.png") });

  // A function template and an accessory.
  await card.getByRole("tab", { name: "Function templates" }).click();
  await card.getByRole("button", { name: "Edit" }).click();
  await card.getByRole("button", { name: "Add" }).click();
  await dialog(page).getByRole("searchbox").fill("coil");
  await dialog(page).locator(".list button").first().click();
  await card.getByRole("button", { name: "Save" }).click();
  await expect(card.locator("ol li")).toHaveCount(1);
  await card.getByRole("tab", { name: "Accessories" }).click();
  await card.getByRole("button", { name: "Edit" }).click();
  await card.getByRole("button", { name: "Add" }).click();
  await card.getByLabel("Part number", { exact: false }).first().fill("SIE.CLIP");
  await page.screenshot({ path: test.info().outputPath("accessories.png"), fullPage: true });
  await card.getByRole("button", { name: "Save" }).click();
  await expect(card.locator("ol li strong").first()).toContainText("SIE.CLIP");

  // CLD-039 AC: an accessory takes none of its own.
  await row(page, "SIE.CLIP").click();
  await card.getByRole("tab", { name: "Properties" }).click();
  await card.getByRole("button", { name: "Edit" }).click();
  await card.getByRole("searchbox").fill("accessory");
  await card.getByLabel("Part is accessory").selectOption("yes");
  // Whoever goes on while the server still saves is not asked whether to leave unsaved work.
  await page.route("**/sheet", async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 500));
    await route.continue();
  });
  await card.getByRole("button", { name: "Save" }).click();
  await card.getByRole("tab", { name: "Accessories" }).click();
  await expect(card).toContainText("has no accessories of its own");
});

test("files and folders go into a master data scheme", async ({ server, page, context }) => {
  await server.company(context, "Schemes", "grace@example.com");
  await page.goto(server.url + "/data/schemes/");
  await page.getByRole("button", { name: "New scheme…" }).click();
  await dialog(page).getByLabel("Name").fill("Test");
  await dialog(page).getByRole("button", { name: "Create" }).click();
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "seized-schemes-"));
  fs.mkdirSync(path.join(folder, "forms/sub"), { recursive: true });
  fs.writeFileSync(path.join(folder, "forms/title page.form"), "one");
  fs.writeFileSync(path.join(folder, "forms/sub/terminal.form"), "two");
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"),
    page.getByRole("button", { name: "Upload a folder…" }).click()]);
  await chooser.setFiles(path.join(folder, "forms"));
  await row(page, "forms").click();
  await expect(row(page, "title page.form")).toBeVisible();
  const [download] = await Promise.all([page.waitForEvent("download"), row(page, "title page.form").click()]);
  expect(fs.readFileSync(await download.path(), "utf8")).toBe("one");
  await page.screenshot({ path: test.info().outputPath("schemes.png") });
  await page.getByRole("button", { name: "Master data" }).click();
  await expect(row(page, "Test (cloud)")).toBeVisible();
  fs.rmSync(folder, { recursive: true });
});
