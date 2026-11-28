// n8n for Orkestri (see README.md). Run by Orkestri with the Node.js 24 its manifest names (the computer's, or the
// portable one it downloads), no dependency but n8n's own:
//   node launch.js install <dataPath> n8n@<version>   at install: n8n into <dataPath>\n8n with npm (no global install),
//                                                     then started once and stopped: its database, owner, API key and
//                                                     start caches are made then, not at the first card
//   node launch.js serve <port> <token> <dataPath>     the card's page: n8n on 127.0.0.1 behind this proxy on <port>
// The proxy shows a loading page until n8n answers, signs the card in as the local owner it set up, and answers
// Orkestri's bridge (ORKESTRI_BRIDGE) for `orkestri code "<card>" ...` with n8n's public API. n8n itself runs with
// this file as its preload (`--require`), which keeps its start caches.
'use strict';
const http = require('http'), net = require('net'), fs = require('fs'), path = require('path'), crypto = require('crypto');
const { spawn, spawnSync } = require('child_process');

if (require.main !== module) {
  caches(process.env.ORKESTRI_N8N_DATA);
} else {
  const [mode, ...rest] = process.argv.slice(2);
  if (mode === 'install') install(...rest);
  else if (mode === 'serve') serve(...rest);
  else fail('usage: launch.js install <dataPath> n8n@<version> | serve <port> <token> <dataPath>');
}

function fail(why) {
  console.error(why);
  process.exit(1);
}

// n8n's start is mostly Windows file lookups and compiles of its thousands of modules (measured: 15-20 s of a warm
// start). Node's compile cache and a cache of module resolutions (folder + request -> file), both in
// <dataPath>\cache, halve it. A resolution holds while the files do: another install of n8n or of its community
// nodes (their package-lock.json) or a moved profile starts the cache again.
function caches(data) {
  if (!data) return;
  // One file per program (n8n, its task runner), as both may write at once.
  const Module = require('module'), dir = path.join(data, 'cache'), file = path.join(dir, `resolve-${path.basename(process.argv[1] ?? 'node')}.json`);
  fs.mkdirSync(dir, { recursive: true });
  Module.enableCompileCache?.(path.join(dir, 'compile'));
  const stamp = [data, ...['n8n', '.n8n/nodes'].map((f) => fs.statSync(path.join(data, f, 'package-lock.json'), { throwIfNoEntry: false })?.mtimeMs ?? 0)].join('|');
  let saved = {};
  try { saved = JSON.parse(fs.readFileSync(file, 'utf8')); } catch {}
  const known = (saved.stamp === stamp && saved.paths) || {};
  let added = false;
  const resolve = Module._resolveFilename;
  Module._resolveFilename = function (request, parent, isMain, options) {
    if (options || !parent?.path || Module.isBuiltin(request)) return resolve.apply(this, arguments);
    const key = `${parent.path}|${request}`;
    return (known[key] ??= (added = true, resolve.apply(this, arguments)));
  };
  // n8n is ended, never exits by itself: both are written while it runs.
  const save = () => {
    try {
      Module.flushCompileCache?.();
      if (added) fs.writeFileSync(file, JSON.stringify({ stamp, paths: known }));
      added = false;
    } catch {}
  };
  for (const ms of [12000, 30000, 90000]) setTimeout(save, ms).unref();
}

async function install(data, spec) {
  const prefix = path.join(data, 'n8n');
  const have = (() => { try { return JSON.parse(fs.readFileSync(path.join(prefix, 'node_modules', 'n8n', 'package.json'), 'utf8')).version; } catch { return ''; } })();
  if (`n8n@${have}` !== spec) {
    // npm's scripts run `node`: this one (Node 24) first on PATH, whatever else the computer has. Its cache stays in
    // the extension's data folder and goes once n8n is in.
    const bin = path.dirname(process.execPath), cache = path.join(data, 'npm-cache');
    fs.mkdirSync(prefix, { recursive: true });
    const env = { ...process.env, PATH: bin + path.delimiter + process.env.PATH, npm_config_cache: cache, npm_config_update_notifier: 'false',
      npm_config_fund: 'false', npm_config_audit: 'false' };
    const npm = path.join(bin, 'node_modules', 'npm', 'bin', 'npm-cli.js');
    const r = spawnSync(process.execPath, [npm, 'install', '--prefix', prefix, '--omit=dev', '--save-exact', '--loglevel=error', spec], { env, stdio: 'inherit', windowsHide: true });
    fs.rmSync(cache, { recursive: true, force: true });
    if (r.status !== 0) process.exit(r.status ?? 1);
  }
  // Its first start (database, owner, API key, start caches), so the first card opens on a warm one.
  const log = fs.openSync(path.join(data, 'install.log'), 'w');
  const { n8n } = await boot(data, `http://127.0.0.1:${await free()}/`, ['ignore', log, log]);
  await new Promise((ok) => setTimeout(ok, 13000)); // the caches' first save
  n8n.removeAllListeners('exit');
  // Never a tree kill by process id (`taskkill /T /PID`): Windows reuses ids, and a process whose dead parent had that
  // id counts as its child. n8n's own children end with it (Node puts them in its job), the rest with Orkestri's job.
  n8n.kill();
  process.exit(0);
}

