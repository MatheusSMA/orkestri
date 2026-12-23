// GitLab in an Orkestri card (owner request 2026-12-16): pipelines, jobs and merge requests of a project, read from
// GitLab's REST API (CORS open to any origin, the token in a PRIVATE-TOKEN header). Each card keeps its own project in
// this page's storage under its id (`?card=`); the address and token of the last sign-in are offered to new cards.
// Linked agents read it through `orkestri portal eval "GitLab" "ork.…"`.
const card = new URLSearchParams(location.search).get('card') || 'default';
const KEY = 'orkestri-gitlab:' + card, LAST = 'orkestri-gitlab:last';
const read = (k) => { try { return JSON.parse(localStorage.getItem(k)) || {}; } catch (e) { return {}; } };
const st = Object.assign({ url: 'https://gitlab.com', token: '', tab: 'pipelines', recent: [] }, read(LAST), read(KEY));
const save = () => {
  localStorage.setItem(KEY, JSON.stringify(st));
  localStorage.setItem(LAST, JSON.stringify({ url: st.url, token: st.token }));
};

const ACTIVE = new Set(['running', 'pending', 'created', 'preparing', 'waiting_for_resource', 'scheduled', 'canceling', 'waiting_for_callback']);
const LABEL = { success: 'Passou', failed: 'Falhou', running: 'Rodando', pending: 'Na fila', created: 'Na fila', canceled: 'Cancelado',
  canceling: 'Cancelando', skipped: 'Pulado', manual: 'Espera você', scheduled: 'Agendado', preparing: 'Preparando',
  waiting_for_resource: 'Na fila', waiting_for_callback: 'Esperando resposta' };

async function api(path, method = 'GET') {
  let r;
  try {
    r = await fetch(st.url.replace(/\/+$/, '') + '/api/v4' + path, { method, headers: st.token ? { 'PRIVATE-TOKEN': st.token } : {} });
  } catch (e) {
    throw new Error('Sem conexão com ' + st.url);
  }
  if (!r.ok) {
    throw new Error({ 401: st.token ? 'Token inválido ou expirado' : 'Este projeto pede um token: abra Conta', 403: 'Sem permissão (ações pedem um token com escopo api)', 404: 'Não encontrado (ou o token não vê esse projeto)', 429: 'Limite de pedidos do GitLab, tente daqui a pouco' }[r.status] || 'GitLab respondeu ' + r.status);
  }
  return path.endsWith('/trace') ? r.text() : r.json();
}

// A small element builder: text always goes in as text, never as HTML.
function h(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k === 'class') e.className = v;
    else if (v != null && v !== false) e.setAttribute(k, v);
  }
  for (const k of kids.flat(9)) if (k != null && k !== false) e.append(k instanceof Node ? k : String(k));
  return e;
}
const app = document.getElementById('app');
// The page again, each part scrolled as it was.
const parts = () => [app, ...app.querySelectorAll('.col')];
const show = (...els) => { const was = parts().map((x) => x.scrollTop); app.replaceChildren(h('div', { class: 'page' + (view === 'project' ? ' fit' : '') }, els)); parts().forEach((x, i) => { x.scrollTop = was[i] || 0; }); };
const cols = (...l) => { const c = l.filter(Boolean); return h('div', { class: `cols n${c.length}` }, c.map((x) => h('div', { class: 'col' }, x))); };
const ago = (t) => {
  const s = (Date.now() - new Date(t)) / 1000;
  return s < 60 ? 'agora' : s < 3600 ? `há ${Math.floor(s / 60)} min` : s < 86400 ? `há ${Math.floor(s / 3600)} h` : `há ${Math.floor(s / 86400)} d`;
};
const dur = (s) => (s == null ? '' : s < 60 ? `${Math.round(s)}s` : `${Math.floor(s / 60)}m ${Math.round(s % 60)}s`);
const jobStatus = (j) => (j.status === 'failed' && j.allow_failure ? 'warn' : j.status);
// Lucide glyphs (ISC), as in the rest of Orkestri.
const ICON = { refresh: ['M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8M21 3v5h-5M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16M8 16H3v5'],
  gear: ['M20 7h-9M14 17H5M14 17a3 3 0 1 0 6 0a3 3 0 1 0-6 0M4 7a3 3 0 1 0 6 0a3 3 0 1 0-6 0'], down: ['m6 9 6 6 6-6'], back: ['m12 19-7-7 7-7M19 12H5'], x: ['M18 6 6 18M6 6l12 12'],
  retry: ['M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8M21 3v5h-5'], stop: ['M8 5h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3z'], play: ['m7 4 13 8-13 8z'],
  success: ['M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0', 'm8.5 12.2 2.4 2.4 4.8-5'], failed: ['M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0', 'm15 9-6 6M9 9l6 6'],
  warn: ['M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0', 'M12 7.5v5M12 16.2v.1'], running: ['M21 12a9 9 0 1 1-6.2-8.56'], wait: ['M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0', 'M12 7v5l3 2'],
  off: ['M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0', 'M8 12h8'], manual: ['M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0', 'm10 8.5 5.5 3.5-5.5 3.5z'] };
