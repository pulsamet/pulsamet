use sha2::{Digest, Sha256};

pub fn visitor_key(salt: &[u8], site_id: u64, ip: &str, user_agent: &str) -> u64 {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(site_id.to_be_bytes());
    hasher.update(ip.as_bytes());
    hasher.update([0u8]);
    hasher.update(user_agent.as_bytes());
    let digest = hasher.finalize();
    u64::from_be_bytes(digest[..8].try_into().expect("SHA-256 digest has 32 bytes"))
}

pub(crate) fn strip_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

pub fn host_allowed(host: &str, allowed: &[String]) -> bool {
    let host = host.trim().to_lowercase();
    let host = strip_www(&host);
    allowed.iter().any(|entry| {
        let entry = entry.trim().to_lowercase();
        match entry.strip_prefix("*.") {
            Some(base) => {
                let base = strip_www(base);
                host == base || host.strip_suffix(base).is_some_and(|rest| rest.ends_with('.'))
            }
            None => strip_www(&entry) == host,
        }
    })
}

pub fn path_excluded(path: &str, patterns: &[String]) -> bool {
    patterns
        .iter()
        .any(|pattern| !pattern.is_empty() && glob_matches(pattern, path))
}

fn glob_matches(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(index) = rest.find(part) else {
            return false;
        };
        rest = &rest[index + part.len()..];
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn visitor_key_is_stable_and_depends_on_every_input() {
        let key = visitor_key(b"salt", 1, "1.2.3.4", "UA");
        assert_eq!(key, visitor_key(b"salt", 1, "1.2.3.4", "UA"));
        assert_ne!(key, visitor_key(b"other", 1, "1.2.3.4", "UA"));
        assert_ne!(key, visitor_key(b"salt", 2, "1.2.3.4", "UA"));
        assert_ne!(key, visitor_key(b"salt", 1, "1.2.3.5", "UA"));
        assert_ne!(key, visitor_key(b"salt", 1, "1.2.3.4", "UB"));
    }

    #[test]
    fn visitor_key_separates_ip_from_user_agent() {
        assert_ne!(
            visitor_key(b"s", 1, "1.2.3.4", "5UA"),
            visitor_key(b"s", 1, "1.2.3.45", "UA")
        );
    }

    #[test]
    fn host_matching_ignores_case_and_www() {
        let allowed = list(&["Example.com"]);
        assert!(host_allowed("www.EXAMPLE.com", &allowed));
        assert!(host_allowed("example.com", &list(&["www.example.com"])));
        assert!(!host_allowed("blog.example.com", &allowed));
        assert!(!host_allowed("example.com", &[]));
    }

    #[test]
    fn wildcard_host_accepts_apex_and_subdomains_only() {
        let allowed = list(&["*.example.com"]);
        assert!(host_allowed("example.com", &allowed));
        assert!(host_allowed("blog.example.com", &allowed));
        assert!(host_allowed("a.b.example.com", &allowed));
        assert!(!host_allowed("badexample.com", &allowed));
        assert!(!host_allowed("example.com.evil.io", &allowed));
    }

    #[test]
    fn path_patterns_use_glob_on_the_full_path() {
        let patterns = list(&["/admin*", "/preview/*/draft"]);
        assert!(path_excluded("/admin", &patterns));
        assert!(path_excluded("/admin/users/1", &patterns));
        assert!(path_excluded("/preview/42/draft", &patterns));
        assert!(path_excluded("/preview/a/b/draft", &patterns));
        assert!(!path_excluded("/preview/42/final", &patterns));
        assert!(!path_excluded("/blog/admin", &patterns));
        assert!(!path_excluded("/administrator-guide-x/", &list(&["/admin"])));
    }

    #[test]
    fn exact_pattern_requires_full_match() {
        assert!(path_excluded("/health", &list(&["/health"])));
        assert!(!path_excluded("/health/deep", &list(&["/health"])));
    }
}