function free() {
  return new Promise((ok, no) => {
    const s = net.createServer().on('error', no).listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => ok(port));
    });
  });
}

// One request to n8n itself: { status, headers, body } (body parsed when it is JSON).
function call(port, method, url, body, headers = {}) {
  return new Promise((ok, no) => {
    const data = body === undefined ? null : Buffer.from(JSON.stringify(body));
    const req = http.request({ host: '127.0.0.1', port, method, path: url, timeout: 20000,
      headers: { accept: 'application/json', ...(data ? { 'content-type': 'application/json', 'content-length': data.length } : {}), ...headers } }, (res) => {
      const parts = [];
      res.on('data', (p) => parts.push(p)).on('end', () => {
        const text = Buffer.concat(parts).toString('utf8');
        let parsed = text;
        try { parsed = JSON.parse(text); } catch {}
        ok({ status: res.statusCode, headers: res.headers, body: parsed });
      });
    });
    req.on('timeout', () => req.destroy(new Error('n8n did not answer in time'))).on('error', no);
    req.end(data);
  });
}

// n8n started on a free port of 127.0.0.1 and waited for: signed in as the local owner, with the agents' API key.
async function boot(data, base, stdio) {
  const home = path.join(data, 'n8n', 'node_modules', 'n8n');
  if (!fs.existsSync(path.join(home, 'bin', 'n8n'))) fail(`n8n is not installed in ${path.dirname(path.dirname(home))}`);
  // The local owner account, made once (n8n asks for one): its password stays in this file of the profile.
  const ownerFile = path.join(data, 'owner.json');
  let owner;
  try { owner = JSON.parse(fs.readFileSync(ownerFile, 'utf8')); } catch {
    const password = crypto.randomBytes(18).toString('base64url') + 'A7';
    const bcrypt = require(path.join(data, 'n8n', 'node_modules', 'bcryptjs'));
    owner = { email: 'owner@orkestri.local', password, hash: bcrypt.hashSync(password, 10) };
    fs.writeFileSync(ownerFile, JSON.stringify(owner));
  }
  const [inner, broker] = [await free(), await free()];
  const env = { ...process.env, ORKESTRI_N8N_DATA: data,
    N8N_USER_FOLDER: data, N8N_LISTEN_ADDRESS: '127.0.0.1', N8N_HOST: '127.0.0.1', N8N_PORT: String(inner), N8N_PROTOCOL: 'http',
    N8N_EDITOR_BASE_URL: base, N8N_WEBHOOK_URL: base, N8N_RUNNERS_BROKER_LISTEN_ADDRESS: '127.0.0.1', N8N_RUNNERS_BROKER_PORT: String(broker),
    N8N_DIAGNOSTICS_ENABLED: 'false', N8N_VERSION_NOTIFICATIONS_ENABLED: 'false', N8N_VERSION_NOTIFICATIONS_WHATS_NEW_ENABLED: 'false',
    N8N_PERSONALIZATION_ENABLED: 'false', N8N_HIRING_BANNER_ENABLED: 'false', N8N_DYNAMIC_BANNERS_ENABLED: 'false', OTEL_SDK_DISABLED: 'true',
    // n8n's AI assistant (its "Build and debug faster" screen over the editor), its AI workflow builder, its promotions
    // and its paid-credits panel: n8n cloud services, off; they also cost the start time.
    N8N_DISABLED_MODULES: 'instance-ai,workflow-builder,promotions,quick-connect',
    N8N_SECURE_COOKIE: 'false', N8N_ENFORCE_SETTINGS_FILE_PERMISSIONS: 'false', N8N_PUBLIC_API_SWAGGERUI_DISABLED: 'true',
    EXECUTIONS_DATA_SAVE_MANUAL_EXECUTIONS: 'true',
    N8N_INSTANCE_OWNER_MANAGED_BY_ENV: 'true', N8N_INSTANCE_OWNER_EMAIL: owner.email, N8N_INSTANCE_OWNER_FIRST_NAME: 'Orkestri',
    N8N_INSTANCE_OWNER_LAST_NAME: '', N8N_INSTANCE_OWNER_PASSWORD_HASH: owner.hash };
  const n8n = spawn(process.execPath, ['--require', __filename, path.join(home, 'bin', 'n8n'), 'start'], { env, stdio, windowsHide: true });
  n8n.on('exit', (code) => process.exit(code ?? 1));

  const state = { auth: '', key: '' };
  const rest = (method, url, body) => call(inner, method, url, body, { cookie: `n8n-auth=${state.auth}` });
  const api = (method, url, body) => call(inner, method, url, body, { 'x-n8n-api-key': state.key });
  async function login() {
    const r = await call(inner, 'POST', '/rest/login', { emailOrLdapLoginId: owner.email, password: owner.password });
    const cookie = [r.headers['set-cookie'] ?? []].flat().find((c) => c.startsWith('n8n-auth='));
    if (!cookie) throw new Error(`n8n refused the owner's sign-in (${r.status})`);
    state.auth = cookie.split(';')[0].slice('n8n-auth='.length);
  }
  // The agents' API key: made once with the owner's session, kept in this file of the profile, never printed.
  async function apiKey() {
    const file = path.join(data, 'api-key.json');
    try {
      state.key = JSON.parse(fs.readFileSync(file, 'utf8')).key;
      if ((await api('GET', '/api/v1/workflows?limit=1')).status === 200) return;
    } catch {}
    const scopes = (await rest('GET', '/rest/api-keys/scopes')).body?.data;
    const made = await rest('POST', '/rest/api-keys', { label: `Orkestri ${new Date().toISOString().slice(0, 10)}`, scopes, expiresAt: null });
    state.key = made.body?.data?.rawApiKey;
    if (!state.key) throw new Error(`n8n made no API key (${made.status})`);
    fs.writeFileSync(file, JSON.stringify({ key: state.key }));
  }
  for (;;) {
    const r = await call(inner, 'GET', '/healthz/readiness').catch(() => null);
    if (r?.status === 200) break;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  try {
    await login();
    await apiKey();
  } catch (e) {
    n8n.kill();
    fail(`orkestri: ${e.message}`);
  }
  return { n8n, state, inner, login, rest, api };
}

async function serve(portText, token, data) {
  const port = Number(portText);
  const base = `http://127.0.0.1:${port}/`;
  let n8n = null;
  let relogging = null;
  const relogin = () => {
    relogging ??= n8n?.login().catch(() => {}).finally(() => setTimeout(() => (relogging = null), 5000));
  };

  // A request is the card's when it carries the cookie its first address set (`/orkestri/login?token=`): n8n then
  // sees the owner's session. Any other (a webhook, another program) reaches n8n as it is.
  const ours = (req) => (req.headers.cookie ?? '').split(/;\s*/).includes(`orkestri-n8n=${token}`);
  const headers = (req) => {
    const h = { ...req.headers };
    if (ours(req) && n8n?.state.auth) {
      const kept = (h.cookie ?? '').split(/;\s*/).filter((c) => c && !c.startsWith('n8n-auth=') && !c.startsWith('orkestri-n8n='));
      h.cookie = [...kept, `n8n-auth=${n8n.state.auth}`].join('; ');
    }
    return h;
  };
  // Only this address (a page of another site renamed to 127.0.0.1 is refused) and only pages of n8n itself.
  const hosts = [`127.0.0.1:${port}`, `localhost:${port}`];
  const allowed = (req) => hosts.includes(req.headers.host) && (!req.headers.origin || hosts.some((h) => req.headers.origin === `http://${h}`));

  const server = http.createServer((req, res) => {
    const url = new URL(req.url, base);
    if (url.pathname === '/orkestri/health') return res.writeHead(200).end();
    if (!allowed(req)) return res.writeHead(403).end();
    if (url.pathname === '/orkestri/ready') return res.writeHead(n8n ? 200 : 503).end();
    if (url.pathname === '/orkestri/login') {
      if (url.searchParams.get('token') !== token) return res.writeHead(403).end();
      // Kept a year (the token is kept between starts): the card's page, reloaded before Orkestri sends it here again
      // after a restart, is still signed in.
      // `next`: a page of n8n to open signed in (an item card's "Abrir no n8n"), never another site.
      const next = url.searchParams.get('next') ?? '/';
      const location = next.startsWith('/') && !next.startsWith('//') ? next : '/';
      return res.writeHead(302, { location, 'set-cookie': `orkestri-n8n=${token}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict` }).end();
    }
    if (!n8n) {
      if (req.method !== 'GET' || !(req.headers.accept ?? '').includes('text/html')) return res.writeHead(503).end();
      return res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(LOADING);
    }
    const up = http.request({ host: '127.0.0.1', port: n8n.inner, method: req.method, path: req.url, headers: headers(req) }, (r) => {
      if (r.statusCode === 401 && ours(req)) relogin();
      res.writeHead(r.statusCode, r.statusMessage, r.headers);
      r.pipe(res);
    });
    up.on('error', () => res.headersSent ? res.destroy() : res.writeHead(502).end());
    req.pipe(up);
  });
  // n8n's live updates (a WebSocket) go through the same way.
  server.on('upgrade', (req, socket, head) => {
    if (!allowed(req) || !n8n) return socket.destroy();
    const up = net.connect(n8n.inner, '127.0.0.1', () => {
      const lines = Object.entries(headers(req)).map(([k, v]) => `${k}: ${[v].flat().join(', ')}`);
      up.write(`${req.method} ${req.url} HTTP/1.1\r\n${lines.join('\r\n')}\r\n\r\n`);
      up.write(head);
      socket.pipe(up).pipe(socket);
    });
    up.on('error', () => socket.destroy());
    socket.on('error', () => up.destroy());
  });
  server.listen(port, '127.0.0.1');

  n8n = await boot(data, base, 'inherit');
  console.log(`orkestri: n8n ready at ${base}`);
  bridge((op, args) => ops(op, args, { rest: n8n.rest, api: n8n.api, inner: n8n.inner, data }));
}

const LOADING = `<!doctype html><meta charset="utf-8"><title>n8n</title><style>
body{margin:0;height:100vh;display:grid;place-items:center;font:14px system-ui,sans-serif;color:#666;background:#fff}
@media (prefers-color-scheme:dark){body{background:#1f1f1f;color:#aaa}}
i{display:block;width:20px;height:20px;margin:0 auto 12px;border:2px solid currentColor;border-right-color:transparent;border-radius:50%;animation:r .8s linear infinite}
@keyframes r{to{transform:rotate(1turn)}}</style><div><i></i><span id="t"></span></div><script>
const pt = navigator.language.startsWith('pt');
t.textContent = pt ? 'Iniciando o n8n…' : 'Starting n8n…';
setInterval(() => fetch('/orkestri/ready').then((r) => r.ok && location.reload(), () => (t.textContent = pt ? 'O n8n parou: abra-o de novo pela Loja.' : 'n8n stopped: open it again from the store.')), 1000);
</script>`;

// Orkestri's bridge: one JSON line each way, { id, op, args } -> { id, ok, text | error }.
function bridge(handle) {
  const [port, token] = (process.env.ORKESTRI_BRIDGE ?? '').split(':');
  if (!token) return;
  const s = net.connect(Number(port), '127.0.0.1', () => s.write(JSON.stringify({ token }) + '\n'));
  let buffer = '';
  s.on('data', (d) => {
    buffer += d;
    for (let i; (i = buffer.indexOf('\n')) >= 0;) {
      const { id, op, args } = JSON.parse(buffer.slice(0, i));
      buffer = buffer.slice(i + 1);
      handle(op, args ?? []).then((text) => ({ id, ok: true, text }), (e) => ({ id, ok: false, error: e.message })).then((r) => s.write(JSON.stringify(r) + '\n'));
    }
  });
  s.on('error', () => {});
  s.on('close', () => setTimeout(() => bridge(handle), 2000));
}

const OFFERED = 'workflows, create <workflow JSON>, run <id|name> [JSON], executions [id|workflow], activate <id|name>, deactivate <id|name>, item <id|name>, items, '
  + 'types [search], type <node type>, credentials [type], credential-type <type>, credential-new <type> <name> <JSON>, sync <chain JSON>, flow <workflow>, export <workflow>';
// The words of a workflow card (Orkestri's item card: `item`, `items`) in the app's language.
const pt = (process.env.ORKESTRI_LANG ?? 'pt').startsWith('pt');
const say = (p, e) => (pt ? p : e);
const ago = (t) => {
  const s = Math.max(0, (Date.now() - new Date(t)) / 1000);
  const [n, u] = s < 60 ? [Math.round(s), 's'] : s < 3600 ? [Math.round(s / 60), 'min'] : s < 86400 ? [Math.round(s / 3600), 'h'] : [Math.round(s / 86400), 'd'];
  return say(`há ${n} ${u}`, `${n} ${u} ago`);
};
const STATUS = { success: ['sucesso', 'success'], error: ['erro', 'error'], crashed: ['falhou', 'crashed'], canceled: ['cancelada', 'canceled'],
  running: ['rodando', 'running'], waiting: ['esperando', 'waiting'], new: ['começando', 'starting'] };
const TONE = { success: 'success', error: 'error', crashed: 'error', running: 'running', waiting: 'running', new: 'running' };
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const json = (text, why) => {
  try { return JSON.parse(text); } catch { throw new Error(why); }
};
const clip = (text, max = 3000) => (text.length > max ? `${text.slice(0, max)}… (${text.length} characters)` : text);
const said = (r) => {
  if (r.status >= 300) throw new Error(`n8n answered ${r.status}: ${r.body?.message ?? clip(JSON.stringify(r.body), 300)}`);
  return r.body;
};

async function everything(api, url) {
  const out = [];
  for (let cursor = ''; ;) {
    const page = said(await api('GET', `${url}${url.includes('?') ? '&' : '?'}limit=250${cursor ? `&cursor=${cursor}` : ''}`));
    out.push(...page.data);
    if (!page.nextCursor) return out;
    cursor = encodeURIComponent(page.nextCursor);
  }
}

// What an agent asks through `orkestri code "<card>" <op>`. Orkestri passes any op as the agent gave it (this is the
// package's controller, `"controller": "bridge"`): each op's arguments are checked here.
const ARITY = { workflows: [0, 0, 'workflows'], create: [1, 1, 'create <workflow JSON>'], run: [1, Infinity, 'run <id|name> [JSON]'], executions: [0, 1, 'executions [id|workflow]'],
  activate: [1, 1, 'activate <id|name>'], deactivate: [1, 1, 'deactivate <id|name>'], item: [1, 1, 'item <id|name>'], items: [0, 0, 'items'],
  types: [0, 1, 'types [search]'], type: [1, 1, 'type <node type>'], credentials: [0, 1, 'credentials [type]'], 'credential-type': [1, 1, 'credential-type <type>'],
  'credential-new': [3, 3, 'credential-new <type> <name> <data JSON>'], sync: [1, 1, 'sync <chain JSON>'], flow: [1, 1, 'flow <workflow id>'], export: [1, 1, 'export <workflow id|name>'] };
async function ops(op, args, { rest, api, inner, data }) {
  const want = ARITY[op];
  if (want && (args.length < want[0] || args.length > want[1])) throw new Error(`Usage: ${want[2]}`);
  const workflows = () => everything(api, '/api/v1/workflows');
  const find = async (ref) => {
    const all = await workflows();
    const hits = all.filter((w) => w.id === ref).concat(all.filter((w) => w.name.toLowerCase() === String(ref).toLowerCase()));
    const ids = [...new Set(hits.map((w) => w.id))];
    if (ids.length !== 1) throw new Error(ids.length ? `${ref} names ${ids.length} workflows: use its id (${ids.join(', ')})` : `no workflow ${ref}: see workflows`);
    return said(await api('GET', `/api/v1/workflows/${ids[0]}`));
  };
  const execution = async (id) => said(await api('GET', `/api/v1/executions/${id}?includeData=true`));
  const settle = async (id) => {
    for (let i = 0; i < 80; i++) {
      const e = await execution(id).catch(() => null);
      if (e && !['new', 'running', 'waiting'].includes(e.status)) return e;
      await sleep(300);
    }
    return { id, status: 'running', note: `still running: executions ${id} later` };
  };
  if (op === 'workflows') {
    const all = await workflows();
    return all.length ? all.map((w) => `${w.id}  ${w.name}${w.active ? '  (published)' : ''}`).join('\n') : 'no workflows yet';
  }
  if (op === 'create') {
    const w = json(args.join(' '), 'create needs the workflow as JSON: { "name", "nodes", "connections" }');
    const made = said(await api('POST', '/api/v1/workflows', { name: w.name, nodes: w.nodes, connections: w.connections ?? {}, settings: w.settings ?? {} }));
    return `created ${made.id}  ${made.name}`;
  }
  // A workflow run from its trigger, waited for: what a webhook answered and the execution (both `run` and `flow`).
  const runIt = async (w, input) => {
    const hook = w.nodes.find((n) => n.type === 'n8n-nodes-base.webhook' && !n.disabled);
    const trigger = (input === undefined ? w.nodes.find((n) => n.type === 'n8n-nodes-base.manualTrigger' && !n.disabled) : undefined) ?? hook
      ?? w.nodes.find((n) => /trigger$/i.test(n.type) && !n.disabled);
    if (!trigger) throw new Error(`${w.name} has no trigger: add a Manual Trigger (or a Webhook to give it JSON)`);
    if (input !== undefined && trigger !== hook) throw new Error(`${w.name} takes no input: its first node must be a Webhook to receive JSON`);
    const before = new Set((said(await api('GET', `/api/v1/executions?workflowId=${w.id}&limit=20`)).data ?? []).map((e) => e.id));
    let answered = '';
    if (trigger === hook) {
      // A Webhook is called with the JSON as its body: its published address, or n8n's test address (which listens once).
      const p = String(hook.parameters?.path ?? hook.webhookId ?? '').replace(/^\//, '');
      if (!w.active) {
        const r = said(await rest('POST', `/rest/workflows/${w.id}/run`, { triggerToStartFrom: { name: hook.name } }));
        if (!r.data?.waitingForWebhook) throw new Error('n8n did not listen on the test webhook');
      }
      const method = hook.parameters?.httpMethod ?? 'GET', at = `/${w.active ? 'webhook' : 'webhook-test'}/${p}`;
      const r = method === 'GET' ? await call(inner, 'GET', `${at}?${new URLSearchParams(input ?? {})}`) : await call(inner, method, at, input ?? {});
      answered = `webhook answered ${r.status}: ${clip(typeof r.body === 'string' ? r.body : JSON.stringify(r.body), 1000)}\n`;
    } else {
      const r = said(await rest('POST', `/rest/workflows/${w.id}/run`, { triggerToStartFrom: { name: trigger.name } }));
      if (r.data?.executionId) return { answered, execution: await settle(r.data.executionId) };
      if (r.data?.waitingForWebhook) throw new Error(`${w.name} waits for an event (${trigger.type}): it cannot be run from here`);
    }
    for (let i = 0; i < 40; i++) {
      const fresh = (said(await api('GET', `/api/v1/executions?workflowId=${w.id}&limit=5`)).data ?? []).find((e) => !before.has(e.id));
      if (fresh) return { answered, execution: await settle(fresh.id) };
      await sleep(300);
    }
    return { answered: `${answered}no execution of ${w.name} started` };
  };
  if (op === 'run') {
    const w = await find(args[0]);
    const input = args.length > 1 ? json(args.slice(1).join(' '), 'the input must be JSON (a shell may strip its quotes: pass it as --file input.json)') : undefined;
    const { answered, execution: e } = await runIt(w, input);
    return e ? answered + describe(e, w.name) : answered;
  }
  const blocks = await blockOps(op, args, { rest, api, data, find, runIt });
  if (blocks !== undefined) return blocks;
  // Orkestri's item card of a workflow: what it shows (its state, its last execution, its actions, its page).
  if (op === 'items') return JSON.stringify((await workflows()).map((w) => ({ ref: w.id, title: w.name })));
  if (op === 'item') {
    const w = await find(args[0]);
    const last = (said(await api('GET', `/api/v1/executions?workflowId=${w.id}&limit=1`)).data ?? [])[0];
    const took = last?.stoppedAt ? `, ${new Date(last.stoppedAt) - new Date(last.startedAt)} ms` : '';
    const lines = [
      { text: w.active ? say('Publicado: roda pelos seus gatilhos', 'Published: runs on its triggers') : say('Não publicado', 'Not published'), tone: w.active ? 'success' : 'muted' },
      last ? { text: `${say('Última execução', 'Last run')}: ${(STATUS[last.status] ?? [last.status, last.status])[pt ? 0 : 1]} ${ago(last.startedAt)}${took}`, tone: TONE[last.status] ?? 'muted' }
        : { text: say('Nunca executado', 'Never run'), tone: 'muted' },
    ];
    const actions = [{ op: 'run', label: say('Executar', 'Run') }, w.active ? { op: 'deactivate', label: say('Despublicar', 'Unpublish') } : { op: 'activate', label: say('Publicar', 'Publish') }];
    // `${token}` is filled by Orkestri (the card's sign-in, never printed here).
    return JSON.stringify({ title: w.name, lines, actions, blocks: true, open: '/orkestri/login?token=${token}&next=' + encodeURIComponent(`/workflow/${w.id}`) });
  }
  if (op === 'activate' || op === 'deactivate') {
    const w = await find(args[0]);
    said(await api('POST', `/api/v1/workflows/${w.id}/${op}`));
    return `${w.name}: ${op === 'activate' ? say('publicado', 'published') : say('não publicado', 'unpublished')}`;
  }
  if (op === 'executions') {
    const names = Object.fromEntries((await workflows()).map((w) => [w.id, w.name]));
    // An execution's id is a number; anything else names a workflow, whose last 10 are listed.
    if (args[0] && /^\d+$/.test(args[0])) {
      const e = await execution(args[0]);
      return describe(e, names[e.workflowId]);
    }
    const only = args[0] ? `&workflowId=${(await find(args[0])).id}` : '';
    const list = said(await api('GET', `/api/v1/executions?limit=10${only}`)).data ?? [];
    const took = (e) => (e.stoppedAt ? `  ${new Date(e.stoppedAt) - new Date(e.startedAt)} ms` : '');
    return list.length ? list.map((e) => `${e.id}  ${names[e.workflowId] ?? e.workflowId}  ${e.status}  ${e.startedAt}${took(e)}`).join('\n') : 'no executions yet';
  }
  throw new Error(`${op} is not offered by n8n: only ${OFFERED}`);
}

// ---- Blocks (BUGS #110): n8n's nodes as Orkestri's block cards (contributes.cards "serviceBlock") ----------------
// The catalogue is n8n's own (`/types/nodes.json`: every node type with its description; `/types/credentials.json`),
// read once per start and kept on disk per n8n version, so every node n8n has is a block.
const kept = {};
async function typesOf(rest, data, what) {
  if (kept[what]) return kept[what];
  const version = (() => { try { return require(path.join(data, 'n8n', 'node_modules', 'n8n', 'package.json')).version; } catch { return 'x'; } })();
  const file = path.join(data, 'cache', `${what}-${version}.json`);
  try { kept[what] = JSON.parse(fs.readFileSync(file, 'utf8')); } catch {}
  if (!kept[what]) {
    kept[what] = said(await rest('GET', `/types/${what}.json`));
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, JSON.stringify(kept[what]));
  }
  return kept[what];
}
const newest = (v) => (Array.isArray(v) ? Math.max(...v) : v ?? 1);
// The newest description of each node type, without the ones a chain of blocks cannot hold (hidden ones, sticky
// notes, AI sub-nodes, whose outputs are not `main`).
async function nodeTypes(rest, data) {
  const by = new Map();
  for (const t of await typesOf(rest, data, 'nodes')) {
    const was = by.get(t.name);
    if (!was || newest(t.version) > newest(was.version)) by.set(t.name, t);
  }
  const main = (o) => typeof o === 'string' || (Array.isArray(o) && o.some((x) => x === 'main' || x?.type === 'main'));
  return [...by.values()].filter((t) => !t.hidden && t.name !== 'n8n-nodes-base.stickyNote' && main(t.outputs ?? ['main']));
}
const category = (t) => (t.group?.includes('trigger') ? 'Triggers' : t.codex?.categories?.[0] ?? 'Other');
// How many outputs a node has: a number, or 0 when its parameters decide (Switch).
const outputs = (t) => (Array.isArray(t.outputs) ? t.outputs.filter((x) => x === 'main' || x?.type === 'main').length : 0);
async function blockOps(op, args, { rest, api, data, find, runIt }) {
  if (op === 'types') {
    const q = (args[0] ?? '').toLowerCase();
    return JSON.stringify((await nodeTypes(rest, data)).filter((t) => !q || `${t.displayName} ${t.name} ${category(t)}`.toLowerCase().includes(q))
      .map((t) => ({ type: t.name, name: t.displayName, category: category(t), version: newest(t.version), trigger: t.group?.includes('trigger') ?? false })));
  }
  if (op === 'type') {
    const t = (await nodeTypes(rest, data)).find((x) => x.name === args[0] || x.displayName.toLowerCase() === args[0].toLowerCase());
    if (!t) throw new Error(`no node type ${args[0]}: see types`);
    const credentials = [...(t.credentials ?? [])];
    // HTTP Request picks its credential's type in a parameter.
    if (t.name === 'n8n-nodes-base.httpRequest') credentials.push({ fromParameter: 'genericAuthType', displayOptions: { show: { authentication: ['genericCredentialType'] } } },
      { fromParameter: 'nodeCredentialType', displayOptions: { show: { authentication: ['predefinedCredentialType'] } } });
    return JSON.stringify({ type: t.name, version: newest(t.version), name: t.displayName, description: t.description, defaults: t.defaults ?? {}, category: category(t),
      trigger: t.group?.includes('trigger') ?? false, outputs: outputs(t), outputNames: t.outputNames ?? [], inputs: Array.isArray(t.inputs) ? t.inputs.length : 1,
      properties: t.properties ?? [], credentials });
  }
  if (op === 'credentials') {
    const list = said(await rest('GET', '/rest/credentials')).data ?? [];
    return JSON.stringify(list.filter((c) => !args[0] || c.type === args[0]).map((c) => ({ id: c.id, name: c.name, type: c.type })));
  }
  if (op === 'credential-type') {
    const all = await typesOf(rest, data, 'credentials');
    const c = all.find((x) => x.name === args[0]);
    if (!c) throw new Error(`no credential type ${args[0]}`);
    const oauth = (name, depth = 0) => /oauth/i.test(name) || (depth < 5 && (all.find((x) => x.name === name)?.extends ?? []).some((e) => oauth(e, depth + 1)));
    return JSON.stringify({ type: c.name, name: c.displayName, oauth: oauth(c.name), properties: c.properties ?? [] });
  }
  if (op === 'credential-new') {
    const made = said(await api('POST', '/api/v1/credentials', { type: args[0], name: args[1], data: json(args[2], 'the credential data must be JSON') }));
    return JSON.stringify({ id: made.id, name: made.name, type: args[0] });
  }
  // A chain of blocks made the workflow it is: created once, then updated in place (its id kept in the blocks).
  if (op === 'sync') {
    const c = json(args[0], 'sync needs the chain as JSON');
    const name = new Map(c.blocks.map((b) => [b.id, b.name]));
    const nodes = c.blocks.map((b) => {
      const n = { id: b.id, name: b.name, type: b.type, typeVersion: b.version, position: [Math.round(b.x ?? 0), Math.round(b.y ?? 0)], parameters: b.parameters ?? {} };
      if (b.credentials && Object.keys(b.credentials).length) n.credentials = b.credentials;
      // A Webhook needs an id and a path of its own (n8n's editor makes them; here the block's id).
      if (b.type === 'n8n-nodes-base.webhook') { n.webhookId = b.id; n.parameters = { path: b.id, ...n.parameters }; }
      return n;
    });
    const connections = {};
    for (const l of c.links ?? []) {
      const from = name.get(l.from), to = name.get(l.to);
      if (!from || !to) continue;
      const outs = (connections[from] ??= { main: [] }).main;
      while (outs.length <= (l.output ?? 0)) outs.push([]);
      outs[l.output ?? 0].push({ node: to, type: 'main', index: l.input ?? 0 });
    }
    const body = { nodes, connections, settings: { executionOrder: 'v1' } };
    const was = c.workflow ? await api('GET', `/api/v1/workflows/${c.workflow}`) : null;
    if (was?.status === 200) {
      said(await api('PUT', `/api/v1/workflows/${c.workflow}`, { name: was.body.name, ...body }));
      return JSON.stringify({ workflow: c.workflow });
    }
    const made = said(await api('POST', '/api/v1/workflows', { name: c.name || 'Orkestri', ...body }));
    return JSON.stringify({ workflow: made.id });
  }
  // A run of a chain's workflow: each node's last run, as its block shows it.
  if (op === 'flow') {
    const w = said(await api('GET', `/api/v1/workflows/${args[0]}`));
    const { answered, execution: e } = await runIt(w);
    if (!e) throw new Error(answered.trim());
    const runs = e.data?.resultData?.runData ?? {};
    const nodes = {};
    for (const [n, list] of Object.entries(runs)) {
      const r = list.at(-1) ?? {};
      const outs = (r.data?.main ?? []).map((items) => (items ?? []).map((i) => i.json));
      nodes[n] = { ms: r.executionTime ?? null, error: r.error?.message ? `${r.error.message}${r.error.description ? ` (${r.error.description})` : ''}` : null,
        count: outs.reduce((a, o) => a + o.length, 0), items: clip(JSON.stringify(outs.length > 1 ? outs : outs[0] ?? [], null, 1), 4000) };
    }
    const error = e.data?.resultData?.error;
    return JSON.stringify({ execution: e.id, status: e.status, error: error ? `${error.node?.name ? `${error.node.name}: ` : ''}${error.message}` : null, nodes, webhook: answered.trim() || null });
  }
  // A workflow as blocks: its nodes and their links, for Orkestri to lay out (Montar no canvas).
  if (op === 'export') {
    const w = await find(args[0]);
    const links = [];
    for (const [from, outs] of Object.entries(w.connections ?? {})) {
      (outs.main ?? []).forEach((targets, output) => (targets ?? []).forEach((t) => links.push({ from, to: t.node, output, input: t.index ?? 0 })));
    }
    return JSON.stringify({ workflow: w.id, name: w.name, blocks: w.nodes.filter((n) => n.type !== 'n8n-nodes-base.stickyNote')
      .map((n) => ({ name: n.name, type: n.type, version: n.typeVersion, parameters: n.parameters ?? {}, credentials: n.credentials ?? {}, x: n.position?.[0] ?? 0, y: n.position?.[1] ?? 0 })), links });
  }
  return undefined;
}

// An execution for an agent: its status, then the error (and the node it came from), or the last node's items.
function describe(e, name) {
  const head = `execution ${e.id} of ${name ?? e.workflowId}: ${e.status}${e.note ? ` (${e.note})` : ''}`;
  const result = e.data?.resultData;
  if (!result) return head;
  const last = result.lastNodeExecuted;
  const run = last ? result.runData?.[last]?.at(-1) : undefined;
  const error = result.error ?? run?.error;
  const where = error?.node?.name ?? last;
  if (error) return `${head}\nerror${where ? ` in ${where}` : ''}: ${error.message}${error.description ? ` (${error.description})` : ''}`;
  const items = (run?.data?.main ?? []).flat().filter(Boolean).map((i) => i.json);
  return `${head}\n${last}: ${clip(JSON.stringify(items))}`;
}
