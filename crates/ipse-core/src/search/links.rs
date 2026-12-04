//! The links between files, for AIs (issue #335): the files whose relations point to
//! one file, and the shortest chains of links between two files. Both read only the
//! links the index read once per file, and what links to a file from the index's list
//! for it, never every file; among the files a client may read only: a link from or
//! through any other file is not seen, so nothing shows that it exists.

use std::collections::HashMap;

use super::document::Document;
use super::graph::node_of;
use super::{GraphNode, SearchIndex, fold, sort_key};
use crate::vault::{Category, FileType, Id};

/// A file whose relations point to another, with the relation's word as written there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming<'i> {
    /// The file the relation is written in.
    pub node: GraphNode<'i>,
    /// The relation's word, as written: `mère`, `works at`.
    pub word: &'i str,
}

/// How one step of a chain goes from a file to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Via<'i> {
    /// A relation written on one of the two files.
    Relation {
        /// The relation's word, as written.
        word: &'i str,
        /// True when it is written on the step's first file, pointing to the next;
        /// false when it is written on the next file, pointing back.
        forward: bool,
    },
    /// An event both files are in, as a participant or its place.
    Event(GraphNode<'i>),
}

/// One step of a chain: the file it reaches, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step<'i> {
    /// The file reached.
    pub node: GraphNode<'i>,
    /// How it is linked to the file before it.
    pub via: Via<'i>,
}

/// One chain of links from a file to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain<'i> {
    /// The file it starts from.
    pub from: GraphNode<'i>,
    /// Its steps, the last one reaching the other file.
    pub steps: Vec<Step<'i>>,
}

/// The shortest chains between two files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chains<'i> {
    /// At most the limit asked, all of the same, shortest, length.
    pub chains: Vec<Chain<'i>>,
    /// True when there were more chains of that length than the limit.
    pub more: bool,
}

/// A link met while walking: from which file, and how.
#[derive(Debug, Clone, Copy)]
enum Edge<'i> {
    Relation { word: &'i str, forward: bool },
    Event(usize),
}

