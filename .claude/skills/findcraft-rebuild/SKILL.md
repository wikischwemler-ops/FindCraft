---
name: findcraft-rebuild
description: Rebuilds FindCraft, the fast Windows file search (Rust, egui), exactly 1:1, on request under another name - window, command line and MCP server, search by name and content on whole drives, Office/PDF/ZIP, filters, sorting by several columns, preview, Explorer context menu, installer with animated page, updater. Contains a precise specification, the list of all fixed bugs and an automatic acceptance check, so that no function is missing and no old bug returns. Use it to rebuild, restore, rename or set up FindCraft again, and before changing its code. Triggers - "FindCraft", "rebuild FindCraft", "FindCraft nachbauen", "Dateisuche nachbauen", "Tool umbenennen", "findc".
---

# Rebuild FindCraft 1:1

Talk to the user in their language. Texts in the repository are English.

Goal: a program that behaves and looks **exactly like FindCraft**. **Only the name may differ.**
Leave nothing out and do not improve or tidy up anything unless the user asks for it.

## Contents

| Path | Contents |
|---|---|
| `scripts/rebuild.py` | creates the project under the chosen name |
| `scripts/accept.py` | acceptance check: name, tests, search results, pictures, user folders, stress test |
| `scripts/demo_files.py` | neutral demo files for pictures and the check |
| `references/specification.md` | every detail in words: modules, search language, window, sizes, colours, installer |
| `references/fixed-bugs.md` | **all fixed bugs** with cause, solution and check |
| `template/` | original files; only in copies outside the repository. Inside the repository its own files are the original |

## Two ways

- **Copy (default, certainly 1:1):** use `rebuild.py` and change no code.
- **Write it anew** (only on request, e.g. another language): first read `specification.md` and `fixed-bugs.md` completely; the result must pass the same checks. In doubt the original files decide.

Before any change to the code read `references/fixed-bugs.md`. It says which obvious "simplification" brings back which bug.

## Steps

1. **Ask only for what is missing:** name, target folder, GitHub repository for the updater (`owner/repo`).
   - Name: letters and digits, no spaces, 2 to 20 characters. It becomes window title, file name, settings folder and setup name.
   - Command line program: by default the name in lower case plus `c`; `--cli` changes it.
   - The updater needs a **public** repository. Create one or make one public only when the user explicitly asks.
2. **Requirements:** Windows, Rust 1.100 or newer (tested with 1.100.1), Python 3 with Pillow, Inno Setup 6. MSVC or `gnullvm` toolchain; the latter needs the `bin` folder of llvm-mingw in `PATH`.
3. **Create the project** (the target folder must not exist yet):
   ```
   python scripts/rebuild.py --name MySearch --target D:\projects\MySearch --repo owner/MySearch
   ```
   Under another name the installer gets a **new AppId**; otherwise the setup would overwrite an installed FindCraft.
4. **Acceptance:**
   ```
   python scripts/accept.py --project D:\projects\MySearch --drive D:\
   ```
   Every line must say `ok`. If one fails, fix the cause, not the test. The first build takes several minutes, so run it in the background. Keep the screen unlocked: on a locked one Windows refuses the clipboard and `copies_files_and_text` fails.
5. **Look at the pictures** in `target/acceptance/` and compare them with `docs/images/`. Only dates, drive buttons and the demo folder may differ. Then go through the list below in the real window.
6. **Installer:** `tools\build_installer.bat` builds without user folders and stops if one is left in a program. Never publish a setup that was built differently.
7. **Publish** only on request: branch `prefix/name`, pull request, release `v<version>` with the setup and `findcraft-mcp.exe` as assets. The updater reads version, file name and SHA-256 from that release. Releases of the MCP server must never be marked "latest".

The MIT license requires that the copyright notice in `LICENSE` stays; another one may be added.

## Check in the window

These cannot be checked automatically:

- [ ] The window opens completely inside the display, also after moving to another one, and scales with its size.
- [ ] Type `*.t*` into "File / extension" and search a whole drive for text; meanwhile sort, click file types, type: **never "Not responding"**, other programs stay usable.
- [ ] Drag the preview by its grip: the height stays, also for files with very many matches. × closes it, a double-click opens it again.
- [ ] Drag the line right of "Folder"; double-click shows whole paths, again goes back to automatic.
- [ ] Sort by several columns with Ctrl+click and with the arrow; `# ×` resets. Default for content: most matches first.
- [ ] Ctrl+C: pasting in Explorer copies files, pasting in an editor gives paths.
- [ ] Right-click on a type and on a hit: "Exclude …" removes the hits at once without reading again.
- [ ] Alt+C, Alt+W, Alt+R switch inside the field without typing a letter. An invalid regex turns red.
- [ ] Menu → Deutsch switches everything; it is kept after a restart.
- [ ] Setup: language, welcome, license, information in the chosen language, animated "How it works", folder, start menu, options, summary, finish with program start. No administrator rights.
- [ ] Right-click on folder, drive and folder background starts the search there; uninstalling removes everything, also the PATH entry.
- [ ] Updater: with a release newer than the program the bar "New version available" appears and installs after a click.

At the end say honestly which points were checked and which were not.
