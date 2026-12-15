#!/usr/bin/env python3
"""Checks that the Rust collector writes the same bytes as this one, until
this one is removed (#15).  Both collect the tests' fixture repository, from
a `--local` checkout and from a cache clone, and write the synthetic dataset;
any differing file fails the check.

    parity.py BINARY [--sources SOURCES.toml --local NAME=PATH ...]

With `--sources`, both also collect that config (with `--no-network`).

`report size` agrees with `report-size.py` only where Python's zlib is the
classic one (Ubuntu, Debian, the CI runners): the binary bundles it, and
zlib-ng (Fedora's) compresses differently."""

import argparse
import filecmp
import json
import os
import random
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import test_collect  # noqa: E402

HERE = Path(__file__).parent


def run(argv):
    env = dict(os.environ, SOURCE_DATE_EPOCH="1700000000")
    p = subprocess.run(argv, env=env, capture_output=True, text=True)
    return p.returncode


def differences(a, b):
    """Relative paths that differ, or exist on one side only."""
    out = []
    cmp = filecmp.dircmp(a, b)
    stack = [("", cmp)]
    while stack:
        rel, c = stack.pop()
        out += [f"{rel}{n}" for n in c.left_only + c.right_only + c.funny_files]
        _, mismatch, errors = filecmp.cmpfiles(c.left, c.right, c.common_files, shallow=False)
        out += [f"{rel}{n}" for n in mismatch + errors]
        stack += [(f"{rel}{n}/", sub) for n, sub in c.subdirs.items()]
    return sorted(out)


def compare(name, py_argv, rs_argv, tmp):
    py, rs = Path(tmp) / name / "py", Path(tmp) / name / "rs"
    codes = (run(py_argv + ["--out", str(py)]), run(rs_argv + ["--out", str(rs)]))
    diff = differences(py, rs)
    ok = codes[0] == codes[1] and not diff
    print(f"{name}: {'same' if ok else 'DIFFERENT'} (exit {codes[0]} / {codes[1]}, "
          f"{sum(1 for _ in py.rglob('*') if _.is_file())} files)")
    for d in diff[:20]:
        print(f"  {d}")
    return ok


ACTIONS = HERE.parent / ".github" / "actions"
REPORT_ENV = {"GITHUB_SHA": "abc", "GITHUB_RUN_ID": "9", "GITHUB_REPOSITORY": "o/r", "GITHUB_SERVER_URL": "https://github.com"}


