// A real server with its own data directory for each test file, and people signed in to it.
"use strict";
const { execFileSync, spawn } = require("node:child_process");
const fs = require("node:fs");
const net = require("node:net");
const os = require("node:os");
const path = require("node:path");
const { test: base, expect } = require("@playwright/test");

const EXE = process.platform === "win32" ? ".exe" : "";
const BIN = process.env.SEIZED_BIN || path.join(__dirname, "../../../target/debug");
const PROGRAM = path.join(BIN, "seized-server" + EXE);
const CLI = path.join(BIN, "seized-schematic-cli" + EXE);
const PASSWORD = "correct horse battery";
const API = "/api/v1";

function freePort() {
  return new Promise((resolve, reject) => {
    const s = net.createServer();
    s.on("error", reject);
    s.listen(0, "127.0.0.1", () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
  });
}

class Server {
  static async start() {
    const s = new Server();
    s.dir = fs.mkdtempSync(path.join(os.tmpdir(), "seized-browser-"));
    s.data = path.join(s.dir, "data");
    fs.mkdirSync(s.data);
    s.mails = [];
    const port = await freePort();
    s.url = "http://127.0.0.1:" + port;
    s.process = spawn(PROGRAM, ["serve", "--data", s.data, "--addr", "127.0.0.1:" + port, "--url", s.url],
      { stdio: ["ignore", "ignore", "pipe"] });
    let said = "";
    s.process.stderr.on("data", (d) => { said += d; });
    for (let n = 0; ; n += 1) {
      if (s.process.exitCode !== null || n > 200) throw new Error("the server does not start: " + said);
      if (await fetch(s.url + API + "/health").then((r) => r.ok, () => false)) return s;
      await new Promise((done) => setTimeout(done, 100));
    }
  }

  stop() {
    this.process.kill();
    fs.rmSync(this.dir, { recursive: true, force: true, maxRetries: 5 });
  }

  command(...args) {
    return execFileSync(PROGRAM, [args[0], "--data", this.data, ...args.slice(1)], { encoding: "utf8" });
  }

  /** The newest mail to `to`; taking them from the server removes them there. */
  mail(to) {
    for (const line of this.command("mails").split("\n").filter(Boolean)) this.mails.push(JSON.parse(line));
    const found = this.mails.filter((m) => m.to === to).pop();
    if (!found) throw new Error("no mail to " + to);
    return found;
  }

  /** A person with an account in `context`; `start` is what they begin with. */
  async register(context, email, start) {
    const ask = async (method, p, data) => {
      const r = await context.request.fetch(this.url + API + p, { method, data, headers: { "seized-page": "1" } });
      if (!r.ok()) throw new Error(method + " " + p + ": " + r.status() + " " + await r.text());
      const text = await r.text();
      return text ? JSON.parse(text) : null;
    };
    const { request } = await ask("POST", "/identity/register", { email });
    const code = this.mail(email).body.match(/<b>(\d+)<\/b>/)[1];
    const { ticket } = await ask("POST", "/identity/confirm", { request, email, code });
    await ask("POST", "/identity/create", { ticket, password: PASSWORD, start });
    return ask;
  }

  /** Company organization `name` with `email` as its administrator. */
  async company(context, name, email) {
    const serial = this.command("company", "--org", name, "--customer", name).trim().split(" ").pop();
    const ask = await this.register(context, email, { Company: { serial, customer: name } });
    await give(ask, email, "Admin");
    return ask;
  }

  /** `email` as a member with `role` in every product that has it. */
  async member(admin, context, email, role) {
    await admin("POST", "/members/invite", { addresses: email });
    const secret = this.mail(email).body.match(/#invitation=([^"]+)"/)[1];
    const ask = await this.register(context, email, "None");
    await ask("POST", "/identity/invitations/accept", { Secret: secret });
    const { organization } = await admin("GET", "/identity");
    await ask("POST", "/identity/organization", { organization });
    await give(admin, email, role);
    return ask;
  }

  /** A backup of a project of the desktop program's samples: its file, and its name in it. */
  backup() {
    const home = { ...process.env, HOME: this.dir, USERPROFILE: this.dir, APPDATA: this.dir };
    const cli = (...args) => execFileSync(CLI, args, { cwd: this.dir, env: home, encoding: "utf8" });
    const config = path.join(this.dir, "config");
    cli("new", this.dir, "Empty");
    const run = (project, action, ...args) => cli("run", "--project", path.join(this.dir, project + ".ssch"),
      "--config", config, "--action", action, ...args);
    run("Empty", "master.install_examples");
    const sample = fs.readdirSync(this.dir, { recursive: true }).find((f) => f.endsWith("IEC structure.sschb"));
    cli("new", this.dir, "Plant", "--from", path.join(this.dir, sample));
    const file = path.join(this.dir, "Plant.sschbak");
    run("Plant", "project.backup", "/target:" + file);
    return file;
  }
}

/** Gives member `email` `role` in the products the pages are for. */
async function give(admin, email, role) {
  const member = (await admin("GET", "/members")).find((m) => m.email === email);
  const roles = Object.fromEntries(["DataManagement", "Viewer"].map((p) => [p, role]));
  await admin("POST", "/members/roles", { members: [member.id], roles });
}

const test = base.extend({
  server: [async ({}, use) => {
    const s = await Server.start();
    await use(s);
    s.stop();
  }, { scope: "worker" }],
  /** What a page says that no page should: errors in its scripts, and what its policy refused. */
  page: async ({ page }, use) => {
    const wrong = [];
    page.on("pageerror", (e) => wrong.push(String(e)));
    page.on("console", (m) => { if (m.type() === "error" && /Content Security Policy/.test(m.text())) wrong.push(m.text()); });
    await use(page);
    expect(wrong).toEqual([]);
  },
});

module.exports = { test, expect, Server, PASSWORD, API };
