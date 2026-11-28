"""Own (item 59): the native windows an app-window card shows (VSCodium), for test runs of the app off screen.
egui's screenshots hold only egui's frame; these windows are other top-level windows over it.

  python tools/native.py info  <Orkestri.exe>                   the windows over its client area: rect, styles, region
  python tools/native.py shot  <Orkestri.exe> <egui.png> <out.png>   the egui shot with each window's PrintWindow on
                                                                     it, cut by its window region, plus whatever DWM
                                                                     still draws outside it (a composed capture)
  python tools/native.py type  <Orkestri.exe> <text>            WM_CHAR to the window (as typed keys reach it)
  python tools/native.py key   <Orkestri.exe> <ctrl+shift+p>    a key with modifiers: the window's thread key state
                                                                     says Ctrl/Shift down while it reads the posted key
  python tools/native.py click <Orkestri.exe> <x> <y>           a left click at (x, y) of the window

Do not open the program's native dialogs or menus this way: placed for a window off screen, Windows moves them onto a
screen (seen: a Save As dialog on the person's screen).

Only windows of other processes that sit over Orkestri's client area are touched (a test run is off screen), never
the person's input: posted messages and a key state shared for a moment with that one thread.
"""
import ctypes, ctypes.wintypes as w, os, sys, time

u32, g32, k32 = ctypes.windll.user32, ctypes.windll.gdi32, ctypes.windll.kernel32
u32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))  # per monitor v2: physical pixels, as Orkestri
EnumProc = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
P = ctypes.c_void_p
# Handles are pointers: without these ctypes cuts them to 32 bits.
for f, res, args in [(u32.GetWindow, w.HWND, [w.HWND, w.UINT]), (u32.GetWindowRect, w.BOOL, [w.HWND, P]), (u32.GetClientRect, w.BOOL, [w.HWND, P]),
                     (u32.ClientToScreen, w.BOOL, [w.HWND, P]), (u32.IsWindowVisible, w.BOOL, [w.HWND]), (u32.GetWindowLongW, ctypes.c_long, [w.HWND, ctypes.c_int]),
                     (u32.GetWindowThreadProcessId, w.DWORD, [w.HWND, P]), (u32.PostMessageW, w.BOOL, [w.HWND, w.UINT, w.WPARAM, w.LPARAM]),
                     (u32.GetWindowRgn, ctypes.c_int, [w.HWND, P]), (u32.GetDC, P, [w.HWND]), (u32.ReleaseDC, ctypes.c_int, [w.HWND, P]),
                     (u32.PrintWindow, w.BOOL, [w.HWND, P, w.UINT]), (g32.CreateRectRgn, P, [ctypes.c_int] * 4), (g32.GetRegionData, w.DWORD, [P, w.DWORD, P]),
                     (g32.DeleteObject, w.BOOL, [P]), (g32.CreateCompatibleDC, P, [P]), (g32.DeleteDC, w.BOOL, [P]), (g32.SelectObject, P, [P, P]),
                     (g32.CreateDIBSection, P, [P, P, w.UINT, P, P, w.DWORD]), (k32.OpenProcess, w.HANDLE, [w.DWORD, w.BOOL, w.DWORD]),
                     (k32.QueryFullProcessImageNameW, w.BOOL, [w.HANDLE, w.DWORD, w.LPWSTR, P]), (k32.CloseHandle, w.BOOL, [w.HANDLE])]:
    f.restype, f.argtypes = res, args


def image_of(hwnd):
    pid = w.DWORD()
    u32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    h = k32.OpenProcess(0x1000, False, pid.value)  # PROCESS_QUERY_LIMITED_INFORMATION
    buf, n = ctypes.create_unicode_buffer(1024), w.DWORD(1024)
    ok = h and k32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n))
    if h:
        k32.CloseHandle(h)
    return os.path.normcase(buf.value) if ok else ""


def top_windows():
    out = []
    u32.EnumWindows(EnumProc(lambda h, _: out.append(h) or True), 0)
    return out  # front to back


