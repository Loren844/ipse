<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.png">
    <img alt="Ipse: the memory of your whole life, as files you own. Your AI reads what you allow. Nothing is written until you say yes." src="docs/images/banner-light.png" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/Loren844/ipse/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Loren844/ipse?color=9b2c3a"></a>
  <a href="https://github.com/Loren844/ipse/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Loren844/ipse/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="License: Apache 2.0" src="https://img.shields.io/badge/license-Apache%202.0-9b2c3a"></a>
  <img alt="Windows, macOS, Linux" src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-desktop%20app-9b2c3a">
  <a href="https://modelcontextprotocol.io"><img alt="Speaks MCP" src="https://img.shields.io/badge/speaks-MCP-9b2c3a"></a>
  <a href="https://glama.ai/mcp/servers/Loren844/ipse"><img alt="Ipse MCP server on Glama" src="https://glama.ai/mcp/servers/Loren844/ipse/badges/score.svg"></a>
</p>

<p align="center">
  <a href="https://github.com/Loren844/ipse/releases/latest"><img alt="Download for macOS" src="docs/images/download-macos.png" height="44"></a>
  &nbsp;
  <a href="https://github.com/Loren844/ipse/releases/latest"><img alt="Download for Windows" src="docs/images/download-windows.png" height="44"></a>
  &nbsp;
  <a href="https://github.com/Loren844/ipse/releases/latest"><img alt="Download for Linux" src="docs/images/download-linux.png" height="44"></a>
</p>

<p align="center">
  <a href="docs/guide/install.md">Install</a> ·
  <a href="docs/guide/getting-started.md">Getting started</a> ·
  <a href="docs/guide/connecting.md">Connect your AI</a> ·
  <a href="docs/guide/obsidian.md">Obsidian</a> ·
  <a href="docs/guide/self-hosting.md">Home server</a> ·
  <a href="docs/guide/threat-model.md">Privacy</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="https://github.com/Loren844/ipse/issues/new">Report a bug</a>
</p>

<br>

Your AI forgets who your friends are, what you did last summer and what is on next week, so you tell it again and again. **Ipse** keeps that memory for it: your people, places, events and days, built from your contacts, calendars, location history and your own servers (Home Assistant, Jellyfin, Immich), in a folder of Markdown files on your computer. Any AI app that speaks MCP (Claude Desktop, Claude Code, LM Studio, Cursor, VS Code, and claude.ai through a home server) reads it with the rights you give it. When it wants to change something, it sends a proposal, and you review it like a pull request.

<p align="center">
  <a href="https://getipse.com/#trailer"><img alt="Ipse in 16 seconds: an AI that forgets you, then one that answers from your memory" src="docs/images/trailer.gif" width="480"></a>
  <br>
  <sub>Ipse in 16 seconds. <a href="https://getipse.com/#trailer"><strong>Watch the full trailer</strong></a> (1 min, with sound).</sub>
</p>

## ✨ What it does

<table>
  <tr>
    <td width="50%" valign="top">
      <img alt="Home" src="docs/images/home.png">
      <strong>Your days at a glance</strong><br>
      <sub>What is coming up, with whom and where, and what waits for your decision.</sub>
    </td>
    <td width="50%" valign="top">
      <img alt="An AI's proposal in Ipse's review inbox: accepted, then undone" src="docs/images/review.gif">
      <strong>Your AI proposes, you decide</strong><br>
      <sub>Facts from your notes, duplicates, nicknames, summaries of your days: each shows what would change. Accept, refuse with a comment, or undo later.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img alt="The agenda's month" src="docs/images/month.png">
      <strong>Your agenda, kept in sync</strong><br>
      <sub>Calendar files and links, iCloud, Fastmail or any CalDAV and CardDAV account, synced in the background. By list, week, month and kind.</sub>
    </td>
    <td width="50%" valign="top">
      <img alt="The agenda by years" src="docs/images/timeline.png">
      <strong>Your life by years and months</strong><br>
      <sub>What marked each period and the people you saw most; a map of the places you go, from your location history.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img alt="Everything around a person" src="docs/images/around.png">
      <strong>Everything around someone</strong><br>
      <sub>One screen per person or place: when you met, the events and visits, photos, what your AI remembers, reminders, notes, and who is often there too.</sub>
    </td>
    <td width="50%" valign="top">
      <img alt="Connected AIs and their rights" src="docs/images/ais.png">
      <strong>Rights per AI and per category</strong><br>
      <sub>Enforced by Ipse, not by a line in a prompt. Health, location, home and private notes stay closed until you open them.</sub>
    </td>
  </tr>
