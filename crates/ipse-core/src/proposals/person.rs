//! The person's own changes, made in the interface (decision 0016): checked and
//! written like a proposal's changes, by the same code, at once, as one change of the
//! history by the person. A proposal an AI made from the old text no longer applies
//! and becomes stale; a source that changes the file again proposes instead of writing
//! over the person.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use super::Proposals;
use super::apply::{self, Pending};
use super::change::{self, Change, NewRelation, existing, memory_path};
use super::key;
use crate::slug::to_file_stem;
use crate::vault::body::{Fact, Relation};
use crate::vault::{Category, DateTime, FileType, MemoryFile, Source};
use crate::{Error, Result};

/// What the person wants a file to say, from the interface's form.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Draft {
    /// The front-matter keys the form shows, with their new values (lists as arrays,
    /// `null` for none). Keys left out are not changed.
    #[serde(default)]
    pub keys: BTreeMap<String, Value>,
    /// Its facts, in order; `None` leaves them as they are.
    #[serde(default)]
    pub facts: Option<Vec<DraftFact>>,
    /// Its relations, in order; `None` leaves them as they are.
    #[serde(default)]
    pub relations: Option<Vec<NewRelation>>,
    /// Its notes, empty for none; `None` leaves them as they are.
    #[serde(default)]
    pub notes: Option<String>,
    /// The category it moves to, one of the memory's (issue #359); `None` leaves it
    /// where it is. Only the person moves a file: no proposal carries it.
    #[serde(default)]
    pub category: Option<String>,
}

/// One fact of a [`Draft`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DraftFact {
    /// Its position among the facts of the file as it was read, or `None` for a new
    /// fact.
    #[serde(default)]
    pub was: Option<usize>,
    /// What it says.
    pub text: String,
}

/// A file the person created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    /// Its path, relative to the vault, with `/`.
    pub file: String,
    /// Its identifier.
    pub id: String,
    /// The change of the history it made.
    pub change: Option<String>,
}

/// The version of the file at `path`, as the interface read it: a short hash of its
/// bytes. Saving with an older version is refused: the file changed meanwhile.
///
/// # Errors
///
/// [`Error::Io`] when the file cannot be read.
pub fn version(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|source| Error::Io {
        action: "read",
        path: path.to_owned(),
        source,
    })?;
    Ok(blake3::hash(&bytes).to_hex()[..16].to_owned())
}

/// Today in the vault's time zone, like `2026-11-28`: the start of the time it writes
/// in RFC 3339.
fn today(proposals: &Proposals<'_>) -> String {
    let now = DateTime::now(proposals.vault.settings().time_zone()).to_string();
    now.get(..10).unwrap_or_default().to_owned()
}

fn changed_meanwhile() -> Error {
    Error::Refused(
        "This file changed since you opened it: open it again to see what it says now.".to_owned(),
    )
}

