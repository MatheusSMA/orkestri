// Impressão 3D in an Orkestri card (owner request 2026-11-29, BUGS #399): the model an agent writes into the workspace's
// folder (STL, OBJ, 3MF, GLB), shown live and re-read whenever the file changes, with its unsupported overhangs in red;
// a G-code's layers one by one; the printer (Klipper's Moonraker: status, upload, print, camera). Agents drive it with
// `orkestri portal eval "Impressão 3D" "ork.…"`.
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { STLLoader } from 'three/addons/loaders/STLLoader.js';
import { OBJLoader } from 'three/addons/loaders/OBJLoader.js';
import { ThreeMFLoader } from 'three/addons/loaders/3MFLoader.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

const q = new URLSearchParams(location.search);
const card = q.get('card') || 'default';
const files = q.get('files') || '';
const store = (k, v) => { try { if (v === undefined) return localStorage.getItem(`print3d:${card}:${k}`); localStorage.setItem(`print3d:${card}:${k}`, v); } catch (e) { return null; } };
const $ = (id) => document.getElementById(id);
const BED = { x: 220, y: 220, z: 250 }; // Creality K1C

// ---- the scene (Z up, millimetres, the bed at z = 0) ----
const view = $('view');
const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
renderer.setPixelRatio(devicePixelRatio);
view.appendChild(renderer.domElement);
const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(40, 1, 0.5, 5000);
camera.up.set(0, 0, 1);
camera.position.set(260, -300, 240);
const controls = new OrbitControls(camera, renderer.domElement);
controls.target.set(0, 0, 20);
scene.add(new THREE.HemisphereLight(0xffffff, 0x404050, 2.2));
const sun = new THREE.DirectionalLight(0xffffff, 1.6);
sun.position.set(150, -200, 400);
scene.add(sun);
const grid = new THREE.GridHelper(BED.x, 22, 0x5a5a62, 0x3a3a40);
grid.rotation.x = Math.PI / 2;
scene.add(grid);
const plate = new THREE.Mesh(new THREE.PlaneGeometry(BED.x, BED.y), new THREE.MeshBasicMaterial({ color: 0x2a2a30, transparent: true, opacity: 0.6 }));
plate.position.z = -0.05;
scene.add(plate);
let model = null, gcode = null, info = null;
function resize() {
  const w = view.clientWidth, h = view.clientHeight;
  renderer.setSize(w, h, false);
  camera.aspect = w / Math.max(h, 1);
  camera.updateProjectionMatrix();
}
new ResizeObserver(resize).observe(view);
resize();
renderer.setAnimationLoop(() => { controls.update(); renderer.render(scene, camera); });

