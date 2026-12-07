# Changelog

What changed in each version of Ipse, for the people who use it. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/). Before 1.0, a minor version may change the format of memory files; Ipse then says what to do.

## 0.6.2 - 2026-12-07

The same as 0.6.1, which was tagged but never built: its notes held a word the release mistook for a secret. Polish before the launch: the welcome guide lets you go back and skip with a real button, connecting another AI app shows each key and value with a Copy that works, a phone opens search results and shows Ipse's logo on its home screen, and the server's login page speaks one language. The memory's format does not change: a 0.6.0 memory opens as it is. 0.6.0 offers this version in the app.


### Added

- **Ipse's logo on a phone's home screen**: added to the home screen of an iPhone or an Android phone from `ipse serve`, Ipse shows its own icon and name, not a screenshot or a letter ([#402](https://github.com/Loren844/ipse/issues/402)).
- **A way back in the welcome guide**: every step after the hello shows **← Back** to the previous one, with your answers kept ([#384](https://github.com/Loren844/ipse/issues/384)).

### Changed

- **Skip is a real button**: on each question of the welcome guide, **Skip** sits beside **Continue**, same size, on the same line ([#383](https://github.com/Loren844/ipse/issues/383)).
- **One way back to the welcome guide**: Sources opened from the welcome guide shows a single **Back to the welcome guide**, not two ([#385](https://github.com/Loren844/ipse/issues/385)).
- **Key and value, each on its own row**: connecting another AI app shows the variable as Key `IPSE_TOKEN` and Value the code, and the HTTP ways the header as Key `Authorization` and its value, each with its own Copy ([#387](https://github.com/Loren844/ipse/issues/387)).
- **The server's login page speaks your memory's language**, instead of French and English side by side ([#390](https://github.com/Loren844/ipse/issues/390)).
- **Note on its own** and **Accept automatically** explain themselves across the whole width of an AI's card ([#389](https://github.com/Loren844/ipse/issues/389)).

### Fixed

- **Copy buttons copy again** when connecting another AI app, in the desktop app and on `ipse serve` over HTTP; if nothing works, the text is selected and the button says to press Ctrl+C or Cmd+C ([#386](https://github.com/Loren844/ipse/issues/386)).
- **Search on a phone**: tapping a result opens it, in Safari as in Chrome ([#401](https://github.com/Loren844/ipse/issues/401)).
- **Switches on a phone** keep their size whatever the length of their label ([#403](https://github.com/Loren844/ipse/issues/403)).
- **The yellow Sensitive tag** no longer touches its text ([#388](https://github.com/Loren844/ipse/issues/388)).
- **Dependencies** updated past new advisories in `minimatch` and `serde_json` ([#399](https://github.com/Loren844/ipse/issues/399)).

## 0.6.1 - 2026-12-07 [YANKED]

Tagged, but never built: everything it holds is in 0.6.2.

## 0.6.0 - 2026-12-04

Ready for the launch. Your Google and Microsoft calendars and contacts come in without exporting a file, a new memory starts with a short welcome that asks who you are, and community connectors install from the app after showing what they can reach. Your AIs see how people and things are linked, and a skill makes any agent the keeper of your memory. The memory's format does not change: a 0.5.2 memory opens as it is. 0.5.2 offers this version in the app.

### Added

- **Install a community connector**: **Sources → A community connector** takes the folder of a connector written with the kit, shows who wrote it, its rung and everything it can reach, with a warning that it does not come from Ipse, and installs it only once you agree. It then syncs with the others, or imports a file with its **Import a file** button, and shows a **Community** badge in Sources and in the history. Ipse stops running it if its manifest changes. Also `ipse connector add | list | remove` and `ipse import <file> --connector <id>` ([#331](https://github.com/Loren844/ipse/issues/331)).
- **Google and Microsoft accounts, without exporting a file**: **Sources → Google** or **Sources → Microsoft** opens the provider's own sign-in page in your browser; you agree, and your calendars and contacts stay in sync, each event with its guests, only what changed read each time. Ipse never sees your password, only reads, and keeps its access in your system's keychain; disconnecting forgets it (and revokes it at Google). Events and contacts already imported from a file are found again, not doubled. Also `ipse google add | list | remove` and `ipse microsoft add | list | remove` ([#271](https://github.com/Loren844/ipse/issues/271)).
- **Your AIs see how things are linked**: an AI now sees who points to a file, not only what the file itself says, so it can answer "who works at Acme?" or "who are Marie's children?" when the link is written on the other file. Two new tools: `around`, everything around someone (their events, the people and places they share, their reminders), and `path`, the shortest chains of links between two people or things ("how do I know Paul?"). Nothing is written in your memory, and a file the AI may not read is never used ([#335](https://github.com/Loren844/ipse/issues/335)).
- **A welcome for a new memory**: the desktop app asks only for your name, then a full-screen intro asks five optional questions (birthday, where you live, what you do, your projects, your interests), written in your own file, and lets you connect Google, Microsoft or a contacts or calendar file in place. It ends on what your memory already knows. Your file, when empty, offers the questions again ([#356](https://github.com/Loren844/ipse/issues/356)).
- **Add a category, and file into it**: **Connected AIs → Add a category** says what a category is for, and a file's form (**Edit**) has a **Category** field to move it there, encrypted if the category is. Only you can move a file: an AI cannot ([#359](https://github.com/Loren844/ipse/issues/359)).
- **A skill for agents**: [`skills/ipse`](skills/ipse/SKILL.md) makes any agent that reads skills (OpenClaw, Claude Code, Codex, Gemini CLI…) the keeper of your memory: look before answering, propose rather than claim it is written, leave closed categories alone, and keep your memory out of other tools ([#375](https://github.com/Loren844/ipse/issues/375)).
- **The app keeps a log**: the desktop app writes its errors to a log file, at most two of 1 MB, and **Settings → In the background → Open the log** shows it. An error message now says where to look ([#337](https://github.com/Loren844/ipse/issues/337)).

### Changed

- **A calmer home screen**: on a new memory, the first steps show only the one to do now; the disk note appears only when your disk is not encrypted, as a warning; first-visit notes are grey, red is kept for warnings ([#363](https://github.com/Loren844/ipse/issues/363)).
- **Empty screens that invite**: **Sources** opens on the catalogue, **Connected AIs** on a single **Connect an AI** with the categories folded below, and your own file, when empty, on **Tell your memory who you are** ([#364](https://github.com/Loren844/ipse/issues/364)).
- **The graph leaves the interface**: **See all around** shows the same links more clearly, and now appears only when there is something around. The graph stays for your AIs (decision 0022, [#358](https://github.com/Loren844/ipse/issues/358)).
- **Rights bind AIs that go through Ipse**: the [threat model](docs/guide/threat-model.md) says it plainly: an agent that can read your files or run commands can read every category. The README, the guides and the site say so too ([#377](https://github.com/Loren844/ipse/issues/377)).
- **Connecting an AI app keeps its settings file as it was**: only Ipse's entry is written, every other key keeps its place and text ([#338](https://github.com/Loren844/ipse/issues/338)).
- **The website** moves to [getipse.com](https://getipse.com), in your browser's language, with a download button for your system, a privacy page, and a new page along the red thread ([#341](https://github.com/Loren844/ipse/issues/341), [#344](https://github.com/Loren844/ipse/issues/344), [#353](https://github.com/Loren844/ipse/issues/353)).

### Fixed

- **Search results in the side bar** open above the page: the home screen's thread was drawn over them. A person in the results shows one silhouette, not the People folder's group ([#379](https://github.com/Loren844/ipse/issues/379)).
- **Today's note** on the home screen no longer covers the hint below its field ([#355](https://github.com/Loren844/ipse/issues/355)).
- **A person named "Con" or "Nul"** gets a file Windows can open: names Windows reserves for devices are never used ([#339](https://github.com/Loren844/ipse/issues/339)).
- **`ipse serve`** forgets ended sessions, keeps an AI app whose approval is under way when many register at once, and bounds an AI's name to 80 characters ([#340](https://github.com/Loren844/ipse/issues/340)).
- **Connector kit on Windows**: the Python template now writes its messages in UTF-8, so a title with an accent no longer stops the connector with "not a protocol message" ([#331](https://github.com/Loren844/ipse/issues/331)).

## 0.5.2 - 2026-12-02

Connectors open to everyone: a kit to write one in any language, with a template in Python and `ipse check-connector`, which says whether it follows the protocol. The desktop app opens a memory kept on a home server, your memory leaves as one .zip, and a sensitive category can be encrypted on disk, with a recovery phrase. The memory's format does not change: a 0.5.1 memory opens as it is, and a category is encrypted only when you ask. 0.5.1 offers this version in the app.

### Added

- **Write a connector, in any language**: connectors are open to contributions. [Write a connector](docs/guide/write-a-connector.md) is the kit: a template in Python, standard library only, to copy into a repository of your own, the rules a connector follows, and `ipse check-connector`, which reads its manifest, runs it as Ipse would on a throwaway memory, shows the files it would make, and fails when it breaks the protocol or sends the same items twice ([#330](https://github.com/Loren844/ipse/issues/330)).
- **Open a memory on a server from the desktop app**: on the first screen, **Open a memory on a server** takes the address of an Ipse that runs with `ipse serve` (a NAS, a home server) and its access code, kept in your system's keychain. The app then opens that memory as if it were on your computer, and **Connect an AI** shows the address and code to give your AI apps. An `http` address is accepted with a warning, for a network you trust ([#317](https://github.com/Loren844/ipse/issues/317)).
- **Export your memory as a .zip**: **Settings → Your memory → Export as .zip**, or `ipse export memory.zip`, saves the folder and its history in one file, without the search index, where you choose. It lists the sources to connect again where you open it, since their secrets stay in your keychain ([#267](https://github.com/Loren844/ipse/issues/267)).
- **Encrypt a sensitive category**: in **Connected AIs**, each sensitive category (health, location, home, private) can be encrypted on disk with a key kept in your system's keychain and written down once as a 24-word recovery phrase. Ipse, your AIs and search read it as before on this computer; another computer asks for the phrase once. Earlier versions in clear can be removed from the history, and `ipse decrypt --all --to <folder>` makes a copy in clear if you leave Ipse. Also `ipse category list | encrypt | decrypt | unlock | forget-history` ([#278](https://github.com/Loren844/ipse/issues/278), decision 0021).

### Changed

- **The guides start from the app**: [Getting started](docs/guide/getting-started.md) goes through the app's first screen, **Sources** and **Connect an AI**, with the command line in a section of its own; [Install Ipse](docs/guide/install.md) says how to back up and sync your memory, and what to leave out. The website and the README show the trailer and what Ipse does today ([#256](https://github.com/Loren844/ipse/issues/256)).

## 0.5.1 - 2026-11-28

Your memory reaches more AIs: claude.ai, on the web and on your phone, connects to an Ipse on a home server and asks for your approval on Ipse's own page; Cursor, VS Code, Windsurf, Zed and Goose are set up in one click, and any other app by hand. An AI you allow can note on its own what is worth remembering, you can jot something down yourself without an AI, and one screen shows everything around a person or a place. Search says what each result is, and the interface keeps answering while a source syncs. The memory's format gains one kind of file, notes of the day, in a new `notes/` folder: a 0.5 memory opens as it is, and its search index is rebuilt once, at the first start. 0.5.0 offers this version in the app.

### Added

- **Ipse in claude.ai**: on a home server reached over HTTPS (through Tailscale Funnel or Cloudflare Tunnel, for instance), add Ipse in claude.ai as a custom connector with its address followed by `/mcp`. Ipse's own page opens, behind the interface's access code: you name the AI and choose what it reads, sensitive categories closed unless you tick them, and Claude then reaches your memory on the web and on your phone. It is a connected AI like the others, disconnected in one click. `ipse serve --public-url` gives the address seen through the tunnel; [Ipse on a home server](docs/guide/self-hosting.md) says how ([#270](https://github.com/Loren844/ipse/issues/270), decision 0020).
- **More AI apps in one click**: **Connect an AI** and `ipse client add --install` now also set up Cursor, VS Code, Windsurf, Zed and Goose, each in its own settings file, without touching what you wrote there. For any other app, Ipse gives what to paste, the access code filled in ([#266](https://github.com/Loren844/ipse/issues/266)).
- **Ready-made prompts**: your AI app lists four of them in its menu, in your memory's language: **Prepare my day**, **Prepare my week**, **Summarize my month** and **What do you know about…** with a name (**Prépare ma journée** and the others in a French memory). They read nothing by themselves: the AI asks Ipse as usual, with the rights you gave it ([#274](https://github.com/Loren844/ipse/issues/274)).
- **An AI that notes on its own**: in **Connected AIs**, a new switch, **Note on its own**, lets an AI that proposes propose what you mention in passing that lasts (a habit, a person, a project, an important date) without waiting to be asked, never what is passing or sensitive, and tell you so in the conversation. Off until you turn it on; each such proposal waits in **To review**, marked as noted on its own. Also `ipse client set <id> --note-on-its-own on` ([#246](https://github.com/Loren844/ipse/issues/246)).
- **Note something without an AI**: a one-line field on a person's, a place's or an event's page adds a fact dated today, written at once. **Note of the day**, on the home screen and in the app's tray menu, keeps what you jot down in one file a day, each line with its time; `@` and a few letters link a person or a place, so the day shows among what links to them. Notes of the day are in the `private` category, closed to AIs until you open it ([#277](https://github.com/Loren844/ipse/issues/277)).
- **Everything around someone**: **See all around**, on a person's or a place's page, opens one screen with when you met, a strip of months or years leading to the agenda, the events, visits and stays, places seen together, photos, facts, reminders, notes, what links to them and the people seen most with them. The graph is one click away from there ([#244](https://github.com/Loren844/ipse/issues/244)).
- **Is your disk encrypted?** Your memory is plain Markdown, protected by your system's disk encryption. Ipse now checks whether it is on (FileVault, BitLocker or device encryption, LUKS or eCryptfs) and says so in `ipse init`, `ipse check`, once on the home screen and in **Settings → Your memory**, with the steps for your system, and before you open a sensitive category to an AI if it is off. It changes nothing on your system ([#262](https://github.com/Loren844/ipse/issues/262)).

### Changed

- **Search says what each result is**: an event its day, place and people, a person what they are to you or where they work, a fact the words that matched. Results are grouped by kind with their count, events newest first, and the occurrences of a repeating event are one result that unfolds. Typing in the side bar shows a few of each kind; Enter shows them all in **Memory** ([#258](https://github.com/Loren844/ipse/issues/258)).
- **Each proposal is titled by what it changes**: the fact, the merge, the summary or the kinds it sets come first, the AI's reason below; a proposal of one change shows it in its card ([#259](https://github.com/Loren844/ipse/issues/259)).
- **Sources to add are sorted by category**: your connected sources first, then calendars and contacts, home and places, photos and media, each card opening its form on its own ([#245](https://github.com/Loren844/ipse/issues/245)).
- **A tidier side bar**: what you look at first, **To review** apart with its count, and **Connected AIs**, **Sources** and **History** together under **Manage** at the bottom; the phone's menu follows ([#265](https://github.com/Loren844/ipse/issues/265)).
- **The people you see most** leave out work meetings and gatherings of more than 6 people, on the home screen, in the agenda's years and months, on a kind's page and in what your AI hears. The Years view has a switch to count work again ([#264](https://github.com/Loren844/ipse/issues/264)).
- **The home screen's summary** is a recent one that says something: the latest day's of the past week, else the week's, else the month's, else none ([#261](https://github.com/Loren844/ipse/issues/261)).
- **The invented memory** spreads its proposals and imports over the last days, as a real one would ([#269](https://github.com/Loren844/ipse/issues/269)).

### Fixed

- **The interface no longer freezes while a source syncs**, even with a slow calendars server, and the app, your AI and the command line can no longer undo each other's changes when they write at the same time ([#283](https://github.com/Loren844/ipse/issues/283), [#282](https://github.com/Loren844/ipse/issues/282)).
- **Sealing a month of the journal survives a crash at any step**: a stop at the wrong moment could leave a month that looked damaged ([#284](https://github.com/Loren844/ipse/issues/284)).
- **The search index is read back at start** instead of being rebuilt every time, and sees an edit made right after it read a file ([#258](https://github.com/Loren844/ipse/issues/258), [#286](https://github.com/Loren844/ipse/issues/286)).
- **Sources synced from the interface speak your memory's language**, and the Docker image says when it is healthy ([#286](https://github.com/Loren844/ipse/issues/286)).
- **Small inconsistencies in the interface**: counts that agree between screens, clearer series buttons, time zones named in your language with a search field, and buttons that had lost their look ([#260](https://github.com/Loren844/ipse/issues/260), [#287](https://github.com/Loren844/ipse/issues/287)).

## 0.5.0 - 2026-11-25

Your own servers feed your memory: Home Assistant says when you are at home and, if you want, where your phone goes, without exporting a file; Jellyfin says what you watch, and Immich who is on your photos. Everything stays read only, and a new source in a sensitive category stays closed to AIs until you open it. Ipse can now also run on a home server, from a Docker image, with your AI apps and your browser reaching it from your other machines. The memory's format does not change: a 0.4 memory opens as it is. 0.4.0 offers this version in the app.

### Added

- **Where you go, without exporting a file**: a Home Assistant you connected can also read the positions the Home Assistant app of your phone sends it. Turn on **Also read where my phone goes** on the source in **Sources**, or run `ipse homeassistant positions`. Ipse turns them into the places you stay at and your visits there, as the Google Timeline export does, in the `location` category, closed to AIs until you open it ([#208](https://github.com/Loren844/ipse/issues/208)).
- **Ipse on a home server**: `ipse serve` runs the interface, MCP for your AI apps and the sync of your sources in one process, and the Docker image `ghcr.io/loren844/ipse` (amd64 and arm64) runs it on a NAS or a Raspberry Pi. Reaching it from your network is asked with `--listen`; the interface then asks for its own access code, made with `ipse access-code`, and HTTPS is left to your reverse proxy. [Ipse on a home server](docs/guide/self-hosting.md) covers the first start, connecting an AI from another machine, backups and updates ([#224](https://github.com/Loren844/ipse/issues/224), decision 0019).
- **Immich**: connect your own Immich from **Sources**, or with `ipse immich add`, and Ipse knows who is on your photos, how many photos you have together and when the last was taken. Someone is linked to a person of your memory only when Ipse is sure; otherwise it asks you, in **To review**. It never downloads a photo, and keeps the API key in your system's keychain ([#226](https://github.com/Loren844/ipse/issues/226)).
- **Jellyfin**: connect your own Jellyfin from **Sources**, or with `ipse jellyfin add`, and Ipse knows the films and series you watch: one row per series or film in what you are watching, linked to its file when you have one. It reads only the user you choose, and keeps the API key in your system's keychain ([#227](https://github.com/Loren844/ipse/issues/227)).
- **Home Assistant**: connect your own Home Assistant from **Sources**, or with `ipse homeassistant add`, and Ipse knows when you are at home and in which zones. It reads only the person you choose, stays in the `home` category, closed to AIs until you open it, and keeps the token in your system's keychain. Plain `http://` is accepted only on your home network, and Ipse says so ([#225](https://github.com/Loren844/ipse/issues/225)).

### Fixed

- **What changes in a new version** reads as text in the update window: headings and items, without Markdown marks, across the whole width of the window ([#234](https://github.com/Loren844/ipse/issues/234)).

## 0.4.0 - 2026-11-24

Your AI keeps what you tell it: *"remember my PC setup"* becomes a file of your memory, and *"remind me on Thursday"* a reminder it tells you about when the time comes. Once you allow it, one AI can write these without waiting for you, and each stays in the history, undone in one click. The memory's format gains one kind of file, reminders, in a new `reminders/` folder: a 0.3 memory opens as it is. 0.3.0 and 0.3.1 offer this version in the app.

### Added

- **A file copied by hand is noticed**: a copy made in Obsidian (**Make a copy**) or a file manager keeps the id of the original. **Memory** now says so and gives the copy an id of its own in one click, one change of the history you can undo; `ipse check` names it too ([#230](https://github.com/Loren844/ipse/issues/230)).
- **A guide to open your memory in Obsidian**: which folders to exclude, what is safe to change by hand, how links and renames work, and syncing ([#223](https://github.com/Loren844/ipse/issues/223)).
- **Reminders kept in your memory, told by your AI**: say *"remind me to call the plumber on Thursday at 6 pm"* or *"sport every day"*, and your AI writes a reminder file, with when and how often. Ipse does not ring: your AI hears of what is due each time it asks what is going on (at the start of a conversation, or from its app's scheduled tasks), tells you, and marks it done when you did it; a reminder that comes back returns the next time. **Reminders** is a new kind in **Memory**. With **New files** on for that AI, reminders are written and marked done without waiting for you ([#206](https://github.com/Loren844/ipse/issues/206)).
- **"Remember this about me"**: tell your AI *"remember my PC setup"* and it makes a real file of your memory, such as a thing "My PC" with its facts, or adds a fact to the one it finds. In **Connected AIs**, a new switch, **New files**, lets one AI create things, topics, projects, organizations and works in a category that is not sensitive, and add facts to the files it created, without waiting for you. Off until you turn it on, offered after you accepted three of them; each one stays in the history and is undone in one click, and the home screen says how many files it created. People, places, events and files it did not create always wait ([#207](https://github.com/Loren844/ipse/issues/207), decision 0018).

### Fixed

- **The app keeps your theme and language on Windows more often**: the desktop app's window tries several fixed ports for a memory instead of one, so a port set aside by Windows no longer sends it to a new address, where the window's choices are not found.

## 0.3.1 - 2026-11-24

A first look that is easier to pick up: first steps on the home screen, a page on how Ipse works, and a short note the first time each screen opens. The timeline joins the agenda as its Years view, the map is smoother and readable in dark mode, the graph starts from one file with its strongest links, and a file can be edited as Markdown. The memory's format does not change. 0.3.0 offers this version in the app.

### Changed

- **The timeline is now the agenda's Years view**: one Agenda tab with List, Week, Month and Years. A month of the timeline opens its calendar, and the Month view links back to what marked that month. Old timeline links still work ([#211](https://github.com/Loren844/ipse/issues/211)).
- **A smoother map, light and dark**: moving and zooming glide, with a trackpad or a finger too, and close places gather in groups that open with a click. The base map, still off until you turn it on, now comes from OpenFreeMap and is drawn in Ipse's colours, dark when the interface is ([#212](https://github.com/Loren844/ipse/issues/212)).
- **The graph starts from one file**, you by default, with its strongest links nearest and at most 30 at first ("Show more" adds the next ones). Events are no longer drawn: two files seen at the same events are linked by a line as thick as they are often together, and the list beside the drawing says each link in words, such as "47 events with you over 12 months" or a relation written in a file. Click a name to put it in the middle; a trail above leads back. Filters by kind, and events counted over 12 months or since always. **Graph** is back in the side bar, and **See its links**, on a file, opens it there ([#213](https://github.com/Loren844/ipse/issues/213)).

### Added

- **Edit a file as Markdown**: **Modifier** now has two tabs, **Fiche** (the form) and **Markdown** (the file as written, its header included), and opens on the one you chose last. Saving checks the text still reads as a file of your memory, says what is wrong in words without losing what you typed, and is one change of the history you can undo. The id, the type and the owner cannot change there ([#142](https://github.com/Loren844/ipse/issues/142)).
- **First steps** on the home screen: add your contacts or your calendar, connect your AI, ask it a first question, answer its first proposal. Each step is ticked when Ipse sees it done, and the list goes away once all are done or when you hide it. An invented memory says so, and how to create your own ([#172](https://github.com/Loren844/ipse/issues/172)).
- **How it works**, a page that explains Ipse in four ideas: your memory is a folder of your own, your sources fill it, each AI reads what you open to it, it proposes and you decide. From the menu under your name and from the first steps ([#172](https://github.com/Loren844/ipse/issues/172)).
- **A note the first time a screen opens** (Sources, Connected AIs, Review, Agenda, Map, Memory, Graph): what to do there, until you say you read it ([#172](https://github.com/Loren844/ipse/issues/172)).

## 0.3.0 - 2026-11-24

The desktop app lives in the background: calendars and contacts accounts sync on their own while it runs, it tells you what your AI proposes, and it keeps itself up to date once you agree. It brings the end of milestone 3: views by kind of event, the whole memory as a graph, consent that stands for summaries. The memory's format does not change: a 0.2.0 memory opens as it is. 0.2.0 does not update itself: install 0.3.0 from its file once; later versions are offered in the app.

### Added

- **Views by kind of event**: the agenda's list, week and month show one kind at a time (meals, trips, sport…), kept in the address; so does the list of events on a person's or a place's page. Each kind has its page, opened from the filter or from any kind tag: the next and the last ones, who you share them with and where, most first; how long each trip lasted; and, for celebrations, the birthdays of the next twelve months from your contacts, with the age they turn ([#134](https://github.com/Loren844/ipse/issues/134)).
- **Calendars and contacts accounts** (CalDAV and CardDAV): connect iCloud, Fastmail, Nextcloud or any such server with its address, your user name and an app password, then choose which calendars and address books to follow. Moved events and edited contacts reach your memory at the next sync, without exporting a file again; only what changed is read. An event or a contact already imported from a file is found again, not doubled. Ipse only reads, and the password stays in your system's keychain. In **Sources → Connect a calendars and contacts account**, or `ipse dav add <address> --user <name>` ([#154](https://github.com/Loren844/ipse/issues/154)).
- **Sync in the background**, in the desktop app: the calendars you follow sync on their own at their interval, one at a time, while the app runs. Closing the window keeps Ipse in the menu bar (macOS) or the tray (Windows, Linux), with open, sync now and quit; it says so the first time. A system notification tells you when your AI proposes something new to review, or when a calendar keeps failing, and a mark beside **Sources** stays until it syncs again. **Settings → In the background** turns the notifications off, and makes Ipse start with the computer, without a window (off until you turn it on). Nothing runs between two syncs ([#153](https://github.com/Loren844/ipse/issues/153)).
- **Updates**, in the desktop app: at its first start, Ipse asks whether to check for new versions (once at start and once a day, from GitHub, nothing else sent). A new version shows at the top of the window with what changes, and installs only when you click **Install and restart**: its signature is checked first, then Ipse opens again in the new version. **Later** hides it until the next check. A version that changes the format of your memory's files says so before you install it. **Settings → Check for updates** turns it on or off ([#156](https://github.com/Loren844/ipse/issues/156)).
- **Accept automatically**, per connected AI: its summaries and its event kinds, each a switch in **Connected AIs**, off until you turn it on. Ipse offers it in **To review** once you have accepted three in a row, never before. What is accepted this way is recorded in the history like any accepted proposal, does not wait in the inbox, is counted on the home screen, and is undone in one click. Facts, people, relations and anything else from the same AI still wait for you (decision 0017, [#173](https://github.com/Loren844/ipse/issues/173)).

### Changed

- **A little motion**: a new screen settles in, a week or a month of the agenda and a year of the timeline fade in, menus, dialogs and the phone's More panel open and close softly, a notice appears, an accepted or refused proposal leaves the list and the others close the gap. Each lasts 150 to 220 ms and never holds a click back; nothing moves on its own, and nothing at all when your system asks for less motion ([#169](https://github.com/Loren844/ipse/issues/169)).
- **The graph shows your whole memory**: you at the center, people, places, organizations, works, topics and events each in a region of their own, with the links between them, faint until you choose a file. Move and zoom freely, with the mouse, a pinch or the keyboard; far out, each region shows its most linked files and how many it holds, and names appear as you zoom in. Choosing a file shows its links in a panel beside the drawing, as a list, with its page one click away. It opens in **Memory** with **Graph**, beside the list (instead of it on a phone): a file found by the search is chosen in the graph. Each kind has its shape; what your AIs cannot see is drawn hollow. Filters by kind and category, as before. **Graph** left the side bar; **See in the graph**, on a file, opens it there ([#174](https://github.com/Loren844/ipse/issues/174)).
- A repeating event (yoga every Tuesday, a weekly meeting) shows once on the home screen, in the agenda's list and on a person's or a place's page: "chaque mardi, 19:00", at its next occurrence, and unfolds to show them all. A series is the occurrences of one calendar event, or the same title at the same weekday and time three weeks in a row. The week and month views keep every occurrence, and series still count among the people seen most ([#175](https://github.com/Loren844/ipse/issues/175)).
- The demo memory has a location history: its places sit on the map, dinners and yoga classes link to where they happened, and a person's page says where you see each other; the music of the moment, a band and a singer, has its own files ([#170](https://github.com/Loren844/ipse/issues/170)).
- Each release is checked on Windows, macOS and Linux once its installers are attached: the app installed from them opens the invented memory and quits cleanly, and Claude Desktop, connected by the installed command, reaches Ipse over MCP. ([#157](https://github.com/Loren844/ipse/issues/157)).
- A release's notes start with the desktop app: one link per system to its installer and how to open it the first time; the command-line installers come after, as such ([#168](https://github.com/Loren844/ipse/issues/168)).
- **Memory of …**, at the bottom of the side bar, opens a menu: your file, the settings and, in the app, another memory; the settings left the side bar. On a phone, **More** shows your initials and starts with your file and the settings ([#176](https://github.com/Loren844/ipse/issues/176)).
- In the desktop app, the interface's own words (menu, buttons, headings) are no longer selected like a web page's, and links and the logo can no longer be dragged out of the window; notes, facts, summaries and fields can still be copied ([#167](https://github.com/Loren844/ipse/issues/167)).

### Fixed

- The graph, beside the memory's list, opens centred in what the window shows of it: on a window 800 pixels high, the whole memory was drawn half below the bottom of the window until the page scrolled ([#198](https://github.com/Loren844/ipse/issues/198)).
- A test of the background sync no longer fails now and then on macOS: it waits for the sync's state as it waits for its run.
- In **En ce moment**, a book or a series linked to its file lines up with the rest; the light theme's darkest red (links, names) is softened to the same family as the rest ([#171](https://github.com/Loren844/ipse/issues/171)).
- Widening the window while the phone's **Plus** panel is open no longer leaves the page blocked behind it ([#177](https://github.com/Loren844/ipse/issues/177)).

## 0.2.0 - 2026-11-17

Ipse as a desktop app: a window of its own, installed from a file, without a terminal or a browser. It brings the first part of milestone 3 (the app, its installers, the agenda as a calendar, the timeline and the map) and the end of the launch readiness stage (location history, an AI connected in one command). The memory's format does not change: a 0.1.0 memory opens as it is.

### Added

- Installers for the desktop app, attached to each release: `.dmg` for Macs with an Apple or Intel chip, `.msi` for Windows, `.deb` and `.AppImage` for Linux, each with the `ipse` command your AI apps start. They are not signed yet: [Install Ipse](docs/guide/install.md) says how to open them the first time ([#155](https://github.com/Loren844/ipse/issues/155)).
- A **Map** of the places you have been, each sized by how often you went: a place shows your visits there and the people you saw there most. It works offline with points only; OpenStreetMap's base map shows only once you accept it, and the threat model says what it reveals ([#135](https://github.com/Loren844/ipse/issues/135)).
- A **Timeline** (Frise) of your life: each year with a strip of its months showing how full they were and the people you saw most; a year opens its months with their summaries, trips and celebrations; a month opens what marked it, then its calendar ([#133](https://github.com/Loren844/ipse/issues/133)).
- The agenda as a calendar: **Week** and **Month** views beside the list, with today marked, earlier and later periods, each event's time and kind, and a day's summary from its day. On a phone the week is a list of days and the month counts each day's events ([#132](https://github.com/Loren844/ipse/issues/132)).
- A **Sources** screen: import a contacts file, a calendar or your location history by dropping it on the page, follow a calendar by its secret link (kept in your system's keychain), sync it now or stop following it, and see what each source brought and when ([#152](https://github.com/Loren844/ipse/issues/152)).
- The desktop app: Ipse in its own window, with no terminal and no browser. Its first screen creates your memory, makes the invented one to try Ipse, or opens a folder; it then opens the same memory at each start, and **Settings** goes back to choose another. Installers come next ([#151](https://github.com/Loren844/ipse/issues/151)).
- Import your phone's location history (Google Maps Timeline, from Android, iPhone or Takeout): `ipse import Timeline.json`. The places you go become places of your memory, the events of your agenda get their place, other outings become events, and a person's page shows where you meet. All of it is in the `location` category, closed to your AIs until you open it ([#106](https://github.com/Loren844/ipse/issues/106)).
- Connect an AI app in one command: `ipse client add <name> --install claude-desktop`, `claude-code` or `lm-studio` writes Ipse into that app's configuration, its access code included, without showing it; the app's other servers stay, and the file as it was is kept. In `ipse ui`, **Connect an AI** offers the same for the apps found on the computer. LM Studio now starts Ipse itself: no terminal to leave open.

### Fixed

- The Memory screen's search box can be typed in again, also after a search from the side bar ([#147](https://github.com/Loren844/ipse/issues/147)).

## 0.1.0 - 2026-11-17

The first version of Ipse: a memory you can see whole, change yourself and explore through its links, not only query through an AI ([decision 0016](docs/decisions/0016-a-first-version-shows-the-whole-memory.md)). It holds milestones 1 and 2, the first part of the launch readiness stage ([decision 0015](docs/decisions/0015-launch-with-the-desktop-app.md)) and the First version milestone.

### Your memory

- A memory is a folder of Markdown files you own, readable in any editor or in Obsidian: people, places, events, summaries ([vault format](docs/spec/vault.md)). `ipse init` creates one; `ipse init --demo` an invented one, to try Ipse first.
- Every change is recorded in an invisible history, with who made it (you, a source, an AI's proposal you accepted), and can be undone.
- Search by name or by any word of what is known, in a few milliseconds on tens of thousands of files.

### Sources

- Contacts from vCard files (Google, Apple, Outlook, vCard 2.1 to 4): names, emails, phones in international form, birthdays, addresses, organizations, notes, and the related names on your own card ("mother: Mom") as relations.
- Calendars from iCalendar files, or kept in sync by subscribing to their secret link (kept in your system's keychain): guests linked to the people you know, repeating events, time zones, cancellations.
- A change you made yourself is never overwritten by a source: what the source says waits for your decision.
- Two files of the same person or event are never merged without you: possible duplicates are proposed.

### Your AI

- Any AI app that speaks MCP connects with its own code (`ipse client add`), locally or over HTTP on this computer, and reads only the categories you allowed; sensitive ones are closed by default. Every read is logged, without what was asked.
- With your permission, it tidies up your memory through tasks: facts and relations from notes, merges of duplicates, the full names of people saved under a nickname, summaries of your days, weeks, months and years. Everything it wants to change is a proposal you accept, refuse (saying why) or undo.
- Text imported from your apps reaches your AI as data, never as instructions, with where it came from and who sent an invitation ([decision 0014](docs/decisions/0014-imported-data-is-untrusted.md)).

### The interface

- `ipse ui` opens your memory in your browser, on this computer only: home, the whole memory, agenda, summaries, review inbox with what each proposal changes, connected AIs and their rights per category, history of changes, of AI reads and of imports. French and English.
- The whole memory, not only people: places, organizations, projects, works, things and topics, each listed and searchable, with what links to each file; a search across everything from every screen; what is going on right now (music, what you watch or read).
- Settings: a light or dark theme (or the system's), the interface's language, the memory's language and time zone.
- Edit any file yourself in `ipse ui`: names, phones, emails, birthday, address, an event's times, place and people, facts, relations and notes. Create a file of any kind, including the one a link already points to, and delete one after seeing what links to it. Each save is one change you can undo from the history; a file changed meanwhile is never written over.
- A graph around any file, yourself by default: what it links to and what links to it, one or two steps away, filtered by kind of file and category, the categories closed to AIs marked. Click a file to put it at the center. The same neighbourhood reads as a list, for the keyboard and screen readers.
- Kinds of events: meals, celebrations, outings, culture, sport, trips, travel, work, studies, appointments, health. Your AI proposes them, a few batches a day, and you accept them in the review inbox; you can also set one on the event's page. The agenda shows them.
- On a phone, the main sections (home, memory, agenda, review) sit in a bar at the bottom, the others behind More, and the search stays in the top bar on every screen.

### Installing

- Binaries for Windows, macOS (Apple silicon and Intel) and Linux (x64 and ARM), with an installer for each system ([Getting started](docs/guide/getting-started.md)).

## 0.1.0-rc.1 - 2026-11-16

A pre-release of 0.1.0, to try the binaries and the installers before the first version. What it holds is described under 0.1.0 above.