impl Proposals<'_> {
    /// Writes what the person changed in `file` (relative to the vault), read at
    /// `version`, as one change of the history by the person. Returns that change;
    /// `None` when the file already said so.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] with a plain-language message when the file changed since
    /// `version`, or a value is not valid; [`Error::Io`], [`Error::Invalid`] or
    /// [`Error::History`] when the file or the history cannot be written.
    pub fn edit(&self, file: &str, version_read: &str, draft: &Draft) -> Result<Option<String>> {
        let path = memory_path(self.vault.root(), file)?;
        let mut current = existing(self.vault, file)?;
        if version(&path)? != version_read {
            return Err(changed_meanwhile());
        }
        let moved = self.moved_to(&current, draft.category.as_deref())?;
        let history = self.vault.history()?;
        let mut record = history.change(Source::Person)?;
        // Facts written in an editor may have no identifier yet: they get one first,
        // in the same change, so that each can be edited. A file that moves to another
        // category is written there first too, encrypted if that category is.
        let unnamed =
            draft.facts.is_some() && current.sections().facts.iter().any(|f| f.id.is_none());
        if unnamed || moved.is_some() {
            if let Some(category) = moved {
                let common = current.common_mut();
                common.category = category;
                common.updated = DateTime::now(self.vault.settings().time_zone());
            }
            current.write()?;
            record.touched(&path);
            current = MemoryFile::read(&path)?;
        }
        let mut changes = changes_for(&current, file, draft);
        if changes.is_empty() {
            return Ok(record.commit("Edit a file")?.map(|e| e.id));
        }
        for change in &mut changes {
            change::check(self.vault, change, &[])?;
        }
        let plan = apply::plan_changes(self.vault, &changes, None, false)?;
        if let Some(reason) = plan.preview.stale {
            return Err(Error::Refused(reason));
        }
        apply::write(self.vault, plan.files, &mut record)?;
        Ok(record.commit("Edit a file")?.map(|e| e.id))
    }

    /// The category `file` moves to when the person chose `to`; `None` when it stays
    /// where it is.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] when `to` is not one of the memory's categories.
    fn moved_to(&self, file: &MemoryFile, to: Option<&str>) -> Result<Option<Category>> {
        let Some(to) = to
            .map(str::trim)
            .filter(|t| *t != file.common().category.as_str())
        else {
            return Ok(None);
        };
        let known = crate::rights::Categories::of(self.vault.settings());
        match Category::new(to).filter(|_| known.all().contains(&to)) {
            Some(category) => Ok(Some(category)),
            None => Err(Error::Refused(format!(
                "The `category` must be one of this memory's categories: {}.",
                known.all().join(", ")
            ))),
        }
    }

    /// Writes `text` as the whole of `file` (relative to the vault), read at `version`,
    /// as one change of the history by the person (issue #142): the file as the person
    /// typed it, in Markdown. The text must read back as a memory file of the same id
    /// and type; facts without an identifier get one. Returns that change; `None` when
    /// the file already said so.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] with a plain-language message when the file changed since
    /// `version`, when the text does not read as a memory file ("Line 4: …"), or when
    /// it changes `id`, `type` or `owner`, or names a category the memory does not
    /// have; [`Error::Io`] or [`Error::History`] when the file or the history cannot be
    /// written.
    pub fn edit_text(&self, file: &str, version_read: &str, text: &str) -> Result<Option<String>> {
        let path = memory_path(self.vault.root(), file)?;
        let current = existing(self.vault, file)?;
        let kind = current.common().file_type;
        if !kind.is_entity() && kind != crate::vault::FileType::Event {
            return Err(Error::Refused(
                "Only a person, a place, an event… is edited here.".to_owned(),
            ));
        }
        if version(&path)? != version_read {
            return Err(changed_meanwhile());
        }
        let mut edited = MemoryFile::parse(&path, text).map_err(|e| match e {
            Error::Invalid { line, problem, .. } => {
                let problem = if let Some(line) = line {
                    format!("Line {line}: {problem}.")
                } else {
                    let mut chars = problem.chars();
                    let first = chars.next().map(|c| c.to_uppercase().to_string());
                    format!("{}{}.", first.unwrap_or_default(), chars.as_str())
                };
                Error::Refused(problem)
            }
            other => other,
        })?;
        let (was, now) = (current.common(), edited.common());
        if now.id != was.id {
            return Err(Error::Refused("The `id` cannot be changed.".to_owned()));
        }
        if now.file_type != was.file_type {
            return Err(Error::Refused(
                "The `type` cannot be changed: create a new file instead.".to_owned(),
            ));
        }
        if current.entity().map(|e| e.owner) != edited.entity().map(|e| e.owner) {
            return Err(Error::Refused("The `owner` cannot be changed.".to_owned()));
        }
        if now.category != was.category {
            let known = crate::rights::Categories::of(self.vault.settings());
            if !known.all().contains(&now.category.as_str()) {
                return Err(Error::Refused(format!(
                    "The `category` must be one of this memory's categories: {}.",
                    known.all().join(", ")
                )));
            }
        }
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
        let on_disk = crate::seal::open(&path, &on_disk)?;
        let typed = text
            .strip_prefix('\u{feff}')
            .unwrap_or(text)
            .replace("\r\n", "\n");
        if on_disk.replace("\r\n", "\n") == typed {
            return Ok(None);
        }
        edited.common_mut().updated =
            crate::vault::DateTime::now(self.vault.settings().time_zone());
        let history = self.vault.history()?;
        let mut record = history.change(Source::Person)?;
        if edited.write()? {
            record.touched(&path);
        }
        Ok(record.commit("Edit a file as Markdown")?.map(|e| e.id))
    }

    /// Gives the file `file`, a copy that holds another file's `id` (issue #230), an id
    /// of its own, as the person's change in one change of the history. Returns the new
    /// id.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] when `file` is not a memory file, or not such a copy (its id
    /// is its own, or it is the file kept as the one with that id); errors writing the
    /// file or the history.
    pub fn own_id(&self, file: &str) -> Result<String> {
        let path = memory_path(self.vault.root(), file)?;
        let is_copy = crate::vault::copies(self.vault.root())?
            .iter()
            .any(|c| c.path.to_string_lossy().replace('\\', "/") == file);
        if !is_copy {
            return Err(Error::Refused(format!(
                "{file} has an id of its own already."
            )));
        }
        let mut copy = MemoryFile::read(&path)?;
        let id = crate::vault::Id::generate();
        let now = crate::vault::DateTime::now(self.vault.settings().time_zone());
        let common = copy.common_mut();
        common.id = id.clone();
        common.created = now;
        common.updated = now;
        let history = self.vault.history()?;
        let mut record = history.change(Source::Person)?;
        if copy.write()? {
            record.touched(&path);
        }
        record.commit("Give a copied file an id of its own")?;
        Ok(id.to_string())
    }

    /// Creates the file `change` describes (a [`Change::Create`]) as the person's, in
    /// one change of the history. With `stem`, the file is named so when that name is
    /// free: to create the file a link already points to.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] when `change` is not a creation or is not valid; errors
    /// writing the file or the history.
    pub fn create(&self, mut change: Change, stem: Option<&str>) -> Result<Created> {
        if !matches!(change, Change::Create { .. }) {
            return Err(Error::Refused("Only a new file can be created.".to_owned()));
        }
        change::check(self.vault, &mut change, &[])?;
        if let (
            Some(stem),
            Change::Create {
                file: Some(file),
                file_type,
                ..
            },
        ) = (stem, &mut change)
            && file_type != "event"
            && to_file_stem(stem).as_deref() == Some(stem)
            && !crate::vault::naming::reserved_on_windows(stem)
        {
            let folder = file.split('/').next().unwrap_or_default().to_owned();
            let wanted = format!("{folder}/{stem}.md");
            if !self.vault.root().join(&wanted).exists() {
                *file = wanted;
            }
        }
        let rel = change.file().unwrap_or_default().to_owned();
        let plan = apply::plan_changes(self.vault, std::slice::from_ref(&change), None, false)?;
        if let Some(reason) = plan.preview.stale {
            return Err(Error::Refused(reason));
        }
        let history = self.vault.history()?;
        let mut record = history.change(Source::Person)?;
        apply::write(self.vault, plan.files, &mut record)?;
        let entry = record.commit("Create a file")?;
        let created = MemoryFile::read(self.vault.root().join(&rel))?;
        Ok(Created {
            file: rel,
            id: created.common().id.to_string(),
            change: entry.map(|e| e.id),
        })
    }

    /// Adds a quick note to `file` (relative to the vault), as one change of the history
    /// by the person (issue #277): a fact of an entity, or a line of an event's notes,
    /// that starts with today's date in the vault's time zone. No version is asked: a
    /// note adds a line and changes nothing else. Returns that change; `None` when the
    /// file already said so.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] for an empty or too long note, or a file that is neither an
    /// entity nor an event; errors writing the file or the history.
    pub fn note(&self, file: &str, text: &str) -> Result<Option<String>> {
        let text = crate::notes::one_line(text)?;
        let current = existing(self.vault, file)?;
        let line = crate::notes::dated(&today(self), &text, self.vault.settings().language());
        let mut change = if current.entity().is_some() {
            Change::AddFact {
                file: file.to_owned(),
                text: line,
            }
        } else if current.common().file_type == FileType::Event {
            let from = current.sections().notes;
            let to = match from.as_deref().map(str::trim_end) {
                Some(notes) if !notes.trim().is_empty() => format!("{notes}\n\n{line}"),
                _ => line,
            };
            Change::SetNotes {
                file: file.to_owned(),
                from,
                to: Some(to),
            }
        } else {
            return Err(Error::Refused(
                "A note goes on a person, a place, a thing or an event.".to_owned(),
            ));
        };
        change::check(self.vault, &mut change, &[])?;
        let plan = apply::plan_changes(self.vault, std::slice::from_ref(&change), None, false)?;
        if let Some(reason) = plan.preview.stale {
            return Err(Error::Refused(reason));
        }
        let history = self.vault.history()?;
        let mut record = history.change(Source::Person)?;
        apply::write(self.vault, plan.files, &mut record)?;
        Ok(record.commit("Add a note")?.map(|e| e.id))
    }

    /// Deletes `file`, read at `version`, in one change of the history by the person,
    /// which can be undone. Links to it are left as they are: they show its name.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] for the owner's own file, or when the file changed since
    /// `version`; errors removing it or writing the history.
    pub fn delete(&self, file: &str, version_read: &str) -> Result<Option<String>> {
        let path = memory_path(self.vault.root(), file)?;
        let found = existing(self.vault, file)?;
        if found.entity().is_some_and(|e| e.owner) || path == self.vault.owner_file() {
            return Err(Error::Refused(
                "Your own file cannot be deleted.".to_owned(),
            ));
        }
        if version(&path)? != version_read {
            return Err(changed_meanwhile());
        }
        let history = self.vault.history()?;
        let mut record = history.change(Source::Person)?;
        apply::write(self.vault, vec![Pending::removal(found)], &mut record)?;
        Ok(record.commit("Delete a file")?.map(|e| e.id))
    }
}