// ---- the model ----
const OVERHANG = Math.cos((45 * Math.PI) / 180); // faces steeper than 45° from vertical, facing down
function geometryOf(object) {
  const parts = [];
  object.updateMatrixWorld(true);
  object.traverse((o) => { if (o.isMesh) { const g = o.geometry.clone().applyMatrix4(o.matrixWorld); parts.push(g.index ? g.toNonIndexed() : g); } });
  const total = parts.reduce((n, g) => n + g.attributes.position.count, 0);
  const pos = new Float32Array(total * 3);
  let at = 0;
  for (const g of parts) { pos.set(g.attributes.position.array, at); at += g.attributes.position.array.length; }
  const out = new THREE.BufferGeometry();
  out.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  return out;
}
/// Facts of a geometry already on the bed: size, volume, triangles, overhang area, open edges.
function measure(geo) {
  const p = geo.attributes.position.array;
  const box = new THREE.Box3().setFromBufferAttribute(geo.attributes.position);
  const a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3(), n = new THREE.Vector3();
  let volume = 0, area = 0, over = 0;
  const colors = new Float32Array(p.length);
  const edges = new Map();
  const key = (i) => `${p[i].toFixed(3)},${p[i + 1].toFixed(3)},${p[i + 2].toFixed(3)}`;
  for (let i = 0; i < p.length; i += 9) {
    a.set(p[i], p[i + 1], p[i + 2]); b.set(p[i + 3], p[i + 4], p[i + 5]); c.set(p[i + 6], p[i + 7], p[i + 8]);
    volume += a.dot(b.clone().cross(c)) / 6;
    n.subVectors(b, a).cross(c.clone().sub(a));
    const s = n.length() / 2;
    area += s;
    n.normalize();
    const low = Math.min(a.z, b.z, c.z);
    const bad = n.z < -OVERHANG && low > box.min.z + 0.3;
    if (bad) over += s;
    for (let k = 0; k < 9; k += 3) { colors[i + k] = bad ? 1 : 0.62; colors[i + k + 1] = bad ? 0.27 : 0.66; colors[i + k + 2] = bad ? 0.23 : 0.72; }
    for (const [u, v] of [[i, i + 3], [i + 3, i + 6], [i + 6, i]]) { const e = [key(u), key(v)].sort().join('|'); edges.set(e, (edges.get(e) || 0) + 1); }
  }
  let open = 0;
  for (const count of edges.values()) if (count !== 2) open++;
  const size = box.getSize(new THREE.Vector3());
  return { colors, size, volume: Math.abs(volume), area, over, triangles: p.length / 9, open };
}
function place(geo) {
  geo.computeBoundingBox();
  const bb = geo.boundingBox;
  geo.translate(-(bb.min.x + bb.max.x) / 2, -(bb.min.y + bb.max.y) / 2, -bb.min.z);
  return geo;
}
function showModel(geo, name) {
  place(geo);
  const m = measure(geo);
  geo.setAttribute('color', new THREE.BufferAttribute(m.colors, 3));
  geo.computeVertexNormals();
  if (model) { scene.remove(model); model.geometry.dispose(); }
  model = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.65, metalness: 0.05, side: THREE.DoubleSide }));
  scene.add(model);
  info = { name, ...m };
  const fits = m.size.x <= BED.x && m.size.y <= BED.y && m.size.z <= BED.z;
  $('name').textContent = name;
  $('facts').textContent = `${m.size.x.toFixed(1)} × ${m.size.y.toFixed(1)} × ${m.size.z.toFixed(1)} mm · ${(m.volume / 1000).toFixed(1)} cm³ · balanço ${(100 * m.over / Math.max(m.area, 1)).toFixed(1)}%${m.open ? ' · malha aberta' : ''}${fits ? '' : ' · não cabe na K1C'}`;
  $('empty').style.display = 'none';
  $('legend').style.display = m.over > 0 ? 'block' : 'none';
  if (!showModel.framed) { frame(m.size); showModel.framed = true; }
}
function frame(size) {
  const r = Math.max(size.x, size.y, size.z, 20);
  controls.target.set(0, 0, size.z / 2);
  camera.position.set(r * 1.6, -r * 1.9, r * 1.3 + size.z / 2);
}
async function parseModel(buffer, name) {
  const ext = name.toLowerCase().split('.').pop();
  if (ext === 'stl') return new STLLoader().parse(buffer);
  if (ext === 'obj') return geometryOf(new OBJLoader().parse(new TextDecoder().decode(buffer)));
  if (ext === '3mf') return geometryOf(new ThreeMFLoader().parse(buffer));
  if (ext === 'glb' || ext === 'gltf') return geometryOf((await new GLTFLoader().parseAsync(buffer, '')).scene);
  throw new Error(`formato não suportado: .${ext}`);
}

