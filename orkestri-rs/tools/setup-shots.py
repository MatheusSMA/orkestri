"""Own (BUGS #119): pictures of every screen of OrkestriSetup.exe, and of the update window, taken on a desktop of its
own (tools/desk.py: nothing shows on the person's screen or takes their focus), on throwaway roots under <out>/root-*;
never the real install. Keys are posted to the window; each picture is PrintWindow's.

  python tools/setup-shots.py <OrkestriSetup.exe> <out-dir> <scale> [<Orkestri.exe>]

<scale> is the window's (ORK_SETUP_SCALE: 1, 1.5, 2). With an Orkestri.exe the update window is taken too: a release
staged beside a throwaway install whose folder a running copy of ping holds, so the updater waits on screen.
Writes <out>/setup-<screen>-<scale>.png. ORK_SHOTS_ROOT puts the roots elsewhere (pictures for the repository: a folder
without a person's name, since the screens show it). Needs Pillow.
"""
import ctypes, ctypes.wintypes as w, json, os, shutil, subprocess, sys, time, winreg
from PIL import Image

u32, g32, k32 = ctypes.windll.user32, ctypes.windll.gdi32, ctypes.windll.kernel32
P = ctypes.c_void_p
for f, res, args in [(u32.CreateDesktopW, P, [w.LPCWSTR, P, P, w.DWORD, w.DWORD, P]), (u32.SetThreadDesktop, w.BOOL, [P]),
                     (u32.GetWindowThreadProcessId, w.DWORD, [w.HWND, P]), (u32.IsWindowVisible, w.BOOL, [w.HWND]),
                     (u32.PostMessageW, w.BOOL, [w.HWND, w.UINT, w.WPARAM, w.LPARAM]), (u32.GetWindowRect, w.BOOL, [w.HWND, P]),
                     (u32.PrintWindow, w.BOOL, [w.HWND, P, w.UINT]), (u32.GetDC, P, [w.HWND]), (u32.ReleaseDC, ctypes.c_int, [w.HWND, P]),
                     (g32.CreateCompatibleDC, P, [P]), (g32.DeleteDC, w.BOOL, [P]), (g32.SelectObject, P, [P, P]), (g32.DeleteObject, w.BOOL, [P]),
                     (g32.CreateDIBSection, P, [P, P, w.UINT, P, P, w.DWORD]), (u32.GetClassNameW, ctypes.c_int, [w.HWND, w.LPWSTR, ctypes.c_int]),
                     (k32.TerminateProcess, w.BOOL, [w.HANDLE, w.UINT]), (k32.WaitForSingleObject, w.DWORD, [w.HANDLE, w.DWORD]),
                     (k32.GetExitCodeProcess, w.BOOL, [w.HANDLE, P]), (k32.CloseHandle, w.BOOL, [w.HANDLE]),
                     (ctypes.windll.dwmapi.DwmGetWindowAttribute, ctypes.c_long, [w.HWND, w.DWORD, P, w.DWORD])]:
    f.restype, f.argtypes = res, args
u32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
EnumProc = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
DESK = os.environ.get("ORK_DESK", "orkestri-setup-shots")
VK = {"tab": 0x09, "enter": 0x0D, "esc": 0x1B, "space": 0x20}
TEST_KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Orkestri (teste)"


class Startup(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR)] + [
        (n, w.DWORD) for n in ("x", "y", "cx", "cy", "chars_x", "chars_y", "fill", "flags")] + [
        ("show", w.WORD), ("reserved2", w.WORD), ("reserved3", P), ("stdin", w.HANDLE), ("stdout", w.HANDLE), ("stderr", w.HANDLE)]