function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24'); svg.setAttribute('class', 'i');
  for (const d of ICON[name]) { const p = document.createElementNS('http://www.w3.org/2000/svg', 'path'); p.setAttribute('d', d); svg.append(p); }
  return svg;
}
const tool = (name, title, onclick) => h('button', { class: 'icon', title, onclick }, icon(name));
// The look of a state: running, waiting, over, or its own.
const kind = (s) => (['running', 'canceling'].includes(s) ? 'running' : ACTIVE.has(s) ? 'wait' : ['success', 'failed', 'warn', 'manual'].includes(s) ? s : 'off');
const mark = (s) => h('span', { class: `st s-${kind(s)}${kind(s) === 'running' ? ' spin' : ''}`, title: LABEL[s] || s }, icon(kind(s)));
const seg = (list, on, go) => h('div', { class: 'seg' }, list.map(([k, t]) => h('button', { class: k === on ? 'on' : '', onclick: () => go(k) }, t)));

// ---- sign-in ------------------------------------------------------------------------------------------------------
function login(error) {
  view = 'login';
  clearTimeout(timer);
  const url = h('input', { value: st.url, placeholder: 'https://gitlab.com', spellcheck: 'false' });
  const token = h('input', { type: 'password', value: st.token, placeholder: 'glpat-…', autocomplete: 'off' });
  const msg = h('div', { class: 'err' }, error || '');
  const go = async (e) => {
    e.preventDefault();
    st.url = url.value.trim().replace(/\/+$/, '') || 'https://gitlab.com';
    st.token = token.value.trim();
    msg.textContent = '';
    try {
      if (st.token) await api('/user');
      save();
      which = st.token ? 'membership' : 'all';
      st.project ? project() : projects();
    } catch (err) { msg.textContent = err.message; }
  };
  show(st.project && h('div', { class: 'top' }, tool('back', 'Voltar', project)),
    h('form', { class: 'form', onsubmit: go },
      h('h2', {}, 'Conectar ao GitLab'), h('p', {}, 'Acompanhe pipelines e merge requests daqui.'),
      h('label', {}, 'Endereço', url),
      h('label', {}, 'Token de acesso', token, h('small', {}, 'Com escopo read_api para ver, ou api para também refazer e cancelar. Sem token, só projetos públicos.')),
      h('button', { type: 'submit', class: 'main' }, 'Entrar'),
      st.token && h('button', { type: 'button', onclick: () => { st.token = ''; save(); login(); } }, 'Sair desta conta'),
      msg, h('small', { class: 'muted' }, 'O token fica só neste computador.')));
  (st.token ? url : token).focus();
}