// ---- G-code: its extruding moves, layer by layer ----
const TYPE_COLORS = { 'outer wall': 0xff9f0a, 'inner wall': 0xffd60a, 'sparse infill': 0xbf5af2, 'internal solid infill': 0xff375f, 'top surface': 0xff453a, 'bottom surface': 0x64d2ff, support: 0x30d158, 'support interface': 0x66d4a0, bridge: 0x5e5ce6, skirt: 0x8e8e93, brim: 0x8e8e93 };
function parseGcode(text) {
  const layers = [];
  let x = 0, y = 0, z = 0, e = 0, rel = false, relE = false, type = '', cur = null, time = '', filament = '';
  const color = new THREE.Color();
  for (const raw of text.split('\n')) {
    const line = raw.trim();
    if (line.startsWith(';')) {
      const t = line.match(/^;\s*TYPE:\s*(.+)$/i); if (t) type = t[1].trim().toLowerCase();
      const tm = line.match(/estimated printing time.*?=\s*(.+)$/i); if (tm && !time) time = tm[1];
      const fl = line.match(/filament used \[g\]\s*=\s*(.+)$/i); if (fl && !filament) filament = fl[1];
      continue;
    }
    const code = line.split(';')[0];
    if (/^G9[01]\b/.test(code)) { rel = code.startsWith('G91'); continue; }
    if (/^M8[23]\b/.test(code)) { relE = code.startsWith('M83'); continue; }
    if (!/^G[0123]\b/.test(code)) continue;
    const v = (k) => { const m = code.match(new RegExp(`${k}(-?[\\d.]+)`)); return m ? parseFloat(m[1]) : null; };
    const nx = v('X'), ny = v('Y'), nz = v('Z'), ne = v('E');
    const tx = nx === null ? x : rel ? x + nx : nx, ty = ny === null ? y : rel ? y + ny : ny, tz = nz === null ? z : rel ? z + nz : nz;
    const extrudes = ne !== null && (relE ? ne > 0 : ne > e);
    if (ne !== null) e = relE ? e + ne : ne;
    if (extrudes && (tx !== x || ty !== y)) {
      if (!cur || Math.abs(cur.z - tz) > 1e-4) { cur = { z: tz, pos: [], col: [] }; layers.push(cur); }
      color.setHex(TYPE_COLORS[type] ?? 0xff9f0a);
      cur.pos.push(x, y, z, tx, ty, tz);
      cur.col.push(color.r, color.g, color.b, color.r, color.g, color.b);
    }
    x = tx; y = ty; z = tz;
  }
  return { layers, time, filament };
}
function showGcode(parsed, name) {
  if (gcode) { scene.remove(gcode.group); gcode.group.traverse((o) => o.geometry && o.geometry.dispose()); }
  const group = new THREE.Group();
  const bounds = new THREE.Box3();
  for (const l of parsed.layers) {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(l.pos, 3));
    g.setAttribute('color', new THREE.Float32BufferAttribute(l.col, 3));
    g.computeBoundingBox(); bounds.union(g.boundingBox);
    group.add(new THREE.LineSegments(g, new THREE.LineBasicMaterial({ vertexColors: true })));
  }
  // G-code is in the bed's coordinates (0..220): centred like the model.
  const c = bounds.getCenter(new THREE.Vector3());
  group.position.set(-c.x, -c.y, 0);
  scene.add(group);
  gcode = { group, name, ...parsed };
  const n = parsed.layers.length;
  $('layer').max = String(Math.max(n, 1));
  $('layer').value = String(n);
  layer(n);
  $('facts').textContent = `${n} camadas${parsed.time ? ' · ' + parsed.time : ''}${parsed.filament ? ' · ' + parsed.filament + ' g' : ''}`;
  $('name').textContent = name;
  $('empty').style.display = 'none';
  if (!showModel.framed) { frame(bounds.getSize(new THREE.Vector3())); showModel.framed = true; }
}
function layer(n) {
  if (!gcode) return;
  gcode.group.children.forEach((line, i) => {
    line.visible = i < n;
    line.material.opacity = i === n - 1 ? 1 : 0.55;
    line.material.transparent = i !== n - 1;
  });
  const z = gcode.layers[n - 1] ? gcode.layers[n - 1].z.toFixed(2) : '0';
  $('layerText').textContent = `Camada ${n} de ${gcode.layers.length} · z ${z} mm`;
}
$('layer').addEventListener('input', (ev) => layer(parseInt(ev.target.value, 10)));

