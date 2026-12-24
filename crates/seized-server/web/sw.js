// The viewer's service worker (CLD-077): what the viewer itself consists of is kept, so that a
// bookmarked viewer opens without a connection. Projects kept for offline viewing are read
// from the cache by viewer.js; every other request goes to the server alone, so that a page
// never takes something old, or this page, for an answer.
"use strict";

const CACHE = "seized-viewer-app";
const PARTS = ["/viewer/", "/viewer/viewer.css", "/viewer/viewer.js", "/viewer/manifest.json", "/viewer/model3d.js",
  "/viewer/markup.js", "/viewer/icon.svg", "/web/shell.css", "/web/pages.css", "/web/shell.js", "/web/de.js",
  "/web/access.js", "/web/share.js", "/api/v1/viewer/cube",
  "/api/v1/viewer/shortcuts"];

self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(PARTS)));
});

self.addEventListener("fetch", (e) => {
  const { pathname, origin } = new URL(e.request.url);
  if (e.request.method !== "GET" || origin !== location.origin || !PARTS.includes(pathname)) return;
  e.respondWith((async () => {
    const cache = await caches.open(CACHE);
    try {
      const answer = await fetch(e.request);
      // A newer server's version replaces the kept one.
      if (answer.ok) e.waitUntil(cache.put(pathname, answer.clone()));
      return answer;
    } catch (problem) {
      const kept = await cache.match(pathname);
      if (kept) return kept;
      throw problem;
    }
  })());
});
