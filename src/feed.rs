//! Reading RSS and Atom feeds (entries with title, link, date and summary, plain text) and web
//! pages (their title and readable text).

use quick_xml::{Reader, events::Event};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub title: String,
    pub link: String,
    pub date: String,
    pub summary: String,
}

/// Fetches a feed (at most 5 minutes, 32 MB).
pub async fn fetch(url: &str) -> Result<String, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("the feed's address must start with https:// or http://".into());
    }
    let client = reqwest::Client::builder()
        .user_agent("zetlyn/0.1 (feed and page reader)")
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(url).send().await.map_err(|e| format!("the feed could not be fetched: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("the feed answered HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 32 << 20 {
        return Err("the feed is larger than 32 MB".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The entries of an RSS (`item`) or Atom (`entry`) feed.
pub fn parse(xml: &str) -> Result<Vec<Entry>, String> {
    if is_page(xml) {
        return Err("the address gives a web page, not an RSS or Atom feed".into());
    }
    let mut reader = Reader::from_str(xml);
    let mut entries = vec![];
    let mut cur: Option<Entry> = None;
    let mut field = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if name == "item" || name == "entry" {
                    cur = Some(Entry::default());
                }
                if name == "link" {
                    atom_link(&mut cur, &e);
                }
                field = name;
            }
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"link" {
                    atom_link(&mut cur, &e);
                }
            }
            Ok(Event::End(e)) => {
                let n = e.local_name();
                if n.as_ref() == b"item" || n.as_ref() == b"entry" {
                    if let Some(mut en) = cur.take() {
                        en.title = plain(&en.title);
                        en.summary = plain(&en.summary);
                        en.link = en.link.trim().to_string();
                        en.date = en.date.trim().to_string();
                        entries.push(en);
                    }
                }
                field.clear();
            }
            Ok(Event::Text(t)) => {
                let s = t.unescape().map(|c| c.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(&t).into_owned());
                push(&mut cur, &field, &s);
            }
            Ok(Event::CData(t)) => push(&mut cur, &field, &String::from_utf8_lossy(&t)),
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("the feed is not valid XML (at {}): {e}", reader.buffer_position())),
            _ => {}
        }
    }
    Ok(entries)
}

fn atom_link(cur: &mut Option<Entry>, e: &quick_xml::events::BytesStart) {
    let Some(en) = cur.as_mut() else { return };
    let mut href = None;
    let mut rel = None;
    for a in e.attributes().flatten() {
        match a.key.local_name().as_ref() {
            b"href" => href = Some(String::from_utf8_lossy(&a.value).into_owned()),
            b"rel" => rel = Some(String::from_utf8_lossy(&a.value).into_owned()),
            _ => {}
        }
    }
    if let Some(h) = href {
        if en.link.is_empty() || rel.as_deref() == Some("alternate") {
            en.link = h;
        }
    }
}

fn push(cur: &mut Option<Entry>, field: &str, s: &str) {
    let Some(en) = cur.as_mut() else { return };
    let target = match field {
        "title" => &mut en.title,
        "link" => &mut en.link,
        "pubDate" | "published" | "updated" | "date" => &mut en.date,
        "description" | "summary" | "content" => &mut en.summary,
        _ => return,
    };
    target.push_str(s);
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&nbsp;", " ")
}

/// Plain text from HTML-ish text: tags removed, entities decoded, spaces collapsed.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in unescape(s).chars() {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rss_and_atom_entries() {
        let rss = r#"<rss><channel><title>T</title><item><title>Software &amp; mehr</title><link>https://a/1</link><pubDate>Mon, 14 Dec 2026</pubDate><description><![CDATA[<p>Text <b>hier</b></p>]]></description></item></channel></rss>"#;
        let e = parse(rss).unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].title, "Software & mehr");
        assert_eq!(e[0].link, "https://a/1");
        assert_eq!(e[0].summary, "Text hier");
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><title>Eins</title><link rel="alternate" href="https://b/1"/><updated>2026-12-14</updated><summary>Kurz</summary></entry></feed>"#;
        let e = parse(atom).unwrap();
        assert_eq!(e[0].link, "https://b/1");
        assert_eq!(e[0].date, "2026-12-14");
        assert!(parse("<!DOCTYPE html><html><head><link rel=x></head></html>").unwrap_err().contains("web page"));
    }
}