/// The changes that make `current` (at `file`) say what `draft` says. Keys first,
/// the name last (setting it keeps the old one among the other names); then facts,
/// relations and notes.
fn changes_for(current: &MemoryFile, file: &str, draft: &Draft) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut keys: Vec<(&String, &Value)> = draft.keys.iter().collect();
    keys.sort_by_key(|(k, _)| k.as_str() == "name");
    for (name, to) in keys {
        let from = key::get(current, name).unwrap_or(Value::Null);
        let to = trimmed(to);
        if key::normalized(name, &from) != key::normalized(name, &to) {
            changes.push(Change::SetKey {
                file: file.to_owned(),
                key: name.clone(),
                from,
                to,
            });
        }
    }
    let sections = current.sections();
    if let Some(facts) = &draft.facts {
        fact_changes(&sections.facts, file, facts, &mut changes);
    }
    if let Some(relations) = &draft.relations {
        relation_changes(&sections.relations, file, relations, &mut changes);
    }
    let Some(notes) = &draft.notes else {
        return changes;
    };
    let notes = Some(notes.trim_matches('\n').trim_end())
        .filter(|n| !n.trim().is_empty())
        .map(str::to_owned);
    if notes != sections.notes {
        changes.push(Change::SetNotes {
            file: file.to_owned(),
            from: sections.notes,
            to: notes,
        });
    }
    changes
}

