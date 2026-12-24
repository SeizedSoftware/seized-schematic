// The machine documentation in the browser (CLD-051 to CLD-059).
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const zlib = require("node:zlib");
const { test, expect } = require("./server");

const dialog = (page) => page.locator("dialog[open]").last();
const press = (page, name) => dialog(page).getByRole("button", { name, exact: true }).click();
const card = (page, name) => page.locator("section.card").filter({ has: page.getByRole("heading", { name, exact: true }) });

async function download(page, run) {
  const [d] = await Promise.all([page.waitForEvent("download"), run()]);
  return { name: d.suggestedFilename(), data: fs.readFileSync(await d.path()) };
}

test("a machine gets its documentation, sticker and files", async ({ server, page, context }) => {
  test.setTimeout(300_000);
  const admin = await server.company(context, "Docs", "dora@example.com", []);
  await server.give(admin, "dora@example.com", "Admin", ["Documentation"]);
  await admin("PUT", "/documentations/templates", { name: "Plant", folders: [{ name: "Electrics", folders: [] }] });
  await page.goto(server.url + "/account/#home");
  await page.getByRole("link", { name: /Machine documentation/ }).click();
  await expect(page.getByText("There are no documentations. Add one")).toBeVisible();

  // CLD-054: the three steps. A template and a folder exclude each other.
  await page.getByLabel("Add", { exact: true }).selectOption("documentation");
  await dialog(page).getByLabel("Series").fill("VX25");
  await dialog(page).getByLabel("Part number").fill("8806.000");
  await dialog(page).getByLabel("Serial number").fill("A-1");
  await press(page, "Next");
  await press(page, "New location…");
  await dialog(page).getByLabel("Name").fill("Hall 1");
  await press(page, "Save");
  await expect(dialog(page).getByLabel("Location")).toContainText("Hall 1");
  const folder = path.join(server.dir, "Press 7");
  fs.mkdirSync(path.join(folder, "Manuals"), { recursive: true });
  fs.writeFileSync(path.join(folder, "Manuals", "read me.txt"), "Oil every week");
  fs.writeFileSync(path.join(folder, "run.exe"), "MZ");
  await dialog(page).getByLabel("Template").selectOption({ label: "Plant" });
  await expect(dialog(page).getByLabel("Or import a folder")).toBeDisabled();
  await dialog(page).getByLabel("Template").selectOption({ label: "None" });
  await dialog(page).getByLabel("Name").fill("Typed");
  await dialog(page).getByLabel("Or import a folder").setInputFiles(folder);
  await expect(dialog(page).getByLabel("Template")).toBeDisabled();
  await expect(dialog(page).getByLabel("Name")).toHaveValue("Press 7");
  await press(page, "Next");
  await expect(dialog(page)).toContainText("VX25 · 8806.000 · A-1");
  await page.screenshot({ path: test.info().outputPath("wizard.png") });
  await press(page, "Add documentation");
  await expect(dialog(page)).toContainText("Press 7 is added.");
  await expect(dialog(page)).toContainText("Not taken over: run.exe");
  await press(page, "Open");
  await page.getByRole("button", { name: "📁 Manuals" }).click();
  await page.getByRole("button", { name: /read me\.txt/ }).click();
  await press(page, "Show");
  await expect(dialog(page)).toContainText("Oil every week");
  await press(page, "Close");
  await dialog(page).getByLabel("Comment").fill("Which oil?");
  await press(page, "Add comment");
  await expect(dialog(page)).toContainText("dora@example.com");
  await page.screenshot({ path: test.info().outputPath("file.png") });
  await press(page, "Close");

  // CLD-052, CLD-053: two items on the sticker, in the preview and in the PDF alike.
  await card(page, "Machine information").getByRole("button", { name: "Edit…" }).click();
  await dialog(page).getByLabel("Contacts").fill("Ada, 0123");
  await dialog(page).getByLabel("Delivery date").fill("2026-05-01");
  await press(page, "Add field");
  await dialog(page).getByLabel("Name").fill("Weight");
  await dialog(page).getByLabel("Kind").selectOption({ label: "Number" });
  await dialog(page).getByLabel("Value").fill("120");
  await press(page, "Save");
  await expect(card(page, "Machine information")).toContainText("Weight");
  await card(page, "QR code").getByRole("button", { name: "Change sticker…" }).click();
  await dialog(page).getByLabel(/Delivery date/).check();
  await dialog(page).getByLabel(/Weight/).check();
  await expect(dialog(page).getByLabel(/Contacts/)).toBeDisabled();
  await press(page, "Save");
  await expect(page.locator("dialog[open]")).toHaveCount(0);
  await expect(card(page, "QR code").locator(".sticker")).toHaveJSProperty("complete", true);
  await page.screenshot({ path: test.info().outputPath("details.png"), fullPage: true });
  const png = await download(page, () => card(page, "QR code").getByRole("button", { name: "Sticker (PNG)" }).click());
  const pdf = await download(page, () => card(page, "QR code").getByRole("button", { name: "Sticker (PDF)" }).click());
  fs.writeFileSync(test.info().outputPath("sticker.png"), png.data);
  fs.writeFileSync(test.info().outputPath("sticker.pdf"), pdf.data);
  expect([png.name, pdf.name]).toEqual(["Press 7.png", "Press 7.pdf"]);
  const at = pdf.data.indexOf("stream\n", pdf.data.indexOf("/FlateDecode")) + 7;
  const inPdf = zlib.inflateSync(pdf.data.subarray(at));
  const inPng = await page.evaluate(async (b64) => {
    const img = new Image();
    img.src = "data:image/png;base64," + b64;
    await img.decode();
    const c = Object.assign(document.createElement("canvas"), { width: img.width, height: img.height });
    const g = c.getContext("2d");
    g.drawImage(img, 0, 0);
    const d = g.getImageData(0, 0, img.width, img.height).data;
    let sum = 0, right = 0;
    for (let i = 0; i < d.length; i += 4) {
      sum = (sum * 31 + d[i]) % 1000003;
      // Ink beside the code below its name: the two items.
      if ((i / 4) % img.width > img.width / 2 && i / 4 / img.width > img.height * 0.3 && d[i] < 128) right += 1;
    }
    return { sum, right, points: img.width * img.height };
  }, png.data.toString("base64"));
  expect(inPdf.length).toBe(inPng.points);
  expect(inPdf.reduce((sum, v) => (sum * 31 + v) % 1000003, 0)).toBe(inPng.sum);
  expect(inPng.right).toBeGreaterThan(1000);

  // The picture of the sticker, read again, leads here; so does its address, opened by itself.
  const link = await page.evaluate(async () => (await Shell.json("GET", "/documentations/" + new URLSearchParams(location.hash.slice(1)).get("doc"))).link);
  await page.goto(server.url + "/documentation/");
  await page.getByRole("button", { name: "Scan a code…" }).click();
  await dialog(page).getByLabel("Picture of the code").setInputFiles({ name: "photo.png", mimeType: "image/png", buffer: png.data });
  await expect(page.getByRole("heading", { name: "Press 7" })).toBeVisible();
  const fresh = await context.newPage();
  await fresh.goto(link);
  await expect(fresh.getByRole("heading", { name: "Press 7" })).toBeVisible();
  await fresh.close();

  // CLD-059: a project archive, opened in the web viewer.
  await page.getByLabel("Add", { exact: true }).selectOption("file");
  await dialog(page).getByLabel("Files").setInputFiles(server.backup());
  await press(page, "Add");
  await page.getByRole("button", { name: /Plant\.sschbak/ }).click();
  await press(page, "Open in the web viewer");
  await expect(page.locator("#page svg").first()).toBeVisible({ timeout: 120_000 });
  await page.goBack();

  // CLD-055: the archive, imported again.
  const zip = await download(page, () => page.getByRole("button", { name: "Download (ZIP)" }).click());
  expect(zip.name).toBe("Press 7.zip");
  await page.getByLabel("Add", { exact: true }).selectOption("documentation");
  await dialog(page).getByLabel("With the ZIP archive of a documentation").check();
  await dialog(page).getByLabel("Archive", { exact: true }).setInputFiles({ name: zip.name, mimeType: "application/zip", buffer: zip.data });
  await press(page, "Next");
  await press(page, "Next");
  await press(page, "Add documentation");
  await expect(dialog(page)).toContainText("Press 7 is added.");
  await press(page, "Open");
  await page.getByRole("tab", { name: "Management" }).click();
  await expect(page.getByRole("row")).toHaveCount(3);
  await page.screenshot({ path: test.info().outputPath("table.png") });
});

