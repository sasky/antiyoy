// Fast-tap probe (decisions V16): taps the phone MENU button 4× each three ways (Playwright's
// touchscreen.tap, which sends touchStart and touchEnd together; CDP start+end awaited; CDP
// start, 120 ms, end) and prints how many `ui: button MENU` lines each produced. Any default
// bundle served by pwa/serve.sh.
//
//   PLAYWRIGHT_DIR=<dir with node_modules/playwright> node pwa/tools/fasttap.mjs
//
// Optional env: BACKEND=webgpu|webgl2 (default webgl2), URL (default http://127.0.0.1:8080/).
import { createRequire } from "node:module";
import path from "node:path";
const require = createRequire(import.meta.url);
const pw = require(process.env.PLAYWRIGHT_DIR ? path.join(process.env.PLAYWRIGHT_DIR, "node_modules/playwright") : "playwright");
const backend = process.env.BACKEND || "webgl2";
const url = new URL(process.env.URL || "http://127.0.0.1:8080/");
url.searchParams.set("backend", backend);
const browser = await pw.chromium.launch({ channel: "chrome", headless: true, args: ["--enable-unsafe-webgpu", "--enable-features=WebGPU", "--ignore-gpu-blocklist"] });
const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, isMobile: true, hasTouch: true });
const page = await ctx.newPage();
const logs = [];
page.on("console", (m) => logs.push(m.text().replace(/ color:.*/, "")));
await page.goto(url.href);
await page.waitForFunction(() => window.__antiyoy && window.__antiyoy.started, null, { timeout: 60000 });
await page.waitForTimeout(6000);
const cdp = await ctx.newCDPSession(page);
const menu = { x: 352, y: 38 };
const count = () => logs.filter((l) => /ui: button MENU/.test(l)).length;
const results = {};
const trial = async (name, fn) => {
  const before = count();
  await fn();
  await page.waitForTimeout(800);
  results[name] = count() - before;
};
const cdpTap = async (gapMs) => {
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: menu.x, y: menu.y }] });
  if (gapMs) await page.waitForTimeout(gapMs);
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
};
for (let i = 0; i < 4; i++) {
  await trial(`playwright touchscreen.tap #${i + 1}`, () => page.touchscreen.tap(menu.x, menu.y));
  await trial(`cdp start+end, no gap #${i + 1}`, () => cdpTap(0));
  await trial(`cdp start, 120 ms, end #${i + 1}`, () => cdpTap(120));
}
console.log(JSON.stringify({ backend, results, menuLogs: logs.filter((l) => /ui: |hud: layout/.test(l)).slice(-30) }, null, 2));
await browser.close();
