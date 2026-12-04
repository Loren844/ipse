"""The Ipse connector protocol, version 1, for connectors written in Python.

Copy this file beside your connector and leave it as it is: it keeps the order and the
rules of the protocol (docs/spec/connectors.md in the Ipse repository) so that your
connector only says what it reads. Standard library only.

    from ipse_connector import Session

    def read(session):
        for row in ...:
            session.send({"kind": "calendar.event", "op": "upsert", ...})
        return {"complete": False}

    Session.run(read, connector="my-connector", version="0.1.0")

What it does for you:
- answers `hello` with `ready`, waits for `start`;
- groups records into batches of at most 1 000, keeps at most 4 waiting for `ack`;
- sends `done` with the counts, then waits for `bye`;
- turns an exception into an `error` the person can read, never with its details.
"""

import json
import sys

PROTOCOL = 1
MAX_RECORDS = 1000
MAX_IN_FLIGHT = 4


class Failure(Exception):
    """Raise it to stop with an `error` (docs/spec/connectors.md, section 5.9).

    `code` is one of rate_limited, unavailable, auth, bad_input, internal. `message` is
    for the person, in `session.language`, and never holds personal data.
    """

    def __init__(self, code, message, retry_after=None):
        super().__init__(message)
        self.code = code
        self.message = message
        self.retry_after = retry_after


class Need(Exception):
    """Raise it when the person must act: what is reauth, file or config (section 5.7)."""

    def __init__(self, what, message, url=None):
        super().__init__(message)
        self.what = what
        self.message = message
        self.url = url


class Session:
    """One session with the core, on standard input and output."""

    def __init__(self, connector, version, stdin=sys.stdin, stdout=sys.stdout):
        # The protocol is UTF-8 with LF line ends: on Windows, Python would
        # otherwise write the system code page (cp1252) and CRLF.
        for stream in (stdin, stdout):
            if hasattr(stream, "reconfigure"):
                stream.reconfigure(encoding="utf-8", newline="\n")
        self._in = stdin
        self._out = stdout
        self._connector = connector
        self._version = version
        self._records = []
        self._seq = 0
        self._waiting = set()
        self._counts = {"upserts": 0, "deletes": 0, "observes": 0}
        self.hello = {}
        self.full = False
        self.bye = False

    # What the core said in `hello`.
    @property
    def mode(self):
        return self.hello.get("mode")

    @property
    def language(self):
        return self.hello.get("language", "en")

    @property
    def time_zone(self):
        return self.hello.get("time_zone", "UTC")

    @property
    def cursor(self):
        return self.hello.get("cursor")

    @property
    def config(self):
        return self.hello.get("config") or {}

    @property
    def secrets(self):
        return self.hello.get("secrets") or {}

    @property
    def files(self):
        return self.hello.get("files") or []

    @classmethod
    def run(cls, read, connector, version):
        """Runs `read(session)` inside a whole session, then exits."""
        session = cls(connector, version)
        session._open()
        try:
            summary = read(session) or {}
            session.flush(summary.pop("cursor", None))
            session._wait_all()
            done = dict(session._counts)
            if summary.get("complete"):
                done["complete"] = True
            session._write({"type": "done", "summary": done})
        except Failure as failure:
            message = {"type": "error", "code": failure.code, "message": failure.message}
            if failure.retry_after:
                message["retry_after"] = failure.retry_after
            session._write(message)
        except Need as need:
            message = {"type": "need", "what": need.what, "message": need.message}
            if need.url:
                message["url"] = need.url
            session._write(message)
        except Exception as error:  # noqa: BLE001 - a bug in the connector
            # The type only: the message of an exception may quote the person's data.
            log(f"internal error: {type(error).__name__}")
            session._write({
                "type": "error",
                "code": "internal",
                "message": "The connector failed. Nothing already imported is lost.",
            })
        session._wait_bye()

    def send(self, record):
        """Queues one record; sends a batch every 1 000."""
        self._records.append(record)
        op = record.get("op")
        if op in ("upsert", "delete", "observe"):
            self._counts[op + "s"] += 1
        if len(self._records) >= MAX_RECORDS:
            self.flush()

    def flush(self, cursor=None):
        """Sends the records queued so far, with the cursor to resume from after them."""
        if not self._records and cursor is None:
            return
        while len(self._waiting) >= MAX_IN_FLIGHT:
            self._read_ack()
        self._seq += 1
        batch = {"type": "batch", "seq": self._seq, "records": self._records}
        if cursor is not None:
            batch["cursor"] = cursor
        self._write(batch)
        self._waiting.add(self._seq)
        self._records = []

    def progress(self, done, total=None, message=None):
        """Tells the person how far along it is."""
        update = {"type": "progress", "done": done}
        if total is not None:
            update["total"] = total
        if message:
            update["message"] = message
        self._write(update)

    # The protocol's order.
    def _open(self):
        self.hello = self._read()
        if self.hello.get("type") != "hello":
            raise SystemExit("expected hello")
        if self.hello.get("protocol") != PROTOCOL:
            self._write({
                "type": "error",
                "code": "unsupported_protocol",
                "message": "This connector speaks protocol 1.",
            })
            raise SystemExit(1)
        self._write({
            "type": "ready",
            "protocol": PROTOCOL,
            "connector": self._connector,
            "version": self._version,
        })
        start = self._read()
        if start.get("type") == "bye":
            raise SystemExit(0)
        self.full = bool(start.get("full"))

    def _read_ack(self):
        message = self._read()
        kind = message.get("type")
        if kind == "ack":
            self._waiting.discard(message.get("seq"))
            rejected = message.get("rejected") or []
            if rejected:
                log(f"batch {message.get('seq')}: {len(rejected)} records rejected")
        elif kind == "bye":
            self.bye = True
            raise SystemExit(0)

    def _wait_all(self):
        while self._waiting:
            self._read_ack()

    def _wait_bye(self):
        while not self.bye:
            line = self._in.readline()
            if not line:
                return
            if json.loads(line).get("type") == "bye":
                return

    def _read(self):
        line = self._in.readline()
        if not line:
            raise SystemExit(0)
        return json.loads(line)

    def _write(self, message):
        try:
            self._out.write(json.dumps(message, ensure_ascii=False, separators=(",", ":")))
            self._out.write("\n")
            self._out.flush()
        except (BrokenPipeError, ValueError):
            # The core is gone: nothing left to say to it.
            raise SystemExit(0) from None


def log(text):
    """Writes a line for diagnosis on standard error. Never personal data."""
    print(text, file=sys.stderr, flush=True)
