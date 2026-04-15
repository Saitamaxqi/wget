// HTML/CSS link extraction + rewrite helpers: resolve URLs against a base and map them to local mirror-relative paths.
use regex::Regex;
use url::{Url};
use once_cell::sync::Lazy;
use std::path::Path;
use crate::mirror::storage;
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

/// Find inline CSS url(...) references in HTML style attributes and <style> blocks.
pub fn extract_inline_css_urls_html(html: &str, base: &Url) -> Vec<Url> {
    use scraper::{Html, Selector};

    let doc = Html::parse_document(html);
    let mut out = Vec::new();

    let sel_style_attr = Selector::parse("[style]").unwrap();
    for el in doc.select(&sel_style_attr) {
        if let Some(style) = el.value().attr("style") {
            out.extend(extract_urls_from_css(style, base));
        }
    }

    let sel_style_tag = Selector::parse("style").unwrap();
    for el in doc.select(&sel_style_tag) {
        let css_text: String = el.text().collect();
        out.extend(extract_urls_from_css(&css_text, base));
    }

    out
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

/// Rewrite href/src in HTML to relative local paths.
pub fn rewrite_links_html(html: &str, page_url: &Url, mirror_root: &Path, page_disk_path: &Path) -> String {
    // Matches href="..." / src='...' (case-insensitive on attr name)
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"(?i)\b(href|src)\s*=\s*("([^"]*)"|'([^']*)')"#).unwrap());

    RE.replace_all(html, |caps: &regex::Captures| {
        let val = caps.get(3).or_else(|| caps.get(4)).map(|m| m.as_str()).unwrap_or("");
        // Skip data: and anchors/mailto etc.
        if val.is_empty() || val.starts_with('#') || val.starts_with("data:") || val.starts_with("mailto:") || val.starts_with("javascript:") {
            caps.get(0).unwrap().as_str().to_string()
        } else {
            match page_url.join(val) {
                Ok(abs) => {
                    let target = storage::map_any_path(mirror_root, &abs);
                    let rel = storage::rel_from(page_disk_path, &target);
                    // Rebuild using the original quote kind
                    if caps.get(3).is_some() {
                        format!("{}=\"{}\"", &caps[1], rel)
                    } else {
                        format!("{}='{}'", &caps[1], rel)
                    }
                }
                Err(_) => caps.get(0).unwrap().as_str().to_string(),
            }
        }
    }).into_owned()
}

/// Rewrite inline CSS url(...) in style attributes and <style> blocks.
pub fn rewrite_inline_css_urls_html(html: &str, page_url: &Url, mirror_root: &Path, page_disk_path: &Path) -> String {
    // style="..." or style='...'
    static RE_STYLE_ATTR: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r#"(?is)\bstyle\s*=\s*(\"([^\"]*)\"|'([^']*)')"#).unwrap()
    });

    // <style ...> ... </style>
    static RE_STYLE_TAG: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r#"(?is)(<style\b[^>]*>)(.*?)(</style>)"#).unwrap()
    });

    let with_attrs = RE_STYLE_ATTR.replace_all(html, |caps: &regex::Captures| {
        let css = caps
            .get(2)
            .or_else(|| caps.get(3))
            .map(|m| m.as_str())
            .unwrap_or("");

        let rewritten = rewrite_urls_in_css(css, page_url, mirror_root, page_disk_path);
        if caps.get(2).is_some() {
            format!("style=\"{}\"", rewritten)
        } else {
            format!("style='{}'", rewritten)
        }
    });

    RE_STYLE_TAG
        .replace_all(&with_attrs, |caps: &regex::Captures| {
            let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let css = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let suffix = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let rewritten = rewrite_urls_in_css(css, page_url, mirror_root, page_disk_path);
            format!("{}{}{}", prefix, rewritten, suffix)
        })
        .into_owned()
}

/// Rewrite url(...) in CSS to relative local paths.
pub fn rewrite_urls_in_css(css: &str, base: &Url, mirror_root: &Path, css_disk_path: &Path) -> String {
    // url("...") | url('...') | url(unquoted)  (no backrefs)
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*))\s*\)"#).unwrap());

    RE.replace_all(css, |caps: &regex::Captures| {
        let raw = caps.get(1).or_else(|| caps.get(2)).or_else(|| caps.get(3)).map(|m| m.as_str()).unwrap_or("").trim();
        if raw.is_empty() || raw.starts_with("data:") {
            caps.get(0).unwrap().as_str().to_string()
        } else {
            match base.join(raw) {
                Ok(abs) => {
                    let target = storage::map_any_path(mirror_root, &abs);
                    let rel = storage::rel_from(css_disk_path, &target);
                    format!("url({})", if caps.get(1).is_some() { format!("\"{}\"", rel) }
                                   else if caps.get(2).is_some() { format!("\'{}\'", rel) }
                                   else { rel })
                }
                Err(_) => caps.get(0).unwrap().as_str().to_string(),
            }
        }
    }).into_owned()
}