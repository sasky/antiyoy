// Service worker: versioned game files (pkg/<build>/…, *.wasm, *.glb) are
// immutable, so they are served cache-first. The shell (html, loader, build.js,
// manifest, icons) is network-first so a new build is picked up, falling back to
// the cache offline. The page posts { build } once it knows the current build, and
// older builds are dropped from the cache.

const PKG_CACHE = "antiyoy-pkg-v1";
const SHELL_CACHE = "antiyoy-shell-v1";
const SHELL = ["./", "index.html", "loader.js", "build.js", "manifest.webmanifest", "icons/icon.svg", "icons/icon-192.png", "icons/icon-512.png"];

self.addEventListener("install", (event) => {
  event.waitUntil(caches.open(SHELL_CACHE).then((c) => c.addAll(SHELL)).then(() => self.skipWaiting()));
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== PKG_CACHE && k !== SHELL_CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("message", (event) => {
  const build = event.data && event.data.build;
  if (!build) return;
  event.waitUntil(
    caches.open(PKG_CACHE).then(async (cache) => {
      for (const req of await cache.keys()) {
        const path = new URL(req.url).pathname;
        if (path.includes("/pkg/") && !path.includes(`/pkg/${build}/`)) await cache.delete(req);
      }
    }),
  );
});

function isVersioned(url) {
  return url.pathname.includes("/pkg/") || url.pathname.endsWith(".wasm") || url.pathname.endsWith(".glb");
}

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  if (url.origin !== location.origin) return;

  if (isVersioned(url)) {
    event.respondWith(
      caches.open(PKG_CACHE).then(async (cache) => {
        const hit = await cache.match(req);
        if (hit) return hit;
        const res = await fetch(req);
        if (res.ok) cache.put(req, res.clone());
        return res;
      }),
    );
    return;
  }

  event.respondWith(
    fetch(req)
      .then((res) => {
        if (res.ok) caches.open(SHELL_CACHE).then((c) => c.put(req, res.clone()));
        return res;
      })
      .catch(() => caches.match(req).then((hit) => hit || Response.error())),
  );
});
