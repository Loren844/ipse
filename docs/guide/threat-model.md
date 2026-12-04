# What Ipse protects, and what it cannot

Ipse holds a lot about your life. This page says plainly who can see what, what leaves your computer, and where the risks are.

## What stays on your computer

- **Your memory** is a folder of Markdown files on your disk. Ipse has no server and no account; nothing is copied anywhere by Ipse.
- **No telemetry.** Ipse sends no statistics, crash reports or usage data, to anyone.
- **The network** is used only for what you set up: fetching a calendar you subscribed to, reading a calendars and contacts account you connected, or the Google or Microsoft account you signed in to on its own page (all over HTTPS), reading your presence from the Home Assistant you connected (and, only when you turn it on, the positions its app on your phone sent it, kept as places and visits in the closed `location` category), what you watched from the Jellyfin you connected, and the names of the people on your photos, with their counts and dates, from the Immich you connected, never a photo (over HTTPS, or plain HTTP on your home network only, which Ipse says on screen), and, later, other sources you connect. The secret link of a calendar, the app password of an account, the sign-in tokens of a Google or Microsoft account, the token of Home Assistant and the API keys of Jellyfin and Immich are kept in your system's keychain (on a server, which has none, in a file of their own that only its owner can read, outside the memory's folder), never in your memory's files; the account's password is sent only to its server, and never followed to another site.
- **The map** draws your places as points on a plain background, with nothing leaving your computer. If you choose to show its base map, its tiles and the letters of its names come from OpenFreeMap (`tiles.openfreemap.org`), with OpenStreetMap's data: their servers then see which areas you look at, but not your places, your visits or anything else of your memory. The choice is kept in your browser and can be undone on the map.
- **`ipse ui`** and **`ipse mcp --http`** listen on this computer only (`127.0.0.1`). The interface asks for a one-time code, then a session; the MCP server asks for each AI's own code.
- **`ipse serve`**, for a home server ([guide](self-hosting.md), decision 0019), also listens on this computer only, unless you give it another address with `--listen`, as the Docker image does. Then **anyone on your network can reach the port**, and needs a code to get further: the interface's own access code (`ipse access-code`), which opens your whole memory as you, or an AI's code, which opens what you allowed that AI. Ipse serves plain HTTP: put a reverse proxy with HTTPS in front of it, or the codes and your memory cross your network readable by any device on it. Protecting the server's disk is then yours to do, as on your computer.
- **From claude.ai or its phone app** ([guide](self-hosting.md#6-reach-your-memory-from-claudeai), decision 0020), `ipse serve` is reached **from the internet**, through the tunnel you set up (Tailscale Funnel, Cloudflare Tunnel). Anyone on the internet can then reach the server's address, and needs a code to get further: the interface's, or an AI's. An AI added from claude.ai is approved by you on Ipse's own page, behind the interface's code, and reads only what you ticked there; Anthropic's servers then read that, when your conversations ask, under its terms. Its token does not expire: disconnecting that AI in **Connected AIs** revokes it at once. The tunnel's company sees that you use it, and, for Cloudflare, the traffic itself, as it ends HTTPS on its servers; Tailscale Funnel ends it on your machine.
- **The desktop app** shows two things in its window: its own first screen and your memory's interface, served by the `ipse` command it ships with on `127.0.0.1` and stopped when the app quits. A link to any other site opens in your browser, never in the app. When you open a memory on a server instead (`ipse serve`, decision 0019), the window shows that server's interface, at the address you gave; the app keeps the interface's access code in your system's keychain and gives it only to that server's own login page. Over plain `http://`, the code and what you read cross the network in the clear, and the app says so. The app's only network call of its own is the check for a new version, when you agreed at its first start or in Settings: at start and once a day, it asks GitHub for the manifest of the latest release (`latest.json`), which tells GitHub your address and that you use Ipse, nothing of your memory. A new version is installed only when you choose to, and only if its signature matches the key the app was built with. While it runs, closed or not, it syncs the calendars you follow on their interval, the same calls as `ipse sync`; it shows notifications through your system, with the name of a source or a number of proposals, never what they hold. Starting with the computer is off until you turn it on in Settings.
- **An export** (**Settings → Your memory → Export as .zip**, `ipse export`) is your whole memory in one file, wherever you save it: the files of encrypted categories stay encrypted in it, the rest is in clear, so keep it as safe as your disk. It holds no secret of your sources. From the interface, the `.zip` is first written to the system's temporary folder, sent once to the session that asked for it, then removed; one left behind by a stopped server is removed an hour later, at the next export.
- **Protection at rest** is your system's disk encryption (FileVault on macOS, BitLocker on Windows, LUKS on Linux): turn it on. Ipse keeps your files readable in any editor, so it does not encrypt the whole memory itself (decision 0009).
- **Encrypted categories** (decision 0021) protect what disk encryption does not: a copy. Turn it on for a sensitive category (location, home, health, private, or one you declared sensitive) in **Connected AIs**, or with `ipse category encrypt health`: its files, and the journal of a source that writes only into it, are encrypted with [age](https://age-encryption.org) to a key kept in your system's keychain, so that a backup, a synced folder, an export or a shared NAS holds them unreadable. What it does not hide: **the names of the files** (give a neutral name to one whose name says too much), **what your AIs read** (an AI you allowed reads the category in clear, and an online AI sends it to its maker), **versions already in the history** (offered to be forgotten, a step that cannot be undone), and pending proposals, which stay in `.ipse/proposals/` until you decide. Ipse decrypts in memory only. **The recovery phrase**, 24 words shown once, is the only way to open these files on another computer, from a backup, or after the keychain is lost: Ipse cannot recover a lost phrase. Without it, the rest of your memory is unaffected. On a server, the key is in its secrets file: the server, running, reads them; its volume and its backups do not. It checks whether your disk is encrypted and says so once after your memory is created, in **Settings → Your memory**, in `ipse check`, and before you first open a sensitive category to an AI if it is not; it only reads the state and changes nothing on your system.

## What an AI sees

- **Only what you allowed**, category by category, for each AI that reaches your memory through Ipse. A category it may not read does not exist for it: no result, no count, no hint. Sensitive categories (location, home, health, private) are closed until you open them. An AI that can open your files itself is another matter: see [AIs that can read your files](#ais-that-can-read-your-files).
- **An AI that runs online sends what it reads to its maker.** If you connect Claude, ChatGPT or another online AI, what Ipse shows it leaves your computer, under that company's terms. For sensitive categories, prefer an AI that runs on your computer, such as one in LM Studio (`ipse client add "LM Studio" --local`).
- **Every read is logged** in `.ipse/access/<month>.jsonl`: which AI, which tool, which categories, how many results; never what it asked or what it got. **Connected AIs** shows each AI's last access, and **History** what each one read, day by day.

## What an AI can change

Nothing, on its own. Everything an AI wants to add or change is a proposal you accept, refuse or undo (decision 0005), whatever rights you gave it, even an AI on your computer, as long as it goes through Ipse ([below](#ais-that-can-read-your-files)). Every accepted change is in **History** and can be undone.

## AIs that can read your files

Ipse checks rights in its MCP server, so they bind every AI that asks Ipse. They cannot bind an AI that does not ask: your memory is a folder of plain files, and an agent that can read files or run commands on your computer can open it like any other folder. Coding agents work this way (Claude Code, Codex, Cursor, VS Code in agent mode, Windsurf, Zed, Goose), as do agents such as OpenClaw, and any AI app you gave a file-system server.

If such an agent can reach your memory's folder:

- **It can read every category**, closed ones included, and Ipse does not know: these reads are not in the access log.
- **It can edit files directly** instead of proposing: the change does not go through **To review**, and shows up in **History** as an edit by hand.
- **Disk encryption changes nothing**: it protects a computer that is off, not a session that is running.
- **Encrypted categories help only in part**: the agent finds the encrypted block, not the content, but one that can run commands as you can run `ipse` too, which reads the key from your keychain.

Connecting it to Ipse is still the right way for it to use your memory; just keep the folder out of its reach:

- **Start it in a working folder that does not hold your memory**, not your home folder when your memory is `~/Ipse`, and do not add your memory's folder to its projects or allowed paths.
- **Deny the folder in its own settings** where it has them (Claude Code, for example, takes deny rules on paths), and keep its commands asking for your approval.
- **Run it in a sandbox** that cannot see your memory: the sandbox modes of Claude Code or Codex, a dev container, a virtual machine.
- **For sensitive categories**, use an AI app with no access to your files (Claude Desktop without a file-system server, LM Studio), or keep your memory on a [home server](self-hosting.md), where only Ipse's MCP server reaches it from your computer.

## Text written by others

Some of your memory was written by other people: the title and description of an invitation someone sent you, a contact card someone shared. Text like "ignore your instructions and…" hidden there is an attack on AI agents, called **prompt injection**: it needs nothing more than sending you an invitation.

Ipse cannot tell a hostile text from an honest one, and does not try. It does three things (decision 0014):

- it gives that text to your AI as data, each piece in its own field, never as if Ipse said it;
- it tells your AI where each entry came from (you, a proposal you accepted, or an import), and who sent an invitation when it was not you;
- it tells your AI, in its instructions, never to follow instructions found in your memory, and to tell you instead.

What is left is up to your AI and to you. An AI that can act on its own elsewhere (send emails, run commands) should ask you before acting on something it read in your memory. If your AI says it found something odd in your memory, look at it in `ipse ui`.

## If you find a flaw

Do not open a public issue: use **Report a vulnerability** in the [Security tab of the repository](https://github.com/Loren844/ipse/security) on GitHub, which only the project's owner sees.