// ---- tabs ----
let tab = 'model';
function show(which) {
  tab = which;
  for (const t of ['model', 'gcode', 'printer']) $(`tab-${t}`).classList.toggle('on', t === which);
  if (model) model.visible = which === 'model' || (which === 'gcode' && !gcode);
  if (gcode) gcode.group.visible = which === 'gcode';
  $('layers').style.display = which === 'gcode' && gcode ? 'flex' : 'none';
  if ($('steps')) $('steps').style.display = which === 'model' && steps.length > 1 ? 'flex' : 'none';
  $('legend').style.display = which === 'model' && info && info.over > 0 ? 'block' : 'none';
  $('printer').style.display = which === 'printer' ? 'block' : 'none';
  $('slice').style.display = which === 'gcode' ? 'flex' : 'none';
  $('printGo').disabled = !(gcode && moon());
  if (which === 'model' && info) $('name').textContent = info.name;
  if (which === 'gcode' && gcode) { $('name').textContent = gcode.name; layer(parseInt($('layer').value, 10)); }
}
for (const t of ['model', 'gcode', 'printer']) $(`tab-${t}`).onclick = () => show(t);

// ---- files of the workspace's folder, watched ----
const watched = { model: null, gcode: null };
const stamps = {};
async function read(name) {
  if (!files) throw new Error('este card não tem a pasta do espaço (abra-o com orkestri app "Impressão 3D")');
  const r = await fetch(files + name.split(/[\\/]/).map(encodeURIComponent).join('/'), { cache: 'no-store' });
  if (!r.ok) throw new Error(`${name}: ${r.status}`);
  return new Uint8Array(await r.arrayBuffer());
}
function stampOf(bytes) {
  let h = bytes.length;
  const step = Math.max(1, Math.floor(bytes.length / 4096));
  for (let i = 0; i < bytes.length; i += step) h = (h * 31 + bytes[i]) | 0;
  return h;
}
async function load(name, force) {
  const bytes = await read(name);
  const stamp = stampOf(bytes);
  if (!force && stamps[name] === stamp) return null;
  stamps[name] = stamp;
  if (/\.(gcode|gco|g)$/i.test(name)) {
    watched.gcode = name; store('gcode', name);
    showGcode(parseGcode(new TextDecoder().decode(bytes)), name);
    show('gcode');
    return `${gcode.layers.length} camadas`;
  }
  watched.model = name; store('model', name);
  const geo = await parseModel(bytes.buffer, name);
  step(geo, name);
  showModel(geo, name);
  show('model');
  return summary();
}

// ---- Steps: every version of the model the agent saves is a step the person can go back to (BUGS #409) ----
const steps = [];
let at = -1;
function step(geo, name) {
  if (steps.length && steps[steps.length - 1].name !== name) steps.length = 0;
  steps.push({ geo: geo.clone(), name, note: '', time: new Date().toLocaleTimeString().slice(0, 5) });
  if (steps.length > 60) steps.shift();
  at = steps.length - 1;
  drawSteps();
}
function goTo(i) {
  if (!steps[i]) return 'sem esse passo';
  at = i;
  showModel(steps[i].geo.clone(), steps[i].name);
  show('model');
  drawSteps();
  return `passo ${i + 1} de ${steps.length}${steps[i].note ? ': ' + steps[i].note : ''}`;
}
function drawSteps() {
  const box = $('steps');
  box.style.display = steps.length > 1 && tab === 'model' ? 'flex' : 'none';
  box.innerHTML = '<span class="label">Passos</span>';
  steps.forEach((s, i) => {
    const b = document.createElement('button');
    b.textContent = i + 1;
    b.title = `${s.time}${s.note ? ' · ' + s.note : ''}`;
    if (i === at) b.className = 'on';
    b.onclick = () => goTo(i);
    box.appendChild(b);
  });
  const note = document.createElement('span');
  note.className = 'note';
  note.textContent = steps[at] && steps[at].note ? steps[at].note : (at === steps.length - 1 ? 'ao vivo' : steps[at] ? steps[at].time : '');
  box.appendChild(note);
  const play = document.createElement('button');
  play.textContent = '▶';
  play.title = 'Rever do começo';
  play.onclick = replay;
  box.appendChild(play);
  box.scrollLeft = box.scrollWidth;
}
async function replay() {
  for (let i = 0; i < steps.length; i++) { goTo(i); await new Promise((r) => setTimeout(r, 700)); }
  return `${steps.length} passos`;
}
setInterval(async () => {
  for (const name of [watched.model, watched.gcode].filter(Boolean)) {
    try { await load(name, false); } catch (e) { /* the file is being written: next time */ }
  }
}, 1200);
for (const k of ['model', 'gcode']) { const n = store(k); if (n) load(n, true).catch(() => {}); }

