//! The links between files, opened to AIs (issue #335): incoming relations in `get`,
//! `around` and `path`, with every rule of `docs/spec/rights.md`, section 4. All data
//! is invented.

// Test helpers may panic: a failed expectation is a failed test.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use ipse_core::rights::{Categories, Clients, Gateway, MAX_LINKED_FROM};
use ipse_core::search::{SearchIndex, Via};
use ipse_core::time::TimeZone;
use ipse_core::vault::{
    Body, Category, Common, DateTime, EntityFields, EventFields, EventTime, FileType, Id, Language,
    LinkOrText, MemoryFile, Relation, Settings, Vault, WikiLink, body, naming,
};

/// Writes an entity with its relations, `(word, target stem)`; returns its id.
fn entity(
    root: &Path,
    file_type: FileType,
    category: &str,
    name: &str,
    relations: &[(&str, &str)],
) -> String {
    let mut common = Common::new(file_type, &TimeZone::UTC).unwrap();
    common.category = Category::new(category).unwrap();
    let id = common.id.to_string();
    let path = naming::entity_path(root, file_type, Some(name), &common.id).unwrap();
    let sections = Body {
        facts: Vec::new(),
        relations: relations
            .iter()
            .map(|(word, target)| Relation {
                word: (*word).to_owned(),
                link: WikiLink::parse(&format!("[[{target}]]")).unwrap(),
            })
            .collect(),
        notes: None,
    };
    let fields = EntityFields {
        name: Some(name.to_owned()),
        ..EntityFields::default()
    };
    MemoryFile::new(
        &path,
        common,
        Some(fields),
        body::render(&sections, Language::Fr),
    )
    .write()
    .unwrap();
    id
}

fn person(root: &Path, name: &str, relations: &[(&str, &str)]) -> String {
    entity(root, FileType::Person, "people", name, relations)
}

/// Writes an event of `agenda` with its participants and place, as links.
fn event(root: &Path, title: &str, day: &str, place: Option<&str>, who: &[&str]) -> String {
    let mut common = Common::new(FileType::Event, &TimeZone::UTC).unwrap();
    common.category = Category::new("agenda").unwrap();
    let id = common.id.to_string();
    let start = EventTime::parse(day).unwrap();
    let mut fields = EventFields::new(title, start);
    fields.participants = who
        .iter()
        .map(|w| LinkOrText::parse(&format!("[[{w}]]")))
        .collect();
    fields.place = place.map(|p| LinkOrText::parse(&format!("[[{p}]]")));
    let path = naming::event_path(root, title, &start, &common.id).unwrap();
    MemoryFile::new_event(&path, common, fields, "")
        .write()
        .unwrap();
    id
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    token: String,
    lea: String,
    marie: String,
    paul: String,
    julie: String,
    zoe: String,
    acme: String,
    hugo: String,
    diner: String,
}

/// A small family and work: Marie's file says « mère : [[lea-martin]] », Paul « works at
/// : [[acme]] », Julie « travaille chez : [[acme]] »; Paul and Zoé had dinner at Julie's.
/// A file of `health` (closed to AIs by default) says « sœur : [[lea-martin]] » and is
/// Hugo's only link. The AI reads every category open by default.
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    Vault::init(
        &root,
        "Camille Durand",
        Settings::new(Language::Fr, "Europe/Paris").unwrap(),
    )
    .unwrap();
    let lea = person(&root, "Léa Martin", &[]);
    let marie = person(&root, "Marie Martin", &[("mère", "lea-martin")]);
    let acme = entity(&root, FileType::Organization, "people", "Acme", &[]);
    let paul = person(&root, "Paul Durand", &[("works at", "acme")]);
    let julie = person(&root, "Julie Moreau", &[("travaille chez", "acme")]);
    let zoe = person(&root, "Zoé Blanc", &[("parrain", "paul-durand")]);
    let hugo = person(&root, "Hugo Petit", &[]);
    entity(
        &root,
        FileType::Person,
        "health",
        "Nina Secret",
        &[("sœur", "lea-martin"), ("ami", "hugo-petit")],
    );
    let diner = event(
        &root,
        "Dîner chez Julie",
        "2026-11-14",
        Some("julie-moreau"),
        &["paul-durand", "zoe-blanc"],
    );
    event(
        &root,
        "Café",
        "2026-10-02",
        None,
        &["paul-durand", "zoe-blanc"],
    );

    let mut clients = Clients::load(&root).unwrap();
    let (_, token) = clients
        .add(
            "Claude",
            DateTime::now(&TimeZone::UTC),
            &Categories::default(),
            false,
        )
        .unwrap();
    Fixture {
        _dir: dir,
        root,
        token: token.expose().to_owned(),
        lea,
        marie,
        paul,
        julie,
        zoe,
        acme,
        hugo,
        diner,
    }
}

