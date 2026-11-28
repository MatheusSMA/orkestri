// node shots.js <scene> <t> [<t>...]: stills of scenes.html for checking (out: shots/<scene>-<t>.png, not kept).
const { chromium } = require('C:/Users/mathe/source/orkestrai/node_modules/playwright-core');
const path = require('path');
const { pathToFileURL } = require('url');
(async () => {
  const [scene, ...ts] = process.argv.slice(2);
  const b = await chromium.launch({ executablePath: 'C:/Users/mathe/AppData/Local/ms-playwright/chromium-1228/chrome-win64/chrome.exe' });
  const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
  p.on('pageerror', (e) => console.log('pageerror', e.message));
  await p.goto(pathToFileURL(path.join(__dirname, 'scenes.html')).href + `?s=${scene}&t=0`);
  await p.evaluate(() => document.fonts.ready);
  require('fs').mkdirSync(path.join(__dirname, 'shots'), { recursive: true });
  for (const t of ts) { await p.evaluate((t) => renderAt(t), +t); await p.screenshot({ path: path.join(__dirname, 'shots', `${scene}-${t}.png`) }); }
  await b.close();
})();
