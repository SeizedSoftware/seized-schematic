// The web viewer: projects added, shared and deleted there, red-linings with files, their status
// and settings (CLD-070 ... CLD-082).
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const { test, expect } = require("./server");

const dialog = (page) => page.locator("dialog[open]").last();
const side = (page, name) => page.locator("#side").getByRole("button", { name });
const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");

/** Draws on the open page from one place to another, as parts of its size. */
async function drag(page, from, to) {
  const box = await page.locator("#page svg").first().boundingBox();
  const at = ([x, y]) => [box.x + x * box.width, box.y + y * box.height];
  await page.mouse.move(...at(from));
  await page.mouse.down();
  await page.mouse.move(...at(to), { steps: 5 });
  await page.mouse.up();
}

test("a project is added, reviewed and removed in the viewer", async ({ server, page, context, browser }) => {
  test.setTimeout(300_000);
  const admin = await server.company(context, "Viewer", "vera@example.com");
  const folder = await admin("POST", "/folders", { name: "Machines", parent: null });
  await page.goto(server.url + "/viewer/");
  await expect(page.getByText("There is no project here yet.")).toBeVisible();

  // CLD-074: the archive is picked here; the server draws it.
  const backup = server.backup();
  await side(page, "Add project…").click();
  await dialog(page).getByLabel(/Project archive/).setInputFiles(backup);
  await dialog(page).getByLabel("Folder").selectOption({ label: "Machines" });
  await dialog(page).getByRole("button", { name: "Add" }).click();
  await expect(page.locator("#page svg").first()).toBeVisible({ timeout: 120_000 });
  await expect(side(page, "Plant")).toBeVisible();
  const items = await admin("GET", "/items");
  expect(items.map((i) => [i.folder, i.name])).toEqual([[folder.id, "Plant.sschbak"]]);

  // CLD-073: a device is chosen by the keyboard; Shift+R lists where it is.
  await page.keyboard.press("4");
  await page.keyboard.press("Enter");
  await expect(page.locator("#place .on").first()).toBeVisible();
  await page.keyboard.press("Shift+R");
  await expect(page.locator("#devices .places")).toContainText("↪");
  await page.screenshot({ path: test.info().outputPath("device.png") });

  // CLD-078: a red-lining of two elements and a file.
  await page.getByRole("button", { name: "Red pen" }).click();
  await page.getByRole("button", { name: "Rectangle" }).click();
  await drag(page, [0.3, 0.3], [0.5, 0.4]);
  await dialog(page).getByLabel("Description").fill("Wrong clamp");
  await dialog(page).getByRole("button", { name: "Create" }).click();
  await expect(page.getByText("Active: Wrong clamp")).toBeVisible();
  await page.getByRole("button", { name: "Line", exact: true }).click();
  await drag(page, [0.5, 0.4], [0.6, 0.5]);
  await expect(page.locator("#mk > *")).toHaveCount(2);
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.locator("#mk > *")).toHaveCount(1);
  await page.getByRole("button", { name: "Redo" }).click();
  await expect(page.locator("#mk > *")).toHaveCount(2);
  await page.keyboard.press("Control+c");
  await page.keyboard.press("Control+v");
  await expect(page.locator("#mk > *")).toHaveCount(4);
  await page.keyboard.press("Control+x");
  await expect(page.locator("#mk > *")).toHaveCount(0);
  await page.keyboard.press("Control+v");
  await expect(page.locator("#mk > *")).toHaveCount(4);
  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.locator("#mk > *")).toHaveCount(2);
  const photo = path.join(server.dir, "photo.png");
  fs.writeFileSync(photo, PNG);
  await page.keyboard.press("a");
  const box = await page.locator("#page svg").first().boundingBox();
  await page.mouse.click(box.x + box.width * 0.35, box.y + box.height * 0.5);
  await dialog(page).getByLabel("File").setInputFiles(photo);
  await dialog(page).getByRole("button", { name: "Attach" }).click();
  await expect(page.locator("#mk > *")).toHaveCount(3);
  await page.screenshot({ path: test.info().outputPath("red.png") });

  // CLD-079: a colleague reads it, opens the file and rejects it; a mail says why.
  const other = await browser.newContext();
  await server.member(admin, other, "bo@example.com", "Designer");
  const members = await admin("GET", "/accounts");
  const ben = members.find((m) => m.email === "bo@example.com").id;
  await side(page, "Share…").click();
  await dialog(page).getByLabel(/Name of a member/).fill("bo@example.com");
  await dialog(page).getByRole("button", { name: "Add", exact: true }).click();
  await dialog(page).getByLabel("Permission of bo@example.com").selectOption("Edit");
  await page.screenshot({ path: test.info().outputPath("share.png") });
  await dialog(page).getByRole("button", { name: "Apply" }).click();
  await expect(page.locator("dialog[open]")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.locator("#side")).toBeHidden();
  await page.keyboard.press("Enter");
  await page.locator("#markups").getByRole("button", { name: /Wrong clamp/ }).click();
  await dialog(page).getByLabel("Assignee").selectOption(ben);
  await dialog(page).getByRole("combobox", { name: "Status", exact: true }).selectOption({ label: "Review" });
  await page.screenshot({ path: test.info().outputPath("properties.png") });
  await dialog(page).getByRole("button", { name: "Save" }).click();
  await expect(page.locator("dialog[open]")).toHaveCount(0);
  const link = server.mail("bo@example.com").body.match(/href="([^"]+)"/)[1].replaceAll("&amp;", "&");
  const theirs = await other.newPage();
  await theirs.goto(link);
  await expect(dialog(theirs)).toContainText("Wrong clamp");
  await dialog(theirs).getByRole("button", { name: /photo\.png/ }).click();
  await expect(dialog(theirs).locator("img")).toHaveJSProperty("naturalWidth", 1);
  await dialog(theirs).getByRole("button", { name: "Close" }).click();
  await dialog(theirs).getByRole("combobox", { name: "Status", exact: true }).selectOption({ label: "Rejected" });
  await dialog(theirs).getByLabel("Comment on the status change").fill("As ordered");
  await dialog(theirs).getByRole("button", { name: "Save" }).click();
  await expect(theirs.locator("dialog[open]")).toHaveCount(0);
  expect(server.mail("vera@example.com").body).toContain("As ordered");

  // CLD-080: a template, taken for the next description.
  await side(page, "Markup settings").click();
  await dialog(page).getByRole("button", { name: "New template…" }).click();
  await dialog(page).getByLabel("Text").fill("Wire colour differs");
  await dialog(page).getByRole("button", { name: "Save" }).click();
  await expect(dialog(page)).toContainText("Wire colour differs");
  await dialog(page).getByLabel("Use text templates").check();
  await dialog(page).getByLabel("Default description").selectOption({ label: "Wire colour differs" });
  await page.screenshot({ path: test.info().outputPath("settings.png") });
  await dialog(page).getByRole("button", { name: "Save" }).click();
  await expect(page.locator("dialog[open]")).toHaveCount(0);
  await page.getByRole("button", { name: "Sketch" }).click();
  await drag(page, [0.6, 0.6], [0.7, 0.7]);
  await expect(dialog(page).getByLabel("Description")).toHaveValue("Wire colour differs");
  await dialog(page).getByRole("button", { name: "Create" }).click();
  await expect(page.getByText("Active: Wire colour differs")).toBeVisible();
  await side(page, "Status overview").click();
  await dialog(page).locator(".ticket", { hasText: "Wire colour differs" }).dragTo(dialog(page).locator("[data-status=Approved]"));
  await dialog(page).getByRole("button", { name: "Save" }).click();
  await expect(dialog(page).locator("[data-status=Approved] .ticket")).toHaveCount(1);
  await page.screenshot({ path: test.info().outputPath("overview.png") });
  await dialog(page).getByRole("button", { name: "Close" }).click();
  await side(page, "Notifications").click();
  await dialog(page).getByLabel("Member or team").selectOption({ label: "bo@example.com" });
  await dialog(page).getByRole("button", { name: "Add", exact: true }).click();
  await expect(dialog(page).getByRole("button", { name: "Remove" })).toBeVisible();
  await dialog(page).getByRole("button", { name: "Close" }).click();

  // In the desktop program nothing is drawn, but read.
  const inside = await context.newPage();
  await inside.goto(server.url + "/viewer/#client=1&item=" + items[0].id);
  await expect(inside.locator("#markups").getByRole("button", { name: /Wrong clamp/ })).toBeVisible();
  await expect(inside.getByRole("button", { name: "Red pen" })).toHaveCount(0);
  await expect(inside.getByRole("button", { name: "Add project…" })).toHaveCount(0);
  await inside.close();

  // CLD-074 AC, CLD-076: a second version keeps the first; deleted, the first is current again.
  await side(page, "New version…").click();
  await dialog(page).getByLabel(/Project archive/).setInputFiles(backup);
  await dialog(page).getByRole("button", { name: "Add" }).click();
  await expect(page.getByLabel("Version")).toContainText("Version 2 (current)", { timeout: 120_000 });
  await expect(page.locator("#markups")).toContainText("No markups");
  await side(page, "Delete current version…").click();
  await dialog(page).getByRole("button", { name: "Delete" }).click();
  await expect(page.locator("#markups")).toContainText("Wrong clamp");
  await side(page, "Remove from the viewer…").click();
  await dialog(page).getByRole("button", { name: "Remove" }).click();
  await expect(page.getByText("There is no project here yet.")).toBeVisible();
  expect(await admin("GET", "/items")).toHaveLength(1);
});

test("the viewer can be installed and the demo tier adds nothing", async ({ server, page, context }) => {
  await server.company(context, "Demo", "dan@example.com");
  server.command("tier", "--org", "Demo", "demo");
  await page.goto(server.url + "/viewer/");
  await side(page, "Add project…").click();
  await expect(page.getByText("In the demo tier no projects are added")).toBeVisible();
  const manifest = await (await context.request.get(server.url + "/viewer/manifest.json")).json();
  const icon = await context.request.get(server.url + "/viewer/" + manifest.icons[0].src);
  expect(icon.headers()["content-type"]).toContain("image/svg+xml");
});
