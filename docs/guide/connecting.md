# Connecting AI apps

[Getting started](getting-started.md) connects Claude Desktop and LM Studio in one command. This page covers the other cases, and how to change what each AI sees.

## Apps Ipse sets up itself

`ipse client add <name> --install <app>` writes Ipse into the app's MCP configuration, with the access code, which is then shown nowhere:

| `<app>` | App | File | Where Ipse goes |
| --- | --- | --- | --- |
| `claude-desktop` | Claude Desktop | macOS: `~/Library/Application Support/Claude/claude_desktop_config.json`; Windows: `%APPDATA%\Claude\claude_desktop_config.json`; Linux: `~/.config/Claude/claude_desktop_config.json` | `mcpServers` |
| `claude-code` | Claude Code | `~/.claude.json` (every project) | `mcpServers` |
| `lm-studio` | LM Studio 0.3.17 or later | `~/.lmstudio/mcp.json` (Windows: `%USERPROFILE%\.lmstudio\mcp.json`) | `mcpServers` |
| `cursor` | Cursor | `~/.cursor/mcp.json` (every project) | `mcpServers` |
| `vs-code` | VS Code, with Copilot in agent mode | macOS: `~/Library/Application Support/Code/User/mcp.json`; Windows: `%APPDATA%\Code\User\mcp.json`; Linux: `~/.config/Code/User/mcp.json` | `servers` |
| `windsurf` | Windsurf | `~/.codeium/windsurf/mcp_config.json` | `mcpServers` |
| `zed` | Zed | macOS and Linux: `~/.config/zed/settings.json`; Windows: `%APPDATA%\Zed\settings.json` | `context_servers` |
| `goose` | Goose | macOS and Linux: `~/.config/goose/config.yaml`; Windows: `%APPDATA%\Block\goose\config\config.yaml` | `extensions` |

