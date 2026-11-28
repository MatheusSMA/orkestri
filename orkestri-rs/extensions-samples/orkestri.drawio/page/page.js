// draw.io in an Orkestri card (the package README). This page holds draw.io's editor in a frame (embed mode and its
// JSON protocol, same origin), opens the card's diagram file, writes each change back to it, and runs the ops a linked
// terminal sends (`orkestri code`), which it waits for at the package's program.
const q = new URLSearchParams(location.search);
const card = q.get('card'), folder = q.get('folder') || '', dark = q.get('theme') === 'dark';
const frame = document.getElementById('drawio');
let file = '', kind = 'xml', xml = null, timer = 0, saving = Promise.resolve(), waiters = [], asked = 0, polling = false;

const api = (path, init) => fetch(`/orkestri/${path}${path.includes('?') ? '&' : '?'}card=${encodeURIComponent(card)}`, init);
const ui = () => frame.contentWindow.orkestriUi;
const graph = () => ui().editor.graph;
const name = () => file.split(/[\\/]/).pop();
const kindOf = (f) => (/\.png$/i.test(f) ? 'png' : /\.svg$/i.test(f) ? 'svg' : 'xml');
// draw.io's answer to an action of ours: its `message` echoes the action (`ork` names it), a load's is the next load.
const ask = (action) => new Promise((resolve, reject) => {
  const ork = ++asked;
  waiters.push({ ork, event: action.action, resolve, reject });
  frame.contentWindow.postMessage(JSON.stringify({ ...action, ork }), '*');
});
const status = (message) => frame.contentWindow.postMessage(JSON.stringify({ action: 'status', message, modified: true }), '*');
const blob = async (dataUrl) => (await fetch(dataUrl)).blob();
const b64 = (bytes) => { let s = ''; for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000)); return btoa(s); };

addEventListener('message', (e) => {
  if (e.source !== frame.contentWindow || typeof e.data !== 'string') return;
  let m;
  try { m = JSON.parse(e.data); } catch { return; }
  if (m.event === 'init') return show().then(() => polling || ((polling = true), poll()), (err) => status(err.message));
  if (m.event === 'autosave' || m.event === 'save') return changed(m.xml);
  const w = waiters.find((w) => (m.message?.ork == null ? w.event === m.event : w.ork === m.message.ork));
  if (!w) return;
  waiters = waiters.filter((x) => x !== w);
  m.error ? w.reject(new Error(m.error)) : w.resolve(m);
});

// The card's file, shown: a new card's is a free name in its folder, made at its first change.
async function show() {
  const r = await api(`doc?folder=${encodeURIComponent(folder)}`);
  if (!r.ok) throw new Error(await r.text());
  file = decodeURIComponent(r.headers.get('x-file'));
  kind = kindOf(file);
  const bytes = new Uint8Array(await r.arrayBuffer());
  const text = new TextDecoder().decode(bytes);
  const content = !bytes.length ? '' : kind === 'png' ? `data:image/png;base64,${b64(bytes)}`
    : kind === 'svg' ? new DOMParser().parseFromString(text, 'image/svg+xml').documentElement.getAttribute('content') || text : text;
  await load(content);
  xml = null;
}

// `content` (diagram XML, a drawio PNG as a data address, or nothing for a blank one) in the editor, autosaved.
async function load(content) {
  const action = { action: 'load', autosave: 1, title: name() };
  content.startsWith('data:image/png') ? (action.xmlpng = content) : (action.xml = content);
  await ask(action);
}

function changed(next) {
  xml = next;
  clearTimeout(timer);
  timer = setTimeout(save, kind === 'xml' ? 300 : 1000);
}

// The diagram written to the card's file, in its kind: XML, or a PNG or an SVG that holds it (they open again).
function save() {
  clearTimeout(timer);
  const done = saving.then(async () => {
    if (xml == null) return;
    const body = kind === 'xml' ? xml : await blob((await ask({ action: 'export', format: kind === 'png' ? 'xmlpng' : 'xmlsvg' })).data);
    const r = await api('save', { method: 'POST', body });
    if (!r.ok) throw new Error(await r.text());
  });
  saving = done.catch((e) => status(`${name()}: ${e.message}`));
  return done;
}