/// Whether a fetched text is a web page, not a feed.
pub fn is_page(body: &str) -> bool {
    let head: String = body.trim_start().chars().take(600).collect::<String>().to_lowercase();
    (head.starts_with("<!doctype html") || head.contains("<html") || head.contains("<body")) && !head.contains("<rss") && !head.contains("<feed")
}

/// A web page's title and readable text: scripts, styles and markup gone, the main part (`main`
/// or `article`) where the page marks one, paragraphs and list items on lines of their own.
pub fn page_text(html: &str) -> (String, String) {
    let lower = html.to_lowercase();
    let between = |open: &str, close: &str| -> Option<(usize, usize)> {
        let a = lower.find(open)?;
        let start = a + lower[a..].find('>')? + 1;
        let end = start + lower[start..].find(close)?;
        Some((start, end))
    };
    let title = between("<title", "</title>").map(|(a, b)| decode(&html[a..b]).trim().to_string()).unwrap_or_default();
    let (a, b) = between("<main", "</main>").or_else(|| between("<article", "</article>")).or_else(|| between("<body", "</body>")).unwrap_or((0, html.len()));
    let body = &html[a..b];
    let low = body.to_lowercase();
    let mut out = String::new();
    let mut i = 0;
    const SKIP: [&str; 7] = ["script", "style", "noscript", "svg", "template", "head", "iframe"];
    const BREAK: [&str; 16] = ["p", "br", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "section", "article", "td", "dd", "dt"];
    while i < body.len() {
        let Some(off) = low[i..].find('<') else {
            out.push_str(&body[i..]);
            break;
        };
        out.push_str(&body[i..i + off]);
        let t = i + off;
        let Some(end) = low[t..].find('>').map(|e| t + e + 1) else { break };
        let name: String = low[t + 1..end].trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if !low[t + 1..].starts_with('/') && SKIP.contains(&name.as_str()) {
            // Leave out the whole element.
            let close = format!("</{name}");
            i = low[end..].find(&close).map(|c| end + c).and_then(|c| low[c..].find('>').map(|e| c + e + 1)).unwrap_or(body.len());
            continue;
        }
        if BREAK.contains(&name.as_str()) {
            out.push('\n');
        } else {
            out.push(' ');
        }
        i = end;
    }
    let text = decode(&out)
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (title, text)
}

/// HTML character references in plain text.
fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find('&') {
        out.push_str(&rest[..a]);
        let after = &rest[a..];
        let Some(b) = after.find(';').filter(|b| *b <= 10) else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let name = &after[1..b];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "euro" => Some('€'),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "hellip" => Some('…'),
            "auml" => Some('ä'),
            "ouml" => Some('ö'),
            "uuml" => Some('ü'),
            "Auml" => Some('Ä'),
            "Ouml" => Some('Ö'),
            "Uuml" => Some('Ü'),
            "szlig" => Some('ß'),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &after[b + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod page_tests {
    #[test]
    fn a_page_becomes_its_readable_text() {
        let html = "<!doctype html><html><head><title>ThinkPad X1 &ndash; Shop</title><style>p{}</style></head><body><nav>Menu</nav><main><h1>ThinkPad X1 Carbon</h1><p>Preis: 549&nbsp;&euro;</p><script>var x=1;</script><p>Gr&ouml;&szlig;e 14&quot;</p></main><footer>Impressum</footer></body></html>";
        assert!(super::is_page(html));
        let (title, text) = super::page_text(html);
        assert_eq!(title, "ThinkPad X1 – Shop");
        assert_eq!(text, "ThinkPad X1 Carbon\nPreis: 549 €\nGröße 14\"");
    }
}