Only Ipse's entry, `ipse`, is added or replaced: the app's other servers and settings stay. The file as it was is kept next to it, with `.before-ipse` added to its name. Comments at the top of a JSON file, as Zed writes them, are kept; a file Ipse cannot read otherwise (a comment inside the settings, say, or Goose's `extensions` written on one line) is left alone, and the AI is not connected: add Ipse by hand instead. In `ipse ui`, **Connect an AI** offers the same for the apps found on this computer.

What each app needs after that:

- **Claude Desktop**: quit it completely and open it again.
- **Claude Code**: start a new session; `/mcp` lists Ipse.
- **LM Studio**: Ipse appears in the Program tab; pick a model that supports tools.
- **Cursor**: Settings, then MCP: turn Ipse on if it is off.
- **VS Code**: open Chat in Agent mode; VS Code asks once to start Ipse.
- **Windsurf**: refresh Cascade's MCP servers.
- **Zed**: nothing, it reloads its settings; Ipse is among the Agent panel's context servers.
- **Goose**: start a new session; Ipse is among its extensions.

Claude Code, Cursor, VS Code, Windsurf, Zed and Goose can also read files and run commands. Ipse's rights bind what they ask through Ipse, not the files they open themselves: keep your memory's folder outside their working folder, or run them in a sandbox ([AIs that can read your files](threat-model.md#ais-that-can-read-your-files)).

## An app set up by hand

```sh
ipse client add "My app" --vault ~/Ipse
```

shows the code once. In `ipse ui`, **Connect an AI** → **Another app** shows the same code once, with the command to run and the block to paste, the code and the full paths filled in, each with a button to copy it; for an app of the table above that is not on this computer, it shows that app's own block.

The app starts `ipse mcp --vault <folder>`, with the code in the `IPSE_TOKEN` variable. Most apps (Jan, Msty, and others) take a JSON entry like this one in their `mcpServers`, with **full paths** (`~` does not work there; on Windows, `"C:\\Users\\you\\Ipse"`):

```json
{
  "mcpServers": {
    "ipse": {
      "command": "/Users/you/.ipse/bin/ipse",
      "args": ["mcp", "--vault", "/Users/you/Ipse"],
      "env": { "IPSE_TOKEN": "ipse_paste_your_code_here" }
    }
  }
}
```

## An AI app that connects over HTTP

Some AI apps connect to MCP servers by address rather than by starting a program. Start Ipse for them, and leave the terminal open:

```sh
ipse mcp --http --vault ~/Ipse
```

It serves `http://127.0.0.1:7420/mcp`, on this computer only (`--http 8123` for another port). In the AI app, add an MCP server of type "Streamable HTTP" (or just "HTTP") with that address and a header `Authorization` whose value is `Bearer ` followed by your code. For example, with Claude Code:

```sh
claude mcp add --transport http ipse http://127.0.0.1:7420/mcp --header "Authorization: Bearer ipse_paste_your_code_here"
```

A request without the code, or with a wrong one, is refused before anything is read.

To reach your memory from other machines, run it on a home server instead: [Ipse on a home server](self-hosting.md) serves MCP at `/mcp` beside the interface, with the same codes. From claude.ai, on the web and the phone, add it as a custom connector, approved on Ipse's own page: [Reach your memory from claude.ai](self-hosting.md#6-reach-your-memory-from-claudeai).

## A skill for agents

Agents that load skills (OpenClaw, Claude Code, Codex, Gemini CLI and others) can take Ipse's own: [`skills/ipse/SKILL.md`](../../skills/ipse/SKILL.md). It makes the agent the keeper of your memory: it looks there before answering about your life, proposes changes instead of claiming they are written, leaves alone what it may not see, and keeps what it reads out of group chats, web searches and other tools unless you ask. It also tells the agent never to open your memory's folder directly. That is a request the agent follows, not a rule Ipse can enforce: keep the folder out of its reach too ([AIs that can read your files](threat-model.md#ais-that-can-read-your-files)).

Connect the agent to Ipse first, as above: the skill only tells it how to use Ipse's tools. Then copy the `skills/ipse` folder into the agent's skills folder, as its documentation says (for Claude Code, `~/.claude/skills/ipse`). The skill comes from this repository only: a copy found elsewhere may have been changed.

## Ready-made prompts

Not sure what to ask? Ipse offers a few ready-made prompts, in your memory's language. In Claude Desktop, they are in the **+** menu of a conversation, under Ipse; other apps list them where they show an MCP server's prompts.

- **Prepare my day** (**Prépare ma journée**): today's reminders and agenda, who you will see and what not to forget.
- **Prepare my week** (**Prépare ma semaine**): the next seven days, day by day.
- **Summarize my month** (**Résume mon mois**): this month so far, who you saw most, what you listened to and watched.
- **What do you know about…** (**Que sais-tu de…**): everything your memory says about a person, a place or a thing; the app asks you for its name.

A prompt only asks: the AI then reads your memory with its tools, within the rights you gave it.

## Changing what an AI sees

The simplest way: `ipse ui --vault ~/Ipse`, then **Connected AIs**. Each AI has a switch per category, to read and to propose; a sensitive category asks before opening. You can also connect an AI there (its code is shown once, with what to paste in Claude Desktop or LM Studio), disconnect one, and add your own categories. From the command line:

- `ipse client list --vault ~/Ipse` shows the connected AIs and what each may read.
- `ipse client add "Ollama" --local` connects an AI that runs entirely on your computer, such as a local model: it is shown as such. It still reads only the non-sensitive categories until you open others to it.
- Every call an AI makes is written to `.ipse/access/<month>.jsonl`: which categories it read and how many results, never what it asked or what it got. Ipse keeps 12 months.
- Your own categories go in `.ipse/vault.toml`, for example `[categories.studies]` with `sensitive = false`. AIs connected afterwards read it; for those already connected, add it to their `read` list.
- `ipse client set claude --read identity,people,agenda --vault ~/Ipse` changes what an AI may read, from its next request.
- `ipse client set claude --propose people --vault ~/Ipse` lets it **propose** changes in your contacts: facts it read in their notes, things you told it. Nothing is written until you accept them: open `ipse ui` and go to **To review**, or use `ipse proposals list`, then `accept` or `refuse`. No AI can propose by default.
- `ipse client set claude --propose people,summaries --vault ~/Ipse` also lets it write the **summaries** of your days, weeks, months and years: ask it to "summarize my last days", then accept them in `ipse ui`, where **Summaries** shows them by day, week, month and year. They are searchable, and you can rewrite them: Ipse never writes over your words without asking.
- `ipse client remove claude --vault ~/Ipse` disconnects one: its code stops working at its next request.
- An AI that may not read a category gets the same answers as if that data did not exist.
