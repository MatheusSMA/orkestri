// node shotsv.js <scene> <t>...: stills of the phone (2:3) version (shots/<scene>-v-<t>.png).
const { chromium } = require('C:/Users/mathe/source/orkestrai/node_modules/playwright-core');
const path = require('path');
const { pathToFileURL } = require('url');
(async () => {
  const [scene, ...ts] = process.argv.slice(2);
  const b = await chromium.launch({ executablePath: 'C:/Users/mathe/AppData/Local/ms-playwright/chromium-1228/chrome-win64/chrome.exe' });
  const p = await b.newPage({ viewport: { width: 600, height: 900 } });
  p.on('pageerror', (e) => console.log('pageerror', e.message));
  await p.goto(pathToFileURL(path.join(__dirname, 'scenes.html')).href + `?s=${scene}&t=0&v=1`);
  await p.evaluate(() => document.fonts.ready);
  for (const t of ts) { await p.evaluate((t) => renderAt(t), +t); await p.screenshot({ path: path.join(__dirname, 'shots', `${scene}-v-${t}.png`) }); }
  await b.close();
})();
