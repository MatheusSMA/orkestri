"""Own (owner request 2026-11-19, BUGS #90): the Jupyter extension with its kernel inside (docs/store.md, "Jupyter").

    python tools/jupyter-python.py <out folder>

Makes <out>/orkestri.jupyter: extensions-samples/orkestri.jupyter plus `python/`, a portable CPython (python-build-standalone,
pinned by sha256 below) with ipykernel and what it needs installed from the wheels pinned in python-requirements.txt
(--require-hashes --no-deps: the list is all of it), then stripped of what a kernel never uses (bytecode caches, Tk,
IDLE, tests, headers, the bundled pip wheels). Left out of the list on purpose: jedi and parso (IPython's completion,
5600 files) and debugpy (the Jupyter debugger), which the cells do not use; IPython and ipykernel run without them, and
`%pip install jedi debugpy` brings them back. Then `cargo run -p ork-ext --bin ext-pack -- <out> <index folder> <key file>` packs it. Needs the internet;
nothing is installed outside <out>.
"""
import hashlib, os, shutil, subprocess, sys, tarfile, urllib.request

PYTHON = {
    "url": "https://github.com/astral-sh/python-build-standalone/releases/download/20261110/cpython-3.12.16%2B20261110-x86_64-pc-windows-msvc-install_only_stripped.tar.gz",
    "sha256": "355ee61b8207b91574491b1c6dc9b0ebb4408fc56bfafe498f3ef439314b52dc",
}
HERE = os.path.dirname(os.path.abspath(__file__))
PACKAGE = os.path.join(HERE, "..", "extensions-samples", "orkestri.jupyter")
# What a kernel never uses: Tk and IDLE, turtle's demos, C headers and import libraries (no compiler here), the pip
# wheels ensurepip bundles (pip itself is installed), CPython's test modules.
DROP = ["tcl", "include", "libs", "Lib/idlelib", "Lib/tkinter", "Lib/turtledemo", "Lib/ensurepip/_bundled",
        "DLLs/_tkinter.pyd", "DLLs/tcl86t.dll", "DLLs/tk86t.dll"]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def size(path):
    return sum(os.path.getsize(os.path.join(r, f)) for r, _, files in os.walk(path) for f in files)


def main(out):
    target = os.path.join(out, "orkestri.jupyter")
    shutil.rmtree(target, ignore_errors=True)
    shutil.copytree(PACKAGE, target)
    archive = os.path.join(out, "cpython.tar.gz")
    if not os.path.isfile(archive) or sha256(archive) != PYTHON["sha256"]:
        urllib.request.urlretrieve(PYTHON["url"], archive)
    if sha256(archive) != PYTHON["sha256"]:
        sys.exit("the CPython download does not match its pinned sha256")
    python = os.path.join(target, "python")
    with tarfile.open(archive) as t:
        for m in t.getmembers():
            parts = m.name.split("/", 1)
            if len(parts) < 2 or not parts[1]:
                continue
            m.name = parts[1]  # its files are under python/ already
            t.extract(m, python, filter="data")
    env = dict(os.environ, PYTHONNOUSERSITE="1", PIP_NO_CACHE_DIR="1", PIP_DISABLE_PIP_VERSION_CHECK="1")
    subprocess.run([os.path.join(python, "python.exe"), "-m", "pip", "install", "--no-compile", "--no-warn-script-location", "--only-binary=:all:",
                    "--require-hashes", "--no-deps", "-r", os.path.join(target, "python-requirements.txt")], env=env, check=True)
    for d in DROP:
        p = os.path.join(python, *d.split("/"))
        shutil.rmtree(p) if os.path.isdir(p) else os.path.exists(p) and os.remove(p)
    for name in os.listdir(os.path.join(python, "DLLs")):
        if name.startswith("_test") and name.endswith(".pyd"):
            os.remove(os.path.join(python, "DLLs", name))
    site = os.path.join(python, "Lib", "site-packages")
    for root, dirs, _ in os.walk(python, topdown=True):
        for d in list(dirs):
            # Bytecode caches (Python writes them again), and the test suites of the installed packages.
            if d == "__pycache__" or (root != site and root.startswith(site) and d in ("tests", "test")):
                shutil.rmtree(os.path.join(root, d))
                dirs.remove(d)
    # pip's command launchers (ipython.exe, jupyter.exe...) hold the absolute path of this build's python.exe: useless
    # elsewhere, and the package must not carry a path of this machine. Nothing else may hold it.
    here = os.path.abspath(out).encode()
    for root, _, files in os.walk(target):
        for f in files:
            p = os.path.join(root, f)
            with open(p, "rb") as h:
                holds = here.lower() in h.read().lower()
            if holds and os.path.basename(root) == "Scripts" and f.endswith(".exe"):
                os.remove(p)
            elif holds:
                sys.exit(f"{p} holds the build's path")
    print(f"{target}: python/ {size(python) / 1048576:.1f} MB")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
