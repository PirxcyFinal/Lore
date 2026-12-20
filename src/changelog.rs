//! What changed in each version, from `changelog.json` at the top of the repository, as rbxcache has it.
//!
//! The file is built into the binary for the version that is running, and read from GitHub when a newer release
//! exists, to show everything an update would bring.
//!
//! `changelog.json` is `{"versions": [...]}`, each a `Version`: the version without a leading `v`, an optional
//! date as `YYYY-MM-DD`, and the list of changes as sentences. `parse` reads it and sorts it newest first,
//! whatever order the file is in. `bundled` is the copy taken in at build time; the window shows it on the About
//! page, and at launch shows this version's changes after a first install or every version since the one last
//! seen after an update. `lore changelog` prints it, and the release workflow writes the release notes from it.
//!
//! `fetch` reads the file from the `main` branch on raw.githubusercontent.com, and `between` keeps the versions
//! after the running one up to and including the latest release, so an entry on `main` for a version not yet
//! released is not shown.
//!
//! Know before changing it: the test `the_bundled_changelog_covers_this_version` fails unless the newest entry
//! is the version in `Cargo.toml` and every version has a change that is not blank, so a version bump needs its
//! entry. Players read the changes exactly as written; they are not translated.

use crate::api::{RELEASES, release_version};
use crate::lang::tr;
use serde::Deserialize;
use std::time::Duration;

const BUNDLED: &str = include_str!("../changelog.json");
const LATEST: &str = "https://raw.githubusercontent.com/PirxcyFinal/Lore/main/changelog.json";
const GITHUB_RELEASE: &str = "https://api.github.com/repos/PirxcyFinal/Lore/releases/latest";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Version {
    /// Without a leading `v`, e.g. `1.1.0`.
    pub version: String,
    /// The release date, `YYYY-MM-DD`.
    #[serde(default)]
    pub date: String,
    pub changes: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    versions: Vec<Version>,
}

/// Reads a changelog, newest version first whatever order the file has.
fn parse(text: &str) -> Option<Vec<Version>> {
    let mut versions = serde_json::from_str::<File>(text).ok()?.versions;
    versions.retain(|v| release_version(&v.version).is_some());
    versions.sort_by_key(|v| std::cmp::Reverse(release_version(&v.version)));
    Some(versions)
}

/// The changelog this binary was built with.
pub fn bundled() -> Vec<Version> {
    parse(BUNDLED).unwrap_or_default()
}

/// The changelog as it is on GitHub now, or nothing when it cannot be had.
fn fetch(agent: &ureq::Agent) -> Option<Vec<Version>> {
    parse(&agent.get(LATEST).call().ok()?.body_mut().with_config().limit(1 << 20).read_to_string().ok()?)
}

/// The versions after `current` up to and including `latest`: what updating brings.
fn between(versions: Vec<Version>, current: &str, latest: &str) -> Vec<Version> {
    let (current, latest) = (release_version(current), release_version(latest));
    versions.into_iter().filter(|v| release_version(&v.version) > current && release_version(&v.version) <= latest).collect()
}

pub fn since(seen: &str, versions: &[Version]) -> Vec<Version> {
    if release_version(seen).is_none() { versions.first().cloned().into_iter().collect() } else { between(versions.to_vec(), seen, CURRENT) }
}

#[derive(Debug)]
pub struct Update {
    pub version: String,
    pub news: Vec<Version>,
}

impl Update {
    pub fn url(&self) -> String {
        format!("{RELEASES}/tag/v{}", self.version)
    }
}

/// Check the latest published release independently of the server announcement.
pub fn check() -> Result<Option<Update>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(5))).build().into();
    let read =
        (|| agent.get(GITHUB_RELEASE).header("User-Agent", "Lore").call().ok()?.body_mut().with_config().limit(1 << 20).read_to_string().ok())();
    let version = read.and_then(|read| newer_tag(&read, CURRENT)).ok_or_else(|| tr!("Could not check for updates. Try again later.").to_owned())?;
    Ok(version.map(|version| {
        let news = fetch(&agent).map(|all| between(all, CURRENT, &version)).unwrap_or_default();
        Update { version, news }
    }))
}

fn newer_tag(body: &str, installed: &str) -> Option<Option<String>> {
    let release: serde_json::Value = serde_json::from_str(body).ok()?;
    let version = release.get("tag_name")?.as_str()?.strip_prefix('v')?;
    Some((release_version(version)? > release_version(installed)?).then(|| version.to_owned()))
}

/// The changelog as `lore changelog` prints it.
pub fn printed() -> String {
    let version = |v: Version| format!("{}  {}\n{}", v.version, v.date, v.changes.iter().map(|change| format!("  - {change}\n")).collect::<String>());
    bundled().into_iter().map(version).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_changelog_covers_this_version() {
        let versions = bundled();
        let newest = versions.first().expect("changelog.json lists no versions");
        assert_eq!(newest.version, env!("CARGO_PKG_VERSION"), "changelog.json has no entry for the version being built");
        assert!(versions.iter().all(|v| !v.changes.is_empty() && v.changes.iter().all(|c| !c.trim().is_empty())));
        assert!(printed().starts_with(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn an_update_shows_every_version_in_between() {
        let text = r#"{"versions": [
            {"version": "1.0.0", "changes": ["first"]},
            {"version": "2.0.0", "date": "2027-01-01", "changes": ["big"]},
            {"version": "1.10.0", "changes": ["later"]},
            {"version": "1.2.0", "changes": ["early"]},
            {"version": "2.1.0", "changes": ["not out yet"]}
        ]}"#;
        let versions = parse(text).unwrap();
        assert_eq!(versions.iter().map(|v| v.version.as_str()).collect::<Vec<_>>(), ["2.1.0", "2.0.0", "1.10.0", "1.2.0", "1.0.0"]);
        let news = between(versions, "1.2.0", "2.0.0");
        assert_eq!(news.iter().map(|v| v.version.as_str()).collect::<Vec<_>>(), ["2.0.0", "1.10.0"]);
        assert_eq!(news[0].date, "2027-01-01");
        assert!(parse("[]").is_none());
    }

    #[test]
    fn first_install_shows_only_this_version_and_updates_show_unseen_versions() {
        let all = bundled();
        assert_eq!(since("", &all), [all[0].clone()]);
        assert!(since(CURRENT, &all).is_empty());
        assert_eq!(since("1.0.0", &all), all.into_iter().filter(|v| v.version != "1.0.0").collect::<Vec<_>>());
    }

    #[test]
    fn release_tags_must_be_stable_and_newer() {
        assert_eq!(newer_tag(r#"{"tag_name":"v1.10.0"}"#, "1.9.0"), Some(Some("1.10.0".into())));
        assert_eq!(newer_tag(r#"{"tag_name":"v1.9.0"}"#, "1.9.0"), Some(None));
        assert_eq!(newer_tag(r#"{"tag_name":"v1.10.0-beta"}"#, "1.9.0"), None);
        assert_eq!(newer_tag("{}", "1.9.0"), None);
    }
}