def rect_of(hwnd):
    r = w.RECT()
    u32.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


def orkestri(exe):
    exe = os.path.normcase(os.path.abspath(exe))
    cls = ctypes.create_unicode_buffer(64)
    for h in top_windows():
        # BUGS #89: Orkestri's catcher over an unselected card is a window of its own too, never its main one.
        u32.GetClassNameW(h, cls, 64)
        if u32.IsWindowVisible(h) and image_of(h) == exe and cls.value != "OrkestriNativeWindowCatch":
            pt = w.POINT(0, 0)
            u32.ClientToScreen(h, ctypes.byref(pt))
            c = w.RECT()
            u32.GetClientRect(h, ctypes.byref(c))
            return h, (pt.x, pt.y, pt.x + c.right, pt.y + c.bottom)
    sys.exit(f"no window of {exe}")


def over(exe):
    """The visible windows of other processes over Orkestri's client area, back to front."""
    me, client = orkestri(exe)
    found = []
    for h in top_windows():
        if h == me or not u32.IsWindowVisible(h) or image_of(h) == image_of(me):
            continue
        l, t, r, b = rect_of(h)
        if l < client[2] and r > client[0] and t < client[3] and b > client[1]:
            found.append(h)
    return client, found[::-1]


def region_rects(hwnd):
    """The window region as rects in window pixels, or None (no region: all of it)."""
    rgn = g32.CreateRectRgn(0, 0, 0, 0)
    try:
        kind = u32.GetWindowRgn(hwnd, rgn)
        if kind == 0:  # ERROR: no region, all of it shows
            return None
        if kind == 1:  # NULLREGION: none of it shows
            return []
        size = g32.GetRegionData(rgn, 0, None)
        buf = ctypes.create_string_buffer(size)
        g32.GetRegionData(rgn, size, buf)
        count = int.from_bytes(buf.raw[8:12], "little")
        rects = []
        for i in range(count):
            o = 32 + 16 * i
            rects.append(tuple(int.from_bytes(buf.raw[o + 4 * k:o + 4 * k + 4], "little", signed=True) for k in range(4)))
        return rects
    finally:
        g32.DeleteObject(rgn)


