#!/usr/bin/env python3
"""The gate every commit passes: format, lints, tests, crate boundaries.

prek runs it on a commit and in CI (`.pre-commit-config.yaml`); run it by hand
with `python3 scripts/check.py`.
"""
import os
import subprocess
import sys

JOBS = [
    ("fmt", ["cargo", "fmt", "--all", "--check"]),
    ("clippy", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
    ("test", ["cargo", "test", "--workspace"]),
]

# Logic crates never pull in a UI toolkit.
NO_GPUI = ["oculi-core", "oculi-capture", "oculi-render"]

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
        tree = subprocess.run(
            ["cargo", "tree", "-p", crate, "-e", "normal", "--prefix", "none"],
            capture_output=True, text=True,
        ).stdout
        if any(line.startswith("gpui") for line in tree.splitlines()):
            print(f"✗ {crate} depends on gpui")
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
