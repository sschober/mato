//! `mato serve`: the document in a browser, set again after every save
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use mato::lang::Lang;
use mato::preview::Previewer;
use mato::topdf::Job;
use mato::watch;

const USAGE: &str = "usage: mato serve <file.md> [--lan] [--open] [--port N] [--style NAME|file.css]... [--no-style] [--lang LANG]
  shows the pages in a browser, and shows them again after every save, at the
  place where they were; until Ctrl-C. Only this computer can see them;
  --lan lets others in the network in, a phone or a tablet, who know the
  address with its secret part. --open opens the browser";

/// the first port to try, and how many after it
const PORT: u16 = 8017;
const PORTS: u16 = 20;
/// so many connections at once, one or two for each browser window
const CONNECTIONS: usize = 64;
/// a browser that asks for news gets an answer after so long
const PATIENCE: Duration = Duration::from_secs(20);
/// a request's lines, all together
const REQUEST: u64 = 16 << 10;

/// what there is to see
#[derive(Default)]
struct State {
    /// another number after every change
    version: u64,
    title: String,
    size: (f64, f64),
    names: Vec<String>,
    pages: BTreeMap<String, Arc<str>>,
    files: BTreeMap<String, PathBuf>,
    notes: Vec<String>,
    /// the document could not be set: the pages are the last good ones
    failed: bool,
}

struct Shared {
    state: Mutex<State>,
    news: Condvar,
    job: Job,
    /// what every path begins with, for others in the network: `/SECRET/`,
    /// else `/`
    root: String,
    connections: AtomicUsize,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn cli(args: &[String]) -> ExitCode {
    let bad = |e: &str| crate::bad("serve", e);
    let mut job = Job::default();
    let (mut lan, mut open, mut port) = (false, false, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--lan" => lan = true,
            "--open" => open = true,
            "--port" | "-p" => match it.next().and_then(|p| p.parse::<u16>().ok()) {
                Some(p) => port = Some(p),
                None => return bad("--port wants a number up to 65535"),
            },
            "--no-style" => job.no_style = true,
            "--style" | "-s" => match it.next() {
                Some(s) => job.styles.push(s.clone()),
                None => return bad(&format!("--style wants a name ({}) or a file", mato::styles::names())),
            },
            "--lang" | "-l" => match it.next().filter(|l| Lang::of(l).is_some()) {
                Some(l) => job.lang = Some(l.clone()),
                None => return bad(&format!("--lang wants {}", mato::lang::NAMES)),
            },
            a if a.starts_with('-') => return crate::unknown_option("serve", a, USAGE),
            a if !job.input.is_empty() => return bad(&format!("one file at a time ('{a}')")),
            a => job.input = a.into(),
        }
    }
    if job.input.is_empty() {
        return bad("no markdown file given");
    }
    if !std::path::Path::new(&job.input).is_file() {
        return crate::no_such(&job.input);
    }
    for st in &job.styles {
        if let Err(e) = mato::css::Sheet::named(st) {
            return bad(&e);
        }
    }
    match serve(job, lan, open, port) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mato: {e}");
            ExitCode::FAILURE
        }
    }
}

fn serve(job: Job, lan: bool, open: bool, port: Option<u16>) -> Result<(), String> {
    let host = if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
    let ports = port.map_or(PORT..=PORT + PORTS, |p| p..=p);
    let mut why = String::new();
    let listener = ports
        .into_iter()
        .find_map(|p| TcpListener::bind((host, p)).map_err(|e| why = format!("cannot listen at port {p}: {e}")).ok())
        .ok_or(why)?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let root = if lan { format!("/{}/", secret()?) } else { "/".into() };
    let here = format!("http://localhost:{port}{root}");
    eprintln!("mato: {} at {here}", job.input);
    if lan {
        match own_address() {
            Some(a) => eprintln!("mato: for others in the network at http://{a}:{port}{root}"),
            None => eprintln!("mato: for others in the network with this computer's name in place of localhost"),
        }
    }
    eprintln!("mato: Ctrl-C ends it");

    let shared = Arc::new(Shared { state: Mutex::default(), news: Condvar::new(), job, root, connections: AtomicUsize::new(0) });
    let mut by = Previewer::default();
    // (numbers no window has from a server that ran before)
    let mut version = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64);
    set(&shared, &mut by, version);
    let accepting = shared.clone();
    std::thread::spawn(move || accept(&listener, &accepting));
    if open {
        browse(&here);
    }
    let kqueue = watch::Kqueue::create();
    loop {
        kqueue.wait_for_write_on_files(&shared.job.sources()).map_err(|e| e.to_string())?;
        version += 1;
        set(&shared, &mut by, version);
    }
}

