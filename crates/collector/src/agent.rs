use woothee::parser::Parser;

use crate::Device;

const BOT_MARKERS: [&str; 7] = ["bot", "spider", "crawl", "headless", "lighthouse", "slurp", "preview"];
const MAX_BOT_NAME_LEN: usize = 60;

pub(crate) struct Client {
    pub device: Device,
    pub browser: String,
    /// Version majeure seule : les versions complètes rendraient l'appareil trop identifiable.
    pub browser_version: String,
    pub os: String,
}

/// Nomme le robot derrière un user-agent, ou `None` pour un navigateur ordinaire.
/// Un user-agent vide donne un nom vide.
pub(crate) fn bot_name(user_agent: &str) -> Option<String> {
    let user_agent = user_agent.trim();
    if user_agent.is_empty() {
        return Some(String::new());
    }
    let marked = user_agent
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '(' | ')' | ',' | '+'))
        .find(|token| {
            let lowered = token.to_lowercase();
            BOT_MARKERS.iter().any(|marker| lowered.contains(marker))
        });
    if let Some(token) = marked {
        let name = token.split('/').next().unwrap_or(token);
        return Some(name.chars().take(MAX_BOT_NAME_LEN).collect());
    }
    Parser::new()
        .parse(user_agent)
        .filter(|result| result.category == "crawler")
        .map(|result| result.name.to_string())
}

pub(crate) fn client(user_agent: &str) -> Client {
    let parsed = Parser::new().parse(user_agent);
    let (name, version, os, category) = parsed
        .as_ref()
        .map(|result| (result.name, result.version, result.os, result.category))
        .unwrap_or_default();
    let browser = browser_family(user_agent, name);
    Client {
        device: device_from_category(category, os),
        browser: browser.to_string(),
        browser_version: major_version(user_agent, browser, version),
        os: os_family(os).to_string(),
    }
}

fn device_from_category(category: &str, os: &str) -> Device {
    match (category, os) {
        (_, "iPad") => Device::Tablet,
        ("smartphone" | "mobilephone", _) => Device::Mobile,
        ("pc", _) => Device::Desktop,
        _ => Device::Unknown,
    }
}

fn browser_family(user_agent: &str, name: &str) -> &'static str {
    if user_agent.contains("SamsungBrowser") {
        return "Samsung Internet";
    }
    if ["Edg/", "Edge/", "EdgA/", "EdgiOS/"]
        .iter()
        .any(|token| user_agent.contains(token))
    {
        return "Edge";
    }
    if user_agent.contains("OPR/") || user_agent.contains("Opera") {
        return "Opera";
    }
    match name {
        "Chrome" => "Chrome",
        "Safari" => "Safari",
        "Firefox" => "Firefox",
        "Edge" => "Edge",
        "Opera" => "Opera",
        "Internet Explorer" => "Internet Explorer",
        _ => "Unknown",
    }
}

/// Lit la version dans le jeton propre à la famille : celle que donne woothee est souvent celle de
/// Chrome pour les navigateurs qui en dérivent (Edge, Opera, Samsung Internet).
fn major_version(user_agent: &str, browser: &str, parsed_version: &str) -> String {
    let tokens: &[&str] = match browser {
        "Samsung Internet" => &["SamsungBrowser/"],
        "Edge" => &["Edg/", "EdgA/", "EdgiOS/", "Edge/"],
        "Opera" => &["OPR/", "OPiOS/"],
        "Chrome" => &["CriOS/", "Chrome/"],
        "Firefox" => &["FxiOS/", "Firefox/"],
        "Safari" => &["Version/"],
        "Unknown" => return String::new(),
        _ => &[],
    };
    let version = tokens
        .iter()
        .find_map(|token| user_agent.split_once(token).map(|(_, rest)| rest))
        .unwrap_or(parsed_version);
    version.chars().take_while(char::is_ascii_digit).collect()
}

fn os_family(os: &str) -> &'static str {
    if os.starts_with("Windows") {
        return "Windows";
    }
    match os {
        "Mac OSX" => "macOS",
        "iPhone" | "iPad" | "iPod" | "iOS" => "iOS",
        "Android" => "Android",
        "ChromeOS" => "ChromeOS",
        "Linux" => "Linux",
        _ => "Unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME_WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
    const EDGE_WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36 Edg/120.0.0.0";
    const SAFARI_IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
    const FIREFOX_MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:121.0) Gecko/20100101 Firefox/121.0";
    const SAMSUNG_ANDROID: &str = "Mozilla/5.0 (Linux; Android 13; SM-S918B) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/23.0 Chrome/115.0.0.0 Mobile Safari/537.36";

    #[test]
    fn names_bots() {
        assert_eq!(bot_name("  ").as_deref(), Some(""));
        assert_eq!(
            bot_name("Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)").as_deref(),
            Some("Googlebot")
        );
        assert_eq!(
            bot_name("Mozilla/5.0 HeadlessChrome/120.0.0.0 Safari/537.36").as_deref(),
            Some("HeadlessChrome")
        );
        assert_eq!(
            bot_name("Mozilla/5.0 (compatible; AhrefsBot/7.0; +http://ahrefs.com/robot/)").as_deref(),
            Some("AhrefsBot")
        );
        assert_eq!(bot_name(CHROME_WINDOWS), None);
        assert_eq!(bot_name(SAFARI_IPHONE), None);
    }

    #[test]
    fn reduces_agents_to_readable_families() {
        let chrome = client(CHROME_WINDOWS);
        assert_eq!((chrome.browser.as_str(), chrome.os.as_str()), ("Chrome", "Windows"));
        assert_eq!(chrome.browser_version, "120");
        assert_eq!(chrome.device, Device::Desktop);

        let edge = client(EDGE_WINDOWS);
        assert_eq!((edge.browser.as_str(), edge.browser_version.as_str()), ("Edge", "120"));

        let iphone = client(SAFARI_IPHONE);
        assert_eq!((iphone.browser.as_str(), iphone.os.as_str()), ("Safari", "iOS"));
        assert_eq!(iphone.browser_version, "17");
        assert_eq!(iphone.device, Device::Mobile);

        let firefox = client(FIREFOX_MAC);
        assert_eq!((firefox.browser.as_str(), firefox.os.as_str()), ("Firefox", "macOS"));
        assert_eq!(firefox.browser_version, "121");

        let samsung = client(SAMSUNG_ANDROID);
        assert_eq!(
            (samsung.browser.as_str(), samsung.os.as_str()),
            ("Samsung Internet", "Android")
        );
        assert_eq!(samsung.browser_version, "23");
    }

    #[test]
    fn unknown_agent_yields_unknown_values() {
        let unknown = client("curl/8.0");
        assert_eq!(unknown.browser, "Unknown");
        assert_eq!(unknown.browser_version, "");
        assert_eq!(unknown.os, "Unknown");
        assert_eq!(unknown.device, Device::Unknown);
    }
}
