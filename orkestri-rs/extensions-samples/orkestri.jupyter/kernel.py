"""The notebook cells' controller (the manifest's `contributes.cards[].controller`): one per pipeline, kept alive by
Orkestri and spoken to in JSON lines, one request on stdin and its answer on stdout:

  {"id": 1, "op": "start", "args": ["<python.exe>" or ""]}  -> {"id": 1, "ok": true, "text": "<the kernel's name>"}
  {"id": 2, "op": "execute", "args": ["<code>"]}            -> {"id": 2, "event": {"msg_type", "content"}} for each of
                                                               its messages, then {"id": 2, "ok": true, "text":
                                                               "ok" | "error" | "aborted", "count": <execution count>}
  {"id": 5, "op": "complete", "args": ["<code>", <cursor>]} -> {"id": 5, "ok": true, "text": "{\"matches\": [...],
                                                               \"start\": n, \"end\": n}"} (chars of the code)
  {"id": 3, "op": "interrupt"}                              -> {"id": 3, "ok": true, "text": "interrupted"}
  {"id": 4, "op": "stop"}                                   -> {"id": 4, "ok": true, "text": "stopped"}, then it ends

A refusal is {"id", "ok": false, "error"}. It starts the kernel (ipykernel, on "" this package's own Python, else the
one given) with jupyter_client in ORKESTRI_FOLDER, keeps its connection file and log in ORKESTRI_INSTANCE, and ends
with its stdin (Orkestri gone) or with the kernel. The kernel of the package's Python keeps to itself: IPython's
profile and the packages `%pip install` adds in the extension's data folder (ORKESTRI_DATA), never the person's own.
"""
import json
import os
import queue
import subprocess
import sys
import threading
import uuid

from jupyter_client.blocking import BlockingKernelClient
from jupyter_client.connect import write_connection_file
from jupyter_client.launcher import launch_kernel

CREATE_NO_WINDOW = 0x08000000
out_lock = threading.Lock()
kernel = {}


def say(line):
    with out_lock:
        sys.stdout.write(json.dumps(line) + '\n')
        sys.stdout.flush()


def last_lines(path, n=2):
    try:
        lines = [l.strip() for l in open(path, encoding='utf-8', errors='replace') if l.strip()]
    except OSError:
        return ''
    return ' '.join(lines[-n:])


def environment(python, own):
    """The kernel's environment: its folder and Scripts first on PATH, so `!pip` is its own."""
    env = {k: v for k, v in os.environ.items() if not k.startswith('ORKESTRI_')}
    folder = os.path.dirname(python)
    path = [folder, os.path.join(folder, 'Scripts')]
    env['PIP_DISABLE_PIP_VERSION_CHECK'] = '1'
    if own:
        data = os.environ.get('ORKESTRI_DATA') or folder
        base = os.path.join(data, 'python-packages')
        # CPython's user site on Windows: <base>\\Python3XY\\site-packages; made now, so a package is importable at once.
        version = f'Python{sys.version_info.major}{sys.version_info.minor}'
        os.makedirs(os.path.join(base, version, 'site-packages'), exist_ok=True)
        path.insert(0, os.path.join(base, version, 'Scripts'))
        env.update(PYTHONUSERBASE=base, PIP_USER='1', PIP_NO_CACHE_DIR='1', IPYTHONDIR=os.path.join(data, 'ipython'))
    env['PATH'] = os.pathsep.join(path + [env.get('PATH', '')])
    return env


def start(python):
    own = not python
    python = python or sys.executable
    here = os.environ.get('ORKESTRI_INSTANCE') or os.path.dirname(os.path.abspath(__file__))
    os.makedirs(here, exist_ok=True)
    connection, _ = write_connection_file(os.path.join(here, f'kernel-{uuid.uuid4()}.json'), ip='127.0.0.1', key=str(uuid.uuid4()).encode())
    log_path = connection[:-5] + '.log'
    log = open(log_path, 'w')
    proc = launch_kernel([python, '-m', 'ipykernel_launcher', '-f', connection], stdout=subprocess.DEVNULL, stderr=log,
                         env=environment(python, own), cwd=os.environ.get('ORKESTRI_FOLDER') or None, creationflags=CREATE_NO_WINDOW)
    client = BlockingKernelClient(connection_file=connection)
    client.load_connection_file()
    client.start_channels(stdin=False)
    for _ in range(30):  # 60 s at most
        if proc.poll() is not None:
            raise RuntimeError(last_lines(log_path) or f'the kernel ended ({proc.returncode})')
        try:
            client.wait_for_ready(timeout=2)
            break
        except RuntimeError:
            continue
    else:
        raise RuntimeError('the kernel did not answer in 60 s')
    kernel.update(proc=proc, client=client, connection=connection, log=log_path)
    # The kernel ending (a cell ran exit()) ends this controller: the cells' next run starts a new one.
    threading.Thread(target=lambda: (proc.wait(), ended.wait(2), os._exit(0)), daemon=True).start()
    return 'Python (Jupyter)' if own else python


