# malac for VS Code

Work with [malac](https://github.com/lobirus/malac) agents without leaving the editor. malac sits where Claude Code and Copilot do:

- **The right-hand panel.** The chat is a **malac** tab next to *Chat* in the secondary side bar. On VS Code before 1.106, which has no room there for extensions, it is the first view of malac's activity-bar container instead (never both).
- **Editor tabs.** **malac: Open in New Tab** opens a chat in an editor tab. Each tab follows its own agent, is titled after it, and comes back after a reload.
- **The editor title bar.** The pig button next to the editor tabs opens malac; Alt+click opens it in a new tab (`malac.editorTitleButton` hides it).
- **The status bar**, on the right next to Claude Code's: the pig and "malac" when idle, the number of running agents and waiting approvals otherwise. Click it to open malac, or, while approvals wait (it turns amber), to answer them.

The activity bar keeps malac's container (the pig) with the daemon's sessions, jobs and conversations, and a usage view. Everything looks like the rest of VS Code in light, dark and high-contrast themes.

## Chat

- **Streaming transcript.** Answers stream in as Markdown; thinking folds away; every tool call is a card with its command, diff or output; subagents get a card that follows them live and opens their own transcript.
- **Approvals inline.** A tool call that needs permission shows **Allow**, **Always** (for the rest of the session) and **Deny** on its card. Requests from subagents, and requests to enable a plugin that runs code, appear above the composer; **Show details** lists what the plugin would run (hooks, MCP servers, scripts) or the full input. Once answered, anywhere, the card keeps a quiet line with the answer and where it was given: "Allowed · Pixel 9", "Allowed for the session · this computer", "Denied · talk mode". Reopened conversations show it too.
- **Composer.** Enter sends, Shift+Enter starts a new line, ↑ recalls earlier prompts, Esc stops a running agent. The model picker sets the model of the agent (or of the next new agent), with the models under their provider's name and new providers listed as soon as they are configured, the mode button switches the tab between *Ask*, *Edits* and *Autopilot* (Shift+Tab cycles), and **Stop** cancels the turn.
- **Stopped responses.** What was ready of a response you stop stays in the model's context. The line after it says so; **Remove** leaves it out and **Put back** returns it.
- **Rewind and fork.** `/rewind` (or **malac: Rewind Conversation**) lists your prompts and goes back to before the one you pick, with its text in the composer to change and send again. `/fork` continues from a point in a new tab. `/tree` shows every branch of the conversation, to continue from any point.
- **Default models.** A new agent gets its tab's model, else the one set for its workspace, else the session's, else the one you picked last. The model picker's **New agents in this workspace…** and **New agents in this session…** set them, as do `/model workspace provider/model` and `/model session provider/model` (`default` clears it, nothing shows it) and the context menu in the Sessions view.
- **Current file.** A chip shows the active editor's file, `README.md`, or with a selection `README.md:12-30`. A saved file goes with the next message as an attachment; selected lines (or a file with unsaved changes) go inline with their path and line numbers. Click the chip to leave the file out; it stays off until you turn it on again.
- **Slash commands.** Type `/` for a list: the chat's own `/model`, `/mode`, `/compact`, `/clear`, `/tree`, `/rewind`, `/fork` and `/cost`, then `/context` and the tab's custom commands (from `.malac/commands`, `.claude/commands`, plugins and skills, as the daemon reports them). Custom commands go to the agent as typed and the daemon expands them.
- **Files malac sends you.** Ask for a screenshot or a file ("send me a screenshot of the settings page") and malac's `send_to_user` tool puts it in the chat: images inline, other files as a card with **Open** (a copy opens in VS Code) and **Save as…**, with the agent's caption above them. The extension fetches them from the daemon, so they work with a daemon on another machine too.
- **Image viewer.** Click any image in the chat (screenshots in tool results, attached images, images malac sent) for a full-screen viewer: it fits the image, zooms around the pointer with the wheel or a trackpad pinch, pans by dragging, and double-click switches between fit and 100%. `+`, `-`, `0` (fit) and `1` (100%) work from the keyboard, the arrow keys pan, Esc closes. **Open in editor** opens a copy in VS Code's image preview; **Save as…** saves it.
- **Dictation.** When the daemon has a transcription model, the composer has a microphone button (and **malac: Dictate**, ⌥⇧⌘D / Ctrl+Alt+Shift+D). Speak, then click it again or press Enter; the text goes in at the cursor for you to edit and send. Esc drops the recording. VS Code webviews may not use the microphone, so the extension records through `malac voice dictate` on this computer.
- **Speech.** With speech on, malac reads approvals, questions and notable results aloud on this computer (through `malac voice play`), one sentence after another, and shows the sentence in the status bar. Of the devices with "speak on this device" on (`malac.speakOnThisDevice`), it plays on the one you used last.
- **Talk mode.** With a Realtime model, the headset button in the chat header (or **malac: Talk**) opens a terminal running `malac voice talk` for the chat's tab and agent: you talk, the voice model hands the work to malac and tells you what it did.
- **Files and images.** Type `@` to pick workspace files. Drop files from the Explorer (VS Code wants Shift held while dragging into a panel) or from Finder; they are attached by path. Drop or paste screenshots and images (PNG, JPEG, GIF, WebP); they go with the message as images. Other files without a path are saved by the extension and attached from there.
- **Agents and tabs.** The header switches between the tab's agents (subagents are indented) and other tabs, listed by session and workspace; **+** starts a new agent. When the daemon reports that a tab is one part of a larger repository, a hint offers to open a tab at the repository root.

## Views

- **Sessions**: sessions → workspaces → tabs → agents and their subagents. A workspace is a folder with the session's tabs open on it. Agents and tabs have status icons (running, awaiting approval, done, failed, saved). Click to open in the chat; context actions stop, close, start a new agent or close a tab. Other sessions load when expanded. The view's badge counts waiting approvals.
- **Jobs**: background processes agents started, with the elapsed time or exit status. Click for the log (refreshed while it runs); kill from the context menu.
- **Conversations**: saved conversations by day, for this folder or all folders. Click to load one into a tab and continue it.
- **Usage**: tokens and cost today, over the last seven days and per model, from the saved conversations (`GET /api/usage`).

The status bar shows how many agents are running and approvals waiting, and warns when the daemon runs another malac version than the one installed. Click it to open malac.

## Approvals outside the chat

When no visible chat shows a request's tab, a notification says which agent wants what ("main in api wants to use bash: cargo publish"). It closes by itself the moment the request is answered anywhere: in a chat, on another device, in talk mode. VS Code lets extensions close only progress notifications, which take no buttons, so the answer comes from the chat or from **malac: Answer Approvals** (⌥⇧⌘A / Ctrl+Alt+Shift+A, or the status bar item while it shows waiting approvals): pick the request when several wait, then **Allow**, **Always**, **Deny**, **Show details** (the whole command, input or plugin contents, with the same three answers) or **Open in chat**. The picker closes if the request is answered elsewhere meanwhile. `malac.approvalNotifications` turns the notifications off.

## Commands

| Command | |
| --- | --- |
| **malac: Open** | Brings back the chat used last: an editor tab while it is open, else the side-bar chat. The title-bar button and the status bar item run it. |
| **malac: Open in Side Bar** | The chat in the right-hand panel (the activity bar before VS Code 1.106). |
| **malac: Open in New Tab** (⌘⌥⇧M / Ctrl+Alt+Shift+M) | A new chat in an editor tab, with a new agent in the side chat's tab. Alt+click on the title-bar button does the same. |
| **malac: Focus Chat** (⌘⌥M / Ctrl+Alt+M) | Opens the side-bar chat and focuses the composer. |
| **malac: Ask About Selection** | Opens the side-bar chat with the selection as context. Also in the editor context menu. |
| **malac: Add File to Context** (⌘⌥⇧K / Ctrl+Alt+Shift+K) | Attaches the active file, or the files selected in the Explorer, to the chat in use (an editor tab you are working in, else the side-bar chat). |
| **malac: New Agent** | The next message starts a new agent in the chat's tab. |
| **malac: Conversation Tree**, **Rewind Conversation**, **Fork Conversation** | As `/tree`, `/rewind` and `/fork` in the chat in use. |
| **malac: Set Model of New Agents in Workspace**, **… in Session** | The default model where the chat is; **Automatic** clears it. |
| **malac: New Tab for This Folder** | Opens a tab for the folder, the repository root, or another folder. |
| **malac: Stop Agent** | Stops the chat's agent, or picks a running one. |
| **malac: Open Full UI** | The whole web UI in an editor panel. |
| **malac: Answer Approvals** (⌥⇧⌘A / Ctrl+Alt+Shift+A) | The waiting approval requests, then Allow, Always, Deny, Show details or Open in chat. The status bar item runs it while approvals wait. |
| **malac: Restart Daemon** | `malac daemon restart`, e.g. after updating malac. Asks first when agents or jobs run. |
| **malac: Dictate** (⌥⇧⌘D / Ctrl+Alt+Shift+D) | Starts dictating into the chat in use; again stops and inserts the text. |
| **malac: Talk** | Talk mode in a terminal, through the chat's agent. |
| **malac: Voice Settings** | Turns dictation, speech and talk mode on or off and picks their models, voices and the dictation language (the daemon's `[voice]` settings), plus this computer's speech switch. Also in the chat's **…** menu. |
| **malac: Reconnect to Daemon**, **Show Log**, **Run in Terminal** | |

## The daemon and the folder

On startup the extension connects to the daemon named in `~/.malac/daemon.json` (or `$MALAC_HOME`) if one runs. When none does, it starts one the first time you open malac or run one of its commands, as before: `malac web --port 0 --json-ready --cwd <folder>`. It reconnects when the connection drops, finds a daemon that restarted on another port through its new `daemon.json`, and starts it again if it crashed. A daemon stopped on purpose is left stopped until you click **Start daemon** in the chat.

With a saved connection (or any daemon that is not on a loopback address) the extension sends files instead of paths: dropped files, `@` picks and the current file go as uploads (`attachments: [{path: <name>, data}]`, up to 20 MB each), which the daemon saves on its own machine. Folders cannot be sent that way. Selections still go inline. The folder offer and **Restart Daemon** apply only to this machine's daemon.

When the workspace folder has no tab, the chat offers to open one. If the folder sits inside a larger git repository, it suggests the repository root instead, so agents can work on the full stack; the choice is remembered per VS Code workspace (`malac.folderTab` changes the default).

## Settings

| Setting | Default | |
| --- | --- | --- |
| `malac.path` | `malac` | The malac binary. With the default it is looked up on `PATH`, then in `~/.local/bin`, `~/.cargo/bin` and Homebrew. |
| `malac.extraArgs` | `[]` | Extra arguments for `malac web`, for example `["-y"]`. |
| `malac.connection` | `local` | Which daemon: `local` is this machine, or the name of a saved connection in `connections.json` (made with `malac remote add`, as `malac --connect <name>` uses). That daemon must already run. |
| `malac.home` | | The malac home; empty means `$MALAC_HOME`, else `~/.malac`. |
| `malac.startDaemonOnStartup` | `false` | Start the daemon when VS Code starts instead of on first use. |
| `malac.folderTab` | `ask` | `ask`, `folder`, `repositoryRoot` or `never`: what to do when the folder has no tab. |
| `malac.approvalNotifications` | `true` | A notification for each approval request no visible chat shows; it closes once the request is answered. |
| `malac.chat.includeCurrentFile` | `true` | Whether the current-file chip starts out on. |
| `malac.editorTitleButton` | `true` | The malac button in the editor title bar. |
| `malac.speakOnThisDevice` | `true` | Play malac's speech on this computer when speech is on. Not synced between machines. |

Voice needs a malac with the `voice` commands on the computer the extension runs on, and the daemon to have a model for the feature (see [docs/voice.md](../../docs/voice.md)). The buttons appear only when the daemon reports a feature ready; when this window cannot use them (malac is missing or too old, or the window is remote, with the extension away from your microphone) they say why. With a saved connection the commands get `-C <name>`.

## How it works

The extension host holds the only daemon connection (one WebSocket plus the REST API; see [docs/protocol.md](../../docs/protocol.md)) and keeps a model of the daemon's state that the chat, the trees, the status bar and the notifications share. The chat webview is plain TypeScript with no framework; it talks only to the extension host through `postMessage`, so it needs no network access and its Content Security Policy allows nothing but its own scripts and styles. That also works in remote windows (SSH, containers), where the daemon runs next to the extension host. Files malac sends come the same way: the extension host fetches `/api/shared/{id}` with its token and hands the webview the data.

Webview frames get no microphone (VS Code's permissions policy for them leaves it out), so voice runs through the malac CLI on the extension host's machine: `malac voice dictate --json` until Enter (a newline on its stdin) or Esc (killed), `malac voice play <file>` for each `say` broadcast addressed to this connection's listener id (`voice_listen` is sent again after every reconnect), and `malac voice talk` in a terminal. The extension runs them only after `malac --help` lists `voice`, since an older malac would take the words as a prompt.

```
src/
  extension.ts           activation, commands, wiring
  connection/            daemon.json discovery, malac web launcher, WebSocket client, reconnects
  model/                 state store, tree nodes, context chip, folder plan, usage, status (no vscode imports)
  chat/                  chat controller (no vscode imports), webview page, message types; the side-bar view,
                         editor tabs (panel.ts) and the surfaces that route commands to them
  voice/                 the voice CLI (dictation, playback, support check), dictation per window, speech queue (no vscode imports)
  ui/                    tree providers, usage view, status bar, notifications, job logs, full UI panel, voice commands and settings
  webview/*.mts          the chat page: transcript, shared files, image viewer, composer, menus, markdown, drop and paste handling
test/                    node --test unit tests
harness/serve.ts         the chat page in a browser against a real daemon
harness/activate.ts      activation smoke test with a stand-in vscode module (npm run smoke)
scripts/pig-font.py      builds media/malac-icons.woff, the pig glyph for the status bar
```

## Development

```sh
npm install
npm test                 # tsc, then node --test on the compiled tests
code --extensionDevelopmentPath="$PWD" /path/to/project
```

Or open this folder in VS Code and press F5. `npm run package` builds the `.vsix`.

The browser harness runs the real chat controller, store and daemon client in Node, serves the chat page with a stubbed `acquireVsCodeApi`, and renders the tree models and the Usage view as HTML. Point it at a scratch malac home so it never touches your own daemon:

```sh
MALAC_HOME=/tmp/malac-home MALAC_BIN=malac HARNESS_CWD=/path/to/project npm run harness
# http://127.0.0.1:7811/?theme=dark (or light), /trees, /usage
# POST /harness/editor {"path": "...", "selection": {...}} sets the fake active editor
```

`HARNESS_FALLBACK_WS=1` uses the extension's built-in WebSocket client (what older VS Code versions get) instead of Node's. `HARNESS_VOICE_BIN` points the microphone button at a malac with the voice commands (or a stand-in that prints `{"text": …}`).

`npm run smoke` activates the compiled extension with a stand-in `vscode` module against the daemon in `MALAC_HOME` and checks that every command and view is registered, where the chat goes for `VSCODE_VERSION` (default 1.139.1; try 1.99.3 for the activity-bar fallback), the status bar, editor tabs and their restore. `SMOKE_PROMPT=1` adds one real prompt from an editor tab. `SMOKE_VOICE=1` (with `MALAC_BIN` a malac that has the voice commands) checks dictation, talk mode and Voice Settings; `SMOKE_SAY_PROMPT` adds a prompt whose approval must be spoken. `SMOKE_APPROVALS`, a prompt that makes the agent ask for approval, runs it in a tab the chat does not show and checks the approval notification: it opens, closes when the request is answered elsewhere, and **Answer Approvals** answers the next one.