def print_window(hwnd):
    from PIL import Image
    l, t, r, b = rect_of(hwnd)
    width, height = r - l, b - t
    screen = u32.GetDC(None)
    dc = g32.CreateCompatibleDC(screen)

    class BIH(ctypes.Structure):
        _fields_ = [("biSize", w.DWORD), ("biWidth", w.LONG), ("biHeight", w.LONG), ("biPlanes", w.WORD), ("biBitCount", w.WORD),
                    ("biCompression", w.DWORD), ("biSizeImage", w.DWORD), ("biXPelsPerMeter", w.LONG), ("biYPelsPerMeter", w.LONG),
                    ("biClrUsed", w.DWORD), ("biClrImportant", w.DWORD)]
    bih = BIH(40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    g32.CreateDIBSection.restype = ctypes.c_void_p
    bmp = g32.CreateDIBSection(dc, ctypes.byref(bih), 0, ctypes.byref(bits), None, 0)
    old = g32.SelectObject(dc, ctypes.c_void_p(bmp))
    u32.PrintWindow(hwnd, dc, 2)  # PW_RENDERFULLCONTENT
    img = Image.frombuffer("RGBA", (width, height), ctypes.string_at(bits, width * height * 4), "raw", "BGRA", 0, 1).convert("RGB")
    g32.SelectObject(dc, old)
    g32.DeleteObject(ctypes.c_void_p(bmp))
    g32.DeleteDC(dc)
    u32.ReleaseDC(None, screen)
    return img


def info(exe):
    client, windows = over(exe)
    print(f"orkestri client {client}")
    for h in windows:
        l, t, r, b = rect_of(h)
        rects = region_rects(h)
        box = None if rects is None else (min(x[0] for x in rects), min(x[1] for x in rects), max(x[2] for x in rects), max(x[3] for x in rects)) if rects else ()
        style, ex = u32.GetWindowLongW(h, -16) & 0xffffffff, u32.GetWindowLongW(h, -20) & 0xffffffff
        print(f"{h:#x} {os.path.basename(image_of(h))} at ({l - client[0]},{t - client[1]}) {r - l}x{b - t} style={style:08x} ex={ex:08x} "
              f"owner={u32.GetWindow(h, 4) or 0:#x} region={'none' if rects is None else f'{len(rects)} rects, box {box}'}")


def shot(exe, egui_png, out):
    from PIL import Image, ImageChops, ImageDraw
    client, windows = over(exe)
    base = Image.open(egui_png).convert("RGB")
    for h in windows:
        l, t, r, b = rect_of(h)
        img = print_window(h)
        mask = Image.new("L", img.size, 255)
        rects = region_rects(h)
        if rects is not None:
            mask = Image.new("L", img.size, 0)
            d = ImageDraw.Draw(mask)
            for x0, y0, x1, y1 in rects:
                d.rectangle([x0, y0, x1 - 1, y1 - 1], fill=255)
            # Item 69: what DWM still draws outside the region shows too, as on a screen (a system backdrop is not cut
            # by the region); PrintWindow leaves the rest black.
            mask = ImageChops.lighter(mask, img.convert("L").point(lambda v: 255 if v else 0))
        base.paste(img, (l - client[0], t - client[1]), mask)
    base.save(out)
    print(out, base.size, f"{len(windows)} window(s)")


def target(exe):
    _, windows = over(exe)
    if not windows:
        sys.exit("no window over Orkestri")
    return windows[-1]


def type_text(exe, text):
    h = target(exe)
    for c in text:
        u32.PostMessageW(h, 0x0102, ord(c), 1)  # WM_CHAR


def click(exe, x, y):
    """A left click at (x, y) of the window (its own pixels), as the mouse's messages reach it."""
    h = target(exe)
    at = (int(y) << 16) | (int(x) & 0xffff)
    u32.PostMessageW(h, 0x0200, 0, at)  # WM_MOUSEMOVE
    u32.PostMessageW(h, 0x0201, 1, at)  # WM_LBUTTONDOWN
    u32.PostMessageW(h, 0x0202, 0, at)  # WM_LBUTTONUP


def key(exe, combo):
    h = target(exe)
    parts = combo.lower().split("+")
    named = {"esc": 0x1b, "enter": 0x0d, "f1": 0x70}
    vk = named[parts[-1]] if parts[-1] in named else ord(parts[-1].upper())
    tid = u32.GetWindowThreadProcessId(h, None)
    me = k32.GetCurrentThreadId()
    u32.AttachThreadInput(me, tid, True)
    state = (ctypes.c_ubyte * 256)()
    u32.GetKeyboardState(state)
    saved = bytes(state)
    for mod, codes in (("ctrl", (0x11, 0xa2)), ("shift", (0x10, 0xa0)), ("alt", (0x12, 0xa4))):
        if mod in parts:
            for c in codes:
                state[c] = 0x80
    u32.SetKeyboardState(state)
    scan = u32.MapVirtualKeyW(vk, 0)
    u32.PostMessageW(h, 0x0100, vk, 1 | (scan << 16))  # WM_KEYDOWN
    u32.PostMessageW(h, 0x0101, vk, 1 | (scan << 16) | 0xC0000000)  # WM_KEYUP
    time.sleep(0.3)
    u32.SetKeyboardState((ctypes.c_ubyte * 256).from_buffer_copy(saved))
    u32.AttachThreadInput(me, tid, False)


if __name__ == "__main__":
    cmd, exe = sys.argv[1], sys.argv[2]
    {"info": lambda: info(exe), "shot": lambda: shot(exe, sys.argv[3], sys.argv[4]), "type": lambda: type_text(exe, sys.argv[3]),
     "key": lambda: key(exe, sys.argv[3]), "click": lambda: click(exe, sys.argv[3], sys.argv[4])}[cmd]()
