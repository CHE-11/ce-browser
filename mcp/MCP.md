# ce-browser MCP commands

Passage is the development-only MCP server for inspecting ce-browser. It starts with `pnpm tauri dev`. Release builds do not run it.

## Passage (development)

Start the app with `pnpm tauri dev` and wait for `passage: listening`. Passage listens at `http://127.0.0.1:1424/mcp` by default; set `CE_PASSAGE_PORT` to change the port. `GET /health` reports the process ID, version, port, and `startedAt`. After a Rust rebuild, check that `startedAt` changes before calling tools again.

An MCP client can connect directly to that HTTP URL. A client that needs a stdio command can use the adapter in this directory (replace the path with the absolute path to your checkout):

```json
{
  "mcpServers": {
    "ce-passage": {
      "command": "node",
      "args": ["C:\\path\\to\\ce-browser\\mcp\\dev-server.mjs"]
    }
  }
}
```

Set `CE_PASSAGE_PORT` in the adapter's environment when using a different port. The adapter forwards JSON-RPC messages to `/mcp`; it does not start the app.

For direct shell calls, `scripts/passage.ps1` sends `POST /call/<tool>` with a JSON argument object. `health` uses `GET /health` instead:

```powershell
./scripts/passage.ps1 health
./scripts/passage.ps1 webviews
./scripts/passage.ps1 logs '{"stream":"console","limit":50}'
./scripts/passage.ps1 query '{"label":"ui","selector":"button","limit":10}'
./scripts/passage.ps1 eval '{"label":"ui","expression":"document.title"}'
./scripts/passage.ps1 screenshot '{"mode":"screen"}'
```

Most webview tools default `label` to `ui` (the React browser chrome). Use `webviews` to find labels: `tab-<id>` is a page and `popup-<window>-<n>` is a popup. `screenshot` uses `webview` rather than `label` when capturing one webview. Tool names and argument keys are case sensitive.

### Passage tool reference

| Tool | Arguments | Result or action |
| --- | --- | --- |
| `status` | None | Process, profile, data paths, windows, and screenshot directory. |
| `webviews` | None | Webview labels, kinds, addresses, bounds, and visibility. |
| `tabs` | None | Tabs, groups, windows, and workspaces. |
| `settings` | None | Active profile settings. Treat the result as sensitive. |
| `logs` | `sinceId`, `stream` (`stdout`, `stderr`, `console`), `area`, `contains`, `limit` | Filtered backend and frontend log lines, plus `nextId`. Default limit: 200. Pass `nextId` as the next call's `sinceId` for new lines. |
| `ipc` | `sinceId`, `name`, `webview`, `failedOnly`, `limit` | Command timing and success metadata without arguments, return values or error text, plus `nextId`. Default limit: 100. |
| `eval` | **`expression`**, `label`, `timeoutSeconds` | Runs JavaScript in a webview and returns its JSON value; awaits promises. |
| `query` | **`selector`**, `label`, `styles`, `html`, `limit` | Matches CSS elements and returns their text, CSS pixel boxes, and visibility. `styles` is an array of computed CSS property names; `html` includes truncated `outerHTML`. Default limit: 20. |
| `click` | `label`, `selector` or `x` and `y`, `button`, `double` | Real mouse click on the first matching element or at CSS pixel coordinates. `button`: `left`, `right`, or `middle`. |
| `type` | **`text`**, `label`, `selector`, `clear`, `submit` | Types with real key input. A selector clicks the field first; `clear` defaults to true; `submit` presses Enter. |
| `press` | **`keys`**, `label` | Presses a key or chord such as `Enter`, `Escape`, or `Control+L`. |
| `invoke` | **`command`**, `args`, `label`, `timeoutSeconds` | Calls a Tauri command from a webview, as the frontend does. `args` uses camelCase keys; the call appears in `ipc`. |
| `screenshot` | `webview`, `window`, `mode` (`window` or `screen`) | Saves a PNG under `src-tauri/target/passage`. `screen` includes popups; `webview` captures only the named view. |
| `reload` | `label` | Reloads a webview. |
| `devtools` | `label` | Opens DevTools for a webview. |
| `wait` | `label`, `selector`, `gone`, `log`, `sinceId`, `timeoutSeconds` | Waits for a CSS selector to appear or disappear, or for a new log line containing `log`. Default timeout: 10 seconds. |
| `clear` | **`target`** (`logs` or `ipc`) | Clears the selected diagnostic feed. |

**Bold arguments are required.** Optional arguments can be omitted. For MCP clients, the same tools are exposed through `initialize`, `tools/list`, and `tools/call` at `/mcp`; `resources/list` and `prompts/list` return empty lists. Passage binds to loopback and has no bearer token, so other local processes can access it while the dev build runs. Requests with a browser `Origin` are refused.
