//! IMAP, read-only (decided 2026-12-20: Gmail and others through IMAP with an app password,
//! without Google's review). A small client of its own that knows only reading commands:
//! CAPABILITY, LOGIN, LIST, EXAMINE (a mailbox opened read-only), UID SEARCH, UID FETCH with
//! BODY.PEEK (never sets \Seen), LOGOUT. STORE, APPEND, COPY, MOVE, EXPUNGE, DELETE and the
//! like do not exist here: no code path can change a mailbox. Blocking; run it in
//! `spawn_blocking`.

use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::Arc,
    time::Duration,
};

/// The only commands this client can send.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Capability,
    Login { user: String, password: String },
    /// Every mailbox, with its special-use marks (\Sent, \Trash, …).
    List,
    /// Opens a mailbox read-only.
    Examine(String),
    /// The UIDs of messages that arrived on or after a day (`01-Dec-2026`).
    SearchSince(String),
    /// The Message-ID header of some messages, without marking them read.
    FetchIds(Vec<u32>),
    /// One message, whole, without marking it read.
    FetchPeek(u32),
    Logout,
}

impl Cmd {
    fn line(&self) -> String {
        match self {
            Cmd::Capability => "CAPABILITY".into(),
            Cmd::Login { user, password } => format!("LOGIN {} {}", quote(user), quote(password)),
            Cmd::List => "LIST \"\" \"*\"".into(),
            Cmd::Examine(m) => format!("EXAMINE {}", quote(m)),
            Cmd::SearchSince(d) => format!("UID SEARCH SINCE {d}"),
            Cmd::FetchIds(uids) => format!("UID FETCH {} (UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])", uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")),
            Cmd::FetchPeek(uid) => format!("UID FETCH {uid} (UID RFC822.SIZE BODY.PEEK[])"),
            Cmd::Logout => "LOGOUT".into(),
        }
    }
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Where and as whom to log in. `tls: false` only to this computer itself (tests, a local bridge).
#[derive(Clone, Debug)]
pub struct Login {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub tls: bool,
}

/// Known servers, so you only give your address and app password.
pub fn server_for(address: &str) -> Option<(&'static str, u16)> {
    let domain = address.rsplit('@').next()?.to_lowercase();
    Some(match domain.as_str() {
        "gmail.com" | "googlemail.com" => ("imap.gmail.com", 993),
        "icloud.com" | "me.com" | "mac.com" => ("imap.mail.me.com", 993),
        "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => ("outlook.office365.com", 993),
        "gmx.de" | "gmx.net" | "gmx.at" | "gmx.ch" => ("imap.gmx.net", 993),
        "web.de" => ("imap.web.de", 993),
        "yahoo.com" | "yahoo.de" => ("imap.mail.yahoo.com", 993),
        "posteo.de" => ("posteo.de", 993),
        "mailbox.org" => ("imap.mailbox.org", 993),
        "fastmail.com" => ("imap.fastmail.com", 993),
        "t-online.de" => ("secureimap.t-online.de", 993),
        _ => return None,
    })
}

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

/// A mailbox as LIST names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mailbox {
    pub name: String,
    pub flags: Vec<String>,
}

impl Mailbox {
    /// Incoming mail: not sent, drafts, trash, junk, the archive of everything, or not selectable.
    pub fn incoming(&self) -> bool {
        let no = ["\\sent", "\\drafts", "\\trash", "\\junk", "\\all", "\\noselect", "\\nonexistent", "\\flagged"];
        let n = self.name.to_lowercase();
        !self.flags.iter().any(|f| no.contains(&f.to_lowercase().as_str()))
            && !["sent", "gesendet", "draft", "entw", "trash", "papierkorb", "spam", "junk", "deleted", "gelöscht"].iter().any(|w| n.contains(w))
    }

