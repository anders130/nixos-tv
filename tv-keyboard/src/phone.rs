//! Typing from a phone: while the keyboard is on screen, a small HTTP server
//! on the LAN serves one page with a text field; what it sends is typed into
//! the focused field. The panel shows the page's address (with a one-time
//! code in its path) as a QR code.
//!
//! The server listens only while the keyboard is shown and for `linger`
//! after it was hidden. Every request must carry the current code; a code
//! is good for one text (the reply names the next one, so the page can send
//! again), and a few wrong codes replace it. Peers outside `allow` are cut
//! off before a byte is read. The sent text is never logged.

use crate::config::PhoneConfig;
use serde_json::{Value, json};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::os::fd::{AsFd, BorrowedFd};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("phone.html");
/// Letters and digits that cannot be mistaken for each other.
const ALPHABET: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";
const CODE_LENGTH: usize = 8;
/// Wrong codes before the code is replaced.
const STRIKES: u32 = 5;
const MAX_HEAD: usize = 2048;
pub const MAX_BODY: usize = 4096;
const MAX_CONNECTIONS: usize = 8;
/// A connection must have sent its request within this time.
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(10);
/// At most this many requests per window, from everyone together.
const RATE: (u32, Duration) = (20, Duration::from_secs(10));
/// After a failed bind (port taken, no address), try again after this.
const RETRY: Duration = Duration::from_secs(10);

/// An address range (`192.168.0.0/16`, `fe80::/10`, or a single address).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cidr {
    net: IpAddr,
    bits: u8,
}

impl Cidr {
    pub fn parse(text: &str) -> Option<Cidr> {
        let (addr, bits) = match text.split_once('/') {
            Some((a, b)) => (a, Some(b)),
            None => (text, None),
        };
        let net: IpAddr = addr.trim().parse().ok()?;
        let max = if net.is_ipv4() { 32 } else { 128 };
        let bits = match bits {
            Some(b) => b.trim().parse().ok().filter(|&b| b <= max)?,
            None => max,
        };
        Some(Cidr { net, bits })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = match ip {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
            v4 => v4,
        };
        let (net, ip, width) = match (self.net, ip) {
            (IpAddr::V4(n), IpAddr::V4(i)) => (u32::from(n) as u128, u32::from(i) as u128, 32),
            (IpAddr::V6(n), IpAddr::V6(i)) => (u128::from(n), u128::from(i), 128),
            _ => return false,
        };
        let shift = width - u32::from(self.bits);
        if shift >= 128 {
            return true;
        }
        (net >> shift) == (ip >> shift)
    }
}

/// A new code from the kernel's random numbers.
fn code() -> String {
    let mut bytes = [0u8; CODE_LENGTH];
    let filled = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    if let Err(e) = filled {
        // Without randomness no code can be safe: refuse to serve.
        panic!("tv-keyboardd: /dev/urandom: {e}");
    }
    // 31 symbols: 256 % 31 = 8, so drop the top values to stay uniform.
    let mut out = String::new();
    let mut pool = bytes.to_vec();
    while out.len() < CODE_LENGTH {
        for &b in &pool {
            if out.len() < CODE_LENGTH && (b as usize) < 256 - 256 % ALPHABET.len() {
                out.push(ALPHABET[b as usize % ALPHABET.len()] as char);
            }
        }
        if out.len() < CODE_LENGTH {
            let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut pool));
        }
    }
    out
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x.to_ascii_lowercase() ^ y))
            == 0
}

/// The IPv4 addresses of the interfaces that are up (no loopback).
fn interface_addresses() -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    // SAFETY: getifaddrs fills a list that stays valid until freeifaddrs;
    // every pointer is checked before it is read.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return out;
        }
        let mut entry = list;
        while !entry.is_null() {
            let ifa = &*entry;
            let up = ifa.ifa_flags & libc::IFF_UP as u32 != 0;
            let loopback = ifa.ifa_flags & libc::IFF_LOOPBACK as u32 != 0;
            if up
                && !loopback
                && !ifa.ifa_addr.is_null()
                && i32::from((*ifa.ifa_addr).sa_family) == libc::AF_INET
            {
                let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                out.push(Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)));
            }
            entry = ifa.ifa_next;
        }
        libc::freeifaddrs(list);
    }
    out
}

