//! The first steps on the home screen and the notes shown the first time a screen
//! opens (issue #172).
//!
//! The steps are read from the memory as it is, never ticked by hand: a source was
//! added, an AI was connected, an AI read the memory, the person answered a proposal of
//! an AI. What the person put away (the steps, a screen's note) is kept in
//! `.ipse/guide.json`, which is not memory: it stays out of history.
//!
//! A new memory opens on the welcome guide first (issue #356): contacts and calendar,
//! then a few questions whose answers go into the owner's own file.

use std::path::Path;

use ipse_core::connector::{Instances, runs};
use ipse_core::proposals::{Author, Draft, DraftFact, Proposals, Status, version};
use ipse_core::rights::{Clients, Gateway, access_days};
use ipse_core::vault::{Language, MemoryFile, write_atomic};
use ipse_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Where the guide's state is kept, from the vault's root.
pub(crate) const FILE: &str = ".ipse/guide.json";

/// The screens that have a note the first time they open; `disk`, the note on the
/// disk's encryption shown once on the home screen (issue #262).
const SCREENS: [&str; 8] = [
    "sources", "ais", "review", "agenda", "map", "memory", "graph", "disk",
];

/// What `.ipse/guide.json` holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    /// An invented memory, made by `ipse init --demo`.
    #[serde(default)]
    demo: bool,
    /// The person put the first steps away.
    #[serde(default)]
    hidden: bool,
    /// The screens whose note the person read.
    #[serde(default)]
    seen: Vec<String>,
    /// The person finished the welcome guide, or put it off (issue #356).
    #[serde(default)]
    welcomed: bool,
}

impl Saved {
    /// The state as saved; none yet, or a file that cannot be read, is a fresh start.
    fn load(root: &Path) -> Self {
        std::fs::read(root.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, root: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| Error::Refused(e.to_string()))?;
        write_atomic(&root.join(FILE), &bytes)
    }
}

/// One first step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct StepView {
    /// `sources`, `ai`, `question` or `review`.
    id: String,
    /// Done, as the memory shows it.
    done: bool,
}

/// The first steps, on the home screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct GuideView {
    /// An invented memory: the home screen says so, and how to make one's own.
    demo: bool,
    /// In order.
    steps: Vec<StepView>,
    /// A new memory: the welcome guide opens before the home screen (issue #356).
    welcome: bool,
}

/// The first steps to show on the home screen: none once the person put them away, or
/// once every step is done.
///
/// # Errors
///
/// Errors reading the sources, the connected AIs, the access log or the proposals.
pub(crate) fn home(gateway: &Gateway) -> Result<Option<GuideView>> {
    let root = gateway.vault().root();
    let saved = Saved::load(root);
    if saved.hidden {
        return Ok(None);
    }
    if saved.demo {
        return Ok(Some(GuideView {
            demo: true,
            steps: Vec::new(),
            welcome: false,
        }));
    }
    let sources = !Instances::load(root)?.list().is_empty() || !runs(root, 1)?.is_empty();
    let ai = !Clients::load(root)?.list().is_empty();
    let question = !access_days(root, "0000-01-01")?.is_empty();
    let review = Proposals::new(gateway.vault()).list()?.iter().any(|p| {
        matches!(p.by, Author::Client(_))
            && !p.automatic
            && !matches!(p.status, Status::Waiting | Status::Stale { .. })
    });
    let steps: Vec<StepView> = [
        ("sources", sources),
        ("ai", ai),
        ("question", question),
        ("review", review),
    ]
    .into_iter()
    .map(|(id, done)| StepView {
        id: id.to_owned(),
        done,
    })
    .collect();
    if steps.iter().all(|s| s.done) {
        return Ok(None);
    }
    // Nothing in the memory yet but the owner: a new one, which the guide opens.
    let welcome = !saved.welcomed && !sources && !ai;
    Ok(Some(GuideView {
        demo: false,
        steps,
        welcome,
    }))
}

/// The screens whose note the person read.
pub(crate) fn seen(root: &Path) -> Vec<String> {
    Saved::load(root).seen
}

/// Marks a memory as invented, for `ipse init --demo`.
///
/// # Errors
///
/// Errors writing `.ipse/guide.json`.
pub(crate) fn mark_demo(root: &Path) -> Result<()> {
    let mut saved = Saved::load(root);
    saved.demo = true;
    saved.save(root)
}

