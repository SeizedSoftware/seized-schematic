// The viewer's service worker (CLD-077): the application itself is kept, so a bookmarked viewer
// opens without a connection; projects marked offline come from the cache the page fills.
const SHELL = ["./", "manifest.json", "model3d.js", "markup.js"];
self.addEventListener("install", (e) => {
  e.waitUntil(caches.open("seized-viewer-shell").then((c) => c.addAll(SHELL)));
});
self.addEventListener("fetch", (e) => {
  if (e.request.method !== "GET") return;
  e.respondWith(
    fetch(e.request).catch(() =>
      caches.match(e.request).then((r) => r || caches.match("./"))
    )
  );
});