/// sets the document, for all who look at it
fn set(shared: &Shared, by: &mut Previewer, version: u64) {
    let start = Instant::now();
    let made = shared.job.preview(by);
    let mut s = shared.state();
    s.version = version;
    s.failed = made.is_err();
    match made {
        Ok((p, o)) => {
            // (which directory it is in, all lines would say)
            let dir = mato::parent_dir(&shared.job.input).join("").display().to_string();
            s.notes = o.problems.into_iter().chain(o.warnings).map(|n| n.strip_prefix(&dir).map_or(n.clone(), Into::into)).collect();
            s.title = p.title.unwrap_or_default();
            s.size = p.size;
            s.names = p.pages.iter().map(|p| p.name.clone()).collect();
            s.pages = p.pages.into_iter().map(|p| (p.name, p.svg.into())).collect();
            s.files = p.files;
            eprintln!("mato: {} pages in {} ms", s.names.len(), start.elapsed().as_millis());
        }
        Err(e) => s.notes = vec![e],
    }
    for n in &s.notes {
        eprintln!("{n}");
    }
    drop(s);
    shared.news.notify_all();
}

/// letters and digits nobody guesses
fn secret() -> Result<String, String> {
    let mut b = [0u8; 12];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| format!("/dev/urandom: {e}"))?;
    // (32 of them: no l, o, 0, 1, which look alike on a phone)
    Ok(b.iter().map(|b| char::from(b"abcdefghijkmnpqrstuvwxyz23456789"[usize::from(b % 32)])).collect())
}

/// this computer's address in its network: where a packet to the outside
/// would come from (none is sent)
fn own_address() -> Option<std::net::IpAddr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|a| !a.is_loopback() && !a.is_unspecified())
}

