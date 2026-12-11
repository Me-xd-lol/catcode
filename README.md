# CatCode CLI

```
 /\__/\ 
( o.o )   <- always watching
  > ^ <
```

A small, fast, full-screen terminal coding agent in Rust. Chat with
OpenAI, Anthropic, OpenRouter, Google, Meta, Mistral, DeepSeek, xAI,
Alibaba — or any custom OpenAI-compatible endpoint — with agents,
skills, MCP tools, themes, chat tabs, persistent memory, and a
`/build` mode that actually writes your app to disk and verifies it.

## Install

**One-command install (recommended):**

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/Me-xd-lol/catcode/main/setup.ps1 | iex
```

```bash
# Linux / macOS
curl -fsSL https://raw.githubusercontent.com/Me-xd-lol/catcode/main/install.sh | sh
```

This downloads the release binary, puts `catcode` on your PATH, and
plants the factory-reset secret (see Quick start step 5). Open a new
terminal afterwards, `cd` to any project folder, and just type:

```bash
catcode
```

**From a release binary:** grab the asset for your OS
(`catcode-windows-x86_64.exe`, `catcode-linux-x86_64`, or
`catcode-macos-arm64`) from the GitHub Releases page.

**From source** (needs a stable Rust toolchain):

```bash
git clone https://github.com/Me-xd-lol/catcode.git
cd catcode
cargo build --release
./target/release/catcode   # Windows: .\target\release\catcode.exe
```

> Windows GNU-toolchain note: `Cargo.lock` pins `parking_lot 0.12.4`,
> `parking_lot_core 0.9.11`, `native-tls 0.2.11`, and `schannel 0.1.21`
> because newer releases need MinGW `dlltool`. Don't run a plain
> `cargo update` on that toolchain.

**Linux binary:** `chmod +x catcode-linux-x86_64`, move it to
`~/.local/bin/catcode`, and run `catcode`. An optional desktop
launcher uses an icon from the `icons/` folder — see the Install
section of the website (the `website` branch) for the `.desktop` snippet.

### Upgrading

From v1.0.4 on, just run `/update` inside CatCode: it checks GitHub,
downloads the new binary, and installs it in place. On Windows the old
binary is set aside as `catcode.old` during the swap and deleted
automatically the next time CatCode starts.

On older versions without `/update`, upgrade manually: download the
new asset and replace the old file. CatCode is a single static binary
with no installer and no system registration, so replacing the file
(in the setup.ps1 install folder, in `~/.local/bin`, or anywhere else)
is the whole upgrade. Your config in `~/.catcode/config.toml` is not
touched by the swap.

### Uninstalling

Delete the binary file (and, for setup.ps1 installs, the install
folder containing it). Optionally also remove `~/.catcode` to wipe
keys and settings, and the desktop launcher file on Linux if you
created one. The factory-reset environment variable planted by the
installer is harmless if left behind; remove it from your environment
if you want it gone.

## Quick start (new users)

### 1. Run it

From a release binary, just launch it (`catcode-windows-x86_64.exe`,
`catcode-linux-x86_64`, or `catcode-macos-arm64`). From source:

```bash
cargo run --release
```

### 2. First launch: connect a provider

The API setup window opens automatically. It works entirely from
the keyboard:

1. **Provider** — `Tab` / `Shift+Tab` cycles OpenAI, Anthropic,
   OpenRouter, Google, Meta, Mistral, DeepSeek, xAI, Alibaba, and
   your custom providers. The description under the tabs shows the
   endpoint for the selected one.
2. **API key** (`↑`/`↓` moves between fields) — paste or type your
   key. It is shown masked (`••••`) and saved to
   `~/.catcode/config.toml`. Treat that file like a secret.
3. **Base URL** — prefilled with the provider's endpoint; leave it
   unless you use a proxy. Custom providers need their own URL here.
4. **Model** — prefilled with a sensible default for built-in
   providers; for custom providers (and Meta) type the exact model
   name your endpoint expects.
5. **Enter** saves and closes setup. **Esc** skips for now — you can
   reopen setup any time with `/keys` (or change model any time
   with `Ctrl+K`).

No key handy for the provider you picked? Press `Esc`, then add a
custom one later with `/customadd <name> <base_url>`.

### 3. Your first prompts

In the message box at the bottom, type and press Enter:

```text
Explain this codebase in five bullets.
```

```text
remember that I prefer short answers with code examples
```

That last one is stored in your config's memory and sent to the AI
on future requests (`/memory` lists or manages it).

To build something, describe it after `/build` — ideally in an
empty folder first (`/cd` into it, or launch CatCode there):

```text
/build a CLI todo app in Rust that saves tasks to a json file
```

CatCode improves your prompt with the AI, has it emit each file,
writes the files for real, lists everything it created, and runs
`cargo build` to verify. `/rewind` undoes the last build.

### 4. The keys you'll actually use

| Key | What it does |
|---|---|
| `Enter` | Send prompt (**Esc** cancels a running answer) |
| `Ctrl+Q` | Quit (Ctrl+C never exits, so copying still works) |
| `Ctrl+K` | Model picker |
| `Ctrl+T` / `Tab` / `Shift+←/→` | New / cycle chat tabs (click a tab, or its ✕, too) |
| `↑` / `↓` | Prompt history; lists when `/` suggestions are open |
| `←` / `→`, `Home` / `End` | Move the text cursor (`Ctrl+←/→` by word) |
| `PgUp`/`PgDn`, mouse wheel | Scroll the chat |

Type `/` in the message box to see every command, with Tab/arrow
completion for names *and* arguments.

### 5. (Optional) Factory-reset secret

`/erase` wipes your config and returns you to first-time setup. It
is guarded by a secret code that is **not** stored in the config.
The one-command installer above already plants it. If you installed
the binary manually, plant it yourself — on Windows:

```powershell
powershell -ExecutionPolicy Bypass -File .\setup.ps1
```

It plants a random 4-digit code in a randomly-named (24-char) user
environment variable — never in the config. The script prints only
the variable *name*; look your code up yourself when needed. On
macOS/Linux, do the equivalent yourself: export any environment
variable whose name is 24 alphanumeric characters and whose value is
exactly 4 digits (e.g. in your shell profile). Open a new terminal
afterwards so CatCode can see it.

## Everyday use

Type a prompt and press Enter. `Ctrl+Q` quits (Ctrl+C never does),
`Esc` cancels a running answer, `Ctrl+K` opens the model picker.
The cat in the strip above the chat reads what you type and watches
the AI work; the effort glyph in the top-right corner shows the
current reasoning effort. Scroll with PgUp/PgDn, Shift+↑/↓, Home/End,
or the mouse wheel; click tabs, suggestions, and modal rows.

### Slash commands

Type `/` for the completion list (↑/↓ + Tab/Enter), and after a
space most commands complete their arguments too (`/theme ⏎`,
`/cd <folder>` with real folder listing, `/effort`, `/model`…).

| Command | What it does |
|---|---|
| `/model [name]` | Model picker (Ctrl+K) or set directly |
| `/effort [low\|medium\|high\|xhigh\|max]` | Reasoning effort picker |
| `/theme [name]` | 6 built-in themes: midnight, dracula, solar, amber, forest, mono |
| `/cd [path]` | Working directory (folder completion, `~`, `..`) |
| `/keys` | API key / provider setup |
| `/settings` | Settings hub (model, effort, keys, memory, theme, erase) |
| `/customadd <name> [base_url]` | Add a custom provider |
| `/agents` | Manage agent profiles |
| `/skills` | Toggle knowledge skills |
| `/mcp [add\|remove\|list\|tools]` | MCP servers |
| `/build <idea>` | Improve the prompt, then build the app for real |
| `/btw <question>` | Side question while the AI is working |
| `/new`, `/fork` | New chat tab / branch this chat |
| `/memory [add\|forget\|clear\|on\|off]` | Persistent memory (`remember that …` also works inline) |
| `/rewind` | Undo the last `/build` (snapshot restore) |
| `/focus` | Hide the mascot; distraction-free |
| `/erase` | Factory reset (env-secret code + confirmation) |
| `/clear`, `/help`, `/quit` | Basics |

Chat tabs: **Ctrl+T** new, **Tab/Shift+Tab** or **Shift+←/→** cycle,
**Alt+1…9** jump, **✕** click or **Ctrl+Esc** close. Tabs name
themselves with a small AI title request from your first prompt.

## Providers

Built in: OpenAI, Anthropic, OpenRouter, Google (Gemini,
OpenAI-compatible endpoint), Meta (Llama API), Mistral, DeepSeek,
xAI, Alibaba (Qwen via DashScope compatible-mode) — all except
Anthropic speak the OpenAI-compatible Bearer protocol. Anything
else OpenAI-compatible works as a custom provider:
`/customadd myserver https://example.com/v1` creates one (unlimited
customs, each with its own key/URL/model, shown as closable tabs in
`/keys` setup and the model picker).

