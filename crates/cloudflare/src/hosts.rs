//! Périmètre des hostnames d'un site dans une zone Cloudflare.
//!
//! Reprend les règles de `host_allowed` de l'Analytics : `www.` est ignoré, `*.base` couvre
//! `base` et tous ses sous-domaines. Une zone voit tout son domaine : le filtre limite ce qui est
//! importé aux hostnames du site.

use crate::fields::HOST;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostScope {
    exact: Vec<String>,
    wildcards: Vec<String>,
    excluded: Vec<String>,
    covered: Vec<String>,
    ignored: Vec<String>,
}

impl HostScope {
    /// `domains` : domaine principal et domaines acceptés du site, `*.base` possible.
    /// `excluded` : hostnames de la zone à écarter, par exemple un sous-domaine qui a son propre site.
    pub fn new(zone: &str, domains: &[String], excluded: &[String]) -> Self {
        let zone = zone.trim().trim_end_matches('.').to_lowercase();
        let mut scope = Self::default();

        for entry in domains {
            let entry = entry.trim().to_lowercase();
            let (base, wildcard) = match entry.strip_prefix("*.") {
                Some(base) => (strip_www(base), true),
                None => (strip_www(&entry), false),
            };

            if !is_hostname(base) || !in_zone(base, &zone) {
                push_unique(&mut scope.ignored, entry);
                continue;
            }

            if wildcard {
                push_unique(&mut scope.wildcards, base.to_owned());
                push_unique(&mut scope.covered, format!("*.{base}"));
            } else {
                push_unique(&mut scope.exact, base.to_owned());
                push_unique(&mut scope.exact, format!("www.{base}"));
                push_unique(&mut scope.covered, base.to_owned());
                push_unique(&mut scope.covered, format!("www.{base}"));
            }
        }

        for host in excluded {
            let host = host.trim().to_lowercase();
            let host = strip_www(&host);
            if is_hostname(host) {
                push_unique(&mut scope.excluded, host.to_owned());
                push_unique(&mut scope.excluded, format!("www.{host}"));
            }
        }

        scope
    }

    pub fn is_empty(&self) -> bool {
        self.exact.is_empty() && self.wildcards.is_empty()
    }

    /// Hostnames ou jokers importés, pour l'affichage.
    pub fn covered(&self) -> &[String] {
        &self.covered
    }

    /// Domaines du site hors de la zone (ou invalides), écartés de l'import.
    pub fn ignored(&self) -> &[String] {
        &self.ignored
    }

    pub fn excluded(&self) -> &[String] {
        &self.excluded
    }

    /// Le périmètre importe-t-il ce hostname ? Utile pour signaler le trafic d'un autre site de la même zone.
    pub fn includes(&self, host: &str) -> bool {
        let host = host.trim().to_lowercase();
        if self.excluded.contains(&host) {
            return false;
        }

        self.exact.contains(&host)
            || self
                .wildcards
                .iter()
                .any(|base| host == *base || host.ends_with(&format!(".{base}")))
    }

    /// Condition GraphQL sur le hostname, à insérer dans un `AND` de filtre. `None` si rien n'est couvert.
    pub fn filter(&self) -> Option<String> {
        let mut any = Vec::new();
        if !self.exact.is_empty() {
            let hosts: Vec<String> = self.exact.iter().map(|host| format!("\"{host}\"")).collect();
            any.push(format!("{{{HOST}_in: [{}]}}", hosts.join(", ")));
        }
        for base in &self.wildcards {
            any.push(format!(
                "{{OR: [{{{HOST}: \"{base}\"}}, {{{HOST}_like: \"%.{base}\"}}]}}"
            ));
        }

        let included = match any.len() {
            0 => return None,
            1 => any.remove(0),
            _ => format!("{{OR: [{}]}}", any.join(", ")),
        };
        if self.excluded.is_empty() {
            return Some(included);
        }

        // Pas d'opérateur `_notin` documenté : une exclusion par hostname.
        let excluded: Vec<String> = self
            .excluded
            .iter()
            .map(|host| format!("{{{HOST}_neq: \"{host}\"}}"))
            .collect();

        Some(format!("{{AND: [{included}, {}]}}", excluded.join(", ")))
    }
}

