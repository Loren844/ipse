//! First-party connectors, built into the `ipse` program (decision 0002, connectors
//! spec Q1). Each runs in its own process, started as `ipse connector <name>`.

pub(crate) mod calendar;
pub(crate) mod cloud;
pub(crate) mod contacts;
mod content_line;
pub(crate) mod dav;
pub(crate) mod homeassistant;
pub(crate) mod immich;
pub(crate) mod jellyfin;
pub(crate) mod rest;
pub(crate) mod stays;
pub(crate) mod timeline;

use ipse_core::{Error, Result};

/// Runs the connector `name` on standard input and output.
pub(crate) fn run(name: &str) -> Result<()> {
    let stdin = std::io::stdin().lock();
    let stdout = std::io::stdout().lock();
    let outcome = match name {
        calendar::ID => calendar::run(stdin, stdout),
        contacts::ID => contacts::run(stdin, stdout),
        dav::ID => dav::run(stdin, stdout),
        cloud::GOOGLE_ID => cloud::run(cloud::GOOGLE, stdin, stdout),
        cloud::MICROSOFT_ID => cloud::run(cloud::MICROSOFT, stdin, stdout),
        homeassistant::ID => homeassistant::run(stdin, stdout),
        jellyfin::ID => jellyfin::run(stdin, stdout),
        immich::ID => immich::run(stdin, stdout),
        timeline::ID => timeline::run(stdin, stdout),
        _ => {
            return Err(Error::Refused(format!(
                "There is no built-in connector named {name:?}."
            )));
        }
    };
    outcome.map_err(|e| Error::Refused(e.to_string()))
}
