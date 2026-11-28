//! Deterministic RSS/Atom fixture feeds served over a built-in HTTP server.
//!
//! Three feeds (calqued on Kipple's confLib): `tech` (RSS 2.0), `news` (RSS 2.0),
//! `loose` (Atom), 7 items each with fixed publication dates, stable GUIDs and
//! identifiable contents. In full mode, `publish_new_items` appends one new item
//! per feed after the first refresh (rules with requires_second_refresh).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct FixtureItem {
    pub guid: String,
    pub title: String,
    pub link: String,
    pub pub_ts: i64,
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FeedFormat {
    Rss,
    Atom,
}

#[derive(Debug, Clone)]
pub struct Feed {
    pub path: &'static str,
    pub format: FeedFormat,
    pub title: &'static str,
    pub link: &'static str,
    pub items: Vec<FixtureItem>,
}

pub const ITEMS_PER_FEED: usize = 7;
/// Fixed base timestamp (2023-11-14T22:13:20Z), items spaced by 1 hour.
pub const BASE_TS: i64 = 1_700_000_000;

fn make_items(feed: &str, n: usize, offset_ts: i64) -> Vec<FixtureItem> {
    (1..=n)
        .map(|i| FixtureItem {
            guid: format!("urn:greader-compat-checker:{feed}:{i}"),
            title: format!("{feed} item {i:02} — fixture content {feed}-{i}"),
            link: format!("https://fixture.invalid/{feed}/{i}"),
            pub_ts: BASE_TS + offset_ts + (i as i64) * 3600,
            content: format!("<p>Body of {feed} item {i:02}. Marker {feed}-{i}-CONTENT.</p>"),
        })
        .collect()
}

fn default_feeds() -> Vec<Feed> {
    vec![
        Feed {
            path: "/fixtures/tech.xml",
            format: FeedFormat::Rss,
            title: "Tech Fixture",
            link: "https://fixture.invalid/tech",
            items: make_items("tech", ITEMS_PER_FEED, 0),
        },
        Feed {
            path: "/fixtures/news.xml",
            format: FeedFormat::Rss,
            title: "News Fixture",
            link: "https://fixture.invalid/news",
            items: make_items("news", ITEMS_PER_FEED, 100_000),
        },
        Feed {
            path: "/fixtures/loose.atom",
            format: FeedFormat::Atom,
            title: "Loose Atom Fixture",
            link: "https://fixture.invalid/loose",
            items: make_items("loose", ITEMS_PER_FEED, 200_000),
        },
    ]
}

/// HTTP fixture server. Binds 0.0.0.0:<port> (port 0 = random free port chosen by
/// the OS, printed by the caller) so parallel checkers never conflict.
pub struct FixtureServer {
    pub port: u16,
    feeds: Arc<Mutex<Vec<Feed>>>,
}

impl FixtureServer {
    pub fn start(port: u16) -> Result<FixtureServer, String> {
        let listener =
            TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("bind fixtures: {e}"))?;
        let actual = listener.local_addr().map_err(|e| e.to_string())?.port();
        let feeds = Arc::new(Mutex::new(default_feeds()));
        let feeds2 = feeds.clone();
        std::thread::spawn(move || serve(listener, feeds2));
        Ok(FixtureServer {
            port: actual,
            feeds,
        })
    }

    pub fn feed_url(&self, host: &str, path: &str) -> String {
        format!("http://{host}:{}{path}", self.port)
    }

    pub fn all_feed_paths(&self) -> Vec<&'static str> {
        self.feeds.lock().unwrap().iter().map(|f| f.path).collect()
    }

    /// Full mode: append one new item per feed (published "now"), to be picked up
    /// by the target's next refresh.
    pub fn publish_new_items(&self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(BASE_TS);
        let mut feeds = self.feeds.lock().unwrap();
        for f in feeds.iter_mut() {
            let n = f.items.len() + 1;
            let feed_name = f
                .path
                .trim_start_matches("/fixtures/")
                .trim_end_matches(".xml")
                .trim_end_matches(".atom");
            f.items.push(FixtureItem {
                guid: format!("urn:greader-compat-checker:{feed_name}:{n}"),
                title: format!("{feed_name} item {n:02} — NEW after second refresh"),
                link: format!("https://fixture.invalid/{feed_name}/{n}"),
                // slightly in the past: readers may drop items dated in the future
                pub_ts: now - 3600,
                content: format!("<p>Second-refresh body of {feed_name} item {n:02}. Marker {feed_name}-{n}-NEW.</p>"),
            });
        }
    }
}

