// node record.js [scene...] (env ONLY=v or h for one version, CRF=n to squeeze a busy scene): renders scenes.html frame by frame (30 fps, one loop) into videos/<scene>.mp4 (H.264, no
// sound, seamless loop) and videos/<scene>.jpg (its poster), and the phones' 2:3 videos/<scene>-v.mp4 and .jpg. Needs ffmpeg on PATH and the playwright-core of
// ../../../orkestrai (any playwright-core works: change the require).
const { chromium } = require('C:/Users/mathe/source/orkestrai/node_modules/playwright-core');
const { spawn } = require('child_process');
const path = require('path');
const { pathToFileURL } = require('url');
const ALL = ['canvas', 'talk', 'notes', 'portal', 'lead', 'wire', 'music', 'themes', 'device', 'kanban', 'api', 'git', 'connect', 'simple', 'extensions'];
const FPS = 30;
(async () => {
  const scenes = process.argv.slice(2).length ? process.argv.slice(2) : ALL;
  const b = await chromium.launch({ executablePath: 'C:/Users/mathe/AppData/Local/ms-playwright/chromium-1228/chrome-win64/chrome.exe' });
  const land = await b.newPage({ viewport: { width: 1280, height: 800 } });
  // Phones get a 2:3 version (scenes.html &v=1: a camera follows the action), 720 x 1080.
  const tall = await b.newPage({ viewport: { width: 600, height: 900 }, deviceScaleFactor: 1.2 });
  const passes = process.env.ONLY === 'v' ? [[tall, '-v', '&v=1']] : process.env.ONLY === 'h' ? [[land, '', '']] : [[land, '', ''], [tall, '-v', '&v=1']];
  for (const [p, suffix, q] of passes) for (const s of scenes) {
    p.on('pageerror', (e) => console.log('pageerror', e.message));
    await p.goto(pathToFileURL(path.join(__dirname, 'scenes.html')).href + `?s=${s}&t=0${q}`);
    await p.evaluate(() => document.fonts.ready);
    const P = await p.evaluate(() => window.period);
    const out = path.join(__dirname, 'videos', `${s}${suffix}.mp4`);
    const ff = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', String(FPS), '-c:v', 'png', '-i', '-', '-an', '-c:v', 'libx264',
      '-preset', 'slow', '-crf', process.env.CRF || '24', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', out], { stdio: ['pipe', 'inherit', 'inherit'] });
    const n = Math.round(P * FPS);
    for (let i = 0; i < n; i++) {
      await p.evaluate((t) => renderAt(t), i / FPS);
      const png = await p.screenshot({ type: 'png' });
      if (!ff.stdin.write(png)) await new Promise((r) => ff.stdin.once('drain', r));
      if (i === Math.round(n * 0.55)) await p.screenshot({ path: path.join(__dirname, 'videos', `${s}${suffix}.jpg`), type: 'jpeg', quality: 82 });
    }
    ff.stdin.end();
    await new Promise((r) => ff.on('close', r));
    console.log(s + suffix, n, 'frames');
  }
  await b.close();
})();