/// `POST /api/guide`: `{"hide": true}` puts the first steps away; `{"seen": "review"}`
/// says the person read that screen's note; `{"welcomed": true}` that they finished the
/// welcome guide or put it off.
#[derive(Debug, Deserialize)]
struct ChangeBody {
    #[serde(default)]
    hide: bool,
    #[serde(default)]
    seen: Option<String>,
    #[serde(default)]
    welcomed: bool,
}

/// What `POST /api/guide` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct NotesView {
    /// The screens whose note the person read.
    seen: Vec<String>,
}

/// Puts the first steps away, or a screen's note.
///
/// # Errors
///
/// [`Error::Refused`] when the body cannot be read or names no known screen; errors
/// writing `.ipse/guide.json`.
pub(crate) fn change(gateway: &Gateway, body: &[u8]) -> Result<NotesView> {
    let body: ChangeBody = serde_json::from_slice(body)
        .map_err(|_| Error::Refused("The request could not be read.".to_owned()))?;
    let root = gateway.vault().root();
    let mut saved = Saved::load(root);
    if body.hide {
        saved.hidden = true;
    }
    if body.welcomed {
        saved.welcomed = true;
    }
    if let Some(screen) = body.seen {
        if !SCREENS.contains(&screen.as_str()) {
            return Err(Error::Refused("There is no such screen.".to_owned()));
        }
        if !saved.seen.contains(&screen) {
            saved.seen.push(screen);
        }
    }
    saved.save(root)?;
    Ok(NotesView { seen: saved.seen })
}

/// Current projects the welcome guide keeps, at most.
const MAX_PROJECTS: usize = 5;

/// Longest answer, in characters.
const MAX_ANSWER: usize = 300;

/// `POST /api/guide/about`: what the person said about themselves in the welcome guide
/// (issue #356). Every answer may be left empty.
#[derive(Debug, Default, Deserialize)]
struct AboutBody {
    /// `YYYY-MM-DD`, or `--MM-DD` without the year.
    #[serde(default)]
    birthday: Option<String>,
    /// Where they live: a town, a region.
    #[serde(default)]
    city: Option<String>,
    /// What they do: a job, studies.
    #[serde(default)]
    work: Option<String>,
    /// What they are working on these days, one each.
    #[serde(default)]
    projects: Vec<String>,
    /// What they like.
    #[serde(default)]
    interests: Option<String>,
}

/// What `POST /api/guide/about` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct AboutView {
    /// The owner's file, to open it.
    id: String,
    /// The facts written, as they read in the file.
    facts: Vec<String>,
    /// The birthday written, if one was.
    birthday: Option<String>,
}

/// `text` on one line with single spaces; `None` when empty.
///
/// # Errors
///
/// [`Error::Refused`] when longer than [`MAX_ANSWER`].
fn answer(text: Option<&str>) -> Result<Option<String>> {
    let text = text
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() > MAX_ANSWER {
        return Err(Error::Refused(format!(
            "An answer holds at most {MAX_ANSWER} characters."
        )));
    }
    Ok(Some(text))
}

/// The month `month` (1 to 12) of `year`, as the vault's language writes it.
fn month_name(language: Language, year: i16, month: i8) -> String {
    const FR: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let names = if language == Language::Fr { FR } else { EN };
    let index = usize::try_from(month.clamp(1, 12) - 1).unwrap_or_default();
    format!("{} {year}", names[index])
}

/// The facts the answers make, in the vault's language; `when` names the month the
/// projects are current in, like `décembre 2026`.
///
/// # Errors
///
/// [`Error::Refused`] for an answer that is too long.
fn facts_of(body: &AboutBody, language: Language, when: &str) -> Result<Vec<String>> {
    let fr = language == Language::Fr;
    let mut facts = Vec::new();
    if let Some(city) = answer(body.city.as_deref())? {
        facts.push(if fr {
            format!("Vit à {city}")
        } else {
            format!("Lives in {city}")
        });
    }
    if let Some(work) = answer(body.work.as_deref())? {
        facts.push(if fr {
            format!("Travail : {work}")
        } else {
            format!("Work: {work}")
        });
    }
    let mut projects = 0;
    for project in &body.projects {
        if projects == MAX_PROJECTS {
            break;
        }
        if let Some(project) = answer(Some(project))? {
            projects += 1;
            facts.push(if fr {
                format!("Projet en cours ({when}) : {project}")
            } else {
                format!("Current project ({when}): {project}")
            });
        }
    }
    if let Some(interests) = answer(body.interests.as_deref())? {
        facts.push(if fr {
            format!("Centres d’intérêt : {interests}")
        } else {
            format!("Interests: {interests}")
        });
    }
    Ok(facts)
}