    /// Your sent mail (by its \Sent mark, else its name).
    pub fn sent(&self) -> bool {
        let n = self.name.to_lowercase();
        self.flags.iter().any(|f| f.eq_ignore_ascii_case("\\sent")) || (!self.flags.iter().any(|f| f.eq_ignore_ascii_case("\\noselect")) && (n.ends_with("sent") || n.ends_with("sent mail") || n.ends_with("sent items") || n.contains("gesendet")))
    }
}

/// The mailbox name Zetlyn gives your sent mail, whatever the server calls it.
pub const SENT: &str = "SENT";

pub struct Session {
    s: Box<dyn Stream>,
    buf: Vec<u8>,
    tag: u32,
    /// Every command sent, for tests: never the password.
    pub sent: Vec<String>,
}

/// One untagged response: its text (literals left out) and its literals.
#[derive(Debug, Default)]
struct Untagged {
    text: String,
    literals: Vec<Vec<u8>>,
}

impl Session {
    pub fn connect(l: &Login) -> Result<Session, String> {
        let addr = format!("{}:{}", l.host, l.port);
        let tcp = std::net::ToSocketAddrs::to_socket_addrs(&addr)
            .map_err(|e| format!("cannot find the server {}: {e}", l.host))?
            .find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(15)).ok())
            .ok_or_else(|| format!("cannot reach the server {}", l.host))?;
        tcp.set_read_timeout(Some(Duration::from_secs(60))).ok();
        tcp.set_write_timeout(Some(Duration::from_secs(30))).ok();
        let s: Box<dyn Stream> = if l.tls {
            use rustls_platform_verifier::ConfigVerifierExt;
            let config = rustls::ClientConfig::with_platform_verifier().map_err(|e| e.to_string())?;
            let name = rustls::pki_types::ServerName::try_from(l.host.clone()).map_err(|e| e.to_string())?;
            let conn = rustls::ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
            Box::new(rustls::StreamOwned::new(conn, tcp))
        } else {
            let local = tcp.peer_addr().map(|a| a.ip().is_loopback()).unwrap_or(false);
            if !local {
                return Err("without TLS only to this computer itself".into());
            }
            Box::new(tcp)
        };
        let mut x = Session { s, buf: vec![], tag: 0, sent: vec![] };
        let greeting = x.line()?;
        if !greeting.starts_with("* OK") && !greeting.starts_with("* PREAUTH") {
            return Err(format!("the server did not greet: {}", greeting.chars().take(80).collect::<String>()));
        }
        Ok(x)
    }

    fn fill(&mut self) -> Result<(), String> {
        let mut chunk = [0u8; 16 * 1024];
        let n = self.s.read(&mut chunk).map_err(|e| format!("the server stopped answering: {e}"))?;
        if n == 0 {
            return Err("the server closed the connection".into());
        }
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(())
    }

    /// One line without its CRLF.
    fn line(&mut self) -> Result<String, String> {
        loop {
            if let Some(i) = self.buf.windows(2).position(|w| w == b"\r\n") {
                let l: Vec<u8> = self.buf.drain(..i + 2).take(i).collect();
                return Ok(String::from_utf8_lossy(&l).into_owned());
            }
            if self.buf.len() > 1 << 20 {
                return Err("a line from the server is too long".into());
            }
            self.fill()?;
        }
    }

    fn bytes(&mut self, n: usize) -> Result<Vec<u8>, String> {
        while self.buf.len() < n {
            self.fill()?;
        }
        Ok(self.buf.drain(..n).collect())
    }

    /// Sends one command; its untagged responses, or what went wrong.
    fn run(&mut self, c: &Cmd) -> Result<Vec<Untagged>, String> {
        self.tag += 1;
        let tag = format!("Z{}", self.tag);
        self.sent.push(match c {
            Cmd::Login { user, .. } => format!("LOGIN {user} ***"),
            _ => c.line(),
        });
        self.s.write_all(format!("{tag} {}\r\n", c.line()).as_bytes()).map_err(|e| e.to_string())?;
        self.s.flush().map_err(|e| e.to_string())?;
        let mut out = vec![];
        loop {
            let mut l = self.line()?;
            if let Some(rest) = l.strip_prefix(&format!("{tag} ")) {
                return if rest.starts_with("OK") {
                    Ok(out)
                } else {
                    Err(rest.trim_start_matches("NO ").trim_start_matches("BAD ").chars().take(200).collect())
                };
            }
            let mut u = Untagged::default();
            // A literal: `{n}` at the end of the line, then n bytes, then the line goes on.
            loop {
                let lit = l.strip_suffix('}').and_then(|x| x.rsplit_once('{')).and_then(|(head, n)| n.trim_end_matches('+').parse::<usize>().ok().map(|n| (head.to_string(), n)));
                match lit {
                    Some((head, n)) if n <= 60 << 20 => {
                        u.text.push_str(&head);
                        u.literals.push(self.bytes(n)?);
                        l = self.line()?;
                    }
                    Some(_) => return Err("a message is too large".into()),
                    None => {
                        u.text.push_str(&l);
                        break;
                    }
                }
            }
            out.push(u);
        }
    }

    pub fn login(&mut self, user: &str, password: &str) -> Result<(), String> {
        let caps = self.run(&Cmd::Capability)?;
        if caps.iter().any(|u| u.text.to_uppercase().contains("LOGINDISABLED")) {
            return Err("the server does not allow a login with a password here".into());
        }
        self.run(&Cmd::Login { user: user.into(), password: password.into() })
            .map(|_| ())
            .map_err(|e| format!("login refused: {e}. With Gmail, iCloud and most others you need an app password, not your normal one."))
    }

    pub fn list(&mut self) -> Result<Vec<Mailbox>, String> {
        let mut out = vec![];
        for u in self.run(&Cmd::List)? {
            let t = &u.text;
            let Some(rest) = t.strip_prefix("* LIST ") else { continue };
            let (flags, rest) = match (rest.find('('), rest.find(')')) {
                (Some(a), Some(b)) if a < b => (rest[a + 1..b].split_whitespace().map(String::from).collect(), &rest[b + 1..]),
                _ => (vec![], rest),
            };
            // `"/" "INBOX"` or `"/" INBOX`, or the name as a literal.
            let name = if let Some(l) = u.literals.first() {
                String::from_utf8_lossy(l).into_owned()
            } else {
                let r = rest.trim();
                let after_delim = if let Some(x) = r.strip_prefix("NIL") { x } else { r.splitn(2, "\" ").nth(1).unwrap_or(r) };
                after_delim.trim().trim_matches('"').replace("\\\"", "\"").replace("\\\\", "\\")
            };
            out.push(Mailbox { name, flags });
        }
        Ok(out)
    }

    /// Opens a mailbox read-only; its UIDVALIDITY.
    pub fn examine(&mut self, mailbox: &str) -> Result<u32, String> {
        let r = self.run(&Cmd::Examine(mailbox.into()))?;
        Ok(r.iter().find_map(|u| u.text.split("UIDVALIDITY ").nth(1).and_then(|x| x.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())).unwrap_or(0))
    }

    pub fn search_since(&mut self, unix: i64) -> Result<Vec<u32>, String> {
        let r = self.run(&Cmd::SearchSince(imap_day(unix)))?;
        Ok(r.iter().filter_map(|u| u.text.strip_prefix("* SEARCH")).flat_map(|x| x.split_whitespace().filter_map(|n| n.parse().ok())).collect())
    }

    /// The Message-ID of each message (UID to the id, without its angle brackets).
    pub fn message_ids(&mut self, uids: &[u32]) -> Result<std::collections::HashMap<u32, String>, String> {
        let mut out = std::collections::HashMap::new();
        for chunk in uids.chunks(500) {
            for u in self.run(&Cmd::FetchIds(chunk.to_vec()))? {
                let Some(uid) = u.text.split("UID ").nth(1).and_then(|x| x.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u32>().ok()) else { continue };
                let h = u.literals.first().map(|l| String::from_utf8_lossy(l).into_owned()).unwrap_or_default();
                let id = h.split_once(':').map(|(_, v)| v.trim().trim_matches(['<', '>']).to_string()).unwrap_or_default();
                if !id.is_empty() {
                    out.insert(uid, id);
                }
            }
        }
        Ok(out)
    }

    /// One message, whole (RFC 822), without marking it read.
    pub fn fetch(&mut self, uid: u32) -> Result<Option<Vec<u8>>, String> {
        let r = self.run(&Cmd::FetchPeek(uid))?;
        Ok(r.into_iter().find(|u| u.text.contains("FETCH")).and_then(|u| u.literals.into_iter().next()))
    }

    pub fn logout(mut self) {
        let _ = self.run(&Cmd::Logout);
    }
}

