# Events from a spreadsheet

> An example [Ipse](https://github.com/Loren844/ipse) connector, to copy and change. Replace this README with your connector's: keep the headings, which are what Ipse asks every connector to say ([the protocol](https://github.com/Loren844/ipse/blob/main/docs/spec/connectors.md), section 8).

Imports a `.csv` file with one event per row into Ipse. Each row becomes an event in your memory, in `events/`.

| | |
| --- | --- |
| Id | `csv-events` |
| Rung (decision 0008) | 4, a file export: a spreadsheet has no API to read from. |
| Modes | `import` |
| Access | the files the person picks; no network; no secret |
| Category | `agenda` |
| Kind | `calendar.event` |

## Getting the file

Any spreadsheet saves as CSV: in Numbers, Excel or LibreOffice, File → Export → CSV, in UTF-8. The first row names the columns:

| Column | Needed | What it holds |
| --- | --- | --- |
| `title` | yes | The event's title. |
| `start` | yes | `2026-11-14` for a whole day; `2026-11-14T20:00` in the memory's time zone; or `2026-11-14T20:00:00+01:00`. |
| `end` | no | Same forms. Exclusive. |
| `location`, `description` | no | Text. |
| `id` | no | The event's id where it comes from. Without it, the id is made from the title and the start. |

## Records

One `upsert` per row, `external_id` = the `id` column, else `csv:` and a hash of the title and the start, so that importing the same file twice gives the same ids. Its `data`, fields left out when empty:

| Field | Type |
| --- | --- |
| `title` | text |
| `start`, `end` | `YYYY-MM-DD`, or RFC 3339 with offset |
| `location`, `description` | text |

Rows without a title or a start that can be read are skipped; the log says their line number, never their content.

## What it sends where

Nothing leaves the computer: it reads the file the person gives and sends its rows to Ipse, on this computer.

## Trying it

Requires Python 3.9 or later (standard library only) and Ipse 0.5.2 or later, the first version with `ipse check-connector`.

```sh
ipse check-connector connector.toml --file sample/events.csv
```

On Windows, write `"python"` instead of `"python3"` in `connector.toml`'s `command`; Python there knows time zones only with `pip install tzdata`, and without it reads times written without an offset in the computer's time zone. `--keep ./try` keeps the memory the check made, to look at it with `ipse ui --vault ./try`.

## License

Choose one: Ipse is under Apache 2.0, and any license that lets people use and share your connector works.
