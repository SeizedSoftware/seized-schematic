// Generating a project from a shared library in the browser (BLD-001, BLD-023, BLD-024).
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const zlib = require("node:zlib");
const { test, expect } = require("./server");

const dialog = (page) => page.locator("dialog[open]");

/** A ZIP archive of `files` (name, content), stored as they are. */
function zip(files) {
  const local = [], central = [];
  let at = 0;
  for (const [name, data] of files) {
    const about = Buffer.alloc(26);
    about.writeUInt16LE(20, 0);
    about.writeUInt16LE(0x21, 8); // 1980-01-01
    about.writeUInt32LE(zlib.crc32(data), 10);
    about.writeUInt32LE(data.length, 14);
    about.writeUInt32LE(data.length, 18);
    about.writeUInt16LE(Buffer.byteLength(name), 22);
    const where = Buffer.alloc(14);
    where.writeUInt32LE(at, 10);
    local.push(Buffer.from("PK\x03\x04"), about, Buffer.from(name), data);
    central.push(Buffer.from("PK\x01\x02\x14\x00"), about, where, Buffer.from(name));
    at += 30 + Buffer.byteLength(name) + data.length;
  }
  const directory = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06");
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(at, 16);
  return Buffer.concat([...local, directory, end]);
}

/** The package of a library: configurator Line makes a page of the tutorial's for each motor. */
function library(server) {
  const macro = server.tutorial().find((f) => f.endsWith("Page.sschpm"));
  const asks = (name, more) => ({ name, ...more });
  const content = { typicals: [
    { kind: "macro", name: "Motor", variables: [
      asks("Drive", { display: { de: "Antrieb" }, mandatory: true }),
      asks("Cooling", { selection: ["none", "fan"] }),
      asks("Fan", { mandatory: true, visibility: "=Cooling == 'fan'" }),
    ], macros: [{ file: "Page.sschpm", kind: "page", variant: "A", structure: { mode: "values", values: {
      function_designation: "=Drive", location_designation: "='L' + InstanceIndex" } } }] },
    { kind: "configurator", name: "Line", elements: [{ typical: "Motor", instances: { kind: "unlimited" } }] },
    { kind: "script", name: "After", script: { file: "after.rhai" } },
    { kind: "configurator", name: "Scripted", elements: [{ typical: "Afterwards" }] },
    { kind: "group", name: "Afterwards", elements: [{ typical: "After" }] },
  ] };
  const settings = { languages: ["de", "en"] };
  const file = { format: "seized-generator-library", version: 1, library: { name: "Machines", description: "Conveyors and their drives",
    settings, editing: content, versions: [{ number: 1, published: true, settings, content }] } };
  return zip([["library.sbldx", Buffer.from(JSON.stringify(file))], ["files/Page.sschpm", fs.readFileSync(macro)],
    ["files/after.rhai", Buffer.from("1")]]);
}

test("a project is generated from a shared library", async ({ server, page, context }) => {
  test.setTimeout(120_000);
  const ask = await server.company(context, "Generator", "gina@example.com");
  await page.goto(server.url + "/generator/");
  await expect(page.getByText("Nobody shares a library yet")).toBeVisible();
  const shared = await context.request.put(server.url + "/api/v1/generator/libraries",
    { data: library(server), headers: { "seized-page": "1", "content-type": "application/octet-stream" } });
  expect(shared.status(), await shared.text()).toBe(200);
  await ask("POST", "/folders", { name: "Plants", parent: null });

  await page.reload();
  await page.screenshot({ path: test.info().outputPath("library.png") });
  await page.getByRole("button", { name: "Version 1" }).click();
  const fresh = page.locator("section.card", { hasText: "A new project" });
  await fresh.getByLabel("Name").fill("Conveyor 7");
  await page.screenshot({ path: test.info().outputPath("project.png") });
  await fresh.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("button", { name: /^Scripted/ })).toBeDisabled();
  await page.screenshot({ path: test.info().outputPath("configurator.png") });
  await page.getByRole("button", { name: "Line", exact: true }).click();

  // BLD-024: two instances with answers of their own; a question comes with the answer before it.
  await page.getByRole("button", { name: "+" }).click();
  await expect(page.locator("summary", { hasText: "Motor 2" })).toBeVisible();
  const motor = (n) => page.locator("details", { hasText: "Motor " + n }).first();
  await motor(1).getByLabel("Drive").fill("M1");
  await motor(1).getByLabel("Drive").press("Tab");
  await expect(motor(1).getByRole("textbox", { name: "Fan" })).toHaveCount(0);
  await motor(1).getByLabel("Cooling").selectOption("fan");
  await expect(motor(1).getByRole("textbox", { name: "Fan" })).toBeVisible();
  // BLD-023: what is mandatory is asked for before anything is made.
  await page.getByRole("button", { name: "Generate", exact: true }).click();
  await expect(page.locator("#toasts")).toContainText("Fan");
  await motor(1).getByRole("textbox", { name: "Fan" }).fill("F1");
  await motor(2).getByLabel("Drive").fill("M2");
  await motor(2).getByLabel("Drive").press("Enter");
  await motor(2).getByText("Macros", { exact: true }).click();
  await page.screenshot({ path: test.info().outputPath("questions.png"), fullPage: true });
  // The answers are still there after a reload, in this tab.
  await page.reload();
  await expect(motor(2).getByLabel("Drive")).toHaveValue("M2");
  await expect(motor(1).getByRole("textbox", { name: "Fan" })).toHaveValue("F1");

  // Out as a file and in again.
  const saved = page.waitForEvent("download");
  await page.getByRole("button", { name: "Export answers (Excel)" }).click();
  const file = path.join(server.dir, "Line.xlsx");
  await (await saved).saveAs(file);
  await motor(1).getByLabel("Drive").fill("M9");
  await motor(1).getByLabel("Drive").press("Enter");
  await page.locator("input[type=file]").setInputFiles(file);
  await expect(page.getByText("All answers of Line.xlsx are taken over.")).toBeVisible();
  await expect(motor(1).getByLabel("Drive")).toHaveValue("M1");

  await page.getByRole("button", { name: "Generate", exact: true }).click();
  await expect(dialog(page)).toContainText("Conveyor 7 is generated", { timeout: 60_000 });
  await page.screenshot({ path: test.info().outputPath("generated.png") });
  await dialog(page).getByRole("link", { name: "Show it in data management" }).click();
  await expect(page.getByText("Conveyor 7.sschbak").first()).toBeVisible();
  // What came out has a page for each motor.
  const [item] = await ask("GET", "/items");
  const stored = await context.request.get(server.url + "/api/v1/items/" + item.id + "/content", { headers: { "seized-page": "1" } });
  expect(stored.status()).toBe(200);
  expect(server.pages(await stored.body()).map((p) => p.name)).toEqual(["=M1+L0/1", "=M2+L1/1"]);
});

test("the questions are asked in German", async ({ server, browser }) => {
  const context = await browser.newContext({ locale: "de-DE" });
  const page = await context.newPage();
  await server.company(context, "Werk", "greta@example.com");
  await context.request.put(server.url + "/api/v1/generator/libraries",
    { data: library(server), headers: { "seized-page": "1", "content-type": "application/octet-stream" } });
  await page.goto(server.url + "/generator/");
  await expect(page.getByRole("heading", { name: "Projektgenerator" })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("de.png") });
  await context.close();
});
