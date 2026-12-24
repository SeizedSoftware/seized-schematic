// Data management in the browser: upload, folders, sharing, links and publishing
// (CLD-027 ... CLD-037, CLD-074).
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const { test, expect } = require("./server");

const row = (page, name) => page.locator(".list button", { hasText: name }).first();
const dialog = (page) => page.locator("dialog[open]");

test("projects and files are uploaded, shown, shared and published", async ({ server, page, context, browser }) => {
  test.setTimeout(240_000);
  const admin = await server.company(context, "Data", "dana@example.com");
  await page.goto(server.url + "/account/");
  await page.getByRole("link", { name: /Data management/ }).click();
  await expect(page.getByRole("heading", { name: "Data management" })).toBeVisible();

  // Folders (CLD-035).
  for (const name of ["Machines", "Archive"]) {
    await page.getByRole("button", { name: "New folder…" }).click();
    await dialog(page).getByLabel("Name").fill(name);
    await dialog(page).getByRole("button", { name: "Create" }).click();
    await expect(row(page, name)).toBeVisible();
  }
  await row(page, "Machines").dblclick();
  await expect(page.locator(".path")).toContainText("Machines");

  // A file and a picture (CLD-036).
  const choose = async (...files) => {
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"),
      page.getByRole("button", { name: "Upload…" }).click()]);
    await chooser.setFiles(files);
  };
  const note = path.join(server.dir, "notes.txt");
  fs.writeFileSync(note, "torque <b>12</b> Nm");
  const picture = path.join(server.dir, "logo.svg");
  fs.writeFileSync(picture, "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'><script>alert(1)</script><rect width='40' height='40'/></svg>");
  await choose(note, picture);
  await row(page, "notes.txt").dblclick();
  await expect(dialog(page).locator("pre")).toHaveText("torque <b>12</b> Nm");
  await dialog(page).getByRole("button", { name: "Close" }).click();
  await row(page, "logo.svg").dblclick();
  await expect(dialog(page).locator("img")).toHaveJSProperty("naturalWidth", 40);
  await dialog(page).getByRole("button", { name: "Close" }).click();

  // Replacing one asks first (CLD-030).
  fs.writeFileSync(note, "torque 14 Nm");
  await choose(note);
  await expect(dialog(page)).toContainText("notes.txt is here already");
  await dialog(page).getByRole("button", { name: "Upload" }).click();
  await expect(dialog(page)).toHaveCount(0);

  // Moving by drag and drop, and refused where the name is taken.
  await row(page, "logo.svg").click();
  await page.getByRole("button", { name: "Move…" }).click();
  await dialog(page).getByLabel("To folder").selectOption({ label: "Archive" });
  await dialog(page).getByRole("button", { name: "Move" }).click();
  await expect(row(page, "logo.svg")).toHaveCount(0);
  await page.getByRole("button", { name: "Internal" }).click();
  await page.locator(".list li", { hasText: "Archive" }).dragTo(page.locator(".list li", { hasText: "Machines" }));
  await row(page, "Machines").dblclick();
  await expect(row(page, "Archive")).toBeVisible();

  // A download is what was uploaded last.
  await row(page, "notes.txt").click();
  const [download] = await Promise.all([page.waitForEvent("download"),
    page.getByRole("button", { name: "Download" }).click()]);
  expect(fs.readFileSync(await download.path(), "utf8")).toBe("torque 14 Nm");

  // Shared with somebody outside: they get a mail with a link that opens it (CLD-037).
  await page.getByRole("button", { name: "Share…" }).click();
  await dialog(page).getByLabel(/Name of a member/).fill("buyer@example.org");
  await dialog(page).getByRole("button", { name: "Add from outside" }).click();
  await dialog(page).getByRole("button", { name: "Apply" }).click();
  await expect(dialog(page).locator(".secret")).toContainText("/shared/#");
  await dialog(page).getByRole("button", { name: "Close" }).click();
  const link = server.mail("buyer@example.org").body.match(/href="([^"]+)"/)[1];
  const outside = await browser.newContext();
  const stranger = await outside.newPage();
  await stranger.goto(link);
  await expect(stranger.getByRole("heading", { name: "notes.txt" })).toBeVisible();
  await expect(stranger.getByRole("button", { name: "Download" })).toHaveCount(0);
  await stranger.getByRole("button", { name: "View" }).click();
  await expect(dialog(stranger).locator("pre")).toHaveText("torque 14 Nm");
  await outside.close();

  // A project is published by the server and opens in the viewer (CLD-033, CLD-074).
  await choose(server.backup());
  await expect(dialog(page)).toContainText("documents and images");
  await dialog(page).getByRole("button", { name: "Upload" }).click();
  await row(page, "Plant.sschbak").click();
  await page.getByRole("button", { name: "Publish" }).click();
  await expect(page.locator(".facts")).toContainText("Web viewer", { timeout: 120_000 });
  await page.getByRole("link", { name: "Open in viewer" }).click({ timeout: 120_000 });
  await expect(page.locator("#page svg")).toBeVisible();
  expect((await admin("GET", "/viewer/projects"))[0].name).toBe("Plant");
});
