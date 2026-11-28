// node look.js: screenshots of index.html down the page (shots/page-NN.png, not kept).
const { chromium } = require('C:/Users/mathe/source/orkestrai/node_modules/playwright-core');
const path = require('path');
const { pathToFileURL } = require('url');
(async () => {
  const w = +(process.argv[2] || 1440), h = +(process.argv[3] || 900);
  const b = await chromium.launch({ executablePath: 'C:/Users/mathe/AppData/Local/ms-playwright/chromium-1228/chrome-win64/chrome.exe' });
  const p = await b.newPage({ viewport: { width: w, height: h } });
  p.on('pageerror', (e) => console.log('pageerror', e.message));
  await p.goto(pathToFileURL(path.join(__dirname, 'index.html')).href);
  await p.waitForTimeout(2200);
  const H = await p.evaluate(() => document.documentElement.scrollHeight);
  console.log('height', H);
  let i = 0;
  for (let y = 0; y < H; y += h - 100) {
    await p.evaluate((y) => window.scrollTo({ top: y, behavior: 'instant' }), y);
    await p.waitForTimeout(1400);
    await p.screenshot({ path: path.join(__dirname, 'shots', `page-${w}-${String(i++).padStart(2, '0')}.png`) });
  }
  await b.close();
})();