/// The address a phone on the LAN reaches the TV at: an allowed one,
/// home networks (192.168/16) first, then 172.16/12, then 10/8.
pub fn pick_address(candidates: &[Ipv4Addr], allow: &[Cidr]) -> Option<Ipv4Addr> {
    let rank = |ip: &Ipv4Addr| match ip.octets() {
        [192, 168, ..] => 0,
        [172, b, ..] if (16..32).contains(&b) => 1,
        [10, ..] => 2,
        _ => 3,
    };
    candidates
        .iter()
        .filter(|ip| allow.iter().any(|c| c.contains(IpAddr::V4(**ip))))
        .min_by_key(|ip| rank(ip))
        .copied()
}

/// The QR code of `text`, one string of 0 and 1 per row (1 is dark).
pub fn qr(text: &str) -> Vec<String> {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M) else {
        return Vec::new();
    };
    let width = code.width();
    code.to_colors()
        .chunks(width)
        .map(|row| {
            row.iter()
                .map(|c| if *c == qrcode::Color::Dark { '1' } else { '0' })
                .collect()
        })
        .collect()
}

/// A request as far as the server cares.
#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub body: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Parse {
    More,
    Done(Request),
    Fail(u16),
}

/// Parses an HTTP/1.x request once it is complete.
pub fn parse(input: &[u8]) -> Parse {
    let Some(end) = input.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if input.len() > MAX_HEAD {
            Parse::Fail(431)
        } else {
            Parse::More
        };
    };
    if end > MAX_HEAD {
        return Parse::Fail(431);
    }
    let Ok(head) = std::str::from_utf8(&input[..end]) else {
        return Parse::Fail(400);
    };
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (first.next(), first.next(), first.next(), first.next())
    else {
        return Parse::Fail(400);
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Parse::Fail(400);
    }
    let mut length = 0usize;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return Parse::Fail(400);
        };
        if name.eq_ignore_ascii_case("content-length") {
            match value.trim().parse() {
                Ok(n) => length = n,
                Err(_) => return Parse::Fail(400),
            }
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            return Parse::Fail(411);
        }
    }
    if length > MAX_BODY {
        return Parse::Fail(413);
    }
    let body = &input[end + 4..];
    if body.len() < length {
        return Parse::More;
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Parse::Done(Request {
        method: method.into(),
        path: path.into(),
        query: query.into(),
        body: body[..length].to_vec(),
    })
}

/// What a sent text becomes: printable characters only (no line breaks or
/// other control characters, which a one-line field would take as keys).
pub fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    }
}

fn response(status: u16, kind: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'self'; form-action 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{body}",
        reason(status),
        body.len()
    )
    .into_bytes()
}

fn reply(status: u16, message: Value) -> Vec<u8> {
    response(status, "application/json", &message.to_string())
}

struct Connection {
    stream: TcpStream,
    peer: IpAddr,
    input: Vec<u8>,
    output: Vec<u8>,
    /// The response is queued; close once it is written.
    answered: bool,
    deadline: Instant,
}

struct Session {
    listener: TcpListener,
    connections: Vec<Connection>,
    code: String,
    url_base: String,
    strikes: u32,
    /// The address and its QR code, for the panel.
    view: Value,
}

impl Session {
    fn url(&self) -> String {
        format!("{}{}", self.url_base, self.code)
    }

    fn renew(&mut self) {
        self.code = code();
        self.strikes = 0;
        let url = self.url();
        self.view = json!({"url": url, "qr": qr(&url)});
    }
}

pub struct Phone {
    config: PhoneConfig,
    session: Option<Session>,
    hidden_since: Option<Instant>,
    retry: Option<Instant>,
    window: (Instant, u32),
}

impl Phone {
    pub fn new(config: PhoneConfig) -> Phone {
        Phone {
            config,
            session: None,
            hidden_since: None,
            retry: None,
            window: (Instant::now(), 0),
        }
    }

    pub fn listening(&self) -> bool {
        self.session.is_some()
    }

    /// Opens the server while the keyboard is shown; closes it `linger`
    /// after it was hidden.
    pub fn update(&mut self, shown: bool, now: Instant) {
        if !self.config.enable {
            return;
        }
        if shown {
            self.hidden_since = None;
            if self.session.is_none() && self.retry.is_none_or(|t| now >= t) {
                self.open(now);
            }
        } else if self.session.is_some() {
            let since = *self.hidden_since.get_or_insert(now);
            if now.duration_since(since) >= self.config.linger {
                self.close();
            }
        } else {
            self.retry = None;
        }
    }

