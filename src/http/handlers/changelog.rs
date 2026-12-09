use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use serde::Serialize;

use crate::models::User;
use crate::updates;

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    if !user.is_admin {
        return Err(laravel::abort(403));
    }

    let update = updates::available().await?.map(|release| AvailableUpdate {
        sections: sections(&release.notes),
        version: release.version,
        date: release.published_at.map(|at| at.chars().take(10).collect()),
        url: release.url,
    });

    Ok(inertia::render(
        "Changelog",
        props! {
            current => env!("CARGO_PKG_VERSION"),
            update => update,
            releases => releases(CHANGELOG),
        },
    ))
}

#[derive(Serialize)]
struct AvailableUpdate {
    version: String,
    date: Option<String>,
    url: String,
    sections: Vec<Section>,
}

#[derive(Serialize)]
struct Release {
    version: String,
    date: Option<String>,
    sections: Vec<Section>,
}

#[derive(Serialize)]
struct Section {
    title: String,
    items: Vec<String>,
}

/// Lit le format du `CHANGELOG.md` : `## version - date`, `### rubrique`, puis une liste à puces.
/// La mise en forme dans le texte des points (`**gras**`, `` `code` ``) est laissée à l'interface.
fn releases(changelog: &str) -> Vec<Release> {
    let mut releases: Vec<Release> = Vec::new();

    for line in changelog.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            let (version, date) = match heading.split_once(" - ") {
                Some((version, date)) => (version, Some(date.trim().to_owned())),
                None => (heading, None),
            };
            releases.push(Release {
                version: version.trim().to_owned(),
                date,
                sections: Vec::new(),
            });
        } else if let Some(title) = line.strip_prefix("### ") {
            if let Some(release) = releases.last_mut() {
                release.sections.push(Section {
                    title: title.trim().to_owned(),
                    items: Vec::new(),
                });
            }
        } else if let Some(section) = releases.last_mut().and_then(|release| release.sections.last_mut()) {
            if let Some(item) = line.strip_prefix("- ") {
                section.items.push(item.trim().to_owned());
            } else if let (Some(item), false) = (section.items.last_mut(), line.trim().is_empty()) {
                item.push(' ');
                item.push_str(line.trim());
            }
        }
    }

    releases
}

/// Les notes d'une release GitHub reprennent la rubrique de sa version dans le `CHANGELOG.md`.
fn sections(notes: &str) -> Vec<Section> {
    releases(&format!("## notes\n{notes}"))
        .pop()
        .map(|release| release.sections)
        .unwrap_or_default()
}
