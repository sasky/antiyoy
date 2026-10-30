// Picks the WebGPU or WebGL2 bundle and starts the game.
// Bevy 0.20 fixes the web backend at compile time, so the build ships two wasm
// bundles; see docs/decisions.md. Force one with ?backend=webgpu|webgl2.
import { BUILD } from "./build.js";

const status = document.getElementById("status");

async function pickBackend() {
  const forced = new URLSearchParams(location.search).get("backend");
  if (forced === "webgpu" || forced === "webgl2") return forced;
  if (navigator.gpu) {
    try {
      if (await navigator.gpu.requestAdapter()) return "webgpu";
    } catch (_) {
      // fall through to WebGL2
    }
  }
  return "webgl2";
}

async function main() {
  if ("serviceWorker" in navigator) {
    navigator.serviceWorker
      .register("sw.js")
      .then(() => navigator.serviceWorker.ready)
      .then((reg) => reg.active?.postMessage({ build: BUILD }))
      .catch((e) => console.warn("service worker:", e));
  }

  const backend = await pickBackend();
  window.__antiyoy = { build: BUILD, backend, started: false };
  console.info(`antiyoy: build ${BUILD}, backend ${backend}`);

  const base = `./pkg/${BUILD}/${backend}`;
  const wasm = await import(`${base}/antiyoy.js`);
  try {
    await wasm.default({ module_or_path: `${base}/antiyoy_bg.wasm` });
  } catch (e) {
    // winit hands control to the browser's event loop by throwing; that is not a failure.
    if (!String(e).includes("Using exceptions for control flow")) {
      status.textContent = "Failed to start";
      throw e;
    }
  }
  window.__antiyoy.started = true;
  status.hidden = true;
}

main();