/// A day as IMAP writes it: `5-Dec-2026`.
pub fn imap_day(unix: i64) -> String {
    let d = crate::world::day_string(unix.div_euclid(86_400));
    let (y, m, day) = (&d[..4], d[5..7].parse::<usize>().unwrap_or(1), d[8..10].trim_start_matches('0'));
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{day}-{}-{y}", M[m.clamp(1, 12) - 1])
}

/// The id of a message of an IMAP connection, as Zetlyn's items carry it: negative, so it never
/// meets the Mail app's ids; the same for the same message, also when it lies in two mailboxes
/// (Gmail's labels): from its Message-ID, else from where it lies (mailbox, UIDVALIDITY, UID).
pub fn message_id(connection: &str, header_id: Option<&str>, mailbox: &str, validity: u32, uid: u32) -> i64 {
    use sha2::{Digest, Sha256};
    let key = match header_id {
        Some(h) => format!("{connection}\0id\0{h}"),
        None => format!("{connection}\0{mailbox}\0{validity}\0{uid}"),
    };
    let h = Sha256::digest(key);
    let n = i64::from_be_bytes(h[..8].try_into().unwrap()) & 0x3fff_ffff_ffff_ffff;
    -(n.max(1))
}

/// A message as read from IMAP, for the flows.
#[derive(Clone, Debug)]
pub struct Found {
    pub message: i64,
    pub mailbox: String,
    pub sender: String,
    pub sender_name: String,
    pub subject: String,
    pub received: i64,
    pub pdf_names: Vec<String>,
    pub bulk: bool,
    pub raw: Vec<u8>,
}

