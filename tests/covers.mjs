// The invented sleeves as PNG, made once.
import { createRequire } from 'node:module'; import { mkdirSync, existsSync, writeFileSync } from 'node:fs'; import { cover } from './fake-spotify.mjs';
export async function covers(dir) {
  if (existsSync(dir + '/211.png')) return; mkdirSync(dir, { recursive: true }); const { chromium } = createRequire(import.meta.url)('playwright'), b = await chromium.launch(), p = await b.newPage({ viewport: { width: 640, height: 640 } });
  for (const n of [...Array(12).keys(), ...Array(12).keys().map(i => 100 + i), ...Array(12).keys().map(i => 200 + i)]) { await p.setContent('<style>*{margin:0}svg{display:block}</style>' + cover(n)); writeFileSync(`${dir}/${n}.png`, await p.screenshot()); } await b.close();
}
