# ce-browser

**ce-browser is a work in progress.** I use it as my daily browser on Windows, but I’m not ready to recommend it to everyone yet.

I’ve tried just about every browser I can find. Some feel bloated, run slowly, or have too many bugs. Others are missing features I use every day, are hard to customize, or are just plain ugly. So I started building the browser I wanted to use.

I want ce-browser to be fast, lightweight, secure, and private by default. It should feel familiar the first time you open it, be easy to make your own, and give developers a simple way to build extensions. You can already sync your profiles through a provider you use without creating a ce-browser account.

Cross-platform support and an open-source release are longer-term goals. Today, ce-browser runs on **Windows only**, and the source is available under the [ce-browser Non-Commercial License](LICENSE.md).

*The rest of this README is AI-generated.*

---

## Getting started

Download the Windows x64 installer from [GitHub Releases](https://github.com/CHE-11/ce-browser/releases/latest). If you’re working from a checkout, see [Development](#development).

- Press **Ctrl+K** to search tabs, bookmarks, history, and browser commands.
- Press **Ctrl+/** to see keyboard shortcuts. Open `ce://shortcuts` to change them.
- Open `ce://settings` to configure the browser, `ce://styles` to change its appearance, or `ce://extensions` to choose which tools appear on each toolbar.
- To use the same profiles on another PC, follow [Profiles and sync](#profiles-and-sync).

## Profiles and sync

Each profile has its own bookmarks, history, settings, session, downloads list, and extensions. **Settings > Profiles** lets you create profiles or export and import an encrypted profile file. Cookies stay on the computer.

### Sync through your own provider

ce-browser works with a folder that your sync provider keeps up to date across computers. You don’t need a ce-browser account. The **Default** profile controls the sync folder for all profiles.

1. On the PC with the profiles you want to share, open **Settings > Sync** in the Default profile.
2. Choose **Create** and pick a dedicated empty folder inside your provider’s sync directory. ce-browser moves your profiles there.
3. Wait for your provider to finish copying the folder to the other PC.
4. On the other PC, **export any local profiles you want to keep first**. In **Settings > Sync**, choose **Select** and open the synced folder. This switches to the profiles in that folder and removes the profiles stored in the browser’s local app data.

ce-browser reads and writes local copies of profile JSON files and syncs changes in the background. Extension files and board images live in the shared folder. Check **Settings > Sync** for progress, errors, and conflicts.

### Storage and backups

| Location | Contents |
| --- | --- |
| `%APPDATA%\com.ce.browser` or the selected sync folder | `profiles.json` and a folder for each profile, starting with `Default` |
| Each profile folder | Files such as `settings.json`, `bookmarks.json`, `history.json`, and `session.json`, plus the `extensions` folder |
| `%LOCALAPPDATA%\com.ce.browser` | The installed app’s WebView2 data, including cookies and logins, and the `sync-live` working copies |
| `_backups_` in the sync folder | ZIP backups created when the last browser window closes. Each PC keeps its newest 50 backups. Board images, extension files, and recordings are stored separately in `_backups_/files`. |

Download history syncs across computers. The files themselves stay in each computer’s download folder.

## Tabs and workspaces

Drag tabs to reorder them. Right-click a tab to pin it, duplicate it, add it to a group, or move it to another workspace. By default, ce-browser restores your previous session with pinned tabs first. Change this under **Settings > Startup**.

- **Vertical tabs** move the tab strip to the left. Enable them under **Settings > Tabs**, drag the sidebar’s right edge to resize it, or collapse it to icons.
- **Tab groups** keep related tabs together. Click the group label to collapse it. Hover over a collapsed group to pick a tab, or right-click the label to change the name or color.
- **Workspaces** keep separate sets of tabs in the same window. Switching workspaces leaves the others open in the background.
- **Split view** shows two tabs side by side. Right-click a tab and choose **Split with current tab**. Drag the divider to resize the panes or double-click it to make them equal.
- **Peek** opens a link over the current page. Shift+click a link to preview it, then press Esc to dismiss it or open it in a tab or split view.
- **Sleeping tabs** suspend background pages after 30 minutes by default. Visible, pinned, and audible tabs stay awake. Change the delay or exempt sites under **Settings > Tabs**. Click a tab’s speaker icon to mute or unmute it.

## Keyboard shortcuts

These are the default bindings. In `ce://shortcuts`, choose **Record** and press a key combination. Press a second one within a second to create a two-step shortcut.

| Shortcut | Action |
| --- | --- |
| Ctrl+T / Ctrl+W | Open / close a tab |
| Ctrl+Shift+Z | Reopen a closed tab |
| Ctrl+Shift+A | Search open and recently closed tabs |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+1 through Ctrl+8 / Ctrl+9 | Select a numbered tab / the last tab |
| Ctrl+Alt+1 through Ctrl+Alt+9 | Switch workspaces |
| Ctrl+L, Alt+D, or F6 | Focus the address bar |
| Ctrl+R or F5 | Reload |
| Alt+Left / Alt+Right | Go back / forward |
| Ctrl+D | Bookmark the current page |
| Ctrl+Shift+B | Toggle the bookmarks bar |
| Ctrl+Shift+T | Toggle the tools toolbar |
| Ctrl+Shift+S | Toggle the status bar |
| Ctrl+J | Open downloads |
| Ctrl+F / Ctrl+Shift+F | Find in the current page / all tabs |
| Ctrl+= / Ctrl+- / Ctrl+0 | Zoom in / out / reset |
| F12 / Ctrl+Shift+I | Open developer tools / inspect |
| Ctrl+K | Open the command palette |
| Ctrl+/ | Show the shortcut cheat sheet |

## Customization and extensions

Open `ce://styles` to customize individual parts of the browser or copy styles from another profile. **Settings > Appearance** includes **Site accent**, which tints the active tab and address bar using the site’s theme color or favicon.

Right-click the **status bar** to choose widgets. You can show page zoom and browser UI zoom separately, monitor tab memory and network speed, or add quick notes and a timer.

### Installing extensions

On `ce://extensions`, paste a Chrome Web Store or Edge Add-ons link or extension ID. You can also install a `.zip` or `.crx` file, or choose **Load unpacked** for a folder containing `manifest.json`.

Choose where to show the button. **P** places it next to the address bar, **S** puts it on the tools toolbar, and **AB** puts it inside the address bar beside the bookmark star. You can select multiple locations or choose **Unpin** to hide it. Right-click a toolbar icon to change its placement.

You can also open extension popups as side panels and make those panels resizable.

### WebView2 compatibility

Popups, content scripts, autofill, badges, and page menu items generally work. The most recently enabled extension with a new-tab override controls new tabs. Some behaviors differ from Chrome and Edge.

- WebView2 doesn’t deliver extension keyboard commands or toolbar clicks for extensions without a popup.
- Extension bookmark APIs use WebView2’s bookmarks. Manage ce-browser’s own bookmarks at `ce://bookmarks`.
- An enabled extension using `declarativeNetRequest` or `webRequest` takes over request blocking. The `downloads` permission makes downloads use one connection so the extension can see them.

## Privacy and site controls

**Settings > Privacy** includes the following options.

| Setting | Behavior |
| --- | --- |
| Strip tracking parameters | Removes parameters such as `utm_*`, `fbclid`, and `gclid` from addresses and copied links. On by default. |
| Fingerprint shield | Adds noise to canvas, WebGL, and audio reads. The noise resets when you close the browser. |
| HTTPS-only | Tries HTTPS for HTTP pages, with exceptions for localhost and sites you allow. |
| Index page text | Lets history search match words on visited pages. On by default. |
| Remember text inputs | Saves form entries and suggests them across the browser and websites. Off by default. |

Under **Settings > Ad blocker**, you can block ads and trackers, review paused sites, and manage hidden elements. Use the shield in the address bar to pause blocking for a site and its subdomains.

The **Password** tool generates a password locally and copies it to the clipboard. Choose its length and character types in the popup.

### Separate browsing sessions

- **Containers** give a tab group its own cookies, logins, and cache. Changing a group’s container reloads its pages.
- **New ephemeral tab** opens an InPrivate tab that stays out of history and session restore. Ephemeral tabs share a private session until you close the last one.
- **Guest windows** run in a separate process with a temporary profile and no extensions. They leave your regular profile alone.

### Page controls

Click the sliders button on the toolbar to adjust the current site. You can restore copy and paste, hide sticky banners or individual elements, force dark mode, and save zoom for a domain or a specific URL. Changes to JavaScript, image, and font blocking take effect on the next load.

Use **Auto-refresh** to reload a tab on a schedule and **Notify when the page changes** to flag text changes. **Network log** shows recent requests and status codes for that tab. **Color and font** lets you inspect an element and copy its styling.

## Everyday tools

### Search and bookmarks

Type `gh react` to search GitHub or `!yt cats` to search YouTube. Other built-in keywords include `w` for Wikipedia and `r` for Reddit. Add keywords under **Settings > Search**, using `%s` for the query in the search URL.

The address bar also handles calculations and conversions such as `2*(3+4)`, `10 km to mi`, and `32 f to c`. Currency conversions such as `10 usd to eur` need an internet connection for exchange rates.

Click the star in the address bar to add or edit a bookmark. Use the size controls in the bookmark editor to change how much space it takes up. To move bookmarks between browsers, import or export an HTML file at `ce://bookmarks`.

### Reading, capture, and media

- **Reader mode** shows the article in the current tab. Choose **Show original** to return to the site. **Reading** estimates reading time and shows a word count and readability score.
- **Translate** replaces article text on the page. Set the language and provider under **Settings > Translate**. A custom provider URL uses `%s` for text and `%t` for the target language.
- **Page capture** saves a full page, the visible area, or a selected region as a PNG. Choose **Edit** to annotate or blur parts of the image. **Copy text from image** uses Windows OCR.
- **Record tab**, **Record area**, and **Record window** save a GIF of up to 15 seconds at about 8 fps, with a maximum long edge of 1,280 pixels.
- **Media** lists audio and video across open tabs. Play, pause, or seek from the toolbar. Use `[` and `]` to adjust playback speed.
- **Save HTML** saves a single file with accessible styles inlined. **Save Markdown** includes the article text, links, and image URLs.

### Downloads and files

Choose a folder, enable save prompts, or set a file name template under **Settings > Downloads**. The default keeps the site’s suggested name. For example, `{site}-{date}-{name}` adds the host and date while preserving the file extension. Use `{ext}` to place the extension yourself.

**Accelerate large downloads** is on by default. For files of at least 8 MiB, ce-browser can use four connections when the server supports range requests. Use the download shelf or `ce://downloads` to check progress, pause, resume, cancel, or reveal a file in Explorer.

Open `ce://files` to browse folders and preview JSON, CSV, Markdown, and logs up to 2 MB.

### Data extraction and shopping

Use **Extract data** to pick a list or table on a page. Open `ce://datasets` to preview the results, export them, or start a crawl.

At `ce://shopping`, add a product URL to track prices and stock, then organize products with notes and tags. Price tracking works without an AI provider.

For AI summaries, choose **Settings > AI providers**. Options include OpenAI, Claude, a custom OpenAI-compatible endpoint, and Local / Ollama. Review the destination before approving a key. Windows DPAPI protects saved keys for the current Windows user. Profile sync and exports exclude them.

### Windows integration

Use **Install site** in a tab’s menu to add a Start menu shortcut. **Make default** opens Windows settings so you can confirm the browser association. The tray icon offers recent tabs, quick search, and an option to quit.

Press **Ctrl+Alt+Space** to restore the browser and focus the address bar. Change the **Summon shortcut** under **Settings > System** and restart the browser to apply it.

**Battery saver** is on by default. On battery power, background tabs go to sleep sooner and the browser limits the frame rate of the visible page.

## Internal pages

Type a `ce://` address in the address bar. For tools that need a source page, start from that page’s controls so the tool opens with the right content.

| Address | Purpose |
| --- | --- |
| `ce://newtab` | Built-in new tab page |
| `ce://bookmarks`, `ce://boards` | Organize bookmark folders or browse saved pins |
| `ce://history` | Search visits, remove entries, or clear history |
| `ce://downloads`, `ce://files` | Manage downloads and browse local files |
| `ce://settings` | Browser preferences. Use `ce://settings?focus=settings-profiles` to jump to profiles. |
| `ce://styles`, `ce://extensions`, `ce://shortcuts` | Customize the interface, tools, and key bindings |
| `ce://permissions` | Review camera, microphone, location, and notification permissions |
| `ce://scripts` | Manage JavaScript, TypeScript, Python, and CSS for a page or domain |
| `ce://rewrites` | Block or redirect matching requests, or serve a local file up to 8 MiB for a GET request |
| `ce://storage?tab=<id>` | Inspect or edit cookies and local storage for a tab’s site |
| `ce://network?id=<id>` | Inspect a tab’s network log |
| `ce://reader`, `ce://capture-editor`, `ce://print-editor` | Read an article, annotate a capture, or prepare a PDF |
| `ce://datasets`, `ce://shopping` | Manage extracted data and tracked products |
| `ce://whats-new` | Read release notes for the installed version |

## Development

ce-browser uses Tauri 2, Rust, and Microsoft Edge WebView2 on Windows. The UI uses React 19, TypeScript, Tailwind CSS 4, and Vite 8. Tabs, downloads, and extensions depend on WebView2 APIs. There are no macOS or Linux builds.

### Run from source

Use a Windows development machine with Node.js, pnpm, Rust (MSVC), the Visual Studio C++ build tools, the Windows SDK, and the WebView2 Runtime. From the repository root, run the following commands.

```powershell
pnpm install
pnpm tauri dev
```

Tauri starts Vite and opens the native window. `pnpm dev` alone starts only the frontend server. The UI needs Tauri’s native commands and events.

| Command | Purpose |
| --- | --- |
| `pnpm ts:check` | Type-check the frontend |
| `cargo check --manifest-path src-tauri/Cargo.toml` | Check the Rust crate |
| `./scripts/test-rust.ps1` | Run the Windows Rust library tests |
| `pnpm --dir frontend test:coupons` | Run the coupon session tests |
| `pnpm build` | Type-check and build the frontend |
| `pnpm build:exe` | Build the Windows x64 NSIS installer. The release script requires the project’s updater signing key. |

The installer path is `src-tauri/target/release/bundle/nsis/ce-browser_<version>_x64-setup.exe`.

### Inspect the native app with Passage

Development builds start Passage at `http://127.0.0.1:1424/mcp`. Release builds leave it disabled. Passage accepts calls from local processes without a token, so use it only on a trusted development machine.

```powershell
./scripts/passage.ps1 health
./scripts/passage.ps1 webviews
./scripts/passage.ps1 logs '{"stream":"console","limit":50}'
./scripts/passage.ps1 eval '{"label":"ui","expression":"document.title"}'
./scripts/passage.ps1 screenshot
```

The `ui` webview hosts the browser interface. Pages use `tab-<id>` and popups use `popup-<window>-<n>`. After a Rust edit, wait for `health` to report a new `startedAt` before testing. Vite reloads frontend changes in place.

See the [Passage tool reference](mcp/MCP.md) for HTTP and stdio setup, arguments, and examples. The [native performance benchmarks](scripts/performance.md) cover startup, tab switching, page timing, and process measurements.

### Rust build storage

Run the read-only report from the repository root. It measures the main build folders under `src-tauri/target`. Logical sizes can count hard links more than once. The default cutoff is seven days. To preview a shorter retention period, run the second command.

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\scripts\rust-storage.ps1
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\scripts\rust-storage.ps1 -Days 3 -Prune -WhatIf
```

To permanently remove the eligible caches, review the preview, close ce-browser and wait for all Cargo and rustc processes to exit. Repeat the second command without `-WhatIf`. The script rescans at execution time and requires exclusive access to Cargo's debug lock files. If the checkout is synced, check how deletions propagate to other machines first.

Only recognized crate directories in `debug/incremental` qualify. The script keeps the two most recently modified directories per crate and any with changes inside the cutoff. Cargo regenerates missing caches on demand, so the next build of an affected variant may take longer. Dependencies, installers, release builds and browser profiles stay in place.