/// How much of a mailbox's look-back time is read: messages in it, and those still to fetch after
/// this look (at most `limit` a look).
#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    pub total: usize,
    pub left: usize,
}

/// What a raw message says about itself.
pub fn envelope(raw: &[u8]) -> Option<(String, String, String, i64, Vec<String>, bool)> {
    use mail_parser::MimeHeaders;
    let m = mail_parser::MessageParser::default().parse(raw)?;
    let from = m.from().and_then(|f| f.first());
    let sender = from.and_then(|a| a.address()).unwrap_or("").to_lowercase();
    let name = from.and_then(|a| a.name()).unwrap_or("").to_string();
    let subject = m.subject().unwrap_or("").to_string();
    let received = m.date().map(|d| d.to_timestamp()).unwrap_or(0);
    let pdfs = m
        .attachments()
        .filter_map(|p| {
            let n = p.attachment_name().unwrap_or("").to_string();
            let pdf = n.to_lowercase().ends_with(".pdf") || p.content_type().is_some_and(|c| c.ctype() == "application" && c.subtype() == Some("pdf"));
            pdf.then(|| if n.is_empty() { "attachment.pdf".to_string() } else { n })
        })
        .collect();
    let bulk = m.header("List-Id").is_some() || m.header("List-Unsubscribe").is_some() || m.header("Precedence").and_then(|h| h.as_text()).is_some_and(|p| p.eq_ignore_ascii_case("bulk") || p.eq_ignore_ascii_case("list"));
    Some((sender, name, subject, received, pdfs, bulk))
}

