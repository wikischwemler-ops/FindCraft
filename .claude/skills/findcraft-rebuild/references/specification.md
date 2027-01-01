# Specification of FindCraft (0.2.10)

Program `findcraft.exe`, command line `findc.exe`, MCP server `findcraft-mcp.exe`. Under another name replace them accordingly.
In doubt the original files decide. Sizes are logical units (egui points), KB = 1024.

## 1. Structure

Rust 2021: one library (search core) and three programs.

| File | Task |
|---|---|
| `src/index.rs` | parallel directory walk, compact index in memory, copy on disk |
| `src/expr.rs` | search language: lexer, parser, conditions, sizes, dates, exclusions |
| `src/query.rs` | all inputs (`Query`) → checked condition and text pattern |
| `src/search.rs` | search over the index, also while it grows; hits through a channel |
| `src/docs.rs` | text of Office, OpenDocument, EPUB, PDF; file lists of ZIP |
| `src/pool.rs` | threads with low priority |
| `src/gui.rs`, `gui/side.rs` (side bar), `sort.rs`, `palette.rs`, `theme.rs`, `fit.rs`, `settings.rs`, `shell.rs`, `update.rs`, `main.rs` | window |
| `src/bin/findc.rs` | command line |
| `src/bin/findcraft-mcp/` | MCP server: `main.rs` tools, `rpc.rs` protocol |

Dependencies exactly as in `Cargo.toml` and `Cargo.lock`. Release: `opt-level 3`, `lto thin`, `codegen-units 1`, `strip`; no `panic = "abort"`.

## 2. Index