fn serve(listener: TcpListener, feeds: Arc<Mutex<Vec<Feed>>>) {
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let feeds = feeds.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                return;
            }
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/")
                .split('?')
                .next()
                .unwrap_or("/")
                .to_string();
            let body = {
                let feeds = feeds.lock().unwrap();
                match feeds.iter().find(|f| f.path == path) {
                    Some(f) => render_feed(f),
                    None => "not found".to_string(),
                }
            };
            let (status, ctype) = if feeds.lock().unwrap().iter().any(|f| f.path == path) {
                ("200 OK", "application/rss+xml; charset=utf-8")
            } else {
                ("404 Not Found", "text/plain")
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        });
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn rfc822(ts: i64) -> String {
    // Good enough for feeds: fixed GMT rendering.
    let days = ts.div_euclid(86400);
    let secs = ts.rem_euclid(86400);
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    let (y, mo, d) = civil_from_days(days);
    let dow = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][(days + 4).rem_euclid(7) as usize];
    format!(
        "{dow}, {d:02} {mo} {y:04} {h:02}:{m:02}:{s:02} GMT",
        mo = month_name(mo)
    )
}

fn iso8601(ts: i64) -> String {
    let days = ts.div_euclid(86400);
    let secs = ts.rem_euclid(86400);
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    let (y, mo, d) = civil_from_days(days);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn month_name(m: u32) -> &'static str {
    [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(m - 1) as usize]
}

fn render_feed(f: &Feed) -> String {
    match f.format {
        FeedFormat::Rss => {
            let mut s = String::new();
            s.push_str(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\">\n<channel>\n",
            );
            s.push_str(&format!("<title>{}</title>\n", esc(f.title)));
            s.push_str(&format!("<link>{}</link>\n", esc(f.link)));
            s.push_str("<description>greader-compat-checker fixture</description>\n");
            for it in &f.items {
                s.push_str("<item>\n");
                s.push_str(&format!(
                    "<guid isPermaLink=\"false\">{}</guid>\n",
                    esc(&it.guid)
                ));
                s.push_str(&format!("<title>{}</title>\n", esc(&it.title)));
                s.push_str(&format!("<link>{}</link>\n", esc(&it.link)));
                s.push_str(&format!("<pubDate>{}</pubDate>\n", rfc822(it.pub_ts)));
                s.push_str(&format!(
                    "<description><![CDATA[{}]]></description>\n",
                    it.content
                ));
                s.push_str("</item>\n");
            }
            s.push_str("</channel>\n</rss>\n");
            s
        }
        FeedFormat::Atom => {
            let mut s = String::new();
            s.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");
            s.push_str(&format!("<title>{}</title>\n", esc(f.title)));
            s.push_str(&format!("<link href=\"{}\"/>\n", esc(f.link)));
            s.push_str(&format!("<id>{}</id>\n", esc(f.link)));
            s.push_str(&format!(
                "<updated>{}</updated>\n",
                iso8601(f.items.last().map(|i| i.pub_ts).unwrap_or(BASE_TS))
            ));
            for it in &f.items {
                s.push_str("<entry>\n");
                s.push_str(&format!("<id>{}</id>\n", esc(&it.guid)));
                s.push_str(&format!("<title>{}</title>\n", esc(&it.title)));
                s.push_str(&format!("<link href=\"{}\"/>\n", esc(&it.link)));
                s.push_str(&format!("<published>{}</published>\n", iso8601(it.pub_ts)));
                s.push_str(&format!("<updated>{}</updated>\n", iso8601(it.pub_ts)));
                s.push_str(&format!(
                    "<content type=\"html\">{}</content>\n",
                    esc(&it.content)
                ));
                s.push_str("</entry>\n");
            }
            s.push_str("</feed>\n");
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_feeds_have_7_items_each() {
        let feeds = default_feeds();
        assert_eq!(feeds.len(), 3);
        for f in &feeds {
            assert_eq!(f.items.len(), ITEMS_PER_FEED);
            assert!(
                f.items
                    .iter()
                    .all(|i| i.guid.starts_with("urn:greader-compat-checker:"))
            );
        }
    }

    #[test]
    fn rss_render_contains_items() {
        let feeds = default_feeds();
        let xml = render_feed(&feeds[0]);
        assert!(xml.contains("<rss version=\"2.0\">"));
        assert_eq!(xml.matches("<item>").count(), 7);
        assert!(xml.contains("urn:greader-compat-checker:tech:1"));
    }

    #[test]
    fn atom_render_contains_entries() {
        let feeds = default_feeds();
        let xml = render_feed(&feeds[2]);
        assert!(xml.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
        assert_eq!(xml.matches("<entry>").count(), 7);
    }

    #[test]
    fn publish_adds_one_item_per_feed() {
        let fs = FixtureServer::start(0).unwrap();
        fs.publish_new_items();
        let feeds = fs.feeds.lock().unwrap();
        for f in feeds.iter() {
            assert_eq!(f.items.len(), ITEMS_PER_FEED + 1);
            assert!(f.items.last().unwrap().title.contains("NEW"));
        }
    }
}