/// New messages of a connection since a moment: `inbox_only` only the inbox, else every
/// mailbox of incoming mail. `skip`: ids known already (not fetched again). Mail from `own`
/// addresses is left out. At most `limit` messages a time, newest first. `sent`: your sent mail too
/// (its mailbox named `SENT`, your own mail kept there).
pub fn find(connection: &str, l: &Login, since: i64, inbox_only: bool, sent: bool, skip: &std::collections::HashSet<i64>, own: &std::collections::HashSet<String>, limit: usize) -> Result<(Vec<Found>, Counts), String> {
    let mut s = Session::connect(l)?;
    s.login(&l.user, &l.password)?;
    let listed = if inbox_only && !sent { vec![] } else { s.list()? };
    let mut boxes: Vec<String> = if inbox_only { vec!["INBOX".into()] } else { listed.iter().filter(|m| m.incoming()).map(|m| m.name.clone()).collect() };
    let sent_boxes: Vec<String> = if sent { listed.iter().filter(|m| m.sent()).map(|m| m.name.clone()).collect() } else { vec![] };
    boxes.extend(sent_boxes.iter().cloned());
    let mut out = vec![];
    // Every message of the look-back time once (Gmail's labels show one in several mailboxes).
    let (mut all, mut left) = (std::collections::HashSet::new(), 0usize);
    for b in boxes {
        let Ok(validity) = s.examine(&b) else { continue };
        let mut uids = s.search_since(since)?;
        uids.sort_unstable_by(|a, b| b.cmp(a));
        let ids = if uids.is_empty() { Default::default() } else { s.message_ids(&uids)? };
        for uid in uids {
            let id = message_id(connection, ids.get(&uid).map(String::as_str), &b, validity, uid);
            if !all.insert(id) || skip.contains(&id) {
                continue;
            }
            if out.len() >= limit {
                left += 1;
                continue;
            }
            let Some(raw) = s.fetch(uid)? else { continue };
            let Some((sender, sender_name, subject, received, pdf_names, bulk)) = envelope(&raw) else { continue };
            let is_sent = sent_boxes.contains(&b);
            if (own.contains(&sender) && !is_sent) || received < since - 86_400 {
                continue;
            }
            out.push(Found { message: id, mailbox: if is_sent { SENT.to_string() } else { b.clone() }, sender, sender_name, subject, received, pdf_names, bulk, raw });
        }
    }
    s.logout();
    Ok((out, Counts { total: all.len(), left }))
}

/// Logs in and counts the mailboxes: a check for Settings.
pub fn check(l: &Login) -> Result<usize, String> {
    let mut s = Session::connect(l)?;
    s.login(&l.user, &l.password)?;
    let n = s.list()?.len();
    s.examine("INBOX")?;
    s.logout();
    Ok(n)
}

#[cfg(test)]
pub mod fake {
    //! A tiny IMAP server on this computer for tests: answers the reading commands, refuses
    //! everything else, and records every command it got.
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    pub struct Fake {
        pub port: u16,
        pub got: Arc<Mutex<Vec<String>>>,
    }