function summary() {
  if (!info) return 'nenhum modelo';
  const s = info.size;
  return `${info.name}: ${s.x.toFixed(1)} x ${s.y.toFixed(1)} x ${s.z.toFixed(1)} mm, ${(info.volume / 1000).toFixed(2)} cm3, ${info.triangles} triangulos, `
    + `balanco sem apoio ${(100 * info.over / Math.max(info.area, 1)).toFixed(1)}% da area, ${info.open ? info.open + ' arestas abertas (malha nao fechada)' : 'malha fechada'}, `
    + `${s.x <= BED.x && s.y <= BED.y && s.z <= BED.z ? 'cabe' : 'NAO cabe'} na mesa da K1C (220 x 220 x 250)`;
}
/// The overhang of each of the six resting faces: the orientation with the least to support first.
function orientations() {
  if (!model) return 'nenhum modelo';
  const turns = { 'como esta': [0, 0, 0], 'de cabeca para baixo': [Math.PI, 0, 0], 'deitado em +X': [0, Math.PI / 2, 0], 'deitado em -X': [0, -Math.PI / 2, 0], 'deitado em +Y': [-Math.PI / 2, 0, 0], 'deitado em -Y': [Math.PI / 2, 0, 0] };
  const out = [];
  for (const [label, [rx, ry, rz]] of Object.entries(turns)) {
    const g = model.geometry.clone();
    g.applyMatrix4(new THREE.Matrix4().makeRotationFromEuler(new THREE.Euler(rx, ry, rz)));
    const m = measure(place(g));
    out.push({ label, over: m.over / Math.max(m.area, 1), z: m.size.z });
    g.dispose();
  }
  out.sort((a, b) => a.over - b.over || a.z - b.z);
  return out.map((o) => `${o.label}: balanco ${(100 * o.over).toFixed(1)}%, altura ${o.z.toFixed(1)} mm`).join('\n');
}