// ---- project picker -----------------------------------------------------------------------------------------------
let which = st.token ? 'membership' : 'all';
function projects() {
  view = 'projects';
  clearTimeout(timer);
  const q = h('input', { placeholder: 'Buscar projeto' });
  const list = h('div', { class: 'list' }), tabs = h('div');
  const note = (t, c) => list.replaceChildren(h('div', { class: 'empty ' + (c || '') }, t));
  let seq = 0;
  const load = async () => {
    const mine = ++seq;
    tabs.replaceChildren(seg([['membership', 'Meus'], ['starred', 'Favoritos'], ['all', 'Todos']], which, (k) => { which = k; load(); }));
    if (which === 'all' && !q.value.trim()) return note('Digite um nome para buscar em todo o GitLab.');
    if (!list.childElementCount) note('Carregando…');
    const filter = which === 'all' ? '' : `&${which}=true`;
    try {
      const found = await api(`/projects?simple=true&per_page=40&order_by=last_activity_at&search_namespaces=true${filter}&search=${encodeURIComponent(q.value.trim())}`);
      if (mine !== seq) return;
      found.length ? list.replaceChildren(...found.map(row)) : note('Nenhum projeto com esse nome.');
    } catch (e) { if (mine === seq) note(e.message, 'err'); }
  };
  const row = (p) => h('div', { class: 'row', onclick: () => pick(p) },
    h('div', { class: 'grow' }, h('b', {}, p.name), h('div', { class: 'muted cut' }, p.path_with_namespace.split('/').slice(0, -1).join(' / '))),
    p.last_activity_at && h('span', { class: 'muted' }, ago(p.last_activity_at)));
  let typing = 0;
  q.addEventListener('input', () => { clearTimeout(typing); typing = setTimeout(load, 300); });
  const recent = st.recent.filter((r) => r.id !== st.project?.id);
  show(h('div', { class: 'top' }, st.project && tool('back', 'Voltar', project), h('h1', {}, 'Escolha um projeto'), tool('gear', 'Conta', () => login())),
    h('div', { class: 'find' }, q, tabs),
    recent.length > 0 && [h('div', { class: 'past', style: 'margin-top:4px' }, 'Recentes'), h('div', { class: 'list', style: 'margin-bottom:18px' }, recent.map(row))],
    list);
  q.focus();
  load();
}

function pick(p) {
  st.project = { id: p.id, name: p.name, path_with_namespace: p.path_with_namespace };
  st.recent = [st.project, ...st.recent.filter((r) => r.id !== p.id)].slice(0, 6);
  open.clear(); jobs = {}; logJob = null; pipelines = []; mrs = []; at = 0;
  save();
  project();
}

// ---- project: pipelines and merge requests ------------------------------------------------------------------------
let view = '', timer = 0, pipelines = [], mrs = [], jobs = {}, logJob = null, logText = '', error = '', at = 0;
const open = new Set();
const P = () => `/projects/${st.project.id}`;

async function fetchAll() {
  let shown;
  if (st.tab === 'mrs') {
    mrs = await api(`${P()}/merge_requests?state=opened&per_page=20&order_by=updated_at`);
    await Promise.all(mrs.map(async (m) => { m.pipeline = (await api(`${P()}/merge_requests/${m.iid}/pipelines?per_page=1`))[0]; }));
    shown = mrs.map((m) => m.pipeline).filter(Boolean);
  } else {
    pipelines = await api(`${P()}/pipelines?per_page=15`);
    shown = pipelines;
  }
  // The newest pipeline's jobs always (the panel on top), the others' when open or running.
  await Promise.all(shown.filter((p) => p === pipelines[0] || open.has(p.id) || ACTIVE.has(p.status)).map(async (p) => {
    jobs[p.id] = (await api(`${P()}/pipelines/${p.id}/jobs?per_page=100`)).sort((a, b) => a.id - b.id);
  }));
  if (logJob) logJob = Object.values(jobs).flat().find((j) => j.id === logJob.id) || logJob;
  if (logJob) logText = await api(`${P()}/jobs/${logJob.id}/trace`).then(clean, (e) => e.message);
  return shown;
}

async function refresh() {
  clearTimeout(timer);
  let shown = [];
  try { shown = await fetchAll(); error = ''; at = Date.now(); } catch (e) { error = e.message; }
  if (view !== 'project') return;
  draw();
  // Every 10 s while something runs, else every minute.
  timer = setTimeout(refresh, shown.some((p) => ACTIVE.has(p.status)) || (logJob && ACTIVE.has(logJob.status)) ? 10000 : 60000);
}

function project() {
  if (!st.project) return projects();
  view = 'project';
  draw();
  refresh();
}

