# Install Ipse

Ipse is a desktop app for macOS, Windows and Linux. Download it from the [latest release](https://github.com/Loren844/ipse/releases/latest): under **Assets**, the file for your system.

| System | File |
| --- | --- |
| Mac with an Apple chip (M1 and later) | `Ipse-<version>-macos-apple-silicon.dmg` |
| Mac with an Intel chip | `Ipse-<version>-macos-intel.dmg` |
| Windows 10 or 11 | `Ipse-<version>-windows-x64.msi` |
| Linux (Debian, Ubuntu) | `Ipse-<version>-linux-x64.deb` |
| Linux (others) | `Ipse-<version>-linux-x64.AppImage` |

The app comes with the `ipse` command, which your AI apps start to read your memory: **Connect an AI** in the app sets them up.

## macOS

1. Open the `.dmg` and drag **Ipse** to **Applications**.
2. Open Ipse from Applications. The first time, macOS may say it cannot check Ipse for malicious software: Ipse is not yet signed with an Apple Developer certificate.
3. Open **System Settings → Privacy & Security**, scroll to the message about Ipse, and click **Open Anyway**, then confirm. macOS remembers it: the next times, Ipse opens directly.

## Windows

1. Open the `.msi`. If Windows says **Windows protected your PC**, click **More info**, then **Run anyway**: the installer is not yet signed with a code signing certificate.
2. Follow the installer; Ipse is then in the Start menu.

## Linux

- **Debian, Ubuntu**: `sudo apt install ./Ipse-<version>-linux-x64.deb`. Ipse is then among your applications, and `ipse` is on your path.
- **Other distributions**: make the AppImage executable (`chmod +x Ipse-*.AppImage`) and open it.

## The first time

Ipse asks what to open: **Create my memory** (a new folder in your name), **Try it with an invented memory**, **Open an existing memory** (a folder Ipse already made), or **Open a memory on a server** ([Ipse on a home server](self-hosting.md)). It opens the same memory at each start; **Settings → Open or create another memory** goes back to that choice. Then [bring in your contacts and your calendar](getting-started.md#3-bring-in-your-contacts-and-your-calendar) from **Sources**, and [connect your AI](getting-started.md#4-connect-your-ai).

Closing the window does not quit Ipse: it stays in the menu bar (macOS) or the tray (Windows, Linux), near the clock, and keeps the calendars you follow up to date ([Keep your calendar in sync](calendar.md)). Its icon's menu opens the window again, syncs now, or quits Ipse. On Linux, the tray needs `libayatana-appindicator3-1`, which the `.deb` installs; on a desktop without a tray, closing the window quits Ipse.

## Back up your memory

Your memory is a folder of plain files: back it up as any folder, with Time Machine or File History, or sync it with Syncthing.

- **What not to sync:** the search index (`.ipse/index/`), which Ipse rebuilds, and the lock `.ipse/write.lock`, which belongs to the computer that holds it. With Syncthing, list both in the folder's `.stignore`. Open a synced memory on one computer at a time: two copies of Ipse writing at once make a sync conflict, which Syncthing keeps as a second file for you to sort out.
- **With `git`:** your memory already is a repository, which keeps its history. Push it to a private remote of yours. Its `.gitignore` leaves out the index and the raw journal (`journal/`, what your sources brought back as it came), so a `git` copy holds your memory but not that journal: keep a copy of the whole folder with another backup too.

For a copy in one file, **Settings → Your memory → Export as .zip** saves the folder and its history, without the index, where you choose; `ipse export memory.zip` does the same from a terminal. Unzip it and open the folder with **Open an existing memory** to find your memory as it was.

The secrets of your sources (calendar links, app passwords, tokens) are in your system's keychain, not in the memory, so not in the export either: where you open it, connect those sources again. The export lists them.

## New versions

At its first start, Ipse asks whether to check for new versions; **Settings → Check for updates** changes it later. When it checks, it asks GitHub once at start and once a day, and nothing else ([threat model](threat-model.md)). A new version shows at the top of the window with what changes: **Install and restart** downloads it, checks its signature, installs it and opens it again; **Later** hides it until the next check. If a new version changes the format of your memory's files, Ipse says so before you install it. On Windows the installer shows its progress; on Linux, an app installed from the `.deb` asks for your password to update.

## Uninstall

- **macOS**: drag Ipse from Applications to the Bin.
- **Windows**: Settings → Apps → Ipse → Uninstall.
- **Linux**: `sudo apt remove ipse`, or delete the AppImage.

Your memory stays where it is: it is a folder of your files, which uninstalling never touches. Delete it yourself if you no longer want it.

## Without the app

The `ipse` command alone, for servers or the terminal, installs with one line: see [Getting started](getting-started.md).