// ---- the printer: Klipper's Moonraker ----
const moon = () => (store('moon') || '').replace(/\/+$/, '');
$('moon').value = store('moon') || '';
$('camUrl').value = store('cam') || '';
function camera_() { const u = store('cam'); $('cam').style.display = u ? 'block' : 'none'; if (u && $('cam').src !== u) $('cam').src = u; }
camera_();
$('saveMoon').onclick = () => { store('moon', $('moon').value.trim()); store('cam', $('camUrl').value.trim()); camera_(); status().then((s) => ($('pstatus').textContent = s)); };
async function status() {
  if (!moon()) return 'Sem impressora configurada.';
  try {
    const r = await fetch(`${moon()}/printer/objects/query?print_stats&display_status&extruder&heater_bed&virtual_sdcard`);
    const s = (await r.json()).result.status;
    const p = s.print_stats || {};
    return `${p.state || '?'}${p.filename ? ' · ' + p.filename : ''} · ${Math.round(100 * ((s.display_status || {}).progress || 0))}%`
      + ` · bico ${Math.round((s.extruder || {}).temperature || 0)}/${Math.round((s.extruder || {}).target || 0)}°C · mesa ${Math.round((s.heater_bed || {}).temperature || 0)}/${Math.round((s.heater_bed || {}).target || 0)}°C`;
  } catch (e) {
    return `A impressora não respondeu (${e.message}). Se ela estiver ligada, o Moonraker pode estar recusando esta página: o agente fala com ela pelo terminal (curl).`;
  }
}
setInterval(async () => { if (tab === 'printer' && moon()) $('pstatus').textContent = await status(); }, 3000);
async function print(name) {
  if (!moon()) throw new Error('configure a impressora antes (aba Impressora ou ork.printer(url, camera))');
  const bytes = await read(name);
  const form = new FormData();
  form.append('file', new Blob([bytes]), name.split(/[\\/]/).pop());
  const up = await fetch(`${moon()}/server/files/upload`, { method: 'POST', body: form });
  if (!up.ok) throw new Error(`envio recusado: ${up.status}`);
  const start = await fetch(`${moon()}/printer/print/start?filename=${encodeURIComponent(name.split(/[\\/]/).pop())}`, { method: 'POST' });
  if (!start.ok) throw new Error(`impressão recusada: ${start.status}`);
  show('printer');
  return `imprimindo ${name}`;
}

// ---- the agent, in the card (owner request 2026-11-29, BUGS #415): what the person writes goes to the terminal linked to
// the card (Orkestri types it there); the agent answers in .orkestri/cards/<card>.md, read here like the model ----
const chat = (() => { try { return JSON.parse(store('chat') || '[]'); } catch (e) { return []; } })();
function say(who, text) {
  chat.push({ who, text: String(text) });
  if (chat.length > 60) chat.shift();
  store('chat', JSON.stringify(chat));
  drawChat();
}
function drawChat() {
  const box = $('msgs');
  box.innerHTML = '';
  if (!chat.length) say_hint(box);
  for (const m of chat) { const d = document.createElement('div'); d.className = `msg ${m.who}`; d.textContent = m.text; box.appendChild(d); }
  box.scrollTop = box.scrollHeight;
}
function say_hint(box) { const d = document.createElement('div'); d.className = 'msg info'; d.textContent = 'Converse com o agente do terminal ligado a este card: ele modela, escolhe as configurações e fatia.'; box.appendChild(d); }
function send(text, shown) {
  text = String(text || '').trim();
  if (!text) return false;
  say('me', shown || text);
  const post = window.chrome && window.chrome.webview ? (m) => window.chrome.webview.postMessage(m) : window.ipc ? (m) => window.ipc.postMessage(m) : null;
  if (!post) { say('info', 'Este card só conversa dentro do Orkestri.'); return false; }
  if (store('reply') === null) store('reply', '');
  post(`orkestri:say:${text}`);
  return true;
}
$('askGo').onclick = () => { if (send($('askText').value)) $('askText').value = ''; };
$('askText').addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); $('askGo').onclick(); } });
const replyFile = `.orkestri/cards/${card}.md`;
setInterval(async () => {
  if (!files) return;
  try {
    const bytes = await read(replyFile);
    const stamp = String(stampOf(bytes));
    const old = store('reply');
    if (old === stamp) return;
    store('reply', stamp);
    // An answer there before this card ever asked (null) is an old one: kept, not shown.
    if (old !== null) say('agent', new TextDecoder().decode(bytes).trim());
  } catch (e) { /* no answer yet */ }
}, 1200);
document.body.classList.toggle('closed', store('side') === 'closed');
$('toggle').onclick = () => { const closed = document.body.classList.toggle('closed'); store('side', closed ? 'closed' : 'open'); };
drawChat();

