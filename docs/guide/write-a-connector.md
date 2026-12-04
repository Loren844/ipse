# Write a connector

A connector brings one source into Ipse: a service, an app's export, a device. It is a small program of its own, in the language you like, that Ipse starts and talks to in JSON on its standard input and output ([decision 0002](../decisions/0002-connectors-as-processes.md)). You write it and keep it in your own repository; nothing in Ipse's code changes.

This page is the kit: a template to start from, the rules a connector follows, and a command that checks it.

## 1. Start from the template

[`kit/connector-template-python`](../../kit/connector-template-python) is a whole connector in Python, standard library only. It imports a `.csv` file of events, which Ipse turns into files in `events/`. Copy the folder into a new repository of yours:

| File | What to do with it |
| --- | --- |
| `connector.toml` | The manifest. Change every value. |
| `connector.py` | What your source gives: replace `read`. |
| `ipse_connector.py` | The protocol: batches, acknowledgements, errors, the end of the session. Leave it as it is. |
| `README.md` | Your connector's page, with the headings Ipse asks for. |
| `sample/` | Invented data to check the connector with. Never your own. |
| `.github/workflows/check.yml` | Runs the check on every change. |

In another language, the [protocol](../spec/connectors.md) is a dozen kinds of message, one JSON object per line: `ipse_connector.py` reads as a description of it, about 200 lines. In Rust, depend on `ipse-protocol` from this repository (`git = "https://github.com/Loren844/ipse"`): `ipse_protocol::connector::Session` does what `ipse_connector.py` does, and the built-in connectors in `crates/ipse/src/connectors/` use it.

## 2. The manifest

`connector.toml` tells Ipse what the connector is before it starts it, and the person what it can reach before they install it ([the protocol](../spec/connectors.md), section 2). What matters most:

- **`id`**: a-z, 0-9 and `-`, unique. Not the id of a connector built into Ipse.
- **`modes`**: `import` for a file the person gives (an export), `sync` for a source read on a schedule (an API), or both.
- **`rung`**: how the data is reached, from the best to the last resort ([decision 0008](../decisions/0008-automation-within-the-rules.md)): 1 an official API, 2 the device itself, 3 a relay the person runs, 4 a file export. Take the highest the source allows, and say in your README why a higher one is not possible.
- **`kinds`**: the record kinds it sends. Records of any other kind are refused.
- **`category`**: the rights category of what it brings, one of `identity`, `people`, `agenda`, `places`, `media`, `work`, `things`, `summaries`, `location`, `home`, `health`, `private`. The person decides which AI reads which category; the last four are sensitive, closed to every AI until the person opens them.
- **`[access]`**: the hosts it contacts, whether it reads the files the person picks, and the secrets Ipse keeps for it in the system's keychain. Ask for nothing more than it needs: the person reads this list before installing.

## 3. What to send

A connector sends **records**: `kind`, `op` (`upsert`, `delete` or `observe`), `external_id`, `observed_at` and `data` ([the journal](../spec/journal.md), section 3). Ipse writes them to the raw journal, never edited after, and turns the kinds it knows into files of the memory.

The kinds Ipse turns into files today, with the shape of their `data`:

| Kind | Becomes | Shape of `data` |
| --- | --- | --- |
| `calendar.event` | an event in `events/` | [Calendar](../connectors/calendar.md#records) |
| `contact.card` | a person in `people/` | [Contacts](../connectors/contacts.md) |
| `location.visit`, `location.points`, `location.place` | places and visits | [Location history](../connectors/location.md) |
| `home.presence` | stays at home and in zones | [Home Assistant](../connectors/homeassistant.md) |
| `media.watched` | films and series watched | [Jellyfin](../connectors/jellyfin.md) |
| `photos.person` | who is on the photos | [Immich](../connectors/immich.md) |

A connector that sends one of these kinds shows up in the memory at once: an export of events from any app is a `calendar.event` connector. A new kind (`media.listened`, `health.activity`…) is kept in the journal until Ipse learns to make files from it: open an issue with its shape, and it can be added.

Rules every connector follows:

- **The same item keeps the same `external_id`**, run after run: the id of the source, or a hash of what does not change. Importing the same file twice must bring nothing new.
- **`observed_at`** is when the fact was true at the source, in UTC: `2026-11-14T19:00:00Z`.
- **`done` with `complete: true`** only when the session sent every item the source holds now: Ipse then removes the items it did not send. Leave it out for a file, a part of the source, or only what changed.
- **Never log personal data**: standard error is kept for diagnosis. Write a line number, a count or an error's type, never a title, a name or a row. The same for the messages of `error` and `need`, which the person reads.
- **Secrets come in `hello`** and are never written anywhere.
- **What you read is untrusted**: a title can hold anything. Send it as it is; Ipse marks it as third-party data before an AI reads it ([decision 0014](../decisions/0014-imported-data-is-untrusted.md)).

## 4. Check it

`ipse check-connector` comes with Ipse 0.5.2 and later. The [desktop app](install.md) installs the `ipse` command beside it; without the app, [one line](getting-started.md#with-the-command-line) installs the command alone.

```sh
ipse check-connector connector.toml --file sample/events.csv
```

Ipse reads the manifest and names what is wrong in it. It then runs the connector as it would in the app, with the same clean environment and timeouts, on a throwaway memory, and runs it a second time to see that nothing comes in twice:

```text
Manifest: csv-events 0.1.0 (rung 4, import)
First run (import): done, 4 written, 0 rejected
  calendar.event: 4
Files Ipse made from it: events/ 4
Second run, on the same files: done, 0 written, 0 rejected
The connector follows the protocol.
```

- `--sync` runs it in mode `sync`, the second time from the cursor it gave.
- `--config name=value` gives it a setting; a secret named in the manifest comes from the variable `IPSE_SECRET_<NAME>` (`IPSE_SECRET_TOKEN` for `token`), never from the command line.
- `--keep ./try` keeps the memory it made: `ipse ui --vault ./try` shows it as a person would see it.

It fails, with the reason, when the connector breaks the protocol (something on standard output that is not a message, no `ready` within 10 seconds, a batch out of order), when records are refused, or when the same items come in again. The template's workflow runs it on every change.

## 5. Share it

Open an issue with the **Share a connector** form: what it reads, its rung and access, and its repository. Connectors that pass the check are listed for others to find. To use it, **Sources → A community connector** takes the folder that holds `connector.toml`, or `ipse connector add <folder>`. Ipse shows its name, author, rung and what it can reach (network, files, secrets, what it brings) with a warning that it does not come from Ipse, and installs it only once you agree. A connector that syncs runs with the others; one that reads a file gets an **Import a file** button in the list of community connectors, or `ipse import <file> --connector <id>`. If its manifest changes or its folder moves, Ipse stops running it until you add it again. `ipse connector list` and `ipse connector remove <id>` list and remove them.

To pick something to write, the [connector issues labelled `help wanted`](https://github.com/Loren844/ipse/issues?q=is%3Aopen+label%3A%22help+wanted%22) describe sources people asked for, what each gives and how to reach it.
