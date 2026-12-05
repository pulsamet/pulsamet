use laravel::http::Redirect;
use laravel::inertia::{self, Page as InertiaPage, props};
use laravel::prelude::*;

include!(concat!(env!("OUT_DIR"), "/documentation.rs"));

pub struct Section {
    title: &'static str,
    pages: &'static [Page],
}

pub struct Page {
    slug: &'static str,
    label: &'static str,
    title: &'static str,
    html: &'static str,
    headings: &'static [(&'static str, &'static str)],
}

pub async fn index() -> laravel::Result<Redirect> {
    let first = pages().next().ok_or_else(|| laravel::abort(404))?;

    Ok(Redirect::to(format!("/docs/{}", first.slug)))
}

pub async fn show(Params(slug): Params<String>) -> laravel::Result<InertiaPage> {
    let page = pages()
        .find(|page| page.slug == slug)
        .ok_or_else(|| laravel::abort(404))?;

    let navigation: Vec<_> = SECTIONS
        .iter()
        .map(|section| {
            let pages: Vec<_> = section
                .pages
                .iter()
                .map(|page| serde_json::json!({ "slug": page.slug, "label": page.label }))
                .collect();
            serde_json::json!({ "title": section.title, "pages": pages })
        })
        .collect();

    Ok(inertia::render(
        "Documentation",
        props! {
            navigation,
            page => serde_json::json!({
                "slug": page.slug,
                "title": page.title,
                "html": page.html,
                "headings": page.headings.iter().map(|(id, text)| serde_json::json!({ "id": id, "text": text })).collect::<Vec<_>>(),
            }),
        },
    ))
}

fn pages() -> impl Iterator<Item = &'static Page> {
    SECTIONS.iter().flat_map(|section| section.pages)
}