- Entry: folder number u32, name (offset u32, length u16 in one common string), flags, size, time of change and creation in Unix seconds (0 = unknown).
- Flags: DIR 1, CLOUD 2 (attributes 0x1000, 0x40000, 0x400000), HIDDEN 4 (hidden or system). Folders have size 0.
- Folders pass on IN_NOISE (`.git node_modules target __pycache__ .venv .vs .gradle .pio $recycle.bin`) and IN_HIDDEN.
- Roots: separated by `;` or `,` (a folder that exists with the comma in its name stays whole), quotes and `/` allowed, `D:` → `D:\`, nested ones are dropped, missing ones are an error.
- Links and junctions are listed but not entered. Unreadable folders are counted (`denied`).
- Copy in `%LOCALAPPDATA%\FindCraft\index.bin`, mark `FCIDX\0\0\x02`, little-endian; temporary file and rename; only complete scans with subfolders.
- An index counts as fresh for 60 s. Later, name searches answer at once from the old one and repeat hidden with the new one; content searches always scan again.

## 3. Threads

Search: own pool per search, half of the cores (at least 2). Sorting: one pool, a quarter (at least 1). Scan: half, 2 to 16. All below normal priority.
Finished index: steps of 200,000 in parallel. Growing index: steps of 5,000 in the search's own thread, 10 ms pause when idle.

## 4. Search language (field "File / extension")

- Space, `AND`, `UND` = and; `OR`, `ODER` = or; `NOT`, `NICHT`, `-word` = not. Capitals only, not in quotes. `;` and `|` separate alternatives and bind tighter than "and".
- `-` counts only at the start of a word (`usb-cable` is one word). Brackets only at the start of a word.
- Without `*`/`?`: part of the name. With wildcards: the whole name. If the word contains `\` or "Path" is on: compared with the whole path.
- Keys, English and German (see `KEYS`): `size`, `date/modified`, `created`, `kind`, `ext/type`, `name`, `folder/path`, `content`, `is/attr` (`hidden`, `folder`, `file`).
- `content:` at most once, not in brackets, not after NOT, not next to OR or `;`, not together with the text field.
- Unfinished input is valid and restricts nothing. Wrong values (`size:much`) are errors.
- Sizes: `10MB` = 10 up to 11 MB, `>10MB` starts right after 10 MB, `1MB..5MB`, `>=`, `<=`, `<`, `=`; comma or point; units B, K, M, G, T.
  Classes: empty 0, tiny to 16 KB, small to 1 MB, medium to 128 MB, large to 1 GB, huge to 4 GB, gigantic above.
- Dates in local time, week from Monday: `today yesterday week lastweek month lastmonth year lastyear`, `7d`/`14t`, `2026`, `2026-12`, `2026-12-24`, `24.12.2026`, comparisons and ranges; `>2025` starts after the whole year.
- Kinds: document, picture, video, music, program, archive, code, mail, folder; extensions in `Group::extensions`.
- Regex switch: the whole field is one regular expression for the name (with "Path" for the path).
- Whole words use `\b{start-half}` and `\b{end-half}`; `.c` matches `main.c`.
- **Exclude:** separated by `;` or `,`; plain word = whole name or extension (`log`, `package-lock.json`, `min.js`); with `*`/`?` a pattern; with `\` or `/` at the end a folder with everything in it. Never case-sensitive. Alone it is no search.

## 5. Content search

- ripgrep's searcher line by line, CRLF, 64 MB line buffer. Binary = zero byte: stops there and counts "binary files"; "Binary" turns this off.
- UTF-8, UTF-16 with BOM; for non-ASCII search text also windows-1252.
- At most 200 lines per file for the preview, counted up to 100,000. Lines cut to 300 characters around the first match (`…`), tab = 4 spaces, control characters `·`.
- Documents: docx/docm, xlsx/xlsm, pptx/pptm, odt/ods/odp, epub, pdf (up to 200 MB). Empty files are not read.
- "Names in ZIP archives": only the file list, one hit per archive with a count; only for name searches.

## 6. Window

**Start:** 80 % of the width and 86 % of the height of the work area (at most 1500×1000), centred, at least 420×320. Zoom = smaller ratio to 1280×820, 0.7 to 1.2, in steps of 0.05. On another display the window is moved back inside.
**Fonts:** Segoe UI and Consolas from Windows; body, buttons, monospace 13, small 11, heading 18, preview 12.5.
**Colours:** six themes (Graphite, Instrument, Steel blue, Windows 11, Monochrome, Petrol), each light and dark; all values are in `src/palette.rs`. A seventh to choose, "Arctic" (`arctic`, German "Arktis"), also changes shapes (corners 5 instead of 4, white or grey controls with a fine edge, white text on `accent_fill`, a paler selection), the sizes (body and buttons 14, small 12, heading 21, monospace 13.5, table rows 28). Three looks as in known editors come after it, with the same values as in ScreenCraft: One Dark Pro (`onedarkpro`), Harbor (`harbor`, German "Hafen"), Islands (`islands`). After them Flow (`flow`) and the looks of GitCraft: Mint, Blue, Gold, Coral, Plum, Nova (`mint`, `blue`, `gold`, `coral`, `plum`, `nova`). In Flow a mark of 3 px in front of the current row glides to its new place within 0.25 s (`src/motion.rs`); not when animation effects are off in Windows. In all looks after Arctic a chosen row has 18 % accent in the light and 16 % in the dark ones, text on chosen buttons is a bit stronger. If cards and background are the same colour, every second row takes the colour of the bars. Default: Petrol, light. "Like Windows" follows the setting of Windows, also while the program runs. The title bar changes with it. Corners 4.
**Sizes:** fields and buttons 26 high, spacing 8×6, button padding 10×3, scroll bar 14 wide, handle at least 44, always visible.

From top to bottom:

1. *Update bar* (only when needed): "New version available: x", "Install now", "What is new?", "Later"; then progress.
2. *Text in files*: switches `Aa` `ab` `.*` (28 wide) between label and field. Has the focus at start.
3. *File / extension*: the same switches.
4. *Exclude*.
5. *Search in*: between label and field "Folder …", one button per drive (fixed and removable), "All" from two drives on.
6. "Search" (104 wide, "Stop" during a search), All/Files/Folders, drop-downs Kind, Modified, Size (the last two with an own range), extension field 150 wide, "History", "Menu", "?".
7. Check boxes Subfolders (on), Names in ZIP archives, Skip hidden, Skip .git, target …, Path, Office/PDF (on), Binary (off) – the last two start a content search again at once; "Clear filters" only with an active filter.

The arrangement is the same in all themes. The labels stand in front of the fields, never inside them, so that it is clear where typing starts. Labels are 104 wide, all fields end at the right edge. **Short ways:** all buttons stand on the left, close together, none at the right edge; also "Open", "Show in Explorer", "Copy", × before the path in the preview and the buttons behind the titles of the side bar; lines 6 and 7 wrap only if the window is too narrow, so list and preview keep their size. Marked text in a field has 45 % accent. Pasted line breaks become a space, in *Exclude* and *Search in* "; ". Tooltips everywhere. Texts are `t(german, english)` in the code; English is the default.

**Behaviour:** names are searched live 120 ms after the last input; content starts with Enter or "Search". Enter adds to the history (15 entries, saved ones separately).
**Side bar** (`src/gui/side.rs`, 340 wide at start, from 154 up to 32 % of the window, over the full height left of the preview): *File types* and *Folders*, lines 22 high, in one scroll area; only visible lines are drawn.
  A line is number, then name, over a bar of full height (`theme::bar()`: the panel colour with 28 % accent in the dark, 20 % in the light mode; a test checks the contrast in all themes). No thin bars, no yellow bars. The chosen line has a frame in the accent colour.
  "Files" and "Size" at the top choose what numbers, bars and order compare (saved as `by_size`).
  *File types:* "All types", then the first 5 and "Show all n types" (more than 6 types). The bar is the share of all hits. Click filters, Ctrl+click several, right-click excludes.
  *Folders:* "All folders", then a tree of the folders with hits of the picked types. Numbers include the folders below; the bar is the share of the folder above. Folders without own hits and with a single folder in them share its line; if that is too long its middle is left out (first folder, "…", last ones), because the first one tells it from its neighbours. At first the top and every folder with 70 % of the hits of the one above are open; what is opened or closed by hand stays so. "Expand" and "Collapse" beside the title do it for all folders, also for those a running search still finds ("+" and "−" below 230 wide); a single folder on top stays open. The arrow (or left/right on the focused line) opens, a click elsewhere shows only the hits in this folder and below. Right-click: Show in Explorer, Copy path. Tooltip: whole path, hits, size, percent.
  The tree is made by the sort thread (`sort.rs`), never by the window.
**Line above the table**, always there: "All folders", or "Only in <path>" with "Show all". A new search shows all folders again. Type and folder together without a hit: "No hits of this type in this folder".
**Table:** number 52 (above 99,999 rows 78), name 30 % resizable, type 74, folder the rest or as dragged, matches 96 (only for content or ZIP), size 85, modified 130; row 22, header 26. The yellow folder icon behind the name shows the file selected in Explorer.
**Sorting:** default matches descending, otherwise name ascending. Click sorts, again reverses; Ctrl or Shift adds; arrow menu with "Also sort by this" and "Reset sorting"; the digit at the arrow is the rank. Numbers and dates start descending. "Type" sorts by frequency. After matches or type the path decides.
  During a search it sorts again after 700 ms or five times the last sorting time at the earliest.
**Selection:** click, Ctrl, Shift, Ctrl+A. Right-click on a selected row is for all selected.
**Context menu:** Open, Show in Explorer, Copy (Ctrl+C), Copy filename, Copy paths only, Copy as table (Excel), Copy matching lines, Select all, Exclude .ext.
  Ctrl+C puts CF_HDROP and CF_UNICODETEXT on the clipboard. The table has tabs and a header.
**Preview:** 28 % of the height, from 50 up to 60 % of the window, grip 54×4 on top. Open, Show in Explorer, Copy, ×, then the path. Without matches the start of the file, or "No text preview."; more matches: "There are more matches."
**Empty table:** start page "Find files by content or by name" with five clickable examples; "Searching …" with a counter; "Nothing found" with fitting reasons and "Clear filters".
**Status bar:** hits (filtered "x of y hits"), selected, time, files read and amount, skipped ones with reason; on the right the entries of the index with its state.
**Design** (button before Menu): Light, Dark, Like Windows in one row; the seventeen themes in two columns in the order of `palette::ALL`, running down; Next design (F12, works everywhere). A click shows and keeps the choice, the menu stays open.

**Menu:** Read again (F5), Save list … (UTF-8 with BOM), Deutsch, Check for updates at start (on), Check for updates now, version.
**Keys:** Enter, Esc, F1, F5, Ctrl+F (text field, again: name field, everything marked), arrows, Page Up/Down (20 rows), Home, End, with Shift extend, Ctrl+A, Ctrl+C, Alt+C/W/R. Dropping a folder or file on the window sets "Search in".
**Numbers:** English `1,234` and `2026-12-24 18:00`, German `1.234` and `24.12.2026 18:00`. Sizes B, KB, MB with one decimal, GB with two.

**Settings:** `%APPDATA%\FindCraft\settings.json`; folder at the first start `%USERPROFILE%`. Missing fields take the default.

## 7. Command line

`findcraft.exe [folder] [--name TEXT] [--content TEXT] [--shot PICTURE.png] [--shot-help]`. With `--shot` the window does not take the keyboard. Wrong arguments do not prevent the start.
`findc NAME [FOLDER …]` with `-r -c -e -t -E -s -w -p -b -x -d -S --flat --no-hidden -z --no-docs --stats`; prints the path or `path:line: text`; returns 0 with hits, 1 without, 2 on errors.

### Pictures for the README

Never use the pictures of `accept.py`: their demo files are in the temporary folder, so they show the user name. Take them by hand: `python scripts/demo_files.py D:\demo` (delete it afterwards), with an empty `APPDATA` and `LOCALAPPDATA`:

```
findcraft.exe D:\demo --content TODO --shot docs\images\contents.png
findcraft.exe D:\demo --name "*.hex;*.c;*.h date:year" --shot docs\images\names.png
findcraft.exe D:\demo --shot docs\images\start.png
findcraft.exe D:\demo --shot-help --shot docs\images\help.png
findcraft.exe D:\demo --content TODO --shot-colors arctic --shot docs\images\arctic.png
```

`looks.png` puts six of them together: `--shot-colors` onedarkpro, harbor, islands, each with `--shot-mode` dark and light.

## 8. Updater

At start (can be switched off) and on click: `GET api.github.com/repos/<repo>/releases/latest`, limit 15 s. Version from `tag_name`, setup = asset `FindCraft-Setup-*.exe`, SHA-256 from `digest`.
At start errors and "up to date" are silent, on click they are shown. "Install now" downloads to `%TEMP%\FindCraft-update`, checks the SHA-256, starts the setup with `/SILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /DIR=<own folder>` and closes; the setup starts the new version.

## 9. Installer

Inno Setup 6, `WizardStyle=modern`, 110 %, English and German with language choice, no administrator rights, `%LOCALAPPDATA%\Programs\FindCraft`. All pages also on updates.
Pages: welcome, license (MIT), information (`info-en.txt`/`info-de.txt`), animated page (40 pictures per language, 4 steps of 10, 110 ms, last picture of each step 18 ticks), folder, start menu, options, summary, finish.
Options: Explorer context menu (on), desktop icon (on), autostart (off), PATH (off).
Context menu in `HKCU\Software\Classes\{Directory,Drive,Directory\Background}\shell\FindCraft`, for the background `%V` instead of `%1`. Uninstalling removes registry and PATH entries, settings stay.
`packaging/make_graphics.py` draws all graphics: magnifier over lines of text, accent colour, side picture 164×314 and head picture 55×58, each also doubled.

## 10. MCP server

Own program, version of the program, not in the setup but beside it in every release. JSON-RPC over stdio, one message per line; protocol versions 2025-11-25, 2025-06-18, 2025-03-26, 2024-11-05, unknown ones get the newest. Everything read-only.

- `search_files`: `folders` (required), `name`, `name_is_regex`, `content`, `content_is_regex`, `case_sensitive`, `whole_words`, `types`, `exclude`, `only`, `skip_dev_folders` (default true), `include_hidden` (true), `subfolders` (true), `in_zip`, `binary`, `sort` (`path newest oldest largest smallest matches`), `max_results` 1–1000 (100), `max_lines` 0–50 (5), `timeout_seconds` 1–600 (50), `refresh`.
  Answer: `total`, `shown`, `complete`, `seconds`, `entries_searched`, `hits`, if needed `note` and counters for unread files. The last index is used again for 60 s.
- `read_file`: `path`, `from_line` (1), `max_lines` 1–5000 (500); text up to 64 MB, 100,000 characters per answer, documents as text, ZIP as file list, binary files are an error.
- `list_drives`: drives and the user's folder.

Arguments are checked against the schema; errors of a tool go to the AI as text with `isError`.