</table>

## 🚀 Start

[Download the app](https://github.com/Loren844/ipse/releases/latest) and open it: its first screen creates your memory, or an invented one to try. [Install Ipse](docs/guide/install.md) shows each step.

Or with the `ipse` command, on macOS or Linux:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Loren844/ipse/releases/latest/download/ipse-installer.sh | sh
ipse init ~/Ipse-demo --demo
ipse client add Claude --install claude-desktop --vault ~/Ipse-demo
```

Restart Claude Desktop and ask it *"Who did I see most this year?"*. [Getting started](docs/guide/getting-started.md) goes on to your own contacts and calendar, and covers Windows.

On a NAS or a Raspberry Pi, the Docker image `ghcr.io/loren844/ipse` runs the interface, MCP and the sync in one process: see [Ipse on a home server](docs/guide/self-hosting.md).

## 💡 Why Ipse

- **Your whole life, not chat snippets.** A memory of people, places and events, filled from what you already have (contacts, calendars, location history, Home Assistant, Jellyfin, Immich), rather than scraps of what you once typed to an AI. Tell your AI *"remember this"* or *"remind me on Thursday"*, and that goes in too.
- **Files you own.** Markdown with a YAML header in a folder of yours, readable in [Obsidian](docs/guide/obsidian.md) or any editor. Change a file by hand and Ipse picks it up. No account, no cloud: on your computer, or on a server at home if you want one.
- **Nothing is written behind your back.** Data your sources bring is imported as it is; anything an AI infers is a proposal you accept, refuse or undo, and the history says who changed what.
- **You choose what each AI sees,** category by category, and Ipse enforces it in the code that answers.
- **Any model.** Through the open [Model Context Protocol](https://modelcontextprotocol.io), with a local model or an online one.

## ⚡ Fast on a real memory

Measured with `cargo bench` on a 4-core Intel Xeon at 2.1 GHz (a cloud virtual machine), on 24 November 2026:

| What | Median |
| --- | --- |
| Read a file of 5 000 contacts (the contacts connector, in its own process) | 48 ms |
| Read a calendar of 10 000 events (the calendar connector) | 134 ms |
| Index a memory of 5 000 people for search | 58 ms |
| Tell whether that memory changed, as the MCP server does on every request | 4.3 ms |
| Search it | 8 µs |

In a memory of 22 000 files, the view around someone opens in under half a second.

## 🧭 Principles

1. **Simple to pick up.** Install in one step, useful without any setup, no technical word in the interface.
2. **Local first.** Nothing leaves your computer without an explicit action from you ([threat model](docs/guide/threat-model.md)).
3. **Open formats.** Markdown and YAML, never a proprietary format.
4. **The human keeps control.** Every AI change is a proposal: visible, reversible, recorded.
5. **Rights enforced by the software**, never by a line in a prompt, for every AI that goes through Ipse ([an AI that can read your files is another case](docs/guide/threat-model.md#ais-that-can-read-your-files)).
6. **Model-independent.** Any AI app that speaks MCP, local or online.

## 🗺️ Roadmap

✅ released · 🔜 planned

- ✅ **Core** ([0.1.0](https://github.com/Loren844/ipse/releases/tag/v0.1.0)): memory format, journal, index, command line, MCP server with rights per category; contacts and calendar; the review inbox with diff and undo, history, connected AIs; tasks for your AI (facts from notes, duplicates, nicknames, summaries); the whole memory in the interface, editing by hand, kinds of events; binaries for every system and a demo memory.
- ✅ **The desktop app** ([0.2.0](https://github.com/Loren844/ipse/releases/tag/v0.2.0)): installers for Windows, macOS and Linux; the agenda by week and month, the timeline, the map; location history; an AI app connected in one command.
- ✅ **Living in the background** ([0.3.0](https://github.com/Loren844/ipse/releases/tag/v0.3.0)): calendars and contacts accounts (CalDAV, CardDAV), sync while the app runs, notifications, signed updates; views by kind of event; the whole memory as a graph; standing consent for summaries; each release checked on the three systems.
- ✅ **Easier to pick up** ([0.3.1](https://github.com/Loren844/ipse/releases/tag/v0.3.1)): first steps on the home screen, a page on how Ipse works, a note the first time each screen opens; the timeline as the agenda's Years view; a smoother map, light and dark; the graph centred on one file and its strongest links; editing a file as Markdown.
- ✅ **Your AI remembers** ([0.4.0](https://github.com/Loren844/ipse/releases/tag/v0.4.0)): *"remember this about me"* becomes a file of your memory; reminders your AI tells you about when they are due; one AI allowed to create files without waiting, each undone in one click; a guide to open your memory in [Obsidian](docs/guide/obsidian.md).
- ✅ **Your own servers** ([0.5.0](https://github.com/Loren844/ipse/releases/tag/v0.5.0)): Home Assistant (when you are at home, and where your phone goes), Jellyfin (what you watch), Immich (who is on your photos); Ipse on a [home server](docs/guide/self-hosting.md) with `ipse serve` and a Docker image, behind an access code.
- ✅ **More AIs, around someone** ([0.5.1](https://github.com/Loren844/ipse/releases/tag/v0.5.1)): claude.ai on the web and the phone, through a home server; Cursor, VS Code, Windsurf, Zed and Goose in one click; an AI that notes on its own what lasts; notes of the day without an AI; one screen with everything around a person or a place; search that says what each result is.
- ✅ **Open to connectors** ([0.5.2](https://github.com/Loren844/ipse/releases/tag/v0.5.2)): a [kit to write a connector](docs/guide/write-a-connector.md) in any language, with a Python template and `ipse check-connector`; a memory on a home server opened from the desktop app; your memory exported as one .zip; sensitive categories encrypted on disk, with a recovery phrase.
- ✅ **Ready for the launch** ([0.6.0](https://github.com/Loren844/ipse/releases/tag/v0.6.0)): Google and Microsoft accounts without exporting a file; a welcome that gets to know you; community connectors installed from the app; your AIs see how people and things are linked; a skill for agents; your own categories.
- 🔜 **Launch**: the public launch of the desktop app.
- 🔜 **More connectors**: Spotify, Last.fm, Trakt, Letterboxd, books, Apple Health, Strava, Readwise, Wardrowbe ([#247](https://github.com/Loren844/ipse/issues/247) to [#254](https://github.com/Loren844/ipse/issues/254), [#242](https://github.com/Loren844/ipse/issues/242)).
- 🔜 **Reminders and birthdays as notifications** ([#263](https://github.com/Loren844/ipse/issues/263)), and **your year in review** ([#279](https://github.com/Loren844/ipse/issues/279)).
- 🔜 **Semantic search** with a model that runs on your computer, as an option.
- 🔜 **Mobile**: sync and quick capture.

[CHANGELOG.md](CHANGELOG.md) lists every change; [docs/decisions](docs/decisions) explains why.

## 🤝 Contributing

Outside code contributions open with connectors: [write one](docs/guide/write-a-connector.md) in any language, in a repository of your own, and check it with `ipse check-connector`. Bug reports and ideas are welcome too. See [CONTRIBUTING.md](CONTRIBUTING.md) for the repository layout and building from source, and [SECURITY.md](SECURITY.md) to report a flaw.

## 📜 License

[Apache License 2.0](LICENSE).
