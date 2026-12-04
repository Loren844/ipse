# Architecture decisions

One file per structuring choice, numbered in order. A decision is never edited to change its meaning: a new decision supersedes it and both files say so.

Each file has: **Status** (proposed, accepted, superseded), **Date**, **Context**, **Decision**, **Consequences**.

| # | Decision | Status |
| --- | --- | --- |
| [0001](0001-rust-core-tauri-desktop.md) | Rust core, Tauri desktop, performance first | Accepted |
| [0002](0002-connectors-as-processes.md) | Connectors run as separate processes | Accepted |
| [0003](0003-apache-2-license.md) | Apache License 2.0 | Accepted |
| [0004](0004-model-independence.md) | Any LLM, local or online | Superseded by 0010 |
| [0005](0005-write-rule.md) | Who writes to the memory | Accepted |
| [0006](0006-first-sources.md) | First sources: calendar, contacts, location | Accepted |
| [0007](0007-simple-to-pick-up.md) | Simple to pick up | Accepted |
| [0008](0008-automation-within-the-rules.md) | Automatic, within the rules | Accepted |
| [0009](0009-encryption.md) | Encryption: disk and keychain | Accepted |
| [0010](0010-the-person-s-ai-does-the-work.md) | The person's own AI does the work | Accepted |
| [0011](0011-no-silent-merge.md) | People and events are never merged silently | Accepted |
| [0012](0012-local-web-interface.md) | The interface is a local web app, packaged with Tauri later | Accepted |
| [0013](0013-interface-framework.md) | The interface is written with Svelte | Accepted |
| [0014](0014-imported-data-is-untrusted.md) | Imported data is untrusted | Accepted |
| [0015](0015-launch-with-the-desktop-app.md) | Get ready to launch, then launch with the desktop app | Accepted |
| [0016](0016-a-first-version-shows-the-whole-memory.md) | A first version shows the whole memory | Accepted |
| [0017](0017-standing-consent.md) | Standing consent for low-risk changes | Accepted |
| [0018](0018-standing-consent-for-new-files.md) | Standing consent for new files | Accepted |
| [0019](0019-reached-from-the-network.md) | Reached from the network, for a home server | Accepted |
| [0020](0020-reached-from-claude-ai.md) | Reached from claude.ai, over OAuth | Accepted |
| [0021](0021-encrypted-sensitive-categories.md) | Encrypting sensitive categories, by choice | Accepted |
| [0022](0022-the-graph-leaves-the-interface.md) | The graph leaves the interface | Accepted |
