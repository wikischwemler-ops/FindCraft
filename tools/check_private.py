"""Fails if a file contains the user's home folder or user name (before publishing a build).

Usage: python tools/check_private.py FILE...
"""
import os, sys
from pathlib import Path

home = str(Path.home())
words = {home, home.replace("\\", "/"), "\\Users\\" + os.environ.get("USERNAME", Path.home().name)}
bad = 0
for name in sys.argv[1:]:
    data = Path(name).read_bytes().lower()
    n = sum(data.count(w.lower().encode(enc)) for w in words for enc in ("utf-8", "utf-16le"))
    print(f"{name}: {'contains your user folder' if n else 'ok'}")
    bad |= n > 0
sys.exit(bad)