/// The changes that turn the facts `facts_now` of `file` into `facts`.
fn fact_changes(facts_now: &[Fact], file: &str, facts: &[DraftFact], changes: &mut Vec<Change>) {
    let kept: Vec<usize> = facts.iter().filter_map(|f| f.was).collect();
    for (at, fact) in facts_now.iter().enumerate() {
        let Some(id) = &fact.id else { continue };
        if !kept.contains(&at) {
            changes.push(Change::RemoveFact {
                file: file.to_owned(),
                fact: id.as_str().to_owned(),
                text: fact.text.clone(),
            });
        }
    }
    for draft_fact in facts {
        let text = draft_fact
            .text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let old = draft_fact.was.and_then(|at| facts_now.get(at));
        match old {
            Some(old) if text.is_empty() => {
                if let Some(id) = &old.id {
                    changes.push(Change::RemoveFact {
                        file: file.to_owned(),
                        fact: id.as_str().to_owned(),
                        text: old.text.clone(),
                    });
                }
            }
            Some(old) if old.text != text => {
                if let Some(id) = &old.id {
                    changes.push(Change::EditFact {
                        file: file.to_owned(),
                        fact: id.as_str().to_owned(),
                        from: old.text.clone(),
                        to: text,
                    });
                }
            }
            Some(_) => {}
            None if text.is_empty() => {}
            None => changes.push(Change::AddFact {
                file: file.to_owned(),
                text,
            }),
        }
    }
}

/// The changes that turn the relations `relations_now` of `file` into `relations`.
fn relation_changes(
    relations_now: &[Relation],
    file: &str,
    relations: &[NewRelation],
    changes: &mut Vec<Change>,
) {
    let same =
        |word: &str, target: &str, r: &NewRelation| r.word.trim() == word && r.target == target;
    for old in relations_now {
        if !relations
            .iter()
            .any(|r| same(&old.word, &old.link.target, r))
        {
            changes.push(Change::RemoveRelation {
                file: file.to_owned(),
                word: old.word.clone(),
                target: old.link.target.clone(),
            });
        }
    }
    for new in relations {
        let word = new.word.split_whitespace().collect::<Vec<_>>().join(" ");
        if word.is_empty() && new.target.is_empty() {
            continue;
        }
        if !relations_now
            .iter()
            .any(|r| r.word == word && r.link.target == new.target)
        {
            changes.push(Change::AddRelation {
                file: file.to_owned(),
                word,
                target: new.target.clone(),
                display: new.display.clone(),
            });
        }
    }
}

/// `value` with its text trimmed; empty text and empty items are none.
fn trimmed(value: &Value) -> Value {
    match value {
        Value::String(s) if s.trim().is_empty() => Value::Null,
        Value::String(s) => Value::String(s.trim().to_owned()),
        Value::Array(items) => {
            Value::Array(items.iter().map(trimmed).filter(|v| !v.is_null()).collect())
        }
        other => other.clone(),
    }
}
