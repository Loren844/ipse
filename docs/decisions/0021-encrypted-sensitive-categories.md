# 0021 — Encrypting sensitive categories, by choice

- **Status:** Accepted
- **Date:** 2026-11-29
- **Refines:** 0009 (encryption: disk and keychain)
- **Cites:** the rights spec (`docs/spec/rights.md`), the vault spec (`docs/spec/vault.md`), the threat model (`docs/guide/threat-model.md`), decision 0019 (home server)

## Context

Decision 0009 keeps every file in plain Markdown and leaves protection at rest to the disk's encryption, with an encrypted memory "after 1.0", because encrypted files can no longer be read or edited in Obsidian. Disk encryption protects a computer that is off or stolen; it does not protect a copy: a backup on a USB drive, a cloud sync folder, an export (#267), the folder of a NAS another person can open. For most of the memory (people, agenda, media) that trade-off is right. For a few categories it is not: where the person has been (`location`), their home, their health, their private notes.

Issue #278 asks for a middle way: encrypt only what is most sensitive, chosen by the owner, and keep the rest readable.

## Decision

### What is encrypted

- **The person chooses, category by category**, on the categories of **Connected AIs** (**IA connectées**) or with `ipse category encrypt <name>` / `decrypt <name>`. It is offered for **sensitive** categories only: the four built in (`location`, `home`, `health`, `private`) and any the person declared sensitive. Nothing is encrypted by default.
- **Every file of an encrypted category** is encrypted, whatever its type: entities, events, summaries, notes of the day. A file that moves into the category is encrypted at its next write; one that leaves it is written in clear.
- **The raw journal** (`journal/`) of a source whose files all land in an encrypted category (the location history of Home Assistant or Google Timeline) is encrypted too, record by record: each line of a month is its record encrypted on its own (`age:` then base64), so that a month still grows one line at a time and is sealed as before. A source that writes into several categories keeps its journal in clear: the guide says so where the person turns encryption on.
- **Not in scope:** encrypting the whole memory, the file names, or the categories that are not sensitive.

### The file's shape

- A file keeps its **path and its name** (`places/home.md`, `people/dr-martin.md`): links, `ipse check` and Obsidian's file list keep working. **The name of a file is therefore not hidden**; the guide says so, and suggests a neutral name for a file whose name itself is sensitive.
- It stays a **Markdown file** with a short front matter in clear and the rest in one block:

  ```markdown
  ---
  id: 01jc…
  type: place
  category: home
  encrypted: age
  ---
  This file is encrypted by Ipse (category Home). Open it in Ipse to read it.

  -----BEGIN AGE ENCRYPTED FILE-----
  …
  -----END AGE ENCRYPTED FILE-----
  ```

- **Only `id`, `type`, `category` and `encrypted` stay in clear**: enough for rights to be checked and links by id to resolve without the key, nothing about the content. The encrypted block holds the **whole original file**, front matter included.
- **Obsidian shows that stub**: one sentence in the vault's language, then the armoured block. Editing it there breaks nothing that Ipse cannot see: a file that no longer decrypts is reported by `ipse check` and left untouched (vault spec, section 9), its last good version in the history.

### The key

- **[age](https://age-encryption.org/v1)**, X25519, with the `age` crate (the library of `rage`, MIT or Apache-2.0): a small, audited format with no options to get wrong, readable by the standard `age` command if Ipse ever disappears.
- **One key per memory**, made the first time a category is encrypted, kept in the **system keychain** (decision 0009), under the memory's id. On a server, in the secrets file (decision 0019).
- **A recovery phrase** is shown once at that moment: the key itself in 24 words. Ipse asks for three of them back before it encrypts anything, then never shows the phrase again. It is the only way to open the encrypted files on another computer, from a backup, or after the keychain is lost. **Ipse cannot recover a lost phrase**, and says so in those words.
- **Another computer** that opens the memory (a synced folder, an unzipped export, a restored backup) finds no key in its keychain: the first screen asks for the recovery phrase once, then keeps the key there. Until it is given, the encrypted files show as **locked** (their type and category, nothing else) and everything else works.

### Index, search, AIs, history

- **Ipse decrypts in memory only.** No decrypted copy is written to disk, the temporary folder included.
- **The search index** keeps encrypted files out of `.ipse/index/search.bin`: their entries are saved in `.ipse/index/sealed.bin`, encrypted with the same key, and read back at start. Without the key, search simply does not find them.
- **AIs:** nothing changes. An AI allowed to read `health` reads it in clear through MCP, as today: encryption protects copies at rest, not what the person chose to share (`rights.md`). Online AIs still send what they read to their maker (decision 0010); the guide says it again where encryption is turned on.
- **History:** turning encryption on or off is **one change of the history**, named as such ("Encrypt Health", "Decrypt Health"), and can be undone from **History** as any other. **Earlier versions in the history stay in clear**: git keeps what was written before. Ipse says so when encryption is turned on and offers, as a separate and explicit step, to **forget the history of that category** (its files' earlier versions rewritten out of `.git`), with a warning that it cannot be undone. It never does so by itself.

### Backups, export, a memory elsewhere

- **Backups and the export (#267)** carry encrypted files as they are: safe to keep anywhere, useless without the recovery phrase. The export's message says which categories are encrypted and that the phrase will be needed. The keychain's key is never in the export.
- **A memory on a server** (decision 0019) keeps its key in the server's secrets file: the files of its `vault/` volume and their backups are protected; the server itself, running, reads them. The desktop app opening that memory (#317) needs no key: the server decrypts.
- **Ipse's own command, `ipse decrypt --all --to <folder>`**, writes a fully decrypted copy for the person who leaves Ipse, given the recovery phrase.

## Consequences

- The promise "readable without Ipse" holds for everything but the categories the person chose to encrypt, which stay readable with the standard `age` tool and the recovery phrase.
- A lost recovery phrase on a lost computer means the encrypted categories are gone; the rest of the memory is not. The interface says it before and after.
- Editing encrypted files outside Ipse is no longer possible; Ipse's own editor, in the interface, is the way.
- Opening the memory is slower by the decryption of those files and their sealed index; a benchmark in `benches/` measures it on 10 000 encrypted files.
- New dependencies: the `age` crate and a word list for the recovery phrase (BIP-39's English list, public domain).
- The vault spec (sections 2 and 9), the rights spec, the threat model and the guides are updated with the implementation.

## The owner's answers

Settled on 2026-11-30.

1. **Stub or hidden:** files stay `.md`, with the stub Obsidian shows.
2. **The old history in clear:** offered to forget, as a separate and explicit step that cannot be undone; never done by itself.
3. **The raw journal of a location source:** encrypted with its category.
