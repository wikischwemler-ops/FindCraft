"""Creates FindCraft as a new project under the chosen name.

python rebuild.py --name MySearch --target D:\\projects\\MySearch --repo owner/MySearch [--cli mys]
"""
import argparse, re, subprocess, sys, uuid
from pathlib import Path

SKILL = Path(__file__).resolve().parent.parent
APPID = b"B3F0A6D2-91C7-4E58-8D24-6F1E70C9A5B7"
RESERVED = {"test", "core", "std", "alloc", "proc_macro", "self", "super", "crate", "con", "nul", "aux", "prn", "docs", "expr", "index", "pool", "query", "search", "fit", "gui", "settings", "shell", "sort", "theme", "update", "main"}


def source():
    """Folder with the original files and their relative paths."""
    if (SKILL / "template").is_dir():
        root = SKILL / "template"
        files = [p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()]
    else:  # inside the repository its own files are the original
        root = SKILL.parents[2]
        if not (root / "src/index.rs").exists():
            sys.exit("No original files: neither template/ nor the repository around this skill.")
        files = subprocess.run(["git", "ls-files", "-z"], cwd=root, check=True, capture_output=True).stdout.decode("utf-8").split("\0")
        files = [f for f in files if f and (root / f).exists()]
    # The wizard pictures contain the name; packaging/make_graphics.py draws them.
    # This skill describes FindCraft and stays with it.
    return root, sorted(f for f in files if not f.startswith(".claude/") and not re.match(r"packaging/wizard-.*\.bmp$", f))


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--name", required=True, help="letters and digits, 2 to 20 characters")
    a.add_argument("--target", required=True, type=Path, help="new folder")
    a.add_argument("--repo", required=True, help="GitHub repository of the releases: owner/repo")
    a.add_argument("--cli", help="command line program (default: name + c)")
    a = a.parse_args()
    root, files = source()
    name, same = a.name, a.name == "FindCraft"
    slug = name.lower()
    cli = a.cli or ("findc" if same else slug + "c")
    packages = set(re.findall(r'^name = "(.+)"', (root / "Cargo.lock").read_text("utf-8"), re.M)) - {"findcraft"}
    if not re.fullmatch(r"[A-Za-z][A-Za-z0-9]{1,19}", name):
        sys.exit("--name: only letters A-Z and digits, 2 to 20 characters, starting with a letter.")
    if not re.fullmatch(r"[a-z][a-z0-9_-]{0,29}", cli) or cli in (slug, slug + "-mcp"):
        sys.exit("--cli: lower case letters and digits, different from the other programs.")
    if {slug, cli} & (RESERVED | packages):
        sys.exit("The name or command is already used by Rust or one of the packages, please choose another one.")
    if not re.fullmatch(r"[A-Za-z0-9-]+/[A-Za-z0-9._-]+", a.repo):
        sys.exit("--repo must be owner/repo")
    if a.target.exists():
        sys.exit(f"{a.target} already exists. Nothing is overwritten.")

    # In one pass, so a new name is not replaced again itself.
    new = {b"wikischwemler-ops/FindCraft": a.repo, b"FINDCRAFT": slug.upper(), b"FindCraft": name, b"findcraft": slug, b"findc": cli}
    pattern = re.compile(rb"wikischwemler-ops/FindCraft|FINDCRAFT|FindCraft|findcraft|\bfindc\b")
    appid = APPID if same else str(uuid.uuid4()).upper().encode()
    for f in files:
        to = a.target / f.replace("findcraft", slug).replace("findc.rs", cli + ".rs")
        b = (root / f).read_bytes()
        if f in ("README.md", "docs/manual.md"):  # the section about this skill
            b = re.sub(rb"## Rebuild with AI\r?\n.*?(?=^## )", b"", b, flags=re.S | re.M)
        if to.suffix not in (".png", ".ico", ".bmp"):
            b = pattern.sub(lambda m: new[m.group()].encode(), b).replace(APPID, appid)
            if f.endswith("make_graphics.py") and len(name) > 13:  # a long name would not fit into the side picture
                b = b.replace(b"font=font(22 * scale), fill=TEXT", b"font=font(%d * scale), fill=TEXT" % (22 * 13 // len(name)))
        to.parent.mkdir(parents=True, exist_ok=True)
        to.write_bytes(b)
    print(f"{name} created in {a.target}: {slug}.exe, {cli}.exe, {slug}-mcp.exe, updates from github.com/{a.repo}")
    print(f"Next: python accept.py --project {a.target} --drive D:\\")


main()