fn browse(url: &str) {
    let tool = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let quiet = std::process::Stdio::null;
    match std::process::Command::new(tool).arg(url).stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn() {
        // (it may run as long as the browser does)
        Ok(mut c) => drop(std::thread::spawn(move || c.wait())),
        Err(e) => eprintln!("mato: {tool}: {e}"),
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        if shared.connections.fetch_add(1, Ordering::SeqCst) >= CONNECTIONS {
            shared.connections.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let own = shared.clone();
        // (the PDF is made on such a thread: the parser needs the stack)
        let started = std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
            let _ = connection(stream, &own);
            own.connections.fetch_sub(1, Ordering::SeqCst);
        });
        if started.is_err() {
            shared.connections.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn connection(stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let peer_local = stream.local_addr().is_ok_and(|a: SocketAddr| a.ip().is_loopback());
    let mut lines = BufReader::new((&stream).take(REQUEST));
    let mut first = String::new();
    lines.read_line(&mut first)?;
    let mut host = String::new();
    loop {
        let mut l = String::new();
        if lines.read_line(&mut l)? == 0 || l.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            if k.eq_ignore_ascii_case("host") {
                host = v.trim().to_ascii_lowercase();
            }
        }
    }
    let mut words = first.split_whitespace();
    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    // a page somewhere in the web must not read the document by a name of
    // its own that leads here; with a secret nobody can
    let trusted = shared.root != "/" || (peer_local && is_local(&host));
    let answer = match method {
        "GET" | "HEAD" if trusted => answer(target, shared),
        "GET" | "HEAD" => Answer::error(403, "only as localhost"),
        _ => Answer::error(405, "only GET"),
    };
    answer.send(&stream, method == "HEAD")
}

/// a `Host` that names this computer to itself
fn is_local(host: &str) -> bool {
    let name = if host.starts_with('[') { host.split_inclusive(']').next() } else { host.split(':').next() };
    matches!(name, Some("localhost" | "127.0.0.1" | "[::1]"))
}

struct Answer {
    code: u16,
    kind: &'static str,
    body: Vec<u8>,
    /// by its name it is always the same
    keep: bool,
}

impl Answer {
    fn new(kind: &'static str, body: impl Into<Vec<u8>>) -> Answer {
        Answer { code: 200, kind, body: body.into(), keep: false }
    }

    fn error(code: u16, text: &str) -> Answer {
        Answer { code, ..Answer::new("text/plain; charset=utf-8", format!("{text}\n")) }
    }

    fn send(self, mut to: &TcpStream, head: bool) -> std::io::Result<()> {
        let says = match self.code {
            200 => "OK",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            _ => "Internal Server Error",
        };
        // pictures (an SVG may have a script) are nothing but pictures
        let policy = if self.kind.starts_with("image/") {
            "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox"
        } else {
            "default-src 'none'; img-src 'self' data:; connect-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        };
        let mut h = format!("HTTP/1.1 {} {says}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\n", self.code, self.kind, self.body.len());
        // (a browser's own PDF viewer needs its scripts)
        if self.kind != "application/pdf" {
            let _ = write!(h, "Content-Security-Policy: {policy}\r\n");
        }
        let _ = write!(h, "Cache-Control: {}\r\n\r\n", if self.keep { "private, max-age=86400, immutable" } else { "no-store" });
        to.write_all(h.as_bytes())?;
        if !head {
            to.write_all(&self.body)?;
        }
        to.flush()
    }
}

fn answer(target: &str, shared: &Shared) -> Answer {
    let missing = || Answer::error(404, "nothing here");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let Some(path) = path.strip_prefix(&shared.root) else { return missing() };
    match path {
        "" => Answer::new("text/html; charset=utf-8", include_str!("../../../data/serve/index.html")),
        "app.js" => Answer::new("text/javascript; charset=utf-8", include_str!("../../../data/serve/app.js")),
        "style.css" => Answer::new("text/css; charset=utf-8", include_str!("../../../data/serve/style.css")),
        "state" => {
            let known = query.strip_prefix("v=").and_then(|v| v.parse().ok()).unwrap_or(0);
            let (s, _) = shared.news.wait_timeout_while(shared.state(), PATIENCE, |s| s.version == known).unwrap_or_else(PoisonError::into_inner);
            Answer::new("application/json", json(&s, &shared.job.input))
        }
        "doc.pdf" => match (Job { pdf_out: None, ..shared.job.clone() }).run() {
            Ok(o) => Answer::new("application/pdf", o.pdf.unwrap_or_default()),
            Err(e) => Answer::error(500, &e),
        },
        _ => {
            if let Some(page) = path.strip_prefix("page/").and_then(|n| shared.state().pages.get(n).cloned()) {
                return Answer { keep: true, ..Answer::new("image/svg+xml", page.as_bytes()) };
            }
            // only pictures on the pages, by the names they have there
            let file = path.strip_prefix("file/").and_then(|n| shared.state().files.get(n).cloned());
            let Some((file, data)) = file.and_then(|f| std::fs::read(&f).ok().map(|d| (f, d))) else { return missing() };
            Answer { keep: true, ..Answer::new(kind(&file, &data), data) }
        }
    }
}

fn kind(file: &std::path::Path, data: &[u8]) -> &'static str {
    match data {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, ..] => "image/jpeg",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', ..] => "image/webp",
        _ if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn json(s: &State, input: &str) -> String {
    let file = std::path::Path::new(input).file_name().unwrap_or_default().to_string_lossy();
    let list = |all: &[String]| all.iter().map(|t| quoted(t)).collect::<Vec<_>>().join(",");
    format!(
        "{{\"v\":{},\"file\":{},\"title\":{},\"w\":{},\"h\":{},\"failed\":{},\"pages\":[{}],\"notes\":[{}]}}",
        s.version,
        quoted(&file),
        quoted(&s.title),
        s.size.0,
        s.size.1,
        s.failed,
        list(&s.names),
        list(&s.notes)
    )
}

fn quoted(t: &str) -> String {
    let mut out = String::from("\"");
    for c in t.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(root: &str) -> Shared {
        let state = State { version: 7, names: vec!["ab".into()], pages: [("ab".to_string(), "<svg/>".into())].into(), files: [("cd".to_string(), PathBuf::from("Cargo.toml"))].into(), ..State::default() };
        Shared { state: Mutex::new(state), news: Condvar::new(), job: Job { input: "x/\"a\".md".into(), ..Job::default() }, root: root.into(), connections: AtomicUsize::new(0) }
    }

    #[test]
    fn nothing_but_the_document() {
        let s = shared("/");
        assert_eq!([answer("/", &s).code, answer("/page/ab", &s).code, answer("/file/cd", &s).code], [200; 3]);
        for p in ["/file/../Cargo.toml", "/file//etc/passwd", "/Cargo.toml", "/page/cd", "/file/ab", "file/cd", ""] {
            assert_eq!(answer(p, &s).code, 404, "{p}");
        }
        let s = shared("/geheim/");
        assert_eq!([answer("/geheim/", &s).code, answer("/", &s).code, answer("/page/ab", &s).code, answer("/geheimer/", &s).code], [200, 404, 404, 404]);
    }

    #[test]
    fn only_as_localhost() {
        assert!(["localhost:8017", "127.0.0.1", "[::1]:80", "localhost"].iter().all(|h| is_local(h)));
        assert!(!["", "evil.example", "localhost.evil.example:80", "127.0.0.1.evil.example", "[::2]:80"].iter().any(|h| is_local(h)));
    }

    #[test]
    fn news_at_once_when_there_are_some() {
        let a = answer("/state?v=6", &shared("/"));
        let text = String::from_utf8(a.body).unwrap();
        assert!(text.starts_with(r#"{"v":7,"file":"\"a\".md","title":"","#) && text.ends_with(r#""pages":["ab"],"notes":[]}"#), "{text}");
        assert_eq!(quoted("a\n\\"), "\"a\\u000a\\\\\"");
    }

    #[test]
    fn secrets_differ() {
        let (a, b) = (secret().unwrap(), secret().unwrap());
        assert!(a.len() == 12 && a != b);
    }
}