fn json(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

#[test]
fn get_shows_the_files_that_link_to_an_entity_with_the_inverse_kind() {
    let f = fixture();
    let mut gateway = Gateway::open(&f.root).unwrap();
    let access = gateway.fresh_access(Some(&f.token)).unwrap();

    // French: Marie's « mère » is Léa; from Léa, Marie is her child.
    let lea = json(&access.get(&f.lea).unwrap());
    assert_eq!(
        lea["linked_from"],
        serde_json::json!([{
            "id": f.marie, "name": "Marie Martin", "type": "person",
            "word": "mère", "kind": "parent", "inverse": "child"
        }]),
        "the health file's « sœur » is left out"
    );
    assert!(lea.get("linked_from_more").is_none());
    // English and French words for the same kind; no inverse for `works_at`.
    let acme = json(&access.get(&f.acme).unwrap());
    let linked = acme["linked_from"].as_array().unwrap();
    assert_eq!(linked.len(), 2);
    assert_eq!(linked[0]["name"], "Julie Moreau");
    assert_eq!(linked[0]["word"], "travaille chez");
    assert_eq!(linked[1]["name"], "Paul Durand");
    assert_eq!(linked[1]["word"], "works at");
    for link in linked {
        assert_eq!(link["kind"], "works_at");
        assert!(link.get("inverse").is_none());
    }
    // A free word keeps no kind; an event's people are not relations.
    let paul = json(&access.get(&f.paul).unwrap());
    assert_eq!(
        paul["linked_from"],
        serde_json::json!([{ "id": f.zoe, "name": "Zoé Blanc", "type": "person", "word": "parrain" }])
    );
    // Hugo is linked only from the hidden file: nothing shows.
    assert!(
        json(&access.get(&f.hugo).unwrap())
            .get("linked_from")
            .is_none()
    );
    // Nothing is written in the vault.
    let index = SearchIndex::load(&f.root).unwrap();
    let path = index.named("Léa Martin", |_| true)[0].to_owned();
    let text = std::fs::read_to_string(f.root.join(path)).unwrap();
    assert!(!text.contains("marie"), "{text}");
    assert!(access.categories_read().contains("people"));
    assert!(!access.categories_read().contains("health"));
}

#[test]
fn linked_from_is_bounded() {
    let f = fixture();
    for i in 0..=MAX_LINKED_FROM {
        person(
            &f.root,
            &format!("Voisin {i:02}"),
            &[("voisin", "lea-martin")],
        );
    }
    let mut gateway = Gateway::open(&f.root).unwrap();
    let access = gateway.fresh_access(Some(&f.token)).unwrap();
    let lea = json(&access.get(&f.lea).unwrap());
    assert_eq!(
        lea["linked_from"].as_array().unwrap().len(),
        MAX_LINKED_FROM
    );
    assert_eq!(lea["linked_from_more"], true);
}

#[test]
fn around_shows_events_people_places_and_links() {
    let f = fixture();
    let mut gateway = Gateway::open(&f.root).unwrap();
    let access = gateway.fresh_access(Some(&f.token)).unwrap();

    let paul = json(&access.near(&f.paul).unwrap());
    assert_eq!(paul["name"], "Paul Durand");
    let events: Vec<&str> = paul["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(events, ["Dîner chez Julie", "Café"], "the latest first");
    assert_eq!(paul["events"][0]["id"], f.diner.as_str());
    assert_eq!(paul["events"][0]["place"]["name"], "Julie Moreau");
    assert_eq!(paul["people"][0]["name"], "Zoé Blanc");
    assert_eq!(paul["people"][0]["events"], 2);
    assert_eq!(paul["people"][0]["last"], "2026-11-14");
    assert_eq!(paul["linked_from"][0]["word"], "parrain");
    assert_eq!(paul["more"], false);

    // Hidden, unknown and an event look the same.
    let index = SearchIndex::load(&f.root).unwrap();
    let hidden = index
        .named("Nina Secret", |_| true)
        .into_iter()
        .next()
        .unwrap();
    let hidden_id = MemoryFile::read(f.root.join(hidden))
        .unwrap()
        .common()
        .id
        .to_string();
    assert!(access.near(&hidden_id).is_none());
    assert!(access.near("01jd5z8x3k4m2n6p7q9r0s1t2v").is_none());
    assert!(access.near(&f.diner).is_none());
    assert!(access.near("not an id").is_none());
    assert!(!access.categories_read().contains("health"));
    assert!(
        !access.categories_read().contains("identity"),
        "the person's own file is only used to leave them out"
    );
}

#[test]
fn path_finds_the_shortest_chains_through_readable_files() {
    let f = fixture();
    let mut gateway = Gateway::open(&f.root).unwrap();
    let access = gateway.fresh_access(Some(&f.token)).unwrap();

    // Paul and Julie both work at Acme: two steps, each written on its first or last file.
    let found = json(&access.path(&f.paul, &f.julie, 3).unwrap());
    // Paul and Julie are also linked by the dinner at Julie's (her file is its place).
    assert_eq!(found["paths"].as_array().unwrap().len(), 1, "{found}");
    let step = &found["paths"][0]["steps"][0];
    assert_eq!(found["paths"][0]["from"]["name"], "Paul Durand");
    assert_eq!(step["to"]["name"], "Julie Moreau");
    assert_eq!(step["event"]["name"], "Dîner chez Julie");
    assert_eq!(step["event"]["start"], "2026-11-14");
    assert!(step.get("word").is_none());

    // Without the dinner: Paul, Acme (works at, written on Paul), Julie (written on her).
    let index = SearchIndex::load(&f.root).unwrap();
    let not_agenda = |c: &Category| c.as_str() != "agenda" && c.as_str() != "health";
    let chains = index
        .chains(
            &Id::parse(&f.paul).unwrap(),
            &Id::parse(&f.julie).unwrap(),
            3,
            3,
            1_000,
            not_agenda,
        )
        .unwrap();
    assert_eq!(chains.chains.len(), 1);
    let steps = &chains.chains[0].steps;
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].node.name, "Acme");
    assert_eq!(
        steps[0].via,
        Via::Relation {
            word: "works at",
            forward: true
        }
    );
    assert_eq!(steps[1].node.name, "Julie Moreau");
    assert_eq!(
        steps[1].via,
        Via::Relation {
            word: "travaille chez",
            forward: false
        }
    );

    // Two shared events between Paul and Zoé, and a relation: the relation is the step.
    let found = json(&access.path(&f.zoe, &f.paul, 3).unwrap());
    let step = &found["paths"][0]["steps"][0];
    assert_eq!(step["word"], "parrain");
    assert_eq!(step["written_on"], "from");
    assert!(step.get("kind").is_none(), "a free relation");

    // Léa to Paul: Léa, Marie? No: Marie links only to Léa. No chain.
    assert_eq!(
        json(&access.path(&f.lea, &f.paul, 4).unwrap()),
        serde_json::json!({ "paths": [], "more": false })
    );
    // From and to the same entity.
    assert_eq!(
        json(&access.path(&f.lea, &f.lea, 3).unwrap())["paths"],
        serde_json::json!([])
    );
}