MCP tools are exposed to OpenAI-compatible models as
`{server}__{tool}` function calls:

```text
/mcp add files npx -y @modelcontextprotocol/server-filesystem /path/to/dir
/mcp tools
```

## Agents and skills

Drop Markdown files in `./AGENTS/` (or `~/.catcode/agents/`) and
`./SKILLS/` (or `~/.catcode/skills/`); project-local wins on name
collisions. Agents are instruction profiles with optional overrides:

```md
# Coder
model: deepseek-chat
effort: high

You are a pragmatic senior engineer…
```

Manage them with `/agents` (activate, `n` create, `d` delete,
`r` reload). Skills are plain instruction bundles toggled with
`/skills`; active skills and the active agent are injected as
system messages on every request.

## Memory

Say “remember that …”, “my name is …”, “I prefer …” — or use
`/memory add …` — and the fact is stored in `~/.catcode/config.toml`
and injected into future requests. `/memory` lists entries,
`/memory forget <n>` removes one, `/memory off` stops sending them.

## `/build` and `/rewind`

`/build <idea>` first asks the AI to rewrite your idea into a
detailed build prompt, then sends it in build mode: the model must
emit each file as a `### path` heading plus a fenced block, the app
writes them to disk (rejecting absolute/`..` paths), lists every
created file, and runs a real `cargo build` verification whose
output appears in chat. Before writing, overwritten files are backed
up to `~/.catcode/snapshots/<timestamp>/`; `/rewind` deletes what
the build created and restores what it overwrote.

## Development

```bash
cargo build        # debug build
cargo run          # run from source
cargo build --release
```

Config: `~/.catcode/config.toml` (`%USERPROFILE%\.catcode\config.toml`
on Windows). Legacy `~/.thundercode/` and `~/.krypton/` configs
migrate automatically on first load.

## License

MIT — see [LICENSE](LICENSE).

