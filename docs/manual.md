# FindCraft

Full manual. Short version: [README.md](../README.md)

Very fast file search for Windows, written in Rust: by **content** and by **name** (text, wildcards, regular expressions), in folders and on whole drives.

![Content search with a preview of the matches](images/window-contents.png)
*Content search: the matches of the selected file are shown below the list.*

![Name search with file types by frequency](images/window-names.png)
*Name search: file types and folders with their share on the left, one click filters.*

| | |
|---|---|
| ![Start page with examples](images/window-start.png) | ![Help with all search terms](images/window-help.png) |
| *Start page: click an example to try it.* | *Help (F1): search terms, regular expressions and keys.* |

![The same search in the dark mode](images/window-dark.png)
*Six of the seventeen colour themes, each light and dark: button **Design**.*

![The button Design](images/window-design.png)
*Light or dark and the colours in one menu, the same in all programs.*

![The same search in the Arctic theme](images/window-arctic.png)
*The Arctic theme, light or dark, is there to choose and not the default.*

![The look Flow, light and dark](images/window-flow.png)
*The look Flow, light on the left, dark on the right.*

![One Dark Pro, Harbor and Islands, each dark and light](images/looks.png)
*From top to bottom: One Dark Pro, Harbor and Islands, dark and light.*

## Download