ended = threading.Event()


def execute(id, code):
    client, proc = kernel['client'], kernel['proc']
    msg_id = client.execute(code, silent=False, store_history=True, user_expressions={}, allow_stdin=False, stop_on_error=True)
    while True:
        try:
            msg = client.get_iopub_msg(timeout=1)
        except queue.Empty:
            if proc.poll() is not None:
                ended.set()
                return say({'id': id, 'ok': False, 'error': 'the kernel stopped while running this cell'})
            continue
        if msg['parent_header'].get('msg_id') != msg_id:
            continue
        kind = msg['msg_type']
        if kind == 'status':
            if msg['content'].get('execution_state') == 'idle':
                break
            continue
        say({'id': id, 'event': {'msg_type': kind, 'content': msg['content']}})
    status, count = 'ok', None
    while True:
        try:
            reply = client.get_shell_msg(timeout=5)
        except queue.Empty:
            break
        if reply['parent_header'].get('msg_id') == msg_id:
            status, count = reply['content'].get('status', 'ok'), reply['content'].get('execution_count')
            break
    say({'id': id, 'ok': True, 'text': status, 'count': count})


completing = threading.Lock()


def complete(id, code, cursor):
    """IPython's completion at char `cursor`, on a client of its own (the runner's waits on its replies); while a cell
    runs the kernel answers after it, so 3 s at most."""
    with completing:
        client = kernel.get('completer')
        if client is None:
            client = BlockingKernelClient(connection_file=kernel['connection'])
            client.load_connection_file()
            client.start_channels(iopub=False, stdin=False, hb=False, control=False)
            kernel['completer'] = client
        msg_id = client.complete(code, cursor)
        while True:
            reply = client.get_shell_msg(timeout=3)
            if reply['parent_header'].get('msg_id') == msg_id:
                break
    c = reply['content']
    say({'id': id, 'ok': True, 'text': json.dumps({'matches': c.get('matches', []), 'start': c.get('cursor_start', cursor), 'end': c.get('cursor_end', cursor)})})


def safely(f, id, *args):
    try:
        f(id, *args)
    except Exception as e:
        say({'id': id, 'ok': False, 'error': str(e) or type(e).__name__})


def stop():
    proc, client = kernel.get('proc'), kernel.get('client')
    if client:
        try:
            client.shutdown()
            proc.wait(1)
        except Exception:
            pass
    if proc and proc.poll() is None:
        proc.kill()
    for f in (kernel.get('connection'), kernel.get('log')):
        try:
            os.remove(f)
        except (TypeError, OSError):
            pass


def main():
    sys.stdin.reconfigure(encoding='utf-8')
    runs = queue.Queue()

    def runner():
        while True:
            id, code = runs.get()
            try:
                execute(id, code)
            except Exception as e:
                say({'id': id, 'ok': False, 'error': str(e)})

    threading.Thread(target=runner, daemon=True).start()
    for line in sys.stdin:
        try:
            request = json.loads(line)
        except ValueError:
            continue
        id, op, args = request.get('id'), request.get('op'), request.get('args') or []
        try:
            if op == 'start':
                say({'id': id, 'ok': True, 'text': start(args[0] if args else '')})
            elif op == 'execute' and kernel:
                runs.put((id, args[0] if args else ''))
            elif op == 'complete' and kernel:
                threading.Thread(target=safely, args=(complete, id, args[0], args[1]), daemon=True).start()
            elif op == 'interrupt' and kernel:
                from jupyter_client.win_interrupt import send_interrupt
                send_interrupt(kernel['proc'].win32_interrupt_event)
                say({'id': id, 'ok': True, 'text': 'interrupted'})
            elif op == 'stop':
                stop()
                say({'id': id, 'ok': True, 'text': 'stopped'})
                break
            else:
                say({'id': id, 'ok': False, 'error': f'{op} is not offered: start, execute, complete, interrupt, stop (after start)'})
        except Exception as e:
            say({'id': id, 'ok': False, 'error': str(e)})
    stop()
    os._exit(0)


if __name__ == '__main__':
    main()
