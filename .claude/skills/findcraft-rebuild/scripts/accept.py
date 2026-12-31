"""Acceptance check of a rebuild. Returns 0 if everything passed.

python accept.py --project D:\\projects\\MySearch [--drive D:\\] [--toolchain stable-x86_64-pc-windows-gnullvm]
Without --drive the stress test (about 60 s) is left out and the check is incomplete.
"""
import argparse, os, re, subprocess, sys, tempfile
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
# Every test guards a function or a fixed bug (references/fixed-bugs.md).
TESTS = """wildcards_and_words excluded_files whole_words logic properties sizes dates content_word errors_are_reported
filters_alone_are_a_search tags_become_text fits_typical_displays comes_back_inside dragged_height_stays_whatever_the_content
folder_edge_drags_and_fits labels_in_front_and_drives_in_an_own_line fields_copy_and_paste folders_above folder_tree folders_in_the_side_bar long_names_lose_their_middle
bars_are_visible_and_text_on_them_readable table_shows_whole_paths copies_files_and_text versions_parse newer_only_when_really_newer
finds_the_setup_asset names excluded types scope_is_a_folder_not_a_prefix contents match_positions index_survives_saving roots
documents inside_zip without_subfolders hidden_files encodings parts_of_a_file protocol search_and_read""".split()
# Call of the command line on the demo files → expected files
SEARCHES = [
    (["*.hex"], "bootloader.hex firmware-1.0.hex firmware-1.1.hex"),
    (["*.c;*.h size:>100B"], "main.c uart.c"),
    (["uart OR timer"], "timer.c uart.c uart.h"),
    (["uart -*.h"], "uart.c"),
    (["kind:document"], "manual.md notes.txt requirements.docx"),
    (["*.hex date:7d"], "firmware-1.1.hex"),
    (["größe:>5KB endung:hex"], "firmware-1.0.hex firmware-1.1.hex"),
    ([r"^firmware-\d\.\d\.hex$", "-r"], "firmware-1.0.hex firmware-1.1.hex"),
    (["", "-c", "TODO"], "flash.py main.c manual.md notes.txt requirements.docx uart.c uart.h"),
    (["", "-c", "todo", "-s"], ""),
    (["", "-c", "TODO", "--no-docs", "-E", "h;*.py;docs/"], "main.c uart.c"),
    (["", "-e", "-c", r"uart_\w+\(", "-t", "c;h"], "main.c uart.c uart.h"),
    (["*.md content:pictures"], "manual.md"),
]
PICTURES = [("contents", ["--content", "TODO"]), ("names", ["--name", "*.hex;*.c;*.h date:year"]), ("start", []), ("help", ["--shot-help"]), ("dark", ["--content", "TODO", "--shot-mode", "dark"])]
failed = []


def report(what, ok, more=""):
    print(f"{'ok    ' if ok else 'FAILED'} {what} {more}".rstrip(), flush=True)
    if not ok:
        failed.append(what)


def run(*args, **kw):
    return subprocess.run([str(x) for x in args], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", **kw)


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--project", required=True, type=Path)
    a.add_argument("--drive")
    a.add_argument("--toolchain")
    a = a.parse_args()
    p = a.project.resolve()
    bins = re.findall(r'\[\[bin\]\]\s*name = "(.+?)"', (p / "Cargo.toml").read_text("utf-8"))
    slug, cli = bins[:2]
    out = p / "target" / "acceptance"
    out.mkdir(parents=True, exist_ok=True)

    if slug != "findcraft":
        rest = []
        for f in p.rglob("*"):
            r = f.relative_to(p)
            if f.is_file() and r.parts[0] not in ("target", ".git", "dist"):
                if re.search(rb"findcraft|\bfindc\b|B3F0A6D2-91C7", f.read_bytes(), re.I) or re.search(r"findcraft|findc\.", str(r), re.I):
                    rest.append(str(r))
        report("old name is gone", not rest, ", ".join(rest))

    flags = [f"--remap-path-prefix={Path.home()}=user", f"--remap-path-prefix={p}={slug}"]
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    cargo = ["cargo"] + ([f"+{a.toolchain}"] if a.toolchain else [])
    print("building and testing, several minutes the first time …", flush=True)
    t = run(*cargo, "test", "--release", "--locked", "--no-fail-fast", cwd=p, env=env)
    (out / "tests.txt").write_text(t.stdout, "utf-8")
    good = set(re.findall(r"^test (?:\w+::)*(\w+) \.\.\. ok", t.stdout, re.M))
    missing = [x for x in TESTS if x not in good]
    report(f"tests ({len(TESTS) - len(missing)} of {len(TESTS)})", t.returncode == 0 and not missing, " ".join(missing) or ("" if t.returncode == 0 else f"see {out / 'tests.txt'}"))
    if "copies_files_and_text" in missing and "LogonUI.exe" in run("tasklist").stdout:
        print("       The screen is locked, and Windows then refuses the clipboard. Unlock it and run this again.")
    report("no compiler warnings", not re.search(r"^warning", t.stdout, re.M))
    exes = [p / f"target/release/{b}.exe" for b in bins]
    if not good or not all(e.exists() for e in exes):
        report("programs built", False)
        return

    c = run(sys.executable, "tools/check_private.py", *exes, cwd=p)
    report("no user folder inside the programs", c.returncode == 0, "" if c.returncode == 0 else c.stdout.strip())

    with tempfile.TemporaryDirectory() as tmp:
        demo = Path(tmp) / "demo"
        subprocess.run([sys.executable, str(Path(__file__).with_name("demo_files.py")), str(demo)], check=True)
        for args, want in SEARCHES:
            r = run(exes[1], args[0], demo, *args[1:])
            got = sorted({Path(re.sub(r":\d+: .*", "", line)).name for line in r.stdout.splitlines()})
            ok = got == sorted(want.split()) and r.returncode == (0 if want else 1)
            report(f"search {' '.join(args).strip()}", ok, "" if ok else f"found {got}, returned {r.returncode}")
        fresh = dict(os.environ, APPDATA=tmp, LOCALAPPDATA=tmp)
        for name, args in PICTURES:
            to = out / f"{name}.png"
            to.unlink(missing_ok=True)
            try:
                subprocess.run([str(exes[0]), str(demo), *args, "--shot", str(to)], env=fresh, timeout=40)
            except subprocess.TimeoutExpired:
                pass
            report(f"window draws {name}.png", to.exists() and to.stat().st_size > 20_000)

    if a.drive:
        print("stress test, about a minute …", flush=True)
        env[slug.upper() + "_DRIVE"] = a.drive
        s = run(*cargo, "test", "--release", "--locked", "--bin", slug, "whole_drive", "--", "--ignored", "--nocapture", cwd=p, env=env)
        (out / "stress.txt").write_text(s.stdout, "utf-8")
        m = re.search(r"slowest of all: ([\d.]+)(ms|µs|s)", s.stdout)
        ms = float(m[1]) * {"µs": 0.001, "ms": 1, "s": 1000}[m[2]] if m else None
        report("window stays responsive under load (at most 250 ms)", ms is not None and ms <= 250, f"longest pause {ms} ms")
    else:
        print("left out: stress test (no --drive), the check is incomplete")


main()
print("\nPASSED" if not failed else f"\nNOT PASSED: {len(failed)}")
sys.exit(bool(failed))
