use regex::Regex;
use url::{Url};
use once_cell::sync::Lazy;
/// Extract <a href>, <link href>, <img src> from HTML, resolving against base.
/// Returns (hrefs, css_hrefs).
pub fn extract_links_html(html: &str, base: &Url) -> (Vec<Url>, Vec<Url>) {
    use scraper::{Html, Selector};
    let doc = Html::parse_document(html);

    let mut links = Vec::new();
    let mut css = Vec::new();

    // a[href]
    let sel_a = Selector::parse("a[href]").unwrap();
    for el in doc.select(&sel_a) {
        if let Some(h) = el.value().attr("href") {
            if let Ok(u) = base.join(h) {
                links.push(u);
            }
        }
    }

    // link[href] (might be CSS)
    let sel_l = Selector::parse("link[href]").unwrap();
    for el in doc.select(&sel_l) {
        if let Some(h) = el.value().attr("href") {
            if let Ok(u) = base.join(h) {
                // Most link tags are CSS; push to css list to prioritize fetch
                css.push(u);
            }
        }
    }

    // img[src]
    let sel_img = Selector::parse("img[src]").unwrap();
    for el in doc.select(&sel_img) {
        if let Some(s) = el.value().attr("src") {
            if let Ok(u) = base.join(s) {
                links.push(u);
            }
        }
    }

    (links, css)
}

/// Find url(...) references in CSS, resolving against base.
pub fn extract_urls_from_css(css: &str, base: &Url) -> Vec<Url> {
    // Matches url("...") | url('...') | url(unquoted)
    // Capture #1 = double-quoted, #2 = single-quoted, #3 = unquoted
    static RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r#"url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*))\s*\)"#).unwrap()
    });

    let mut out = Vec::new();
    for caps in RE.captures_iter(css) {
        let raw = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .map(|m| m.as_str())
            .unwrap_or("")
            .trim();

        if raw.is_empty() { continue; }
        if raw.starts_with("data:") { continue; } // skip data URIs

        if let Ok(u) = base.join(raw) {
            out.push(u);
        }
    }
    out
}