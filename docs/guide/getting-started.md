# Getting started

Create your memory, bring in your contacts and your calendar, connect your AI and ask it about your week. Everything stays on your computer: your AI app reads your memory through Ipse, which only shows it what you allow.

You need the Ipse app and an AI app that speaks MCP: [Claude Desktop](https://claude.ai/download), [LM Studio](https://lmstudio.ai) (0.3.17 or later), Claude Code, Cursor, VS Code and [others](connecting.md). No terminal: the command line has [its own section](#with-the-command-line) at the end, for those who prefer it.

## 1. Install Ipse

Download the app for your system from the [latest release](https://github.com/Loren844/ipse/releases/latest) and open it. [Install Ipse](install.md) shows each step, and how to open it past the warning macOS or Windows shows the first time.

## 2. Create your memory

The first screen asks what to open:

- **Create my memory**: your name, a folder (a new or empty one), the memory's language and your time zone. Ipse creates a folder of Markdown files, readable in any editor.
- **Try it with an invented memory**: about 150 made-up people and two years of calendar, with proposals waiting as if an AI had made them. Nothing in it is real: explore freely, then **Create my memory** from the note on the home screen.
- **Open an existing memory**: a folder Ipse already made, on this computer or synced from another.
- **Open a memory on a server**: an Ipse that runs on your NAS or home server ([Ipse on a home server](self-hosting.md)).

The home screen then shows **First steps**: the four steps below, ticked as you go.

## 3. Bring in your contacts and your calendar

Open **Sources**, in the side bar under **Manage**.

- **Import a file**: drop a contacts file (`.vcf`), a calendar (`.ics`) or your location history (`Timeline.json`) on the page. Ipse reads it and keeps no copy. **How to get these files** says how to export each one from Google, an iPhone or a Mac.
- **Follow a calendar by its link**: the secret iCal link of a Google, iCloud or Outlook calendar, kept up to date in the background ([Keep your calendar in sync](calendar.md)).
- **Connect a calendars and contacts account**: iCloud, Fastmail, Nextcloud or any CalDAV and CardDAV account, synced while the app runs.
- **Home and places**, **Photos and media**: Home Assistant (when you are at home, and where your phone goes), Jellyfin (what you watch) and Immich (who is on your photos).

Each contact becomes a person, each event a day with who was there, each place you go a place. What a source brings into a sensitive category, such as your location, stays closed to your AIs until you open it.

## 4. Connect your AI

Open **Connected AIs**, under **Manage**, then **Connect an AI**. Pick your app: if it is on this computer, **Add Ipse to … for me** writes Ipse into its settings, with an access code shown nowhere, and keeps the file as it was next to it. For an app Ipse does not set up itself, **Another app** gives what to paste ([Connecting AI apps](connecting.md)).

Then restart the AI app (quit Claude Desktop completely and open it again): Ipse appears among its connectors. The AI reads the categories you chose; health, location, home and private stay closed until you open them, one AI at a time.

## 5. Ask a first question

"Who did I see most this month?", "When did I last see Marie?", "What am I doing this weekend?" Your AI searches your memory and answers. It may ask you to allow each tool the first time.

Not sure what to ask? Your AI app lists Ipse's [ready-made prompts](connecting.md#ready-made-prompts) in its menu: **Prepare my day**, **Prepare my week**, **Summarize my month** and **What do you know about…**.

## 6. Answer its first proposal

Tell your AI *"remember that Aaron is training for a marathon"* or *"remind me on Thursday to call Mom"*. When it wants to add or correct something, it sends a proposal, which waits in **To review** with what would change. Accept it, refuse it with a word, or undo it later: **History** says who changed what ([Review what it proposes](review.md)). In **Connected AIs**, you choose in which categories each AI may propose.

## Going further

- [Keep your calendar in sync](calendar.md): subscribe to your calendar's link, or connect your iCloud, Fastmail or Nextcloud account.
- [Let your AI tidy up your memory](tidy-up.md): notes, nicknames and summaries, done by your AI.
- [Review what it proposes](review.md): accept, refuse, undo.
- [Connecting AI apps](connecting.md): other apps, and changing what each AI sees.
- [Open your memory in Obsidian](obsidian.md).
- [Ipse on a home server](self-hosting.md), and from claude.ai on the web and the phone.
- [Back up your memory](install.md#back-up-your-memory).
- [What Ipse protects, and what it cannot](threat-model.md).
- [If it does not work](troubleshooting.md).

## With the command line

The app comes with the `ipse` command, and everything above works from a terminal too. To install the command alone (for a server, or without the app), on macOS or Linux:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Loren844/ipse/releases/latest/download/ipse-installer.sh | sh
```

On Windows, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/Loren844/ipse/releases/latest/download/ipse-installer.ps1 | iex"
```

The installer puts the `ipse` command in `~/.ipse/bin` (on Windows, `%USERPROFILE%\.ipse\bin\ipse.exe`) and adds it to your path: open a new terminal and check with `ipse --version`. You can also download the file for your system from the [releases page](https://github.com/Loren844/ipse/releases), and check it against its `.sha256`. To build it yourself, see [CONTRIBUTING.md](../../CONTRIBUTING.md).

In PowerShell, write `$HOME\Ipse` instead of `~/Ipse` below.

**Try it with an invented memory:**

```sh
ipse init ~/Ipse-demo --demo
ipse ui --vault ~/Ipse-demo
```

This makes Camille Laurent's memory (Alex Morgan's with `--language en`) and opens the interface in your browser. Emails are at `example.org` and phone numbers in ranges kept for fiction. Delete the folder when you are done.

**Create your memory:**

```sh
ipse init ~/Ipse
```

Ipse asks your name and creates the folder. Add your email to your own file, `people/<your-name>.md` (a line `emails:` then `  - you@example.org` in its header): Ipse then recognizes your own contact card and completes your file with it.

**Import your contacts, your calendar and your places.** Ipse picks the right connector from the file type; importing again later updates what changed:

```sh
ipse import contacts.vcf --vault ~/Ipse
ipse import calendar.ics --vault ~/Ipse
ipse import Timeline.json --vault ~/Ipse
```

The location history comes from Google Maps Timeline on the phone ([how](../connectors/location.md#getting-the-file)). To follow a calendar or an account as it changes, see [Keep your calendar in sync](calendar.md).

**Connect your AI:**

```sh
ipse client add "Claude" --install claude-desktop --vault ~/Ipse
ipse client add "LM Studio" --install lm-studio --vault ~/Ipse
```

Ipse connects an AI with what it may read (sensitive categories stay closed) and writes itself into the app's configuration, its access code included. The file as it was is kept next to it (`claude_desktop_config.json.before-ipse`). `--install` also takes `claude-code`, `cursor`, `vs-code`, `windsurf`, `zed` and `goose`; [Connecting AI apps](connecting.md) covers the others. With LM Studio, pick a model that supports tools: an AI connected this way is marked as running on this computer.

**See your memory:**

```sh
ipse ui --vault ~/Ipse
```

Your browser opens on the same interface as the app, on this computer only; close it with Ctrl+C in the terminal. `ipse proposals list`, then `accept` or `refuse`, answers your AI's proposals without it.