#[test]
fn a_chain_through_a_hidden_file_is_not_found() {
    let f = fixture();
    // With every category, Léa and Hugo are linked through the health file.
    let index = SearchIndex::load(&f.root).unwrap();
    let (lea, hugo) = (Id::parse(&f.lea).unwrap(), Id::parse(&f.hugo).unwrap());
    let all = index.chains(&lea, &hugo, 3, 3, 1_000, |_| true).unwrap();
    assert_eq!(all.chains.len(), 1);
    assert_eq!(all.chains[0].steps[0].node.name, "Nina Secret");

    let mut gateway = Gateway::open(&f.root).unwrap();
    let access = gateway.fresh_access(Some(&f.token)).unwrap();
    assert_eq!(
        json(&access.path(&f.lea, &f.hugo, 4).unwrap()),
        serde_json::json!({ "paths": [], "more": false }),
        "the same as no link at all"
    );
    let secret = index
        .named("Nina Secret", |_| true)
        .into_iter()
        .next()
        .unwrap();
    let secret = MemoryFile::read(f.root.join(secret))
        .unwrap()
        .common()
        .id
        .to_string();
    assert!(access.path(&f.lea, &secret, 3).is_none());
    assert!(
        access
            .path(&f.lea, "01jd5z8x3k4m2n6p7q9r0s1t2v", 3)
            .is_none()
    );
    assert!(
        access.path(&f.lea, &f.diner, 3).is_none(),
        "an event is not an entity"
    );
    assert!(!access.categories_read().contains("health"));
}

