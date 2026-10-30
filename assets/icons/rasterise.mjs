// Renders assets/icons/svg/*.svg white on transparent at 48 px (@2x) and 72 px (@3x)
// into assets/icons/png/. Needs Playwright:
//   PLAYWRIGHT_DIR=/Users/cam/Sasky/astro node assets/icons/rasterise.mjs
import { createRequire } from 'node:module';
import { readdirSync, readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const dir = process.env.PLAYWRIGHT_DIR;
if (!dir) throw new Error('set PLAYWRIGHT_DIR to a directory with node_modules/playwright');
const { chromium } = createRequire(join(dir, 'package.json'))('playwright');

const out = join(here, 'png');
mkdirSync(out, { recursive: true });
const browser = await chromium.launch();
const page = await browser.newPage();
for (const file of readdirSync(join(here, 'svg')).filter((f) => f.endsWith('.svg')).sort()) {
  const name = file.slice(0, -4);
  const svg = readFileSync(join(here, 'svg', file), 'utf8').replaceAll('currentColor', '#fff');
  for (const [suffix, px] of [['@2x', 48], ['@3x', 72]]) {
    await page.setViewportSize({ width: px, height: px });
    await page.setContent(
      `<body style="margin:0;background:transparent"><div style="width:${px}px;height:${px}px">${svg.replace('width="24" height="24"', `width="${px}" height="${px}"`)}</div></body>`,
    );
    const png = await page.screenshot({ omitBackground: true, clip: { x: 0, y: 0, width: px, height: px } });
    writeFileSync(join(out, `${name}${suffix}.png`), png);
  }
}
await browser.close();
console.log('rasterised into', out);
