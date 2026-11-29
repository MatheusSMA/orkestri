// Excalidraw in an Orkestri card (owner request 2026-11-29, BUGS #396). Each card keeps its drawing in this page's
// storage under its own id (`?card=`); linked agents drive it through `orkestri portal eval "Excalidraw" "ork.…"`.
const { Excalidraw, convertToExcalidrawElements, exportToBlob, exportToSvg, serializeAsJSON } = ExcalidrawLib;
const card = new URLSearchParams(location.search).get('card') || 'default';
const KEY = 'orkestri-excalidraw:' + card;
let api = null;
let saved = null;
try { saved = JSON.parse(localStorage.getItem(KEY)); } catch (e) { saved = null; }
const dark = matchMedia('(prefers-color-scheme: dark)').matches;
let timer = 0;
function App() {
  return React.createElement(Excalidraw, {
    excalidrawAPI: (a) => { api = a; },
    initialData: saved ? { elements: saved.elements || [], appState: { viewBackgroundColor: (saved.appState || {}).viewBackgroundColor }, files: saved.files || {} } : null,
    theme: dark ? 'dark' : 'light',
    onChange: (elements, appState, files) => {
      clearTimeout(timer);
      timer = setTimeout(() => { try { localStorage.setItem(KEY, serializeAsJSON(elements, appState, files, 'local')); } catch (e) {} }, 400);
    },
  });
}
ReactDOM.createRoot(document.getElementById('app')).render(React.createElement(App));

const live = () => api.getSceneElements();
const show = (els) => { try { api.scrollToContent(els, { fitToContent: true, animate: true }); } catch (e) {} };
// What agents call. Every call answers something short to print.
window.ork = {
  // Shapes from Excalidraw's element skeletons, added in one step; answers their ids.
  // { type: "rectangle"|"ellipse"|"diamond", x, y, width, height, label: { text }, backgroundColor, strokeColor, id }
  // { type: "text", x, y, text, fontSize }  { type: "arrow", x, y, start: { id }, end: { id }, label: { text } }
  add(skeleton) {
    const list = Array.isArray(skeleton) ? skeleton : [skeleton];
    const els = convertToExcalidrawElements(list, { regenerateIds: false });
    api.updateScene({ elements: [...live(), ...els] });
    show(els);
    return els.map((e) => e.id).join(' ');
  },
  // What is drawn, a line each: id, type, its text, where and how big.
  list() {
    return live().map((e) => `${e.id} ${e.type}${e.text ? ' "' + e.text + '"' : ''} ${Math.round(e.x)},${Math.round(e.y)} ${Math.round(e.width)}x${Math.round(e.height)}`).join('\n') || '(empty)';
  },
  // The whole drawing as an .excalidraw file's JSON (save it to keep it as a file).
  scene() { return serializeAsJSON(live(), api.getAppState(), api.getFiles(), 'local'); },
  // Replaces the drawing with an .excalidraw JSON (text or object).
  load(json) {
    const d = typeof json === 'string' ? JSON.parse(json) : json;
    api.updateScene({ elements: d.elements || [], appState: d.appState ? { viewBackgroundColor: d.appState.viewBackgroundColor } : undefined });
    if (d.files) api.addFiles(Object.values(d.files));
    show();
    return `${(d.elements || []).length} elements`;
  },
  delete(...ids) {
    const gone = new Set(ids.flat());
    api.updateScene({ elements: live().map((e) => (gone.has(e.id) ? { ...e, isDeleted: true } : e)) });
    return 'ok';
  },
  clear() { api.resetScene(); return 'ok'; },
  // A picture of it: an SVG text, or a PNG as a data: address.
  async svg() { return (await exportToSvg({ elements: live(), appState: api.getAppState(), files: api.getFiles() })).outerHTML; },
  async png() {
    const blob = await exportToBlob({ elements: live(), appState: api.getAppState(), files: api.getFiles(), mimeType: 'image/png' });
    return await new Promise((done) => { const r = new FileReader(); r.onload = () => done(r.result); r.readAsDataURL(blob); });
  },
};