Get `FindCraft-Setup-<version>.exe` from the [latest release](https://github.com/wikischwemler-ops/FindCraft/releases/latest). It installs for your user only, without administrator rights. The setup is not signed, so Windows may show a warning the first time.

At start FindCraft asks GitHub for a new version and offers to install it. You can switch this off in the menu.

## Features

- **Text in files**: plain text or regex, start with Enter. Reads text files (UTF-8, UTF-16, old Windows encoding) as well as Word, Excel, PowerPoint, OpenDocument, EPUB and PDF. Binary files only on request.
- **File / extension**: several words, wildcards (`*.hex;*.bin` or `*.hex, *.bin`), `OR`, `NOT`, brackets or regex (`^fw_\d+\.(hex|bin)$`). Hits appear while you type.
- **Filters** as in the Explorer search: kind, date modified, size, extension, with or without subfolders, hidden files, names in ZIP archives.
- **Exclude**: leave out files, extensions and folders, e.g. `*.log; map; package-lock.json; build\`. Also applies to the text search. Quicker: right-click a file type or a hit.
- **Switches as in VS Code** in front of the field: `Aa` match case (Alt+C), `ab` whole word (Alt+W), `.*` regular expression (Alt+R). An invalid expression is shown in red at once.
- **History** of recent searches, and saved searches.
- **See where the files are**: the side bar shows file types and folders with a bar for their share of the hits. "Files" compares numbers, "Size" compares sizes. A click on a folder shows only the hits in it and below, the arrow opens it, "Show all" goes back. "Expand" and "Collapse" open or close all folders.
- **File types** can be combined with a folder; Ctrl+click selects several.
- **Sorting** by any column, with Ctrl+click or the arrow by several at once; `#` resets. Content searches start with the most matches, name searches with the name.
- **Hit list** with numbers; select several with Ctrl, Shift or Ctrl+A. Ctrl+C copies the files (paste in Explorer) and their paths (paste in text). Right-click copies a table for Excel, the file names or only the matching lines.
- **Preview** with adjustable height; close it with ×, a double-click on a hit opens it again.
- **Explorer integration**: right-click a folder or drive → "Search with FindCraft" (Windows 11: under "Show more options"). The folder icon behind a name shows the file selected in Explorer.
- Files that exist only in the cloud are not downloaded; the status bar counts them.
- **Light and dark** in seventeen colour themes, the same as in the other Craft programs: button **Design**; `F12` takes the next one. "Like Windows" follows the setting of Windows. The program starts light. **One Dark Pro**, **Harbor** and **Islands** in the same menu have colours as in known editors, **Mint**, **Blue**, **Gold**, **Coral**, **Plum** and **Nova** those of GitCraft. In **Flow** a mark in front of the current row glides from row to row, except when animation effects are off in Windows. **Arctic** has a larger font and higher rows.
- User interface in English, German available in the menu.

Keys: Enter searches or opens, arrows, Page Up/Down, Home and End select, Ctrl+F goes to the text field and from there to the name field, F1 opens the help, F5 reads the folders again, Esc stops.

## Search terms

| In the field "File / extension" | Meaning |
|---|---|
| `invoice 2026` | both words in the name |
| `"invoice 2026"` | exactly this text |
| `usb OR cable`, `report -old` | one of the words, without this word |
| `size:>10MB`, `size:1MB..5MB`, `size:empty` | file size |
| `date:today`, `date:7d`, `date:2026-12`, `date:>2026-06-01` | last modified |
| `created:2025` | date of creation |
| `kind:picture`, `kind:document`, `kind:music`, `kind:code` | kind of file |
| `ext:c,h`, `folder:projects` | extension, part of the folder path |
| `content:"void main"` | text inside the file |

German words work as well (`größe:`, `datum:`, `art:`, `ODER`, `NICHT` …).

## Command line

```
findc "*.hex" D:\projects
findc -r "^fw_\d+\.(hex|bin)$" D:\
findc "" D:\projects -t "c;h" -c TODO
findc "" D:\projects -c TODO -E "log;map;build/"
findc "kind:picture size:>5MB date:year" D:\
```

`findc --help` lists all options.

## AI assistants (MCP)

`findcraft-mcp.exe` gives AI assistants the search of FindCraft through the [Model Context Protocol](https://modelcontextprotocol.io). It is a single file, does not need the installed program and only reads.

Download it from the [releases](https://github.com/wikischwemler-ops/FindCraft/releases/latest), put it into a folder of your choice and add it once.

The server works with every AI program that supports MCP over stdio. Most take this entry in their MCP configuration:

```json
{"mcpServers": {"findcraft": {"command": "C:\\Tools\\findcraft-mcp.exe"}}}
```

| Program | Where to add it |
|---|---|
| Claude Desktop | Settings, Developer, Edit Config |
| Gemini CLI | `%USERPROFILE%\.gemini\settings.json` |
| GitHub Copilot | `%USERPROFILE%\.copilot\mcp-config.json`, the entry also needs `"type": "stdio", "tools": ["*"]` |
| ChatGPT, Codex | `codex mcp add findcraft -- "C:\Tools\findcraft-mcp.exe"` |
| Claude Code | `claude mcp add --scope user findcraft -- "C:\Tools\findcraft-mcp.exe"` |

Other programs: add an MCP server of type "stdio" with the same command.

| Tool | What it does |
|---|---|
| `search_files` | Files and folders by name, size, date and content, with all search terms from above |
| `read_file` | Text of a file, also Word, Excel, PowerPoint, OpenDocument, EPUB and PDF; the list of files of a ZIP archive |
| `list_drives` | Drives and the user's folder |

The assistant can read every file that you can read, and what it reads goes to the provider of the AI. Build it yourself: `cargo build --release --bin findcraft-mcp`.

## Why it is fast

A parallel scan reads all names into an index in memory. The index is kept on your PC under `%LOCALAPPDATA%\FindCraft` and refreshed in the background. Contents are read with the search engine of ripgrep (`grep-searcher`) on several threads.

Scanning, searching and sorting run beside the user interface, with low priority and on about half of the processor cores. The window stays responsive during a large search.

Measured on a laptop with 8 threads:

| Search | Amount | Time |
|---|---|---|
| Names, scanned from scratch | 444,000 entries | 2.6 s |
| `size:>10MB`, scanned from scratch | 444,000 entries | 3.6 s |
| Content, first read | 303 files, 12 MB | 4.5 s |
| Content, after that | 303 files, 12 MB | 0.1–0.2 s |

The first read of many files is much slower than later ones: they come from the disk, and a virus scanner usually checks each of them.

## Build

`cargo build --release`; the installer: `tools\build_installer.bat` (needs Rust, Python with Pillow, and Inno Setup 6).

## Rebuild with AI

`.claude/skills/findcraft-rebuild` is a skill for Claude Code: it rebuilds FindCraft 1:1, also under another name, and checks the result. It contains the specification and the list of all fixed bugs. Ask for example: "Rebuild FindCraft as MySearch".

## Branch names

Two levels, lower case: `feat/…`, `fix/…`, `docs/…`, `chore/…`, `refactor/…`, `test/…`, `ci/…`. Run `tools\setup_git_hooks.bat` once per clone; the pre-push hook then checks the names.

## License

[MIT](../LICENSE)
