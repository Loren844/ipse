#!/usr/bin/env python3
"""Events from a spreadsheet: an example Ipse connector, to copy and change.

It imports a .csv file with one event per row into Ipse, as `calendar.event` records,
which Ipse turns into files in `events/`. Replace `read` with what your source gives;
leave `ipse_connector.py` as it is.

Columns, by name in the first row: title and start are needed; end, location,
description and id are optional.

- start and end: 2026-11-14 for a whole day, or 2026-11-14T20:00 (in the time zone
  of the memory) or 2026-11-14T20:00:00+01:00.
- id: the event's id in your source. Without it, the id is made from the title and the
  start, so importing the same file twice gives the same ids.
"""

import csv
import hashlib
from datetime import date, datetime, timezone
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

from ipse_connector import Failure, Session, log

ID = "csv-events"
VERSION = "0.1.0"
KIND = "calendar.event"


def read(session):
    total = 0
    for path in session.files:
        total += read_file(session, path)
    session.progress(total, total, message=f"{total} events read")
    # A file is never the whole source: importing it removes nothing.
    return {"complete": False}


def read_file(session, path):
    zone = time_zone(session.time_zone)
    try:
        with open(path, newline="", encoding="utf-8-sig") as file:
            rows = csv.DictReader(file)
            if not rows.fieldnames or not {"title", "start"} <= set(rows.fieldnames):
                raise Failure("bad_input", "The file needs a first row naming the columns, with at least title and start.")
            count = 0
            for number, row in enumerate(rows, start=2):
                event = event_of(row, zone)
                if event is None:
                    # The line number only: never the row itself, which is the person's data.
                    log(f"line {number} skipped: no title or no start that can be read")
                    continue
                session.send(event)
                count += 1
            return count
    except UnicodeDecodeError:
        raise Failure("bad_input", "The file is not text in UTF-8.") from None
    except OSError:
        raise Failure("bad_input", "The file cannot be read.") from None


def event_of(row, zone):
    """The record of one row, or None when the row cannot be an event."""
    title = (row.get("title") or "").strip()
    start = when(row.get("start"), zone)
    if not title or start is None:
        return None
    data = {"title": title, "start": start}
    end = when(row.get("end"), zone)
    if end is not None:
        data["end"] = end
    for field in ("location", "description"):
        value = (row.get(field) or "").strip()
        if value:
            data[field] = value
    external_id = (row.get("id") or "").strip() or made_id(title, start)
    return {
        "kind": KIND,
        "op": "upsert",
        "external_id": external_id,
        "observed_at": observed_at(start),
        "data": data,
    }


def time_zone(name):
    """The memory's time zone; None for the computer's own when Python does not know
    it (on Windows, without the tzdata package)."""
    try:
        return ZoneInfo(name)
    except (ZoneInfoNotFoundError, ValueError):
        log("time zone not found: times without an offset are read in the computer's")
        return None


def when(text, zone):
    """A date (YYYY-MM-DD) or an RFC 3339 time with its offset, or None."""
    text = (text or "").strip()
    if not text:
        return None
    try:
        if len(text) == 10:
            return date.fromisoformat(text).isoformat()
        moment = datetime.fromisoformat(text)
    except ValueError:
        return None
    if moment.tzinfo is None:
        moment = moment.replace(tzinfo=zone) if zone else moment.astimezone()
    return moment.isoformat()


def made_id(title, start):
    """A stable id from what the row says, for rows without one."""
    return "csv:" + hashlib.sha256(f"{title}\n{start}".encode()).hexdigest()[:24]


def observed_at(start):
    """When the fact was true at the source, in UTC: the event's start."""
    if len(start) == 10:
        return start + "T00:00:00Z"
    return datetime.fromisoformat(start).astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


if __name__ == "__main__":
    Session.run(read, connector=ID, version=VERSION)