#[test]
fn path_is_bounded_by_its_steps_and_its_chains() {
    let f = fixture();
    // A line of five: Un, Deux, Trois, Quatre, Cinq, each a friend of the next.
    let names = ["Un", "Deux", "Trois", "Quatre", "Cinq"];
    let stems = ["un", "deux", "trois", "quatre", "cinq"];
    let mut ids = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let next: Vec<(&str, &str)> = stems.get(i + 1).map(|s| ("ami", *s)).into_iter().collect();
        ids.push(person(&f.root, name, &next));
    }
    // Four colleagues of both Marie and Zoé: four chains of two steps.
    for i in 0..4 {
        person(
            &f.root,
            &format!("Collègue {i}"),
            &[("collègue", "marie-martin"), ("collègue", "zoe-blanc")],
        );
    }
    let mut gateway = Gateway::open(&f.root).unwrap();
    let access = gateway.fresh_access(Some(&f.token)).unwrap();

    let four = |steps: u8| json(&access.path(&ids[0], &ids[4], steps).unwrap());
    assert_eq!(four(3)["paths"], serde_json::json!([]));
    let found = four(4);
    assert_eq!(found["paths"][0]["steps"].as_array().unwrap().len(), 4);
    assert_eq!(found["paths"][0]["steps"][3]["to"]["name"], "Cinq");
    assert_eq!(found["paths"][0]["steps"][0]["kind"], "friend");
    // Beyond 4 is 4.
    assert_eq!(four(9), found);
    assert_eq!(four(0)["paths"], serde_json::json!([]), "at least one step");

    let found = json(&access.path(&f.marie, &f.zoe, 3).unwrap());
    let paths = found["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 3);
    assert_eq!(found["more"], true);
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(
            path["steps"][0]["to"]["name"],
            format!("Collègue {i}"),
            "by name"
        );
        assert_eq!(path["steps"][0]["written_on"], "to");
        assert_eq!(path["steps"][1]["to"]["name"], "Zoé Blanc");
    }
}
