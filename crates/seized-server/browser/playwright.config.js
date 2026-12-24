// The browser tests of the server's pages (T14.31, ADR-0306): `npm ci`, then `npm test`, after
// `cargo build -p seized-server -p seized-schematic-cli`. SEIZED_BIN is the folder with the two
// programs when it is not target/debug.
"use strict";
const { defineConfig } = require("@playwright/test");

module.exports = defineConfig({
  testDir: ".",
  testMatch: "*.test.js",
  fullyParallel: false,
  workers: 2,
  forbidOnly: !!process.env.CI,
  retries: 0,
  timeout: 60_000,
  reporter: "list",
  use: {
    // The build machine has Chrome; elsewhere Playwright's own browser is used.
    channel: process.env.CI ? "chrome" : undefined,
    locale: "en-GB",
    screenshot: "only-on-failure",
    actionTimeout: 10_000,
  },
});