test("documentations are shared, sent, received and rejected", async ({ server, page, context, browser }) => {
  test.setTimeout(120_000);
  const admin = await server.company(context, "Sender", "sam@example.com", []);
  await server.give(admin, "sam@example.com", "Admin", ["Documentation"]);
  const inside = await browser.newContext();
  await server.member(admin, inside, "ines@example.com", "User");
  await server.give(admin, "ines@example.com", "User", ["Documentation"]);
  for (const name of ["Drill", "Lathe"]) {
    await admin("POST", "/documentations", { name, enclosure: { part: "1", serial: name } });
  }
  await page.goto(server.url + "/documentation/#tab=table");

  // CLD-057: several at once.
  await page.getByRole("button", { name: "Select several" }).click();
  await page.getByLabel("Select all").check();
  await page.getByRole("button", { name: "Share 2 documentations…" }).click();
  await dialog(page).getByLabel("Search members").fill("ines");
  await dialog(page).getByLabel("Select all").check();
  await dialog(page).getByLabel("For the selected members").selectOption({ label: "Share" });
  await page.screenshot({ path: test.info().outputPath("share.png") });
  await press(page, "Apply");
  const theirs = await inside.newPage();
  await theirs.goto(server.url + "/documentation/");
  await expect(theirs.getByRole("button", { name: "Drill" })).toBeVisible();
  await expect(theirs.getByLabel("Add", { exact: true })).toHaveCount(0);
  await inside.close();

  // CLD-056: a copy to somebody outside.
  const other = await browser.newContext();
  const boss = await server.company(other, "Receiver", "rita@example.com", []);
  await server.give(boss, "rita@example.com", "Admin", ["Documentation"]);
  const send = async (name) => {
    await page.getByLabel("Actions for " + name).selectOption({ label: "Send…" });
    await dialog(page).getByLabel("E-mail address").fill("rita@example.com");
    await dialog(page).getByLabel(/Pass the sticker on/).check();
    await press(page, "Send");
    await expect(dialog(page).getByRole("cell", { name: /rita@example\.com/ })).toBeVisible();
    await page.screenshot({ path: test.info().outputPath("send.png") });
    await press(page, "Close");
  };
  await send("Drill");
  await send("Lathe");
  const inbox = await other.newPage();
  await inbox.goto(server.mail("rita@example.com").body.match(/href="([^"]+)"/)[1]);
  await expect(inbox.getByRole("heading", { name: "Drill" })).toBeVisible();
  await inbox.screenshot({ path: test.info().outputPath("inbox.png"), fullPage: true });
  await card(inbox, "Drill").getByRole("button", { name: "Import…" }).click();
  await press(inbox, "Import");
  await expect(card(inbox, "Machine information")).toBeVisible();
  await inbox.getByRole("tab", { name: "Inbox (1)" }).click();
  await card(inbox, "Lathe").getByRole("button", { name: "Reject…" }).click();
  await press(inbox, "Reject");
  await expect(inbox.getByText("Nothing waits here.")).toBeVisible();
  await page.getByLabel("Actions for Drill").selectOption({ label: "Send…" });
  await expect(dialog(page)).toContainText("No copy waits for anybody.");
  await other.close();

});
