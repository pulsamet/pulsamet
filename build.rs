use std::collections::HashSet;
use std::fmt::Write;
use std::path::Path;
use std::{env, fs};

use pulldown_cmark::{CodeBlockKind, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use syntect::html::{ClassStyle, ClassedHTMLGenerator};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/schema");
    println!("cargo::rerun-if-changed=resources/docs");

    let documentation = generate_documentation(Path::new("resources/docs"));
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("documentation.rs");
    fs::write(out, documentation).unwrap();
}

/// Les pages du dépôt pulsamet/docs, monté en sous-module, sont converties en HTML ici pour être
/// embarquées dans le binaire : la documentation affichée correspond toujours à la version installée.
fn generate_documentation(root: &Path) -> String {
    let Ok(summary) = fs::read_to_string(root.join("documentation.md")) else {
        println!("cargo::warning=resources/docs est vide : lancez `git submodule update --init`.");
        return "pub static SECTIONS: &[Section] = &[];\n".to_owned();
    };

    let syntaxes = SyntaxSet::load_defaults_newlines();
    let mut code = String::from("pub static SECTIONS: &[Section] = &[\n");
    let mut open = false;

    for line in summary.lines().map(str::trim) {
        if let Some(title) = line.strip_prefix("- ## ") {
            if open {
                code.push_str("    ] },\n");
            }
            writeln!(code, "    Section {{ title: {:?}, pages: &[", title.trim()).unwrap();
            open = true;
        } else if let Some((label, file)) = line.strip_prefix("- [").and_then(|rest| rest.split_once("](")) {
            let file = file.trim_end_matches(')');
            let markdown = fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} introuvable"));
            let page = render(&markdown, &syntaxes);
            let headings: String = page
                .headings
                .iter()
                .map(|(id, text)| format!("({id:?}, {text:?}), "))
                .collect();
            writeln!(
                code,
                "        Page {{ slug: {:?}, label: {:?}, title: {:?}, html: {:?}, headings: &[{headings}] }},",
                file.trim_end_matches(".md"),
                label,
                page.title.as_deref().unwrap_or(label),
                page.html,
            )
            .unwrap();
        }
    }

    if open {
        code.push_str("    ] },\n");
    }
    code.push_str("];\n");
    code
}

struct Rendered {
    title: Option<String>,
    html: String,
    headings: Vec<(String, String)>,
}

/// Le titre de niveau 1 est retiré du HTML pour être affiché par la page, les titres reçoivent les
/// mêmes ancres que sur GitHub et les liens `page.md#ancre` pointent vers `/docs/page#ancre`.
fn render(markdown: &str, syntaxes: &SyntaxSet) -> Rendered {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut events = Parser::new_ext(markdown, options).peekable();
    let mut output: Vec<Event> = Vec::new();
    let mut title = None;
    let mut headings = Vec::new();
    let mut ids = HashSet::new();

    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::Heading {
                level, classes, attrs, ..
            }) => {
                let mut inner = Vec::new();
                for event in events.by_ref() {
                    if matches!(event, Event::End(TagEnd::Heading(_))) {
                        break;
                    }
                    inner.push(link(event));
                }
                let text = plain_text(&inner);

                if level == HeadingLevel::H1 && title.is_none() {
                    title = Some(text);
                    continue;
                }

                let id = unique(ascii(&slug(&text)), &mut ids);
                if level == HeadingLevel::H2 {
                    headings.push((id.clone(), text));
                }
                output.push(Event::Start(Tag::Heading {
                    level,
                    id: Some(CowStr::from(id)),
                    classes,
                    attrs,
                }));
                output.extend(inner);
                output.push(Event::End(TagEnd::Heading(level)));
            }
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) if !language.is_empty() => {
                let mut source = String::new();
                for event in events.by_ref() {
                    match event {
                        Event::End(TagEnd::CodeBlock) => break,
                        Event::Text(text) => source.push_str(&text),
                        _ => {}
                    }
                }
                output.push(Event::Html(CowStr::from(code_block(&language, &source, syntaxes))));
            }
            event => output.push(link(event)),
        }
    }

    let mut html = String::new();
    html::push_html(&mut html, output.into_iter());

    Rendered { title, html, headings }
}

/// Les couleurs viennent de classes `hl-*` stylées par la page, pour suivre le thème clair ou sombre.
fn code_block(language: &str, source: &str, syntaxes: &SyntaxSet) -> String {
    let body = match syntax(language, source, syntaxes) {
        Some(syntax) => {
            let mut generator = ClassedHTMLGenerator::new_with_class_style(
                syntax,
                syntaxes,
                ClassStyle::SpacedPrefixed { prefix: "hl-" },
            );
            for line in LinesWithEndings::from(source) {
                generator
                    .parse_html_for_line_which_includes_newline(line)
                    .unwrap_or_else(|error| panic!("coloration de {language} impossible : {error}"));
            }
            generator.finalize()
        }
        None => escape(source),
    };

    format!(
        "<pre><code class=\"language-{}\">{body}</code></pre>\n",
        escape(language)
    )
}

/// Un extrait PHP sans `<?php` serait lu comme du HTML : il est coloré directement comme du code PHP.
fn syntax<'a>(language: &str, source: &str, syntaxes: &'a SyntaxSet) -> Option<&'a SyntaxReference> {
    match language {
        "php" if !source.trim_start().starts_with("<?php") => {
            syntaxes.find_syntax_by_scope(syntect::parsing::Scope::new("source.php").ok()?)
        }
        "json" => syntaxes.find_syntax_by_extension("json"),
        _ => syntaxes.find_syntax_by_token(language),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn link(event: Event) -> Event {
    match event {
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: CowStr::from(local_url(&dest_url)),
            title,
            id,
        }),
        event => event,
    }
}

fn local_url(url: &str) -> String {
    let (path, anchor) = url
        .split_once('#')
        .map_or((url, None), |(path, anchor)| (path, Some(anchor)));

    match path.strip_suffix(".md") {
        Some(page) if !page.contains(':') && !page.contains('/') => match anchor {
            Some(anchor) => format!("/docs/{page}#{}", ascii(anchor)),
            None => format!("/docs/{page}"),
        },
        None if path.is_empty() => format!("#{}", ascii(anchor.unwrap_or_default())),
        _ => url.to_owned(),
    }
}

fn plain_text(events: &[Event]) -> String {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) | Event::Code(text) => Some(text.as_ref()),
            _ => None,
        })
        .collect()
}

/// Même règle que GitHub, pour que les liens de la documentation marchent aux deux endroits.
fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Inertia cherche l'ancre d'une visite sans décoder l'URL : une ancre accentuée n'est jamais
/// trouvée. Les accents sont donc retirés, des titres comme des liens.
fn ascii(anchor: &str) -> String {
    let mut folded = String::with_capacity(anchor.len());
    for c in anchor.chars() {
        match c {
            'à' | 'â' | 'ä' => folded.push('a'),
            'é' | 'è' | 'ê' | 'ë' => folded.push('e'),
            'î' | 'ï' => folded.push('i'),
            'ô' | 'ö' => folded.push('o'),
            'ù' | 'û' | 'ü' => folded.push('u'),
            'ç' => folded.push('c'),
            'œ' => folded.push_str("oe"),
            'æ' => folded.push_str("ae"),
            c if c.is_ascii() => folded.push(c),
            _ => {}
        }
    }
    folded
}

fn unique(slug: String, ids: &mut HashSet<String>) -> String {
    let mut id = slug.clone();
    let mut suffix = 1;
    while !ids.insert(id.clone()) {
        id = format!("{slug}-{suffix}");
        suffix += 1;
    }
    id
}