    fn open(&mut self, now: Instant) {
        let host = match &self.config.host {
            Some(host) => host.clone(),
            None => match pick_address(&interface_addresses(), &self.config.allow) {
                Some(ip) => ip.to_string(),
                None => {
                    eprintln!("tv-keyboardd: phone: no LAN address yet");
                    self.retry = Some(now + RETRY);
                    return;
                }
            },
        };
        let bound = TcpListener::bind(SocketAddr::from((Ipv6Addr::UNSPECIFIED, self.config.port)))
            .or_else(|_| {
                TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, self.config.port)))
            })
            .and_then(|l| l.set_nonblocking(true).map(|()| l));
        let listener = match bound {
            Ok(l) => l,
            Err(e) => {
                eprintln!("tv-keyboardd: phone: port {}: {e}", self.config.port);
                self.retry = Some(now + RETRY);
                return;
            }
        };
        self.retry = None;
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host
        };
        let mut session = Session {
            listener,
            connections: Vec::new(),
            code: String::new(),
            url_base: format!("http://{host}:{}/", self.config.port),
            strikes: 0,
            view: Value::Null,
        };
        session.renew();
        eprintln!(
            "tv-keyboardd: phone: listening on {}:{}",
            host, self.config.port
        );
        self.session = Some(session);
    }

    fn close(&mut self) {
        if self.session.take().is_some() {
            eprintln!("tv-keyboardd: phone: closed");
        }
        self.hidden_since = None;
    }

    /// What the panel shows: the page's address and its QR code.
    pub fn view(&self) -> Value {
        self.session
            .as_ref()
            .map_or(Value::Null, |s| s.view.clone())
    }

    pub fn fds(&self) -> Vec<(BorrowedFd<'_>, bool)> {
        let Some(s) = &self.session else {
            return Vec::new();
        };
        std::iter::once((s.listener.as_fd(), false))
            .chain(
                s.connections
                    .iter()
                    .map(|c| (c.stream.as_fd(), !c.output.is_empty())),
            )
            .collect()
    }

    /// When the loop must wake up for the server.
    pub fn deadline(&self) -> Option<Instant> {
        let close = self
            .hidden_since
            .filter(|_| self.session.is_some())
            .map(|t| t + self.config.linger);
        let connections = self
            .session
            .iter()
            .flat_map(|s| s.connections.iter().map(|c| c.deadline))
            .min();
        [close, connections, self.retry].into_iter().flatten().min()
    }

    fn limited(&mut self, now: Instant) -> bool {
        if now.duration_since(self.window.0) >= RATE.1 {
            self.window = (now, 0);
        }
        self.window.1 += 1;
        self.window.1 > RATE.0
    }

    /// Takes connections, answers requests; `paste(text, enter)` types a
    /// sent text and says whether a field took it.
    pub fn serve(&mut self, now: Instant, paste: &mut dyn FnMut(&str, bool) -> bool) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        loop {
            match session.listener.accept() {
                Ok((stream, peer)) => {
                    let peer = peer.ip();
                    let allowed = self.config.allow.iter().any(|c| c.contains(peer));
                    if !allowed || session.connections.len() >= MAX_CONNECTIONS {
                        continue;
                    }
                    if stream.set_nonblocking(true).is_err() {
                        continue;
                    }
                    session.connections.push(Connection {
                        stream,
                        peer,
                        input: Vec::new(),
                        output: Vec::new(),
                        answered: false,
                        deadline: now + CONNECTION_TIMEOUT,
                    });
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let mut connections = std::mem::take(&mut session.connections);
        connections.retain_mut(|c| {
            if !c.answered {
                let mut chunk = [0u8; 1024];
                loop {
                    match c.stream.read(&mut chunk) {
                        Ok(0) => return false,
                        Ok(n) => {
                            c.input.extend_from_slice(&chunk[..n]);
                            if c.input.len() > MAX_HEAD + MAX_BODY + 4 {
                                break;
                            }
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => return false,
                    }
                }
                let answer = match parse(&c.input) {
                    Parse::More if c.input.len() > MAX_HEAD + MAX_BODY + 4 => {
                        Some(reply(413, json!({"error": "Too long"})))
                    }
                    Parse::More => None,
                    Parse::Fail(status) => Some(reply(status, json!({"error": reason(status)}))),
                    Parse::Done(request) => Some(self.answer(&request, c.peer, now, paste)),
                };
                if let Some(answer) = answer {
                    // The request (maybe a password) is not needed any more.
                    c.input.iter_mut().for_each(|b| *b = 0);
                    c.input.clear();
                    c.output = answer;
                    c.answered = true;
                }
            }
            while !c.output.is_empty() {
                match c.stream.write(&c.output) {
                    Ok(0) => return false,
                    Ok(n) => {
                        c.output.drain(..n);
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => return false,
                }
            }
            !(c.answered && c.output.is_empty()) && now < c.deadline
        });
        if let Some(session) = self.session.as_mut() {
            session.connections = connections;
        }
    }

    fn answer(
        &mut self,
        request: &Request,
        peer: IpAddr,
        now: Instant,
        paste: &mut dyn FnMut(&str, bool) -> bool,
    ) -> Vec<u8> {
        if self.limited(now) {
            return reply(429, json!({"error": "Too many requests, wait a moment"}));
        }
        let session = self.session.as_mut().expect("a session while serving");
        if request.path == "/favicon.ico" {
            return reply(404, json!({"error": "Not found"}));
        }
        let given = request.path.trim_start_matches('/');
        if !same(given, &session.code) {
            session.strikes += 1;
            if session.strikes >= STRIKES {
                eprintln!("tv-keyboardd: phone: too many wrong codes, new code");
                session.renew();
            }
            return reply(
                404,
                json!({"error": "This code is not valid any more: scan the code on the TV again"}),
            );
        }
        match request.method.as_str() {
            "GET" | "HEAD" => response(200, "text/html; charset=utf-8", PAGE),
            "POST" => {
                let Ok(text) = std::str::from_utf8(&request.body) else {
                    return reply(400, json!({"error": "The text is not UTF-8"}));
                };
                let text = clean(text);
                let enter = request.query.split('&').any(|p| p == "enter=1");
                if paste(&text, enter) {
                    eprintln!("tv-keyboardd: phone: text from {peer} typed");
                    session.renew();
                    reply(200, json!({"next": session.code}))
                } else {
                    reply(
                        409,
                        json!({"error": "No text field is selected on the TV", "next": session.code}),
                    )
                }
            }
            _ => reply(405, json!({"error": "Method not allowed"})),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;

    fn cidrs(list: &[&str]) -> Vec<Cidr> {
        list.iter().map(|c| Cidr::parse(c).unwrap()).collect()
    }

    #[test]
    fn cidrs_match_their_ranges() {
        let lan = Cidr::parse("192.168.0.0/16").unwrap();
        assert!(lan.contains("192.168.4.2".parse().unwrap()));
        assert!(!lan.contains("192.169.0.1".parse().unwrap()));
        assert!(
            lan.contains("::ffff:192.168.1.1".parse().unwrap()),
            "mapped v4"
        );
        assert!(!lan.contains("fe80::1".parse().unwrap()));
        let v6 = Cidr::parse("fe80::/10").unwrap();
        assert!(v6.contains("fe80::1234".parse().unwrap()));
        assert!(!v6.contains("2001:db8::1".parse().unwrap()));
        assert!(
            Cidr::parse("0.0.0.0/0")
                .unwrap()
                .contains("8.8.8.8".parse().unwrap())
        );
        assert!(
            Cidr::parse("::/0")
                .unwrap()
                .contains("2001:db8::1".parse().unwrap())
        );
        let one = Cidr::parse("10.0.0.7").unwrap();
        assert!(one.contains("10.0.0.7".parse().unwrap()));
        assert!(!one.contains("10.0.0.8".parse().unwrap()));
        assert_eq!(Cidr::parse("10.0.0.0/33"), None);
        assert_eq!(Cidr::parse("nonsense"), None);
    }

    #[test]
    fn picks_the_home_network_address() {
        let allow = cidrs(&["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"]);
        let ips: Vec<Ipv4Addr> = ["8.8.8.8", "10.0.2.15", "192.168.1.2"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(
            pick_address(&ips, &allow),
            Some("192.168.1.2".parse().unwrap())
        );
        assert_eq!(
            pick_address(&ips[..2], &allow),
            Some("10.0.2.15".parse().unwrap())
        );
        assert_eq!(pick_address(&ips[..1], &allow), None, "public: not offered");
    }

    #[test]
    fn codes_are_random_and_readable() {
        let a = code();
        let b = code();
        assert_eq!(a.len(), CODE_LENGTH);
        assert_ne!(a, b);
        assert!(a.bytes().all(|c| ALPHABET.contains(&c)));
        assert!(same(&a.to_uppercase(), &a), "typed in capitals");
        assert!(!same(&b, &a));
        assert!(!same("", &a));
    }

    #[test]
    fn parses_requests() {
        assert_eq!(parse(b"GET /abc HTTP/1.1\r\nHost: x"), Parse::More);
        assert_eq!(
            parse(b"GET /abc HTTP/1.1\r\nHost: x\r\n\r\n"),
            Parse::Done(Request {
                method: "GET".into(),
                path: "/abc".into(),
                query: String::new(),
                body: vec![]
            })
        );
        let post = b"POST /abc?enter=1 HTTP/1.1\r\ncontent-length: 5\r\n\r\nhel";
        assert_eq!(parse(post), Parse::More);
        let post = b"POST /abc?enter=1 HTTP/1.1\r\ncontent-length: 5\r\n\r\nhello";
        let Parse::Done(r) = parse(post) else {
            panic!()
        };
        assert_eq!(
            (r.query.as_str(), r.body.as_slice()),
            ("enter=1", &b"hello"[..])
        );
        assert_eq!(
            parse(b"POST / HTTP/1.1\r\nContent-Length: 99999\r\n\r\n"),
            Parse::Fail(413)
        );
        assert_eq!(parse(b"nonsense\r\n\r\n"), Parse::Fail(400));
        assert_eq!(parse(&[b'a'; MAX_HEAD + 1]), Parse::Fail(431));
        assert_eq!(
            parse(b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"),
            Parse::Fail(411)
        );
    }

    #[test]
    fn cleans_control_characters() {
        assert_eq!(clean("pa\tss\r\nwörd\u{7f}"), "passwörd");
    }

    #[test]
    fn qr_is_square() {
        let rows = qr("http://192.168.100.123:8765/abcdefgh");
        assert!(rows.len() >= 21);
        assert!(rows.iter().all(|r| r.len() == rows.len()));
        assert!(rows[0].starts_with("1111111"), "finder pattern");
    }

    fn config(port: u16) -> PhoneConfig {
        PhoneConfig {
            enable: true,
            port,
            linger: Duration::from_millis(200),
            allow: cidrs(&["127.0.0.0/8", "::1"]),
            host: Some("127.0.0.1".into()),
        }
    }

    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    /// Sends a request from a thread and serves until it is answered.
    fn exchange(
        phone: &mut Phone,
        request: String,
        paste: &mut dyn FnMut(&str, bool) -> bool,
    ) -> (u16, String) {
        let port = phone.config.port;
        let client = std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(request.as_bytes()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        });
        let start = Instant::now();
        while !client.is_finished() && start.elapsed() < Duration::from_secs(5) {
            phone.serve(Instant::now(), paste);
            std::thread::sleep(Duration::from_millis(5));
        }
        let out = client.join().unwrap();
        let status = out
            .lines()
            .next()
            .and_then(|l| l.split(' ').nth(1))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let body = out.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
        (status, body)
    }

    fn post(code: &str, text: &str, enter: bool) -> String {
        format!(
            "POST /{code}{} HTTP/1.1\r\nHost: tv\r\nContent-Length: {}\r\n\r\n{text}",
            if enter { "?enter=1" } else { "" },
            text.len()
        )
    }

    fn current(phone: &Phone) -> String {
        phone.session.as_ref().unwrap().code.clone()
    }

    #[test]
    fn serves_the_page_and_types_with_one_time_codes() {
        let mut phone = Phone::new(config(free_port()));
        let now = Instant::now();
        phone.update(true, now);
        assert!(phone.listening());
        let view = phone.view();
        let code = current(&phone);
        assert_eq!(
            view["url"],
            format!("http://127.0.0.1:{}/{code}", phone.config.port)
        );
        let mut typed: Vec<(String, bool)> = Vec::new();
        let mut field = true;
        let mut paste = |t: &str, e: bool| {
            typed.push((t.to_string(), e));
            field
        };
        let (status, body) = exchange(
            &mut phone,
            format!("GET /{code} HTTP/1.1\r\nHost: tv\r\n\r\n"),
            &mut paste,
        );
        assert_eq!(status, 200);
        assert!(body.contains("Send + Enter"));
        let (status, body) = exchange(&mut phone, post(&code, "hunter2\n", true), &mut paste);
        assert_eq!(status, 200);
        let next = current(&phone);
        assert_ne!(next, code, "a code types once");
        assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["next"], next);
        let (status, _) = exchange(&mut phone, post(&code, "again", false), &mut paste);
        assert_eq!(status, 404, "the used code");
        drop(paste);
        assert_eq!(typed, vec![("hunter2".to_string(), true)]);
        field = false;
        let mut paste = |_: &str, _: bool| field;
        let (status, body) = exchange(&mut phone, post(&next, "x", false), &mut paste);
        assert_eq!(status, 409, "no field focused");
        assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["next"], next);
    }

    #[test]
    fn a_request_may_arrive_in_pieces() {
        let mut phone = Phone::new(config(free_port()));
        phone.update(true, Instant::now());
        let code = current(&phone);
        let port = phone.config.port;
        let client = std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let head = format!("POST /{code} HTTP/1.1\r\nContent-Length: 6\r\n\r\n");
            s.write_all(head.as_bytes()).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            s.write_all(b"pieces").unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        });
        let mut typed = String::new();
        let start = Instant::now();
        while !client.is_finished() && start.elapsed() < Duration::from_secs(5) {
            phone.serve(Instant::now(), &mut |t, _| {
                typed.push_str(t);
                true
            });
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(client.join().unwrap().starts_with("HTTP/1.1 200"));
        assert_eq!(typed, "pieces");
    }

    #[test]
    fn wrong_codes_replace_the_code() {
        let mut phone = Phone::new(config(free_port()));
        phone.update(true, Instant::now());
        let code = current(&phone);
        let mut paste = |_: &str, _: bool| -> bool { panic!("typed with a wrong code") };
        for _ in 0..STRIKES {
            let (status, _) = exchange(&mut phone, post("wrongwro", "x", false), &mut paste);
            assert_eq!(status, 404);
        }
        assert_ne!(current(&phone), code);
        let (status, _) = exchange(&mut phone, post(&code, "x", false), &mut paste);
        assert_eq!(status, 404, "the guessed-at code is gone");
    }

    #[test]
    fn closes_after_the_keyboard_was_hidden_for_a_while() {
        let mut phone = Phone::new(config(free_port()));
        let start = Instant::now();
        phone.update(true, start);
        let code = current(&phone);
        phone.update(false, start + Duration::from_millis(100));
        assert!(phone.listening());
        phone.update(true, start + Duration::from_millis(150));
        phone.update(false, start + Duration::from_millis(200));
        assert_eq!(phone.deadline(), Some(start + Duration::from_millis(400)));
        phone.update(false, start + Duration::from_millis(350));
        assert!(phone.listening(), "shown again in between");
        assert_eq!(current(&phone), code, "same code while it lingers");
        phone.update(false, start + Duration::from_millis(400));
        assert!(!phone.listening());
        assert_eq!(phone.view(), Value::Null);
        assert!(TcpStream::connect(("127.0.0.1", phone.config.port)).is_err());
        phone.update(true, start + Duration::from_millis(500));
        assert_ne!(current(&phone), code, "a new code next time");
    }

    #[test]
    fn refuses_peers_outside_the_allowed_ranges() {
        let mut cfg = config(free_port());
        cfg.allow = cidrs(&["192.168.0.0/16"]);
        let port = cfg.port;
        let mut phone = Phone::new(cfg);
        phone.update(true, Instant::now());
        let client = std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let _ = s.write_all(b"GET / HTTP/1.1\r\n\r\n");
            let mut line = String::new();
            let _ = std::io::BufReader::new(s).read_line(&mut line);
            line
        });
        let start = Instant::now();
        while !client.is_finished() && start.elapsed() < Duration::from_secs(5) {
            phone.serve(Instant::now(), &mut |_, _| true);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(client.join().unwrap(), "", "closed without an answer");
    }

    #[test]
    fn disabled_never_listens() {
        let mut cfg = config(free_port());
        cfg.enable = false;
        let mut phone = Phone::new(cfg);
        phone.update(true, Instant::now());
        assert!(!phone.listening());
    }
}