const current = () => ui().getFileData(true, null, null, null, null, null, null, null, null, true);
const count = () => Object.values(graph().model.cells).filter((c) => c.vertex || c.edge).length;
const text = (c) => String(graph().getLabel(c) ?? '').replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim();
const below = () => { const b = graph().getBoundingBoxFromGeometry(graph().getChildCells(graph().getDefaultParent())); return b ? b.y + b.height + 40 : 20; };
const changes = async (f) => { const m = graph().model; m.beginUpdate(); try { return f(); } finally { m.endUpdate(); } };
const after = async (answer) => { xml = current(); await save(); return answer; };

// A diagram picture as a one-page PDF (draw.io has no PDF export without a server): its PNG at twice the size on white,
// deflated, drawn at the diagram's size.
async function pdf(png) {
  const img = new Image();
  img.src = png;
  await img.decode();
  const c = Object.assign(document.createElement('canvas'), { width: img.width, height: img.height });
  const x = c.getContext('2d');
  x.fillStyle = '#fff';
  x.fillRect(0, 0, c.width, c.height);
  x.drawImage(img, 0, 0);
  const rgba = x.getImageData(0, 0, c.width, c.height).data, rgb = new Uint8Array(c.width * c.height * 3);
  for (let i = 0, j = 0; i < rgba.length; i += 4) { rgb[j++] = rgba[i]; rgb[j++] = rgba[i + 1]; rgb[j++] = rgba[i + 2]; }
  const data = new Uint8Array(await new Response(new Blob([rgb]).stream().pipeThrough(new CompressionStream('deflate'))).arrayBuffer());
  const [w, h] = [img.width / 2, img.height / 2], parts = [], at = [];
  let size = 0;
  const put = (p) => { parts.push(p); size += p.length; };
  const obj = (n, dict, stream) => { at[n] = size; put(`${n} 0 obj\n${dict}\n`); if (stream) { put('stream\n'); put(stream); put('\nendstream\n'); } put('endobj\n'); };
  const draw = `q ${w} 0 0 ${h} 0 0 cm /I Do Q`;
  put('%PDF-1.4\n');
  obj(1, '<< /Type /Catalog /Pages 2 0 R >>');
  obj(2, '<< /Type /Pages /Kids [3 0 R] /Count 1 >>');
  obj(3, `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${w} ${h}] /Resources << /XObject << /I 5 0 R >> >> /Contents 4 0 R >>`);
  obj(4, `<< /Length ${draw.length} >>`, draw);
  obj(5, `<< /Type /XObject /Subtype /Image /Width ${img.width} /Height ${img.height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length ${data.length} >>`, data);
  const xref = size;
  put(`xref\n0 6\n0000000000 65535 f \n${at.slice(1).map((o) => `${String(o).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`);
  return new Blob(parts, { type: 'application/pdf' });
}

// What a linked terminal can ask (the package's AGENTS.md); `open` and `save <file>` come from the controller once it
// has made that file the card's.
const ops = {
  async open() { clearTimeout(timer); await show(); return `opened ${file} (${count()} cells)`; },
  async save(path) {
    if (path) { file = path; kind = kindOf(path); xml = current(); }
    await save();
    return `saved ${file}`;
  },
  async load(content = '') {
    if (!content.trim()) throw new Error('Usage: load <file or diagram XML>');
    await load(content);
    return after(`loaded ${count()} cells; saved to ${file}`);
  },
  async read() { return current(); },
  async cells() {
    const m = graph().model;
    return Object.values(m.cells).filter((c) => c.vertex || c.edge).map((c) => {
      const g = c.geometry || {};
      const where = c.edge ? `${c.source?.id ?? '?'}->${c.target?.id ?? '?'}` : `${g.x},${g.y} ${g.width}x${g.height}`;
      return `${c.id} ${JSON.stringify(text(c))} ${where}`;
    }).join('\n') || '(empty)';
  },
  async add(spec = '') {
    let items;
    try { items = [JSON.parse(spec)].flat(); } catch (e) { throw new Error(`Usage: add <JSON or file>: ${e.message}`); }
    const g = graph(), m = g.model, parent = g.getDefaultParent(), known = new Set();
    for (const c of items) {
      if (c.id != null && (m.getCell(String(c.id)) || known.has(String(c.id)))) throw new Error(`id ${c.id} is taken`);
      for (const end of [c.source, c.target]) {
        if (end != null && !m.getCell(String(end)) && !known.has(String(end))) throw new Error(`no cell ${end}`);
      }
      if ((c.source == null) !== (c.target == null)) throw new Error('an edge needs source and target');
      if (c.id != null) known.add(String(c.id));
    }
    const added = await changes(() => items.map((c) => {
      const id = c.id != null ? String(c.id) : null;
      if (c.source != null) {
        return g.insertEdge(parent, id, c.label ?? '', m.getCell(String(c.source)), m.getCell(String(c.target)),
          c.style ?? 'edgeStyle=orthogonalEdgeStyle;rounded=0;html=1;');
      }
      const style = c.style ?? (c.type === 'text' ? 'text;html=1;align=center;verticalAlign=middle;' : 'rounded=0;whiteSpace=wrap;html=1;');
      return g.insertVertex(parent, id, c.label ?? '', c.x ?? 0, c.y ?? 0, c.w ?? (c.type === 'text' ? 80 : 120), c.h ?? (c.type === 'text' ? 30 : 60), style);
    }));
    if (added.length) g.scrollCellToVisible(added[added.length - 1]);
    return after(`added ${added.map((c) => c.id).join(' ')}`);
  },
  async delete(...ids) {
    if (!ids.length) throw new Error('Usage: delete <id> [id…]');
    const cells = ids.map((id) => graph().model.getCell(id) ?? (() => { throw new Error(`no cell ${id}`); })());
    await changes(() => graph().removeCells(cells, true));
    return after(`deleted ${ids.join(' ')}`);
  },
  async clear() {
    const g = graph();
    await changes(() => g.model.getChildren(g.model.getRoot()).forEach((layer) => g.removeCells(g.getChildCells(layer, true, true), true)));
    return after('cleared');
  },
  async export(format) {
    const shot = (f, more) => ask({ action: 'export', format: f, border: 10, background: '#ffffff', ...more });
    if (format === 'png') return blob((await shot('xmlpng')).data);
    if (format === 'svg') return blob((await shot('xmlsvg')).data);
    if (format === 'pdf') return pdf((await shot('png', { scale: 2 })).data);
    throw new Error('Usage: export png|svg|pdf <file>');
  },
  async mermaid(source = '') {
    if (!source.trim()) throw new Error('Usage: mermaid <file or Mermaid text>');
    const xmlOf = await new Promise((resolve, reject) => ui().parseMermaidDiagram(source, null, resolve, reject));
    const added = await changes(() => ui().importXml(xmlOf, 20, below(), true));
    return after(`added ${added.length} cells from Mermaid`);
  },
  async csv(source = '') {
    if (!source.trim()) throw new Error('Usage: csv <file or draw.io CSV>');
    const added = await new Promise((resolve, reject) => ui().importCsv(source, resolve, null, true, { error: reject }));
    return after(`added ${added?.length ?? 0} cells from CSV`);
  },
};

// The ops of linked terminals, one at a time, waited for at the package's program.
async function poll() {
  for (;;) {
    let op;
    try {
      const r = await api('next');
      if (r.status === 204) continue;
      if (!r.ok) throw new Error(r.status);
      op = await r.json();
    } catch {
      await new Promise((r) => setTimeout(r, 2000));
      continue;
    }
    let ok = 1, body;
    try {
      if (!Object.hasOwn(ops, op.op)) throw new Error(`${op.op} is not offered: only ${Object.keys(ops).join(', ')}`);
      body = await ops[op.op](...op.args);
    } catch (e) {
      [ok, body] = [0, e.message || String(e)];
    }
    await api(`answer?id=${op.id}&ok=${ok}`, { method: 'POST', body }).catch(() => {});
  }
}

document.body.classList.toggle('dark', dark);
(async () => {
  // draw.io in the app's language and theme, with no Save or Exit button (every change is saved), offline (stealth:
  // nothing that needs an outside service).
  const lang = ((await api(`doc?folder=${encodeURIComponent(folder)}`, { method: 'HEAD' }).then((r) => r.headers.get('x-lang'), () => '')) || 'en').toLowerCase();
  frame.src = `/drawio/index.html?embed=1&proto=json&spin=1&noSaveBtn=1&saveAndExit=0&noExitBtn=1&stealth=1&pwa=0&libraries=1&dark=${dark ? 1 : 0}&lang=${lang === 'pt-br' ? 'pt-br' : lang.split('-')[0]}`;
})();