/// The lower-case stem of a document's file, as links name it.
fn stem_of(doc: &Document) -> String {
    doc.path
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// True for a file a chain may go through: an entity, not an event or a reminder.
fn is_node(doc: &Document) -> bool {
    doc.event.is_none() && !matches!(doc.file_type, FileType::Event | FileType::Reminder)
}

impl SearchIndex {
    /// The files of the allowed categories whose relations point to the entity
    /// `center`, one per relation, by name then word. `None` when there is no such
    /// entity, it is an event, or its category is not allowed.
    #[must_use]
    pub fn linked_from(
        &self,
        center: &Id,
        allowed: impl Fn(&Category) -> bool,
    ) -> Option<Vec<Incoming<'_>>> {
        let start = *self.by_id.get(center)?;
        let doc = self.document(start).filter(|d| allowed(&d.category))?;
        if doc.event.is_some() {
            return None;
        }
        let stem = stem_of(doc);
        let mut found: Vec<Incoming<'_>> = Vec::new();
        for &slot in self.linked_by.get(&stem).into_iter().flatten() {
            let Some(d) = self.document(slot) else {
                continue;
            };
            if slot == start || d.event.is_some() || !allowed(&d.category) {
                continue;
            }
            for link in &d.links {
                if let Some(word) = link.word.as_deref()
                    && link.target == stem
                {
                    found.push(Incoming {
                        node: node_of(d, 1),
                        word,
                    });
                }
            }
        }
        found.sort_by(|a, b| {
            fold(a.node.name)
                .cmp(&fold(b.node.name))
                .then_with(|| a.node.id.cmp(b.node.id))
                .then_with(|| a.word.cmp(b.word))
        });
        Some(found)
    }

    /// The shortest chains of links between the entities `from` and `to`, at most
    /// `max_steps` steps (1 to 4), through the files of the allowed categories only:
    /// relations either way, and events both files are in, as one step. At most
    /// `limit` chains; the walk stops after `max_visited` files. `None` when either
    /// is not an entity of an allowed category; no chain is an empty list.
    #[must_use]
    pub fn chains(
        &self,
        from: &Id,
        to: &Id,
        max_steps: u8,
        limit: usize,
        max_visited: usize,
        allowed: impl Fn(&Category) -> bool,
    ) -> Option<Chains<'_>> {
        let entity = |id: &Id| {
            let slot = *self.by_id.get(id)?;
            let doc = self.document(slot)?;
            (allowed(&doc.category) && is_node(doc)).then_some(slot)
        };
        let (start, goal) = (entity(from)?, entity(to)?);
        let none = Chains {
            chains: Vec::new(),
            more: false,
        };
        if start == goal {
            return Some(none);
        }
        // For each file reached: the files before it on a shortest chain, and how.
        let mut before: HashMap<usize, Vec<(usize, Edge<'_>)>> = HashMap::from([(start, vec![])]);
        let mut frontier = vec![start];
        let mut found = false;
        for _ in 0..max_steps.clamp(1, 4) {
            let mut next: HashMap<usize, Vec<(usize, Edge<'_>)>> = HashMap::new();
            let mut reach = |from: usize, to: usize, edge| {
                if before.contains_key(&to) {
                    return;
                }
                let ways = next.entry(to).or_default();
                // One way from each file: a relation rather than an event, else the
                // latest event.
                match ways.iter_mut().find(|(f, _)| *f == from) {
                    None => ways.push((from, edge)),
                    Some((_, kept)) => {
                        if self.better(edge, *kept) {
                            *kept = edge;
                        }
                    }
                }
            };
            for &here in &frontier {
                self.neighbours(here, &allowed, &mut reach);
            }
            if next.is_empty() {
                break;
            }
            found = next.contains_key(&goal);
            frontier = next.keys().copied().collect();
            frontier.sort_unstable();
            before.extend(next);
            if found || before.len() >= max_visited {
                break;
            }
        }
        if !found {
            return Some(none);
        }
        // Back from the goal, every shortest chain, by name, until one past the limit.
        let mut chains: Vec<Vec<(usize, Edge<'_>)>> = Vec::new();
        let mut trail: Vec<(usize, Edge<'_>)> = Vec::new();
        self.walk_back(goal, start, &before, &mut trail, &mut chains, limit + 1);
        let more = chains.len() > limit;
        chains.truncate(limit);
        let chains = chains
            .into_iter()
            .filter_map(|trail| self.chain_of(start, trail))
            .collect();
        Some(Chains { chains, more })
    }

    /// Calls `reach(here, other, how)` for each entity one step from `here`: what its
    /// relations point to, what points to it, and the other files of its events.
    fn neighbours<'i>(
        &'i self,
        here: usize,
        allowed: &impl Fn(&Category) -> bool,
        reach: &mut impl FnMut(usize, usize, Edge<'i>),
    ) {
        let Some(doc) = self.document(here) else {
            return;
        };
        for link in &doc.links {
            let Some(word) = link.word.as_deref() else {
                continue;
            };
            if let Some(target) = self.resolve(&link.target, allowed)
                && self.document(target).is_some_and(is_node)
            {
                let forward = true;
                reach(here, target, Edge::Relation { word, forward });
            }
        }
        // What points to it, from the index's list of what links to each file.
        let stem = stem_of(doc);
        for &slot in self.linked_by.get(&stem).into_iter().flatten() {
            let Some(d) = self.document(slot) else {
                continue;
            };
            if slot == here || !allowed(&d.category) {
                continue;
            }
            if d.event.is_some() {
                for link in &d.links {
                    if let Some(other) = self.resolve(&link.target, allowed)
                        && other != here
                        && self.document(other).is_some_and(is_node)
                    {
                        reach(here, other, Edge::Event(slot));
                    }
                }
            } else if is_node(d) {
                for link in d.links.iter().filter(|l| l.target == stem) {
                    if let Some(word) = link.word.as_deref() {
                        let forward = false;
                        reach(here, slot, Edge::Relation { word, forward });
                    }
                }
            }
        }
    }

    /// The chain from `start` along `trail`, its steps from the end.
    fn chain_of<'i>(&'i self, start: usize, trail: Vec<(usize, Edge<'i>)>) -> Option<Chain<'i>> {
        let mut steps = Vec::with_capacity(trail.len());
        for (slot, edge) in trail.into_iter().rev() {
            let reached = node_of(self.document(slot)?, 1);
            let via = match edge {
                Edge::Relation { word, forward } => Via::Relation { word, forward },
                Edge::Event(event) => Via::Event(node_of(self.document(event)?, 1)),
            };
            steps.push(Step { node: reached, via });
        }
        Some(Chain {
            from: node_of(self.document(start)?, 0),
            steps,
        })
    }

    /// True when `edge` says more than `kept`: a relation over an event, a later event
    /// over an earlier one.
    fn better(&self, edge: Edge<'_>, kept: Edge<'_>) -> bool {
        match (edge, kept) {
            (Edge::Relation { .. }, Edge::Event(_)) => true,
            (Edge::Event(new), Edge::Event(old)) => {
                let start = |slot: usize| {
                    self.document(slot)
                        .and_then(|d| d.event.as_ref())
                        .map(|e| sort_key(&e.start))
                };
                start(new) > start(old)
            }
            _ => false,
        }
    }

    /// Adds to `chains` the chains from `start` to `at` followed by `trail` (its steps
    /// from the end), the files before each by name, until there are `limit`.
    fn walk_back<'i>(
        &'i self,
        at: usize,
        start: usize,
        before: &HashMap<usize, Vec<(usize, Edge<'i>)>>,
        trail: &mut Vec<(usize, Edge<'i>)>,
        chains: &mut Vec<Vec<(usize, Edge<'i>)>>,
        limit: usize,
    ) {
        if at == start {
            chains.push(trail.clone());
            return;
        }
        let Some(ways) = before.get(&at) else {
            return;
        };
        let mut ways: Vec<&(usize, Edge<'i>)> = ways.iter().collect();
        let name = |slot: usize| self.document(slot).map(|d| fold(&d.name.text));
        ways.sort_by_cached_key(|(slot, _)| (name(*slot), *slot));
        for &(prev, edge) in ways {
            if chains.len() >= limit {
                return;
            }
            trail.push((at, edge));
            self.walk_back(prev, start, before, trail, chains, limit);
            trail.pop();
        }
    }
}