def reports(binary, tmp):
    """The report producers, each given the same inputs."""
    d = Path(tmp) / "inputs"
    (d / "art").mkdir(parents=True)
    rng = random.Random(1)
    (d / "art" / "random.bin").write_bytes(rng.randbytes(300_000))
    (d / "art" / "text.txt").write_text("".join(f"line {i} é {rng.random()}\n" for i in range(200_000)))
    (d / "art" / "binary").write_bytes(Path(binary).read_bytes())
    arts = "x/random={in}/art/random.bin\nx/text={in}/art/text.*\n# a comment\nx/binary={in}/art/binary\n"
    (d / "corpus" / "one").mkdir(parents=True)
    (d / "corpus" / "one" / "a").write_text("x")
    (d / "findings").mkdir()
    (d / "findings" / "crash-1").write_text("x")
    (d / "one.log").write_text("Done 1000 runs in 10 second(s)\nstat::number_of_executed_units: 1000\n")
    (d / "p.log").write_text("test a ... ok\ntest b ... FAILED\ntest c ... ignored\n")
    (d / "cargo-timing.html").write_text(
        'const UNIT_DATA = [\n  {"name": "langsframew", "start": 0.25, "duration": 3.004},\n'
        '  {"name": "serde", "start": 0.0, "duration": 1.5}\n];\n')
    crate = HERE.parent / "crates" / "langsframew"
    summary = {k: {"count": 10, "covered": 7} for k in ("lines", "functions", "regions", "branches")}
    (d / "llvm.json").write_text(json.dumps({"data": [{
        "files": [{"filename": str(crate / "src" / "lib.rs"), "summary": summary}], "totals": summary}]}))
    fuzz = ["--toolchain", "rustc 1", "--corpus", "{in}/corpus/one", "--artifacts", "{in}/findings", "--wall-seconds", "5"]
    steps = {
        "size": (["report-size/report-size.py"], ["report", "size"],
                 ["--output", "{out}/size.json", "--artifacts", arts, "--toolchain", "rustc é"]),
        "compile": (["report-rust-compile/report-compile.py"], ["report", "rust-compile"],
                    ["--output", "{out}/compile.json", "--profile=--workspace --release", "--toolchain", "rustc 1",
                     "--timings", "{in}/cargo-timing.html"]),
        "coverage": (["report-rust-coverage/report-coverage.py"], ["report", "rust-coverage"],
                     ["--input", "{in}/llvm.json", "--output", "{out}/coverage.json", "--tool", "llvm-cov 1"]),
        "fuzz one": (["report-fuzz/fuzz-report.py", "target"], ["report", "fuzz", "target"],
                     ["--name", "one", "--log", "{in}/one.log", "--out", "{out}/frag/one.json"] + fuzz),
        "fuzz two": (["report-fuzz/fuzz-report.py", "target"], ["report", "fuzz", "target"],
                     ["--name", "two", "--log", "{in}/none.log", "--out", "{out}/frag/two.json"] + fuzz),
        "proptest": (["report-fuzz/fuzz-report.py", "proptest"], ["report", "fuzz", "proptest"],
                     ["--log", "{in}/p.log", "--cases", "1000", "--out", "{out}/frag/sub/proptest.json"]),
        "combine": (["report-fuzz/fuzz-report.py", "combine"], ["report", "fuzz", "combine"],
                    ["--commit", "abcdef0123456789", "--run", "http://r", "--date", "2026-01-01T00:00:00Z",
                     "--fragments", "{out}/frag", "--expect", "one", "gone", "--report", "{out}/fuzz.json",
                     "--markdown", "{out}/fuzz.md", "--subject", "rust"]),
    }
    outs = {"py": Path(tmp) / "reports" / "py", "rs": Path(tmp) / "reports" / "rs"}
    for side, out in outs.items():
        out.mkdir(parents=True)
        for name, (script, sub, args) in steps.items():
            head = ([sys.executable, str(ACTIONS / script[0])] + script[1:]) if side == "py" else [binary] + sub
            args = [a.replace("{out}", str(out)).replace("{in}", str(d)) for a in args]
            # from the workspace, where `cargo metadata` finds the crate
            p = subprocess.run(head + args, cwd=HERE.parent,
                               env=dict(os.environ, **REPORT_ENV), capture_output=True, text=True)
            if p.returncode:
                print(f"reports: {side} {name} failed:\n{p.stderr}")
                return False
    diff = differences(outs["py"], outs["rs"])
    print(f"reports: {'same' if not diff else 'DIFFERENT'} ({len(steps)} steps)")
    for f in diff:
        print(f"  {f}")
    return not diff


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("binary")
    ap.add_argument("--sources")
    ap.add_argument("--local", action="append", default=[])
    a = ap.parse_args()
    rs = [str(Path(a.binary).resolve())]
    py = [sys.executable, str(HERE / "collect.py")]
    ok = True
    with tempfile.TemporaryDirectory() as tmp:
        fx = test_collect.Fixture
        fx.setUpClass()
        try:
            sources = fx.sources(fx, extra=test_collect.NEW_SOURCES, name="parity.toml")
            local = ["--sources", sources, "--local", f"r={fx.clone}", "--no-network"]
            ok &= compare("fixture, --local", py + local, rs + ["collect"] + local, tmp)
            def cache(side):
                return ["--sources", sources, "--cache", str(Path(tmp) / f"cache-{side}"), "--no-network"]
            ok &= compare("fixture, cache clone", py + cache("py"), rs + ["collect"] + cache("rs"), tmp)
        finally:
            fx.tearDownClass()
        ok &= reports(rs[0], tmp)
        for scale in ("1", "10"):
            ok &= compare(f"synthetic, scale {scale}", [sys.executable, str(HERE / "synthetic.py"), "--scale", scale],
                          rs + ["synthetic", "--scale", scale], tmp)
        if a.sources:
            extra = ["--sources", a.sources, "--no-network"] + [f"--local={x}" for x in a.local]
            extra += ["--cache", str(Path(tmp) / "cache-sources")]
            ok &= compare(Path(a.sources).name, py + extra, rs + ["collect"] + extra, tmp)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
