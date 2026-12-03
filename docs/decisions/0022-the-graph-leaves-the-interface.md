# 0022 — The graph leaves the interface

- **Status:** Accepted
- **Date:** 2026-12-03
- **Refines:** 0016 (a first version shows the whole memory), item 4

## Context

Decision 0016 gave the first version a graph view around any file (#130, #174, #213). The view around someone (#244) then became the way to explore around a file: it says what the links are (events, places, reminders, notes), where the graph only showed that they exist. The graph stayed one click away, behind a button on that view and on an event. Before the launch, the owner found it confusing to keep two ways of showing the same thing, and asked for it to go (#358).

## Decision

- **The interface no longer has a graph.** Its screen, its drawing and its `GET /api/graph` endpoint are removed. An old address to it around a file (`/memory?graph=1&id=…`) leads to the view around that file.
- **The view around someone is the one way to explore around a file**, reached from the file's page when it has something to show.
- **The index's graph stays in the core**, for what AIs are given (#335).

## Consequences

- One less screen to keep up, test and explain before the launch.
- Obsidian, which opens the memory as it is, still draws its own graph for those who want one (`docs/guide/obsidian.md`).