function act(path, done) {
  return async (e) => {
    e.stopPropagation();
    try { await api(path, 'POST'); error = ''; } catch (err) { error = err.message; }
    if (done) done();
    refresh();
  };
}

// A merge request's pipeline runs on refs/merge-requests/<n>/head or /merge.
const refOf = (p) => { const m = /^refs\/merge-requests\/(\d+)\//.exec(p.ref); return m ? 'Merge request ' + m[1] : p.ref; };
const stop = (p) => st.token && ACTIVE.has(p.status) && tool('stop', 'Cancelar', act(`${P()}/pipelines/${p.id}/cancel`));
const again = (p) => st.token && ['failed', 'canceled'].includes(p.status) && tool('retry', 'Rodar de novo o que falhou', act(`${P()}/pipelines/${p.id}/retry`));
const showLog = (j) => { logJob = j; logText = 'Carregando…'; draw(); refresh(); };

function byStage(list) {
  const by = new Map();
  for (const j of list) (by.get(j.stage) || by.set(j.stage, []).get(j.stage)).push(j);
  return [...by];
}
// A stage's state from its jobs: what needs a look first.
function stageState(js) {
  const all = js.map(jobStatus);
  return ['failed', 'running', 'canceling', 'pending', 'preparing', 'created', 'warn', 'manual', 'canceled'].find((s) => all.includes(s)) || (all.includes('success') ? 'success' : all[0]);
}

// Side by side there is room: the newest pipeline's stages are always open.
const wide = matchMedia('(min-width: 760px)');
wide.addEventListener('change', () => view === 'project' && draw());
// The newest pipeline, told in one look: its state, its stages, what failed and the way to its log.
function newest(p) {
  const list = jobs[p.id] || [], failed = list.filter((j) => j.status === 'failed' && !j.allow_failure), isOpen = wide.matches || open.has(p.id);
  return h('section', { class: `panel now s-${kind(p.status)}` },
    h('div', { class: 'head' },
      h('div', {}, h('h2', {}, LABEL[p.status] || p.status), h('div', { class: 'muted cut' }, `${refOf(p)} · ${ago(p.created_at)}`)), stop(p)),
    list.length > 0 && h('div', { class: 'steps' }, byStage(list).map(([name, js]) => h('div', { class: 's-' + kind(stageState(js)), title: `${name}: ${LABEL[stageState(js)] || stageState(js)}` }, h('i'), h('small', { class: 'cut' }, name)))),
    (failed.length > 0 || (list.length > 0 && !wide.matches)) && h('div', { class: 'acts' },
      failed.slice(0, 2).map((j) => h('button', { onclick: () => (logJob?.id === j.id ? (logJob = null, draw()) : showLog(j)) }, `Por que ${j.name} falhou?`)),
      st.token && failed.length > 0 && h('button', { onclick: act(`${P()}/pipelines/${p.id}/retry`) }, 'Rodar de novo'),
      !wide.matches && h('button', { onclick: () => { isOpen ? open.delete(p.id) : open.add(p.id); if (isOpen) logJob = null; draw(); } }, isOpen ? 'Esconder etapas' : 'Ver etapas')),
    isOpen && jobList(list), logOf(list));
}

function pipelineRow(p) {
  const list = jobs[p.id], isOpen = open.has(p.id);
  const toggle = () => { isOpen ? open.delete(p.id) : open.add(p.id); draw(); if (!isOpen) refresh(); };
  return h('div', {},
    h('div', { class: 'row', onclick: toggle, title: `#${p.iid || p.id} · ${(p.sha || '').slice(0, 8)}` },
      mark(p.status), h('b', { class: 'grow cut' }, refOf(p)),
      p.status !== 'success' && h('span', { class: 'say s-' + kind(p.status) }, LABEL[p.status] || p.status),
      h('span', { class: 'muted' }, ago(p.created_at)), stop(p), again(p)),
    isOpen && (list ? [jobList(list), logOf(list)] : h('div', { class: 'empty', style: 'padding:6px 16px 16px' }, 'Carregando…')));
}

const jobList = (list) => h('div', { class: 'jobs' }, byStage(list).map(([name, js]) => h('div', { style: 'min-width:0' }, h('h3', {}, name),
  js.map((j) => h('button', { class: 'job' + (logJob?.id === j.id ? ' sel' : ''), title: `${j.name}: ${LABEL[j.status] || j.status}${j.duration ? ' em ' + dur(j.duration) : ''}`,
    onclick: () => (logJob?.id === j.id ? (logJob = null, draw()) : showLog(j)) }, mark(jobStatus(j)), h('span', { class: 'cut' }, j.name))))));

function logOf(list) {
  const j = logJob && list.find((x) => x.id === logJob.id);
  return j && h('div', { class: 'log' },
    h('header', {}, mark(jobStatus(j)), h('b', { class: 'cut' }, j.name), h('span', { class: 'muted grow' }, dur(j.duration)),
      st.token && j.status === 'manual' && h('button', { onclick: act(`${P()}/jobs/${j.id}/play`) }, 'Rodar'),
      st.token && ACTIVE.has(j.status) && tool('stop', 'Cancelar', act(`${P()}/jobs/${j.id}/cancel`)),
      st.token && ['failed', 'canceled', 'success'].includes(j.status) && tool('retry', 'Rodar de novo', act(`${P()}/jobs/${j.id}/retry`, () => { logJob = null; })),
      tool('x', 'Fechar', () => { logJob = null; draw(); })),
    h('pre', {}, logText || 'Ainda sem log.'));
}

function mrRow(m) {
  const p = m.pipeline, isOpen = p && open.has(p.id), list = p && jobs[p.id];
  return h('div', {},
    h('div', { class: 'row', title: `!${m.iid} · ${m.source_branch} para ${m.target_branch}`, onclick: () => { if (p) { isOpen ? open.delete(p.id) : open.add(p.id); draw(); if (!isOpen) refresh(); } } },
      mark(p ? p.status : 'none'),
      h('div', { class: 'grow' }, h('b', { class: 'cut', style: 'display:block' }, m.title), h('div', { class: 'muted cut' }, `${m.author ? m.author.name + ' · ' : ''}${m.source_branch}`)),
      m.has_conflicts && h('span', { class: 'tag s-failed' }, 'Conflito'), m.draft && h('span', { class: 'tag' }, 'Rascunho'),
      h('span', { class: 'muted' }, ago(m.updated_at))),
    isOpen && (list ? [jobList(list), logOf(list)] : h('div', { class: 'empty', style: 'padding:6px 16px 16px' }, 'Carregando…')));
}

function draw() {
  const pre = app.querySelector('.log pre'), was = pre && pre.scrollTop;
  const stick = pre && pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 4;
  const body = [error && h('div', { class: 'oops' }, error)];
  if (st.tab === 'mrs') {
    body.push(cols(h('div', { class: 'list' }, mrs.length ? mrs.map(mrRow) : h('div', { class: 'empty' }, at ? 'Nenhum merge request aberto.' : 'Carregando…'))));
  } else if (!pipelines.length) {
    body.push(!error && h('div', { class: 'empty' }, at ? 'Este projeto ainda não rodou nenhum pipeline.' : 'Carregando…'));
  } else {
    const ended = pipelines.filter((p) => ['success', 'failed'].includes(p.status)), rest = pipelines.slice(1);
    body.push(cols(newest(pipelines[0]), rest.length > 0 && [
      h('div', { class: 'past' }, h('span', {}, ended.length ? `${ended.filter((p) => p.status === 'success').length} dos últimos ${ended.length} passaram` : 'Anteriores'),
        h('span', { class: 'dots' }, pipelines.slice().reverse().map((p) => h('i', { class: 's-' + kind(p.status), title: `${refOf(p)}: ${LABEL[p.status] || p.status}, ${ago(p.created_at)}` })))),
      h('div', { class: 'list' }, rest.map(pipelineRow))]));
  }
  show(h('div', { class: 'top' },
    h('button', { class: 'proj', title: st.project.path_with_namespace + ' (trocar de projeto)', onclick: projects }, h('span', { class: 'cut' }, st.project.name || st.project.path_with_namespace.split('/').pop()), icon('down')),
    h('span', { class: 'space' }), seg([['pipelines', 'Pipelines'], ['mrs', 'Merge requests']], st.tab, (k) => { st.tab = k; logJob = null; save(); draw(); refresh(); }),
    tool('refresh', at ? 'Atualizado ' + ago(at) : 'Atualizar', refresh), tool('gear', 'Conta', () => login())), body);
  const now = app.querySelector('.log pre');
  if (now) now.scrollTop = stick || !pre ? now.scrollHeight : was;
}

// A job's log as text: no colours, no section markers, a line redrawn with \r kept as its last state.
function clean(t, n = 400) {
  const lines = t.replace(/\x1b\[[0-9;]*[A-Za-z]/g, '').replace(/section_(?:start|end):\d+:[^\r\n]*\r/g, '')
    .split('\n').map((l) => l.replace(/\r$/, '').split('\r').pop());
  return lines.slice(-n).join('\n').trim();
}

// ---- what agents call ---------------------------------------------------------------------------------------------
const need = () => { if (!st.project) throw new Error('Nenhum projeto: ork.project("grupo/projeto")'); };
const line = (p) => `${p.id} #${p.iid || ''} ${p.status} ${p.ref} ${(p.sha || '').slice(0, 8)} ${p.source || ''} ${p.created_at}`;
window.ork = {
  // Watch a project in this card (path "group/name" or numeric id); answers its path.
  async project(path) {
    if (path === undefined) return st.project ? st.project.path_with_namespace : '(nenhum)';
    pick(await api(`/projects/${encodeURIComponent(path)}`));
    return st.project.path_with_namespace;
  },
  // The last pipelines, a line each: id #iid status ref sha source created_at. `ref` filters by branch or tag.
  async pipelines(n = 5, ref) {
    need();
    const list = await api(`${P()}/pipelines?per_page=${n}${ref ? '&ref=' + encodeURIComponent(ref) : ''}`);
    return list.map(line).join('\n') || '(nenhum pipeline)';
  },
  // A pipeline's jobs (the latest one without an id), a line each: id stage name status duration.
  async jobs(id) {
    need();
    id = id || (await api(`${P()}/pipelines?per_page=1`))[0]?.id;
    if (!id) return '(nenhum pipeline)';
    const list = (await api(`${P()}/pipelines/${id}/jobs?per_page=100`)).sort((a, b) => a.id - b.id);
    open.add(id); refresh();
    return `pipeline ${id}\n` + list.map((j) => `${j.id} ${j.stage} ${j.name} ${j.status}${j.allow_failure && j.status === 'failed' ? ' (allowed)' : ''} ${dur(j.duration)}`).join('\n');
  },
  // The end of a job's log, as plain text.
  async log(jobId, lines = 120) {
    need();
    return clean(await api(`${P()}/jobs/${jobId}/trace`), lines) || '(sem log)';
  },
  // Open merge requests, a line each: !iid pipeline-status source -> target title.
  async mrs() {
    need();
    const list = await api(`${P()}/merge_requests?state=opened&per_page=20&order_by=updated_at`);
    await Promise.all(list.map(async (m) => { m.pipeline = (await api(`${P()}/merge_requests/${m.iid}/pipelines?per_page=1`))[0]; }));
    return list.map((m) => `!${m.iid} ${m.pipeline ? m.pipeline.status + ' ' + m.pipeline.id : 'no-pipeline'} ${m.source_branch} -> ${m.target_branch} ${m.title}`).join('\n') || '(nenhum MR aberto)';
  },
  // Retry or cancel a pipeline (kind "job" for a job). Needs a token with the api scope.
  async retry(id, kind = 'pipeline') { need(); const r = await api(`${P()}/${kind === 'job' ? 'jobs' : 'pipelines'}/${id}/retry`, 'POST'); refresh(); return `${r.id} ${r.status}`; },
  async cancel(id, kind = 'pipeline') { need(); const r = await api(`${P()}/${kind === 'job' ? 'jobs' : 'pipelines'}/${id}/cancel`, 'POST'); refresh(); return `${r.id} ${r.status}`; },
};

if (!st.token && !read(KEY).url && !read(LAST).url) login();
else project();
