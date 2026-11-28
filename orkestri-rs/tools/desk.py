"""Own (item 69): a test run on a desktop of its own (same window station, never the input desktop), for runs that
start a window app's program (VSCodium): nothing the test app or the program does can show on the person's screen or
take their focus. Started from tools/shot.sh, VSCodium took the foreground twice (it inherits the right to from the
shell that started the test): never run a window app that way.

  python tools/desk.py start <Orkestri.exe> <ORK_DATA> <port>   creates the desktop, starts the app there off screen
                                                                (as shot.sh does; build first, stop it by its path)
  python tools/desk.py <native.py command> <args...>             tools/native.py on that desktop (info, shot, ...)
  python tools/desk.py <script.py> <args...>                     any script on that desktop

ORK_DESK names the desktop (default orkestri-test): parallel runs use their own. WinEvents are not raised on such a
desktop, so a program's window is caught there by looking for it (native_window.rs `find`), not as it is created.
"""
import ctypes, ctypes.wintypes as w, os, runpy, sys, time

k32, u32 = ctypes.windll.kernel32, ctypes.windll.user32
DESK = os.environ.get("ORK_DESK", "orkestri-test")
u32.CreateDesktopW.restype = u32.OpenDesktopW.restype = ctypes.c_void_p
u32.SetThreadDesktop.argtypes = [ctypes.c_void_p]


class Startup(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR)] + [
        (n, w.DWORD) for n in ("x", "y", "cx", "cy", "chars_x", "chars_y", "fill", "flags")] + [
        ("show", w.WORD), ("reserved2", w.WORD), ("reserved3", ctypes.c_void_p), ("stdin", w.HANDLE), ("stdout", w.HANDLE), ("stderr", w.HANDLE)]


class Process(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


if sys.argv[1] == "start":
    exe, data, port = sys.argv[2:5]
    assert u32.CreateDesktopW(DESK, None, None, 0, 0x10000000, None), ctypes.GetLastError()  # GENERIC_ALL
    env = dict(os.environ, EGUI_INSPECTION=f"127.0.0.1:{port}", ORK_OFFSCREEN="1", ORK_NO_MATERIAL="1", ORK_DATA=data)
    block = ctypes.create_unicode_buffer("".join(f"{k}={v}\0" for k, v in env.items()) + "\0")
    startup, process = Startup(), Process()
    startup.cb, startup.desktop = ctypes.sizeof(Startup), "WinSta0\\" + DESK
    # CREATE_UNICODE_ENVIRONMENT
    assert k32.CreateProcessW(exe, None, None, None, False, 0x400, block, os.path.dirname(exe), ctypes.byref(startup), ctypes.byref(process)), ctypes.GetLastError()
    print("started", process.pid, "on", DESK)
    time.sleep(5)  # this process's handle keeps the desktop until the app's first thread is on it
else:
    desk = u32.OpenDesktopW(DESK, 0, False, 0x10000000)
    assert desk and u32.SetThreadDesktop(desk), ctypes.GetLastError()
    here = os.path.dirname(os.path.abspath(__file__))
    sys.path.insert(0, here)
    script = sys.argv[1] if sys.argv[1].endswith(".py") else os.path.join(here, "native.py")
    sys.argv = sys.argv[1:] if sys.argv[1].endswith(".py") else sys.argv
    runpy.run_path(script, run_name="__main__")