    /// `messages`: (uid, raw message) in the INBOX; password "app-pass".
    pub fn start(messages: Vec<(u32, Vec<u8>)>) -> Fake {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let got = Arc::new(Mutex::new(vec![]));
        let g = got.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut w = c.try_clone().unwrap();
                let mut r = BufReader::new(c);
                w.write_all(b"* OK fake ready\r\n").unwrap();
                let mut line = String::new();
                let mut mailbox = String::new();
                while r.read_line(&mut line).map(|n| n > 0).unwrap_or(false) {
                    let l = line.trim_end().to_string();
                    line.clear();
                    let (tag, cmd) = l.split_once(' ').unwrap_or((&l, ""));
                    g.lock().unwrap().push(cmd.to_string());
                    let up = cmd.to_uppercase();
                    let ok = |w: &mut std::net::TcpStream| w.write_all(format!("{tag} OK done\r\n").as_bytes());
                    if up.starts_with("CAPABILITY") {
                        w.write_all(b"* CAPABILITY IMAP4rev1 AUTH=PLAIN\r\n").unwrap();
                        ok(&mut w).unwrap();
                    } else if up.starts_with("LOGIN") {
                        if cmd.contains("\"app-pass\"") { ok(&mut w).unwrap() } else { w.write_all(format!("{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n").as_bytes()).unwrap() }
                    } else if up.starts_with("LIST") {
                        w.write_all(b"* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n* LIST (\\HasNoChildren \\Sent) \"/\" \"[Gmail]/Sent Mail\"\r\n* LIST (\\HasNoChildren \\All) \"/\" \"[Gmail]/All Mail\"\r\n* LIST (\\HasNoChildren) \"/\" \"Receipts\"\r\n").unwrap();
                        ok(&mut w).unwrap();
                    } else if up.starts_with("EXAMINE") {
                        mailbox = cmd[8..].trim_matches('"').to_string();
                        w.write_all(b"* 2 EXISTS\r\n* OK [UIDVALIDITY 777] UIDs valid\r\n").unwrap();
                        ok(&mut w).unwrap();
                    } else if up.starts_with("UID SEARCH") {
                        // "Receipts" holds the first message again, under another UID (a Gmail label).
                        let ids: Vec<String> = if mailbox == "Receipts" { messages.iter().take(1).map(|(u, _)| (u + 1000).to_string()).collect() } else { messages.iter().map(|(u, _)| u.to_string()).collect() };
                        w.write_all(format!("* SEARCH {}\r\n", ids.join(" ")).as_bytes()).unwrap();
                        ok(&mut w).unwrap();
                    } else if up.starts_with("UID FETCH") && up.contains("HEADER.FIELDS") {
                        for uid in cmd.split_whitespace().nth(2).unwrap_or("").split(',').filter_map(|x| x.parse::<u32>().ok()) {
                            if let Some((_, raw)) = messages.iter().find(|(u, _)| *u == uid % 1000) {
                                let id = String::from_utf8_lossy(raw).lines().find(|l| l.starts_with("Message-ID:")).unwrap_or("").to_string();
                                let h = format!("{id}\r\n\r\n");
                                w.write_all(format!("* 1 FETCH (UID {uid} BODY[HEADER.FIELDS (MESSAGE-ID)] {{{}}}\r\n{h})\r\n", h.len()).as_bytes()).unwrap();
                            }
                        }
                        ok(&mut w).unwrap();
                    } else if up.starts_with("UID FETCH") {
                        let uid: u32 = cmd.split_whitespace().nth(2).and_then(|x| x.parse().ok()).unwrap_or(0);
                        if let Some((_, raw)) = messages.iter().find(|(u, _)| *u == uid % 1000) {
                            w.write_all(format!("* 1 FETCH (UID {uid} RFC822.SIZE {} BODY[] {{{}}}\r\n", raw.len(), raw.len()).as_bytes()).unwrap();
                            w.write_all(raw).unwrap();
                            w.write_all(b")\r\n").unwrap();
                        }
                        ok(&mut w).unwrap();
                    } else if up.starts_with("LOGOUT") {
                        w.write_all(b"* BYE\r\n").unwrap();
                        ok(&mut w).unwrap();
                        break;
                    } else {
                        w.write_all(format!("{tag} BAD not here\r\n").as_bytes()).unwrap();
                    }
                }
            }
        });
        Fake { port, got }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sent_mail_is_known_by_its_mark_or_its_name() {
        let mb = |name: &str, flags: &[&str]| Mailbox { name: name.into(), flags: flags.iter().map(|f| f.to_string()).collect() };
        assert!(mb("[Gmail]/Sent Mail", &["\\Sent"]).sent());
        assert!(mb("Gesendet", &[]).sent() && mb("INBOX.Sent", &[]).sent() && mb("Sent Items", &[]).sent());
        assert!(!mb("INBOX", &[]).sent() && !mb("Receipts", &[]).sent());
        assert!(!mb("[Gmail]/Sent Mail", &["\\Sent"]).incoming(), "never read as incoming mail");
    }

    fn mail(from: &str, subject: &str, pdf: bool) -> Vec<u8> {
        let mut m = format!("From: Shop <{from}>\r\nTo: me@example.com\r\nSubject: {subject}\r\nDate: Fri, 18 Dec 2026 10:00:00 +0100\r\nMessage-ID: <{subject}@x>\r\nMIME-Version: 1.0\r\n");
        if pdf {
            m.push_str("Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nSee the invoice.\r\n--b\r\nContent-Type: application/pdf; name=\"inv.pdf\"\r\nContent-Disposition: attachment; filename=\"inv.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjQK\r\n--b--\r\n");
        } else {
            m.push_str("Content-Type: text/plain\r\n\r\nHello there.\r\n");
        }
        m.into_bytes()
    }

    fn login(port: u16, password: &str) -> Login {
        Login { host: "127.0.0.1".into(), port, user: "me@example.com".into(), password: password.into(), tls: false }
    }

    #[test]
    fn new_mail_is_read_without_changing_anything() {
        let f = fake::start(vec![(41, mail("billing@shop.example", "Invoice 12", true)), (42, mail("me@example.com", "My own", false)), (43, mail("anna@example.org", "Hi", false))]);
        let (found, counts) = find("gmail", &login(f.port, "app-pass"), 1_798_000_000 - 30 * 86_400, false, false, &Default::default(), &["me@example.com".to_string()].into(), 50).unwrap();
        assert_eq!(found.len(), 2, "own mail left out");
        assert_eq!((counts.total, counts.left), (3, 0), "all three of the look-back time read");
        // At most `limit` a look: the rest is counted as still to read.
        let (some, c) = find("gmail", &login(f.port, "app-pass"), 1_798_000_000 - 30 * 86_400, false, false, &Default::default(), &Default::default(), 1).unwrap();
        assert_eq!((some.len(), c.total, c.left), (1, 3, 2));
        let inv = found.iter().find(|m| m.subject == "Invoice 12").unwrap();
        assert_eq!(inv.pdf_names, vec!["inv.pdf"]);
        assert!(inv.message < 0);
        assert_eq!(inv.message, message_id("gmail", Some("Invoice 12@x"), "INBOX", 777, 41), "stable ids");
        // Sent and "All Mail" are not looked into; only reading commands were sent.
        let got = f.got.lock().unwrap().clone();
        assert!(!got.iter().any(|c| c.contains("Sent") || c.contains("All Mail")), "{got:?}");
        for c in &got {
            let verb = c.split_whitespace().take(2).collect::<Vec<_>>().join(" ").to_uppercase();
            assert!(["CAPABILITY", "LOGIN", "LIST", "EXAMINE", "UID SEARCH", "UID FETCH", "LOGOUT"].iter().any(|v| verb.starts_with(v)), "{c}");
            assert!(!c.to_uppercase().contains("BODY[]") || c.to_uppercase().contains("BODY.PEEK[]"), "never marks read: {c}");
        }
        assert!(got.iter().any(|c| c.starts_with("EXAMINE")) && !got.iter().any(|c| c.to_uppercase().starts_with("SELECT")));
    }

    #[test]
    fn known_mail_is_not_fetched_again_and_a_wrong_password_is_said() {
        let f = fake::start(vec![(41, mail("billing@shop.example", "Invoice 12", true))]);
        let skip = [message_id("gmail", Some("Invoice 12@x"), "INBOX", 777, 41)].into();
        assert!(find("gmail", &login(f.port, "app-pass"), 0, true, false, &skip, &Default::default(), 50).unwrap().0.is_empty());
        assert!(!f.got.lock().unwrap().iter().any(|c| c.contains("BODY.PEEK[])")), "only the ids were fetched");
        let e = find("gmail", &login(f.port, "wrong"), 0, true, false, &Default::default(), &Default::default(), 50).unwrap_err();
        assert!(e.contains("app password"), "{e}");
    }

    #[test]
    fn the_password_is_never_recorded_and_days_are_written_as_imap_wants() {
        let f = fake::start(vec![]);
        let mut s = Session::connect(&login(f.port, "app-pass")).unwrap();
        s.login("me@example.com", "app-pass").unwrap();
        assert!(s.sent.iter().all(|c| !c.contains("app-pass")));
        assert_eq!(imap_day(crate::world::parse_day("2026-12-01").unwrap() * 86_400), "1-Dec-2026");
        assert_eq!(server_for("Someone@GMAIL.com"), Some(("imap.gmail.com", 993)));
    }
}
