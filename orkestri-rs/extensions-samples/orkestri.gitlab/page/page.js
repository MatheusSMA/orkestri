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
const LABEL = { success: 'sucesso', failed: 'falhou', running: 'rodando', pending: 'pendente', created: 'criado', canceled: 'cancelado',
  canceling: 'cancelando', skipped: 'pulado', manual: 'manual', scheduled: 'agendado', preparing: 'preparando',
  waiting_for_resource: 'aguardando recurso', waiting_for_callback: 'aguardando retorno' };

async function api(path, method = 'GET') {
  let r;
  try {
    r = await fetch(st.url.replace(/\/+$/, '') + '/api/v4' + path, { method, headers: st.token ? { 'PRIVATE-TOKEN': st.token } : {} });
  } catch (e) {
    throw new Error('Sem conexão com ' + st.url);
  }
  if (!r.ok) {
    throw new Error({ 401: st.token ? 'Token inválido ou expirado' : 'Precisa de um token (⚙)', 403: 'Sem permissão (ações pedem um token com escopo api)', 404: 'Não encontrado (ou o token não vê esse projeto)', 429: 'Limite de pedidos do GitLab, tente daqui a pouco' }[r.status] || 'GitLab respondeu ' + r.status);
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
const show = (...els) => app.replaceChildren(...els);
const dot = (s, title) => h('span', { class: 'dot s-' + s, title: title || LABEL[s] || s });
const ago = (t) => {
  const s = (Date.now() - new Date(t)) / 1000;
  return s < 60 ? 'agora' : s < 3600 ? `há ${Math.floor(s / 60)} min` : s < 86400 ? `há ${Math.floor(s / 3600)} h` : `há ${Math.floor(s / 86400)} d`;
};
const dur = (s) => (s == null ? '' : s < 60 ? `${Math.round(s)}s` : `${Math.floor(s / 60)}m ${Math.round(s % 60)}s`);
const jobStatus = (j) => (j.status === 'failed' && j.allow_failure ? 'warn' : j.status);

// ---- sign-in ------------------------------------------------------------------------------------------------------
function login(error) {
  view = 'login';
  clearTimeout(timer);
  const url = h('input', { value: st.url, placeholder: 'https://gitlab.com' });
  const token = h('input', { type: 'password', value: st.token, placeholder: 'glpat-…' });
  const msg = h('div', { class: 'err' }, error || '');
  const go = async (e) => {
    e.preventDefault();
    st.url = url.value.trim().replace(/\/+$/, '') || 'https://gitlab.com';
    st.token = token.value.trim();
    msg.textContent = '';
    try {
      if (st.token) await api('/user');
      save();
      st.project ? project() : projects();
    } catch (err) { msg.textContent = err.message; }
  };
  show(h('form', { class: 'form', onsubmit: go },
    h('h2', { style: 'margin:0 0 4px' }, 'GitLab'),
    h('label', { class: 'small muted' }, 'Endereço do GitLab'), url,
    h('label', { class: 'small muted' }, 'Personal access token (escopo read_api; api para refazer e cancelar)'), token,
    h('div', { class: 'small muted' }, 'Vazio: só projetos públicos. O token fica guardado só neste computador, na página deste card.'),
    h('div', { style: 'display:flex;gap:6px' }, h('button', { type: 'submit' }, 'Entrar'),
      st.token && h('button', { type: 'button', onclick: () => { st.token = ''; save(); login(); } }, 'Sair')),
    msg));
  url.focus();
}

// ---- project picker -----------------------------------------------------------------------------------------------
let which = st.token ? 'membership' : 'all';
function projects() {
  view = 'projects';
  clearTimeout(timer);
  const q = h('input', { placeholder: 'Buscar projeto (nome ou grupo/nome)' });
  const list = h('div');
  const tabs = h('div', { style: 'display:flex;gap:4px' });
  let seq = 0;
  const load = async () => {
    const mine = ++seq;
    tabs.replaceChildren(...[['membership', 'Meus'], ['starred', 'Favoritos'], ['all', 'Todos']].map(([k, t]) =>
      h('button', { class: k === which ? 'on' : '', onclick: () => { which = k; load(); } }, t)));
    if (which === 'all' && !q.value.trim()) { list.replaceChildren(h('div', { class: 'muted small' }, 'Digite para buscar em todo o GitLab.')); return; }
    list.replaceChildren(h('div', { class: 'muted small' }, 'Carregando…'));
    const filter = which === 'all' ? '' : `&${which}=true`;
    try {
      const found = await api(`/projects?simple=true&per_page=40&order_by=last_activity_at&search_namespaces=true${filter}&search=${encodeURIComponent(q.value.trim())}`);
      if (mine !== seq) return;
      list.replaceChildren(...(found.length ? found.map(row) : [h('div', { class: 'muted small' }, 'Nenhum projeto.')]));
    } catch (e) { if (mine === seq) list.replaceChildren(h('div', { class: 'err' }, e.message)); }
  };
  const row = (p) => h('div', { class: 'row', onclick: () => pick(p) },
    h('div', { class: 'grow' }, h('b', {}, p.name), h('div', { class: 'small muted grow' }, p.path_with_namespace)),
    p.last_activity_at && h('span', { class: 'small muted' }, ago(p.last_activity_at)));
  let typing = 0;
  q.addEventListener('input', () => { clearTimeout(typing); typing = setTimeout(load, 300); });
  show(h('div', { class: 'bar' },
    st.project && h('button', { class: 'icon', title: 'Voltar', onclick: project }, '←'),
    h('b', { class: 'grow' }, 'Escolher projeto'),
    h('button', { class: 'icon', title: 'Conta e endereço', onclick: () => login() }, '⚙')),
  h('div', { class: 'body' },
    st.recent.length > 0 && [h('h3', {}, 'Recentes deste card'), ...st.recent.map(row)],
    h('div', { style: 'display:flex;gap:8px;align-items:center;margin:8px 0' }, q, tabs),
    list));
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
  await Promise.all(shown.filter((p) => open.has(p.id) || ACTIVE.has(p.status)).map(async (p) => {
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

function pipelineRow(p) {
  const list = jobs[p.id];
  const isOpen = open.has(p.id);
  const toggle = () => { isOpen ? open.delete(p.id) : open.add(p.id); if (!isOpen) refresh(); else draw(); };
  const done = list && list.filter((j) => !ACTIVE.has(j.status) && j.status !== 'manual').length;
  return h('div', { class: 'item' },
    h('div', { class: 'row', onclick: toggle },
      dot(p.status),
      h('div', { class: 'grow' },
        h('b', {}, '#' + (p.iid || p.id)), ' ', h('code', {}, p.ref), ' ', h('span', { class: 'muted small' }, '· ', (p.sha || '').slice(0, 8), ' · ', p.source || '', ' · ', ago(p.created_at))),
      list && h('span', { class: 'small muted' }, `${done}/${list.length}`),
      h('span', { class: 'small muted' }, LABEL[p.status] || p.status),
      ACTIVE.has(p.status) && h('button', { class: 'icon', title: 'Cancelar pipeline', onclick: act(`${P()}/pipelines/${p.id}/cancel`) }, '■'),
      ['failed', 'canceled'].includes(p.status) && h('button', { class: 'icon', title: 'Refazer jobs que falharam', onclick: act(`${P()}/pipelines/${p.id}/retry`) }, '↻')),
    list && list.length > 0 && h('div', { class: 'prog' }, list.map((j) => h('span', { class: 's-' + jobStatus(j), style: 'animation:none', title: j.name }))),
    isOpen && list && stages(p, list));
}

function stages(p, list) {
  const by = new Map();
  for (const j of list) (by.get(j.stage) || by.set(j.stage, []).get(j.stage)).push(j);
  const sel = logJob && list.find((j) => j.id === logJob.id);
  return [
    h('div', { class: 'stages' }, [...by].map(([name, js]) => h('div', { class: 'stage' }, h('h4', {}, name),
      js.map((j) => h('div', { class: 'job' + (sel && sel.id === j.id ? ' sel' : ''), title: `${j.name}: ${LABEL[j.status] || j.status}`,
        onclick: () => { if (sel && sel.id === j.id) { logJob = null; draw(); } else { logJob = j; logText = 'Carregando…'; draw(); refresh(); } } },
      dot(jobStatus(j)), h('span', { class: 'grow' }, j.name), h('span', { class: 'small muted' }, dur(j.duration))))))),
    sel && h('div', { class: 'log' },
      h('div', { class: 'bar', style: 'border-radius:6px 6px 0 0' }, dot(jobStatus(sel)), h('b', { class: 'grow' }, sel.name),
        h('span', { class: 'small muted' }, LABEL[sel.status] || sel.status, sel.duration ? ' · ' + dur(sel.duration) : ''),
        sel.status === 'manual' && h('button', { class: 'icon', title: 'Rodar job manual', onclick: act(`${P()}/jobs/${sel.id}/play`) }, '▶'),
        ACTIVE.has(sel.status) && h('button', { class: 'icon', title: 'Cancelar job', onclick: act(`${P()}/jobs/${sel.id}/cancel`) }, '■'),
        ['failed', 'canceled', 'success'].includes(sel.status) && h('button', { class: 'icon', title: 'Refazer job', onclick: act(`${P()}/jobs/${sel.id}/retry`, () => { logJob = null; }) }, '↻')),
      h('pre', {}, logText || '(sem log)')),
  ];
}

function draw() {
  const pre = app.querySelector('.log pre');
  const stick = pre && pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 4;
  const body = h('div', { class: 'body' });
  if (error) body.append(h('div', { class: 'err' }, error));
  if (st.tab === 'mrs') {
    body.append(...(mrs.length ? mrs.map((m) => h('div', { class: 'item' },
      h('div', { class: 'row', onclick: () => { if (m.pipeline) { open.has(m.pipeline.id) ? open.delete(m.pipeline.id) : open.add(m.pipeline.id); refresh(); } } },
        m.pipeline ? dot(m.pipeline.status) : dot('none', 'sem pipeline'),
        h('div', { class: 'grow' }, h('b', {}, '!' + m.iid), ' ', m.title,
          h('div', { class: 'small muted grow' }, m.author && m.author.name, ' · ', h('code', {}, m.source_branch), ' → ', h('code', {}, m.target_branch), ' · ', ago(m.updated_at))),
        m.draft && h('span', { class: 'tag' }, 'draft'),
        m.has_conflicts && h('span', { class: 'tag', style: 'color:var(--bad)' }, 'conflito')),
      m.pipeline && open.has(m.pipeline.id) && pipelineRow(m.pipeline)))
      : [h('div', { class: 'muted small', style: 'padding:8px' }, at ? 'Nenhum merge request aberto.' : 'Carregando…')]));
  } else {
    if (pipelines.length) body.append(health());
    body.append(...(pipelines.length ? pipelines.map(pipelineRow) : [h('div', { class: 'muted small', style: 'padding:8px' }, at ? 'Nenhum pipeline.' : 'Carregando…')]));
  }
  const tab = (k, t) => h('button', { class: st.tab === k ? 'on' : '', onclick: () => { st.tab = k; save(); draw(); refresh(); } }, t);
  show(h('div', { class: 'bar' },
    h('button', { class: 'link grow', title: 'Trocar de projeto', onclick: projects, style: 'text-align:left' }, st.project.path_with_namespace),
    tab('pipelines', 'Pipelines'), tab('mrs', 'Merge requests'),
    h('button', { class: 'icon', title: at ? 'Atualizado ' + ago(at) : 'Atualizar', onclick: refresh }, '⟳'),
    h('button', { class: 'icon', title: 'Conta e endereço', onclick: () => login() }, '⚙')), body);
  const now = app.querySelector('.log pre');
  if (now) now.scrollTop = stick || !pre ? now.scrollHeight : pre.scrollTop;
}

// The project at a glance: how many of the last pipelines passed, a bar each (oldest left), the newest one's state.
function health() {
  const list = pipelines.slice().reverse(), ended = list.filter((p) => ['success', 'failed'].includes(p.status));
  const ok = ended.filter((p) => p.status === 'success').length, rate = ended.length ? Math.round(ok / ended.length * 100) : null;
  const newest = pipelines[0];
  return h('div', { class: 'health' },
    h('div', {}, h('div', { class: 'big', style: `color:var(--${rate == null ? 'muted' : rate >= 80 ? 'ok' : rate >= 50 ? 'wait' : 'bad'})` }, rate == null ? '—' : rate + '%'),
      h('div', { class: 'small muted' }, `passaram (${ok} de ${ended.length})`)),
    h('div', { class: 'strip' }, list.map((p) => h('span', { class: 's-' + p.status, style: ACTIVE.has(p.status) ? '' : 'animation:none', title: `#${p.iid || p.id} ${p.ref}: ${LABEL[p.status] || p.status} · ${ago(p.created_at)}` }))),
    h('div', { style: 'text-align:right' }, h('div', {}, dot(newest.status), ' ', h('b', {}, LABEL[newest.status] || newest.status)),
      h('div', { class: 'small muted' }, h('code', {}, newest.ref), ' · ', ago(newest.created_at))));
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
