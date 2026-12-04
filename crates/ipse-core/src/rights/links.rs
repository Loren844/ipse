//! The links between files as an AI receives them (issue #335): the files that link to
//! an entity, what is around it, and the shortest chains of links between two
//! entities. Only files this AI may read are used, so a link from or through a hidden
//! file is neither returned nor counted.

use serde::Serialize;

use super::Access;
use crate::search::{GraphNode, Via};
use crate::vault::{Id, RelationKind};

/// At most this many files linking to an entity, in `get` and `around`.
pub const MAX_LINKED_FROM: usize = 50;
/// At most this many events in `around`, the latest first.
pub const MAX_AROUND_EVENTS: usize = 20;
/// At most this many places, people or reminders in `around`.
pub const MAX_AROUND_FILES: usize = 20;
/// At most this many chains in `path`.
pub const MAX_CHAINS: usize = 3;
/// `path` stops walking after this many files.
pub const MAX_VISITED: usize = 5_000;
/// The longest chain `path` looks for, in steps.
pub const MAX_STEPS: u8 = 4;

/// A file, as an AI receives it in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileOut {
    /// Its id, for `get`.
    pub id: String,
    /// Its name, or an event's title.
    pub name: String,
    /// What it is: `person`, `place`, `event`…
    #[serde(rename = "type")]
    pub file_type: String,
    /// For an event: when it starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

/// A file whose relation points to an entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IncomingOut {
    /// The file the relation is written in.
    #[serde(flatten)]
    pub file: FileOut,
    /// The relation's word, as written in that file: `mère`, `works at`.
    pub word: String,
    /// The word's kind in the fixed vocabulary: what the entity is to that file
    /// (`mère` is `parent`). Left out for a free relation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    /// What that file is to the entity, read from its end (`child` for `parent`).
    /// Left out when the vocabulary has no word for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inverse: Option<&'static str>,
}

/// An event around an entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NearEventOut {
    /// The event.
    #[serde(flatten)]
    pub file: FileOut,
    /// Its kind, when someone said: `meal`, `trip`…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Its place, when it is a file this AI may read and not the entity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<FileOut>,
}

/// A place or someone met in an entity's events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MetOut {
    /// The file.
    #[serde(flatten)]
    pub file: FileOut,
    /// In how many of the entity's events.
    pub events: u32,
    /// When the last of them started.
    pub last: String,
}

/// What is around one entity, as the view around someone shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NearOut {
    /// The entity.
    #[serde(flatten)]
    pub file: FileOut,
    /// The events that link to it, the latest first.
    pub events: Vec<NearEventOut>,
    /// The places of those events, the most frequent first.
    pub places: Vec<MetOut>,
    /// The people of those events, but the entity and the person, the most frequent
    /// first.
    pub people: Vec<MetOut>,
    /// The reminders that link to it or name it, by name.
    pub reminders: Vec<FileOut>,
    /// The other files whose relations point to it, by name.
    pub linked_from: Vec<IncomingOut>,
    /// True when one of these lists was cut at its limit.
    pub more: bool,
}

/// One step of a chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepOut {
    /// The file this step reaches.
    pub to: FileOut,
    /// The relation's word, when the step is a relation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word: Option<String>,
    /// That word's kind in the fixed vocabulary, as written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    /// For a relation: `from` when it is written on the file before this step, `to`
    /// when it is written on the file this step reaches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written_on: Option<&'static str>,
    /// The event both files are in, when the step is a shared event.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<FileOut>,
}

/// One chain of links between two entities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChainOut {
    /// The entity it starts from.
    pub from: FileOut,
    /// Its steps; the last one reaches the other entity.
    pub steps: Vec<StepOut>,
}

/// The shortest chains between two entities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PathsOut {
    /// At most [`MAX_CHAINS`], all of the shortest length; empty when none was found
    /// within the steps asked.
    pub paths: Vec<ChainOut>,
    /// True when there were more chains of that length.
    pub more: bool,
}

/// The kind of a relation's word, and the kind read from the other end.
fn kinds(word: &str) -> (Option<&'static str>, Option<&'static str>) {
    let kind = RelationKind::of_word(word);
    (
        kind.map(RelationKind::as_str),
        kind.and_then(RelationKind::inverse)
            .map(RelationKind::as_str),
    )
}

