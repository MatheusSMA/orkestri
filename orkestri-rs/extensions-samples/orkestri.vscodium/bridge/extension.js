// Orkestri bridge: this VSCodium window answers the Orkestri card it lives in. Orkestri listens on 127.0.0.1 and gives
// the program ORKESTRI_BRIDGE=<port>:<token>; the bridge connects, says the token, then answers one JSON line per
// request ({ id, op, args, cwd } -> { id, ok, text | error }): the canvas zoom, and what a linked terminal asks
// (`orkestri code "<card>" open | editors | read | problems | run`). It is the package's controller
// (`"controller": "bridge"`): Orkestri passes any op and its arguments as given, so each op's arguments are checked here,
// and a relative path is from `cwd`, the folder the agent asked from.
const vscode = require('vscode');
const net = require('net');
const path = require('path');

const MAX = 100000;
const cut = text => (text.length > MAX ? `${text.slice(0, MAX)}\n… ${text.length - MAX} more characters` : text);
const where = (uri, pos) => `${uri.fsPath}:${pos.line + 1}:${pos.character + 1}`;

// What each op of an agent takes: [least, most] arguments, and its usage line.
const USAGE = {
  open: [1, 1, 'open path[:line[:column]]'], editors: [0, 0, 'editors'], read: [0, 0, 'read'], problems: [0, 0, 'problems'],
  run: [1, Infinity, 'run command [args]'],
};

const ops = {
  // `path:line[:column]`, made absolute from the agent's folder (`answer`).
  async open(target = '') {
    const [, file, line = '1', column = '1'] = /^(.*?)(?::(\d+))?(?::(\d+))?$/.exec(target);
    const at = new vscode.Position(Math.max(0, line - 1), Math.max(0, column - 1));
    const document = await vscode.workspace.openTextDocument(vscode.Uri.file(file));
    await vscode.window.showTextDocument(document, { selection: new vscode.Range(at, at), preview: false });
    return `opened ${where(document.uri, at)}`;
  },
  editors() {
    const active = vscode.window.tabGroups.activeTabGroup.activeTab;
    const rows = vscode.window.tabGroups.all.flatMap(group => group.tabs).map(tab =>
      `${tab === active ? '*' : '-'} ${tab.input && tab.input.uri ? tab.input.uri.fsPath : tab.label}${tab.isDirty ? ' (unsaved)' : ''}`);
    return rows.join('\n') || 'no editors open';
  },
  read() {
    const editor = vscode.window.activeTextEditor;
    if (!editor) throw new Error('no active editor');
    const { document, selection } = editor;
    if (selection.isEmpty) return cut(`${where(document.uri, selection.active)}\n${document.getText()}`);
    return cut(`${where(document.uri, selection.start)}-${selection.end.line + 1}:${selection.end.character + 1} (selection)\n${document.getText(selection)}`);
  },
  problems() {
    const severity = ['error', 'warning', 'info', 'hint'];
    const rows = vscode.languages.getDiagnostics().flatMap(([uri, list]) => list.map(d =>
      `${where(uri, d.range.start)} ${severity[d.severity]} ${d.message}${d.source ? ` (${d.source})` : ''}`));
    return rows.length ? cut(rows.join('\n')) : 'no problems';
  },
  // Each argument is JSON when it parses (numbers, objects), a text otherwise.
  async run(command, ...args) {
    if (!command) throw new Error('run needs a command id');
    const out = await vscode.commands.executeCommand(command, ...args.map(a => { try { return JSON.parse(a); } catch { return a; } }));
    return out === undefined ? 'done' : cut(typeof out === 'string' ? out : JSON.stringify(out) ?? String(out));
  },
  // From Orkestri: the canvas zoom as VS Code's zoom level (each step 20 %).
  async zoom(level) {
    await vscode.workspace.getConfiguration('window').update('zoomLevel', level, vscode.ConfigurationTarget.Global);
    return 'ok';
  },
};

function activate(context) {
  const [port, token] = (process.env.ORKESTRI_BRIDGE || '').split(':');
  if (!port || !token) return;
  let socket;
  let ended = false;
  const connect = () => {
    let buffer = '';
    socket = net.connect(Number(port), '127.0.0.1', () => socket.write(`${JSON.stringify({ token })}\n`));
    socket.setEncoding('utf8');
    socket.on('data', chunk => {
      buffer += chunk;
      for (let at = buffer.indexOf('\n'); at >= 0; at = buffer.indexOf('\n')) {
        const line = buffer.slice(0, at);
        buffer = buffer.slice(at + 1);
        answer(socket, line);
      }
    });
    socket.on('error', () => {});
    // Orkestri restarted its side, or is busy: try again.
    socket.on('close', () => { if (!ended) setTimeout(connect, 1000); });
  };
  const answer = async (to, line) => {
    let request;
    try { request = JSON.parse(line); } catch { return; }
    let reply;
    try {
      const op = Object.prototype.hasOwnProperty.call(ops, request.op) ? ops[request.op] : null;
      if (!op) throw new Error(`unknown action ${request.op}; use open, editors, read, problems or run`);
      const args = request.args || [];
      const usage = USAGE[request.op];
      if (usage && (args.length < usage[0] || args.length > usage[1])) throw new Error(`Usage: ${usage[2]}`);
      if (request.op === 'open') args[0] = path.resolve(request.cwd || '', args[0]);
      reply = { id: request.id, ok: true, text: await op(...args) };
    } catch (e) {
      reply = { id: request.id, ok: false, error: String((e && e.message) || e) };
    }
    if (!to.destroyed) to.write(`${JSON.stringify(reply)}\n`);
  };
  connect();
  context.subscriptions.push({ dispose: () => { ended = true; socket.destroy(); } });
}

module.exports = { activate, deactivate() {} };