class Process(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


def start(exe, *args, env=None, hidden=False):
    """Starts exe on the test desktop (0x08000000: CREATE_NO_WINDOW for a console program); its process handle and id."""
    block = ctypes.create_unicode_buffer("".join(f"{k}={v}\0" for k, v in dict(os.environ, **(env or {})).items()) + "\0")
    s, p = Startup(), Process()
    s.cb, s.desktop = ctypes.sizeof(Startup), "WinSta0\\" + DESK
    line = ctypes.create_unicode_buffer(subprocess.list2cmdline([exe, *args]))
    assert k32.CreateProcessW(exe, line, None, None, False, 0x400 | (0x08000000 if hidden else 0), block, os.path.dirname(exe), ctypes.byref(s), ctypes.byref(p)), ctypes.GetLastError()
    k32.CloseHandle(p.thread)
    return p.process, p.pid


def stop(handle):
    """Ends a process this script started (by its handle, never by name)."""
    k32.TerminateProcess(handle, 1)
    k32.WaitForSingleObject(handle, 5000)


def exit_code(handle, wait=20):
    k32.WaitForSingleObject(handle, wait * 1000)
    code = w.DWORD()
    k32.GetExitCodeProcess(handle, ctypes.byref(code))
    return code.value


def window(pid, wait=20):
    found, end = [], time.time() + wait
    def each(h, _):
        owner = w.DWORD()
        u32.GetWindowThreadProcessId(h, ctypes.byref(owner))
        name = ctypes.create_unicode_buffer(64)
        u32.GetClassNameW(h, name, 64)
        if owner.value == pid and name.value == "OrkestriWindow" and u32.IsWindowVisible(h):
            found.append(h)
        return True
    while time.time() < end:
        u32.EnumWindows(EnumProc(each), 0)
        if found:
            return found[0]
        time.sleep(0.1)
    raise SystemExit(f"no window of {pid}")


def picture(hwnd):
    r = w.RECT()
    u32.GetWindowRect(hwnd, ctypes.byref(r))
    width, height = r.right - r.left, r.bottom - r.top
    screen = u32.GetDC(None)
    dc = g32.CreateCompatibleDC(screen)
    header = (ctypes.c_int32 * 10)(40, width, -height, 32 << 16 | 1, 0, 0, 0, 0, 0, 0)
    bits = P()
    bmp = g32.CreateDIBSection(dc, header, 0, ctypes.byref(bits), None, 0)
    old = g32.SelectObject(dc, bmp)
    u32.PrintWindow(hwnd, dc, 2)  # PW_RENDERFULLCONTENT
    img = Image.frombuffer("RGBA", (width, height), ctypes.string_at(bits, width * height * 4), "raw", "BGRA", 0, 1).convert("RGB")
    # The window as seen: without the invisible resize borders around it (DWMWA_EXTENDED_FRAME_BOUNDS).
    seen = w.RECT()
    if ctypes.windll.dwmapi.DwmGetWindowAttribute(hwnd, 9, ctypes.byref(seen), ctypes.sizeof(seen)) == 0:
        img = img.crop((seen.left - r.left, seen.top - r.top, seen.right - r.left, seen.bottom - r.top))
    g32.SelectObject(dc, old)
    g32.DeleteObject(bmp)
    g32.DeleteDC(dc)
    u32.ReleaseDC(None, screen)
    return img


def key(hwnd, name, wait=0.5):
    u32.PostMessageW(hwnd, 0x0100, VK[name], 0)  # WM_KEYDOWN
    time.sleep(wait)


def settle(hwnd, wait=0.6):
    time.sleep(wait)
    return picture(hwnd)


def run(setup, out, scale, app):
    env = {"ORK_SETUP_SCALE": scale}
    save = lambda img, name: (img.save(os.path.join(out, f"setup-{name}-{scale}.png")), print("  ", name, img.size))
    root = os.path.join(os.environ.get("ORK_SHOTS_ROOT", out), f"root-{scale}")
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(root)
    ping = os.path.join(os.environ["SystemRoot"], "System32", "PING.EXE")

    # Install: welcome, done.
    h, pid = start(setup, "--root", root, env=env)
    hwnd = window(pid)
    save(settle(hwnd), "welcome")
    key(hwnd, "enter", 3)
    save(settle(hwnd), "done")
    key(hwnd, "esc")
    print("   install exit", exit_code(h))

    # Orkestri running from the app folder (a copy of ping there): the question; then a retry, held for a moment where
    # the new folder takes the old one's place (a file of the old one kept open), for the bar on its way.
    holder = os.path.join(root, "orkestri-next", "ping-holder.exe")
    shutil.copy(ping, holder)
    hold, _ = start(holder, "-n", "120", "127.0.0.1", hidden=True)
    h, pid = start(setup, "--root", root, env=env)
    hwnd = window(pid)
    key(hwnd, "enter")
    save(settle(hwnd), "running")
    stop(hold)
    with open(os.path.join(root, "orkestri-next", "Orkestri.exe"), "rb"):
        key(hwnd, "enter", 0)
        save(settle(hwnd, 1.5), "progress")
    time.sleep(4)
    key(hwnd, "esc")
    print("   retry after running exit", exit_code(h))

    # A failure (a file where the setup stages the app): the message and a retry that works once it is gone.
    blocker = os.path.join(root, "orkestri-next.setup")
    open(blocker, "w").write("in the way")
    h, pid = start(setup, "--root", root, env=env)
    hwnd = window(pid)
    key(hwnd, "enter")
    save(settle(hwnd, 1.5), "error")
    os.remove(blocker)
    key(hwnd, "enter", 0)
    time.sleep(4)
    key(hwnd, "esc")
    print("   retry after error exit", exit_code(h))

    # Uninstall: the question, the box ticked with the keyboard (focus shown), then untick, uninstall keeping the data.
    os.makedirs(os.path.join(root, "profiles", "orkestri-next", "data"), exist_ok=True)
    h, pid = start(os.path.join(root, "uninstall.exe"), "--root", root, env=env)
    hwnd = window(pid)
    save(settle(hwnd), "uninstall")
    key(hwnd, "tab")
    key(hwnd, "space")
    save(settle(hwnd, 0.3), "uninstall-checked")
    key(hwnd, "space")
    key(hwnd, "enter", 0)
    time.sleep(2.5)
    save(settle(hwnd), "uninstalled")
    key(hwnd, "esc")
    print("   uninstall exit", exit_code(h), "data kept:", os.path.isdir(os.path.join(root, "profiles", "orkestri-next", "data")))

    if app:
        # The update window: the updater applies a staged release while a copy of ping still holds the install folder.
        up = os.path.join(os.environ.get("ORK_SHOTS_ROOT", out), f"update-{scale}")
        shutil.rmtree(up, ignore_errors=True)
        install = os.path.join(up, "orkestri-next")
        os.makedirs(os.path.join(install, "bin"))
        os.makedirs(os.path.join(up, "orkestri-next.next", "bin"))
        os.makedirs(os.path.join(up, "orkestri-next.updater"))
        shutil.copy(ping, os.path.join(up, "orkestri-next.next", "Orkestri.exe"))  # "opens" and ends at once
        json.dump({"version": "0.1.12"}, open(os.path.join(up, "orkestri-next.next", "orkestri-release.json"), "w"))
        shutil.copy(app, os.path.join(up, "orkestri-next.updater", "Orkestri.exe"))
        shutil.copy(ping, os.path.join(install, "holder.exe"))
        hold, _ = start(os.path.join(install, "holder.exe"), "-n", "120", "127.0.0.1", hidden=True)
        h, pid = start(os.path.join(up, "orkestri-next.updater", "Orkestri.exe"), "--apply-update", install, env=env)
        hwnd = window(pid)
        save(settle(hwnd, 1.0), "update")
        stop(hold)
        print("   updater exit", exit_code(h), open(os.path.join(up, "orkestri-next.updater", "apply.log")).read().strip())


if __name__ == "__main__":
    setup, out, scale = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), sys.argv[3]
    app = os.path.abspath(sys.argv[4]) if len(sys.argv) > 4 else None
    os.makedirs(out, exist_ok=True)
    desk = u32.CreateDesktopW(DESK, None, None, 0, 0x10000000, None)  # GENERIC_ALL
    assert desk and u32.SetThreadDesktop(desk), ctypes.GetLastError()
    try:
        run(setup, out, scale, app)
    finally:
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, TEST_KEY)  # left by a run that stopped half way
        except OSError:
            pass
