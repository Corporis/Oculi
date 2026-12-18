#!/usr/bin/env python3
"""The gate every commit passes: format, lints, tests, crate boundaries.

prek runs it on a commit and in CI (`.pre-commit-config.yaml`); run it by hand
with `python3 scripts/check.py`.
"""
import os
import re
import subprocess
import sys
from pathlib import Path

JOBS = [
    ("fmt", ["cargo", "fmt", "--all", "--check"]),
    ("clippy", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
    ("test", ["cargo", "test", "--workspace"]),
]

# The off-screen pictures for agents and the README (`--snapshot`), built only
# with their feature: checked here so that they keep compiling. macOS only, as
# they draw with the Mac's headless renderer.
if sys.platform == "darwin":
    JOBS.append((
        "clippy snapshot",
        ["cargo", "clippy", "-p", "oculi", "--features", "snapshot", "--", "-D", "warnings"],
    ))

ROOT = Path(__file__).resolve().parent.parent

# Logic crates and plugins never pull in a UI toolkit.
PLUGINS = [f"oculi-plugin-{d.parent.name}" for d in sorted(ROOT.glob("plugins/*/Cargo.toml"))]
NO_GPUI = ["oculi-core", "oculi-capture", "oculi-render", "oculi-plugin", "oculi-models", "oculi-send", *PLUGINS]

# The one file that names plugins: adding one changes nothing else in Oculi.
BUILTINS = ROOT / "app/src/builtins.rs"

# Git started by an app runs hooks with a bare PATH: find rustup's cargo the
# way a login shell would.
os.environ["PATH"] = os.pathsep.join(
    [os.path.expanduser("~/.cargo/bin"), "/opt/homebrew/opt/rustup/bin", os.environ["PATH"]]
)


def run(name, cmd):
    print(f"── {name}: {' '.join(cmd)}", flush=True)
    return subprocess.run(cmd).returncode == 0


def boundaries():
    ok = True
    for crate in NO_GPUI:
        result = subprocess.run(
            ["cargo", "tree", "-p", crate, "-e", "normal", "--prefix", "none"],
            capture_output=True, text=True,
        )
        tree = result.stdout
        if result.returncode != 0:
            print(f"✗ cannot list what {crate} depends on: {result.stderr.strip()}")
            ok = False
        if any(line.startswith("gpui") for line in tree.splitlines()):
            print(f"✗ {crate} depends on gpui")
            ok = False
    for source in sorted([*ROOT.glob("app/**/*.rs"), *ROOT.glob("crates/**/*.rs")]):
        if source != BUILTINS and re.search(r"\boculi_plugin_\w", source.read_text()):
            print(f"✗ {source.relative_to(ROOT)} names a plugin; only {BUILTINS.relative_to(ROOT)} may")
            ok = False
    # Cerebri is reached through its public API only.
    lock = (ROOT / "Cargo.lock").read_text()
    if 'name = "cerebri' in lock:
        print("✗ Oculi depends on a Cerebri crate")
        ok = False
    print("── boundaries:", "ok" if ok else "FAILED")
    return ok


def main():
    failed = [name for name, cmd in JOBS if not run(name, cmd)]
    if not boundaries():
        failed.append("boundaries")
    if failed:
        print("FAILED:", ", ".join(failed))
        sys.exit(1)
    print("all checks passed")


if __name__ == "__main__":
    main()