fn strip_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// Appartenance sur une frontière de label : `blog.aipix.fr` est dans `aipix.fr`, `monaipix.fr` non.
pub fn in_zone(host: &str, zone: &str) -> bool {
    !zone.is_empty() && (host == zone || host.strip_suffix(zone).is_some_and(|rest| rest.ends_with('.')))
}

/// Seuls les hostnames sûrs entrent dans le texte d'une requête GraphQL.
fn is_hostname(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_')
        })
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn a_subdomain_site_only_covers_itself_and_its_www() {
        let scope = HostScope::new("aipix.fr", &list(&["hinai.aipix.fr"]), &[]);

        assert_eq!(
            scope.filter().unwrap(),
            r#"{clientRequestHTTPHost_in: ["hinai.aipix.fr", "www.hinai.aipix.fr"]}"#
        );
        assert!(scope.includes("www.hinai.aipix.fr"));
        assert!(!scope.includes("aipix.fr"));
        assert!(!scope.includes("autre.aipix.fr"));
    }

    #[test]
    fn an_apex_site_does_not_include_its_other_subdomains() {
        let scope = HostScope::new("aipix.fr", &list(&["aipix.fr", "www.aipix.fr"]), &[]);

        assert_eq!(
            scope.filter().unwrap(),
            r#"{clientRequestHTTPHost_in: ["aipix.fr", "www.aipix.fr"]}"#
        );
        assert!(!scope.includes("hinai.aipix.fr"));
    }

    #[test]
    fn a_wildcard_covers_the_apex_and_every_subdomain() {
        let scope = HostScope::new("aipix.fr", &list(&["*.aipix.fr"]), &[]);

        assert_eq!(
            scope.filter().unwrap(),
            r#"{OR: [{clientRequestHTTPHost: "aipix.fr"}, {clientRequestHTTPHost_like: "%.aipix.fr"}]}"#
        );
        assert!(scope.includes("aipix.fr"));
        assert!(scope.includes("a.b.aipix.fr"));
        assert!(!scope.includes("monaipix.fr"));
    }

    #[test]
    fn an_excluded_host_is_removed_from_a_wildcard() {
        let scope = HostScope::new("aipix.fr", &list(&["*.aipix.fr"]), &list(&["hinai.aipix.fr"]));

        assert_eq!(
            scope.filter().unwrap(),
            "{AND: [{OR: [{clientRequestHTTPHost: \"aipix.fr\"}, {clientRequestHTTPHost_like: \"%.aipix.fr\"}]}, \
             {clientRequestHTTPHost_neq: \"hinai.aipix.fr\"}, {clientRequestHTTPHost_neq: \"www.hinai.aipix.fr\"}]}"
        );
        assert!(!scope.includes("hinai.aipix.fr"));
        assert!(scope.includes("blog.aipix.fr"));
    }

    #[test]
    fn domains_outside_the_zone_are_ignored_on_a_label_boundary() {
        let scope = HostScope::new(
            "aipix.fr",
            &list(&["monaipix.fr", "localhost", "blog.aipix.fr", "*.autre.fr"]),
            &[],
        );

        assert_eq!(scope.covered(), ["blog.aipix.fr", "www.blog.aipix.fr"]);
        assert_eq!(scope.ignored(), ["monaipix.fr", "localhost", "*.autre.fr"]);
    }

    #[test]
    fn several_domains_are_combined_and_unsafe_names_are_rejected() {
        let scope = HostScope::new(
            "aipix.fr",
            &list(&["aipix.fr", "*.docs.aipix.fr", "bad\".aipix.fr"]),
            &[],
        );

        assert_eq!(
            scope.filter().unwrap(),
            "{OR: [{clientRequestHTTPHost_in: [\"aipix.fr\", \"www.aipix.fr\"]}, \
             {OR: [{clientRequestHTTPHost: \"docs.aipix.fr\"}, {clientRequestHTTPHost_like: \"%.docs.aipix.fr\"}]}]}"
        );
        assert_eq!(scope.ignored(), ["bad\".aipix.fr"]);
    }

    #[test]
    fn nothing_covered_gives_no_filter() {
        let scope = HostScope::new("aipix.fr", &list(&["localhost"]), &[]);

        assert!(scope.is_empty());
        assert!(scope.filter().is_none());
    }
}
