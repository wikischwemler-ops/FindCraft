MCP server for FindCraft: AI assistants find files by name, size, date and content and read their text. Read-only. Download `findcraft-mcp.exe`, put it into a folder and add it once.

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

Details: README, section "AI assistants (MCP)".

New in 1.0.1: `list_drives` answers within 3 seconds, also when network drives are offline. It names those drives in `drives_without_answer`.