impl Access<'_> {
    /// A file of the index, marking its category as returned.
    fn file_out(&self, node: &GraphNode<'_>) -> FileOut {
        self.returned(node.category.as_str());
        FileOut {
            id: node.id.to_string(),
            name: node.name.to_owned(),
            file_type: node.file_type.as_str().to_owned(),
            start: node.start.map(|s| self.time_text(s)),
        }
    }

    /// The files this AI may read whose relations point to the entity `id`, by name,
    /// at most [`MAX_LINKED_FROM`], and whether there were more. Empty when there is
    /// no such entity or this AI may not read it.
    #[must_use]
    pub fn linked_from(&self, id: &Id) -> (Vec<IncomingOut>, bool) {
        let Some(found) = self
            .gateway
            .index
            .linked_from(id, |c| self.reads(c.as_str()))
        else {
            return (Vec::new(), false);
        };
        let more = found.len() > MAX_LINKED_FROM;
        let linked = found
            .into_iter()
            .take(MAX_LINKED_FROM)
            .map(|incoming| {
                let (kind, inverse) = kinds(incoming.word);
                IncomingOut {
                    file: self.file_out(&incoming.node),
                    word: incoming.word.to_owned(),
                    kind,
                    inverse,
                }
            })
            .collect();
        (linked, more)
    }

    /// What is around the entity `id`, as the view around someone shows it, each list
    /// bounded. `None` when there is no such entity, it is an event, or this AI may
    /// not read it: the same answer for each.
    #[must_use]
    pub fn near(&self, id: &str) -> Option<NearOut> {
        let parsed = Id::parse(id)?;
        let owner = self.owner_id();
        let found = self
            .gateway
            .index
            .surroundings(&parsed, owner.as_ref(), |c| self.reads(c.as_str()))?;
        let mut more = false;
        let mut cut = |len: usize, max: usize| {
            more |= len > max;
            max
        };
        let met = |s: crate::search::Shared<'_>| MetOut {
            file: self.file_out(&s.node),
            events: s.events,
            last: self.time_text(s.last),
        };
        let events_max = cut(found.events.len(), MAX_AROUND_EVENTS);
        let places_max = cut(found.places.len(), MAX_AROUND_FILES);
        let people_max = cut(found.people.len(), MAX_AROUND_FILES);
        let reminders_max = cut(found.reminders.len(), MAX_AROUND_FILES);
        let (linked_from, linked_more) = self.linked_from(&parsed);
        Some(NearOut {
            file: self.file_out(&found.center),
            events: found
                .events
                .into_iter()
                .take(events_max)
                .map(|h| NearEventOut {
                    file: self.file_out(&h.node),
                    kind: h.kind.map(|k| k.as_str().to_owned()),
                    place: h.place.map(|p| self.file_out(&p)),
                })
                .collect(),
            places: found.places.into_iter().take(places_max).map(met).collect(),
            people: found.people.into_iter().take(people_max).map(met).collect(),
            reminders: found
                .reminders
                .into_iter()
                .take(reminders_max)
                .map(|r| self.file_out(&r))
                .collect(),
            linked_from,
            more: more || linked_more,
        })
    }

    /// The shortest chains of links between the entities `from` and `to`, at most
    /// `max_steps` steps (clamped to 1–[`MAX_STEPS`]), through the files this AI may
    /// read only. `None` when either is not an entity this AI may read, or does not
    /// exist: the same answer for each.
    #[must_use]
    pub fn path(&self, from: &str, to: &str, max_steps: u8) -> Option<PathsOut> {
        let (from, to) = (Id::parse(from)?, Id::parse(to)?);
        let found = self.gateway.index.chains(
            &from,
            &to,
            max_steps.clamp(1, MAX_STEPS),
            MAX_CHAINS,
            MAX_VISITED,
            |c| self.reads(c.as_str()),
        )?;
        let paths = found
            .chains
            .into_iter()
            .map(|chain| ChainOut {
                from: self.file_out(&chain.from),
                steps: chain
                    .steps
                    .into_iter()
                    .map(|step| {
                        let to = self.file_out(&step.node);
                        match step.via {
                            Via::Relation { word, forward } => StepOut {
                                to,
                                word: Some(word.to_owned()),
                                kind: kinds(word).0,
                                written_on: Some(if forward { "from" } else { "to" }),
                                event: None,
                            },
                            Via::Event(event) => StepOut {
                                to,
                                word: None,
                                kind: None,
                                written_on: None,
                                event: Some(self.file_out(&event)),
                            },
                        }
                    })
                    .collect(),
            })
            .collect();
        Some(PathsOut {
            paths,
            more: found.more,
        })
    }
}