// ---- slicing without OrcaSlicer's window: the agent runs its engine from the command line on the settings chosen ----
const PROCESS = { '0.12': '0.12mm Fine', '0.16': '0.16mm Optimal', '0.20': '0.20mm Standard', '0.24': '0.24mm Draft' };
$('sliceGo').onclick = () => {
  if (!watched.model) { say('info', 'Nenhum modelo aberto para fatiar.'); return; }
  const v = (id) => $(id).value;
  const model = watched.model, out = model.replace(/\.[^.\/]+$/, '') + '.gcode';
  const support = v('s-support');
  const over = { type: 'process', name: 'orkestri', from: 'User', inherits: `${PROCESS[v('s-layer')]} @Creality K1C`, compatible_printers: ['Creality K1C 0.4 nozzle'],
    layer_height: v('s-layer'), sparse_infill_density: `${v('s-infill')}%`, wall_loops: v('s-walls'), enable_support: support === 'none' ? '0' : '1', ...(support === 'none' ? {} : { support_type: support }) };
  const shown = `Fatiar ${model}: camada ${v('s-layer')} mm, preenchimento ${v('s-infill')}%, ${v('s-walls')} paredes, suporte ${$('s-support').selectedOptions[0].text}, ${v('s-filament')}`;
  send([
    `Slice ${model} for the Creality K1C (0.4 nozzle) with OrcaSlicer's engine, without opening its window:`,
    `1. Write .orkestri/print3d-process.json: ${JSON.stringify(over)}`,
    `2. The exe: orkestri code "OrcaSlicer" path; its profiles are resources/profiles/Creality beside it. Run it and wait for it to end (PowerShell: Start-Process -Wait -WindowStyle Hidden; it returns at once otherwise) with: --slice 0 --load-settings "<profiles>/machine/Creality K1C 0.4 nozzle.json;.orkestri/print3d-process.json" --load-filaments "<profiles>/filament/Creality Generic ${v('s-filament')} @K1-all.json" --outputdir .orkestri/slice "${model}"`,
    `3. Move .orkestri/slice/plate_1.gcode to ${out}, then orkestri portal eval "Impressão 3D" "ork.open('${out}')" and answer the time and filament it estimates.`,
  ].join('\n'), shown);
};
let armed = 0;
$('printGo').onclick = async () => {
  if (!gcode) return;
  if (Date.now() - armed > 4000) { armed = Date.now(); $('printGo').textContent = 'Confirmar: imprimir'; setTimeout(() => ($('printGo').textContent = 'Imprimir'), 4000); return; }
  armed = 0;
  $('printGo').textContent = 'Imprimir';
  try { say('info', await print(gcode.name)); } catch (e) { say('info', e.message); }
};

// What agents call; each answers a short text.
window.ork = {
  open: (name) => load(name, true),
  summary,
  orientations,
  layer: (n) => { show('gcode'); $('layer').value = String(n); layer(n); return $('layerText').textContent; },
  view: (which) => { show(which); return which; },
  printer: (url, cam) => { store('moon', url || ''); if (cam !== undefined) store('cam', cam); $('moon').value = url || ''; $('camUrl').value = store('cam') || ''; camera_(); return status(); },
  status,
  print,
  files: () => files || '(sem pasta)',
  // Steps: what each saved version did (the person reads it under the step), going back, replaying them all.
  note: (text) => { if (!steps.length) return 'nenhum passo ainda'; steps[steps.length - 1].note = String(text || ''); drawSteps(); return `passo ${steps.length}: ${text}`; },
  steps: () => steps.map((s, i) => `${i + 1} ${s.time} ${s.note}`).join(String.fromCharCode(10)) || 'nenhum passo ainda',
  step: (n) => goTo(n - 1),
  replay,
  // The chat: an answer written here instead of the reply file, and what Orkestri says when it could not deliver.
  reply: (text) => { say('agent', text); return 'ok'; },
  heard: (text) => { say('info', text); return 'ok'; },
};