/// Writes what the person said about themselves into their own file, at once, as one
/// change of the history by the person: the birthday as `birthday`, the rest as facts
/// added after those already there.
///
/// # Errors
///
/// [`Error::Refused`] when the body cannot be read, an answer is too long or the
/// birthday is not a date; errors reading or writing the owner's file or the history.
pub(crate) fn about(gateway: &mut Gateway, body: &[u8]) -> Result<AboutView> {
    let body: AboutBody = serde_json::from_slice(body)
        .map_err(|_| Error::Refused("The request could not be read.".to_owned()))?;
    let root = gateway.vault().root().to_owned();
    let path = gateway.vault().owner_file().to_owned();
    let file = path
        .strip_prefix(&root)
        .map_err(|_| Error::Refused("The memory has no owner's file.".to_owned()))?
        .to_string_lossy()
        .replace('\\', "/");
    let settings = gateway.settings();
    // `2026-12-03T…`: its year and month, in the vault's time zone.
    let now = ipse_core::vault::DateTime::now(settings.time_zone()).to_string();
    let year = now
        .get(..4)
        .and_then(|y| y.parse().ok())
        .unwrap_or_default();
    let month = now.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    let when = month_name(settings.language(), year, month);
    let new = facts_of(&body, settings.language(), &when)?;
    let birthday = answer(body.birthday.as_deref())?;

    let read = MemoryFile::read(&path)?;
    let id = read.common().id.to_string();
    let mut draft = Draft::default();
    if let Some(birthday) = &birthday {
        draft.keys.insert(
            "birthday".to_owned(),
            serde_json::Value::from(birthday.as_str()),
        );
    }
    if !new.is_empty() {
        let mut facts: Vec<DraftFact> = read
            .sections()
            .facts
            .into_iter()
            .enumerate()
            .map(|(i, f)| DraftFact {
                was: Some(i),
                text: f.text,
            })
            .collect();
        facts.extend(new.iter().map(|text| DraftFact {
            was: None,
            text: text.clone(),
        }));
        draft.facts = Some(facts);
    }
    if birthday.is_some() || !new.is_empty() {
        Proposals::new(gateway.vault()).edit(&file, &version(&path)?, &draft)?;
        gateway.refresh()?;
    }
    Ok(AboutView {
        id,
        facts: new,
        birthday,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_broken_file_is_a_fresh_start() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Saved::load(dir.path()), Saved::default());
        std::fs::create_dir_all(dir.path().join(".ipse")).unwrap();
        std::fs::write(dir.path().join(FILE), b"not json").unwrap();
        assert_eq!(Saved::load(dir.path()), Saved::default());
    }

    #[test]
    fn what_was_put_away_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ipse")).unwrap();
        mark_demo(dir.path()).unwrap();
        let mut saved = Saved::load(dir.path());
        assert!(saved.demo);
        saved.seen.push("review".to_owned());
        saved.save(dir.path()).unwrap();
        assert_eq!(seen(dir.path()), vec!["review".to_owned()]);
        assert!(Saved::load(dir.path()).demo);
    }

    fn new_memory(language: Language) -> (tempfile::TempDir, Gateway) {
        use ipse_core::vault::{Settings, Vault};
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings::new(language, "Europe/Paris").unwrap();
        Vault::init(dir.path(), "Inès Roux", settings).unwrap();
        let gateway = Gateway::open(dir.path()).unwrap();
        (dir, gateway)
    }

    #[test]
    fn a_new_memory_opens_the_welcome_guide_until_it_is_done() {
        let (_dir, gateway) = new_memory(Language::Fr);
        assert!(home(&gateway).unwrap().unwrap().welcome);
        change(&gateway, br#"{"welcomed": true}"#).unwrap();
        let guide = home(&gateway).unwrap().unwrap();
        assert!(!guide.welcome);
        assert_eq!(guide.steps.len(), 4);
    }

    #[test]
    fn first_steps_put_away_put_it_away_too() {
        let (_dir, gateway) = new_memory(Language::Fr);
        change(&gateway, br#"{"hide": true}"#).unwrap();
        assert!(home(&gateway).unwrap().is_none());
    }

    #[test]
    fn the_demo_does_not_open_it() {
        let (dir, gateway) = new_memory(Language::En);
        mark_demo(dir.path()).unwrap();
        assert!(!home(&gateway).unwrap().unwrap().welcome);
    }

    #[test]
    fn answers_become_facts_in_the_vault_s_language() {
        let body = AboutBody {
            birthday: None,
            city: Some("  Lyon ".to_owned()),
            work: Some("Infirmière   de nuit".to_owned()),
            projects: vec![
                "Courir un semi".to_owned(),
                " ".to_owned(),
                "Apprendre le piano".to_owned(),
            ],
            interests: Some("Escalade, jazz".to_owned()),
        };
        assert_eq!(
            facts_of(&body, Language::Fr, "décembre 2026").unwrap(),
            [
                "Vit à Lyon",
                "Travail : Infirmière de nuit",
                "Projet en cours (décembre 2026) : Courir un semi",
                "Projet en cours (décembre 2026) : Apprendre le piano",
                "Centres d’intérêt : Escalade, jazz",
            ]
        );
        assert_eq!(
            facts_of(&body, Language::En, "December 2026").unwrap()[..3],
            [
                "Lives in Lyon",
                "Work: Infirmière de nuit",
                "Current project (December 2026): Courir un semi",
            ]
        );
        assert_eq!(month_name(Language::Fr, 2026, 8), "août 2026");
        assert_eq!(month_name(Language::En, 2027, 1), "January 2027");
    }

    #[test]
    fn empty_answers_write_nothing_and_long_ones_are_refused() {
        assert!(
            facts_of(&AboutBody::default(), Language::En, "May 2026")
                .unwrap()
                .is_empty()
        );
        let many = AboutBody {
            projects: (0..9).map(|i| format!("Project {i}")).collect(),
            ..AboutBody::default()
        };
        assert_eq!(
            facts_of(&many, Language::En, "May 2026").unwrap().len(),
            MAX_PROJECTS
        );
        let long = AboutBody {
            work: Some("a".repeat(MAX_ANSWER + 1)),
            ..AboutBody::default()
        };
        assert!(matches!(
            facts_of(&long, Language::En, "May 2026"),
            Err(Error::Refused(_))
        ));

        let (_dir, mut gateway) = new_memory(Language::En);
        let path = gateway.vault().owner_file().to_owned();
        let before = std::fs::read(&path).unwrap();
        let view = about(&mut gateway, br#"{"city": " ", "projects": [""]}"#).unwrap();
        assert!(view.facts.is_empty() && view.birthday.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn the_answers_are_written_in_the_owner_s_file() {
        let (_dir, mut gateway) = new_memory(Language::Fr);
        let view = about(
            &mut gateway,
            r#"{"birthday": "1991-04-12", "city": "Lyon", "work": "Infirmière", "projects": ["Courir un semi"]}"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(view.birthday.as_deref(), Some("1991-04-12"));
        assert_eq!(view.facts.len(), 3);
        let path = gateway.vault().owner_file().to_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("birthday: 1991-04-12"), "{text}");
        assert!(text.contains("Vit à Lyon"), "{text}");
        assert!(text.contains("Travail : Infirmière"), "{text}");
        assert!(text.contains("Projet en cours ("), "{text}");
        let read = MemoryFile::read(&path).unwrap();
        assert_eq!(read.common().id.to_string(), view.id);

        // Asked again, the new facts come after the first ones.
        about(&mut gateway, br#"{"interests": "Jazz"}"#).unwrap();
        let facts = MemoryFile::read(&path).unwrap().sections().facts;
        assert_eq!(facts.len(), 4);
        assert_eq!(facts[3].text, "Centres d’intérêt : Jazz");

        assert!(matches!(
            about(&mut gateway, br#"{"birthday": "not a date"}"#),
            Err(Error::Refused(_))
        ));
    }
}
