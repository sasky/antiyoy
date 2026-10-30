// Headless-browser check of the web build: loads each backend at desktop and
// phone sizes, waits for the game to start, saves screenshots, and reports the
// backend actually used, console errors, the frame-rate log and service-worker
// status.
//
//   pwa/serve.sh &   # in another shell
//   PLAYWRIGHT_DIR=<dir containing node_modules/playwright> node pwa/check.mjs [outdir]
//
// Uses the installed Google Chrome (channel "chrome"), which has WebGPU on macOS.
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import path from "node:path";

const require = createRequire(import.meta.url);
const pw = require(process.env.PLAYWRIGHT_DIR ? path.join(process.env.PLAYWRIGHT_DIR, "node_modules/playwright") : "playwright");
const base = process.env.URL || "http://127.0.0.1:8080/";
const out = process.argv[2] || "pwa/dist-shots";
mkdirSync(out, { recursive: true });

// deviceScaleFactor stays 1: Playwright's DPR emulation changes devicePixelRatio but
// not the ResizeObserver's devicePixelContentBoxSize that winit sizes the canvas from,
// so emulated DPR > 1 gives Bevy an inconsistent window and a wrong scale.
const viewports = [
  { name: "desktop", viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 },
  { name: "phone", viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, isMobile: true, hasTouch: true },
];
const wait = Number(process.env.WAIT_MS || 12000);

const browser = await pw.chromium.launch({
  channel: "chrome",
  headless: true,
  args: ["--enable-unsafe-webgpu", "--enable-features=WebGPU", "--ignore-gpu-blocklist"],
});
const results = [];
for (const backend of (process.env.BACKENDS || "webgpu webgl2").split(" ")) {
  for (const vp of viewports) {
    const ctx = await browser.newContext({ viewport: vp.viewport, deviceScaleFactor: vp.deviceScaleFactor, isMobile: vp.isMobile, hasTouch: vp.hasTouch });
    const page = await ctx.newPage();
    const logs = [];
    page.on("console", (m) => logs.push(`${m.type()}: ${m.text()}`));
    page.on("pageerror", (e) => logs.push(`pageerror: ${e.message}`));
    const t0 = Date.now();
    await page.goto(`${base}?backend=${backend}`);
    let started = false;
    try {
      await page.waitForFunction(() => window.__antiyoy && window.__antiyoy.started, null, { timeout: 60000 });
      started = true;
    } catch (_) {}
    const startMs = Date.now() - t0;
    await page.waitForTimeout(wait);
    const file = path.join(out, `${backend}-${vp.name}.png`);
    await page.screenshot({ path: file });
    const info = await page.evaluate(async () => ({
      gpu: !!navigator.gpu,
      app: window.__antiyoy,
      sw: !!(await navigator.serviceWorker.getRegistration()),
      canvas: (() => {
        const c = document.getElementById("game");
        return c ? `${c.width}x${c.height} css ${c.clientWidth}x${c.clientHeight}` : null;
      })(),
    }));
    const errors = logs.filter((l) => /^(error|pageerror)/.test(l) || /panicked|ERROR/.test(l));
    const fps = logs.filter((l) => l.includes("frames:")).map((l) => l.replace(/.*frames: /, "").replace(/ color:.*/, ""));
    const adapter = logs.find((l) => l.includes("AdapterInfo"));
    const windowLog = logs.filter((l) => l.includes("window: physical")).map((l) => l.replace(/.*window: /, "").replace(/ color:.*/, ""));
    results.push({ backend, vp: vp.name, started, startMs, file, ...info, fps, window: windowLog, errors: errors.slice(0, 5), adapter: adapter && adapter.slice(0, 160) });
    await ctx.close();
  }
}
await browser.close();
console.log(JSON.stringify(results, null, 2));
