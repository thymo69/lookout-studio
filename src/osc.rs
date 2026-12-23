//! A tiny OSC client for talking to a DAW's remote script (AbletonOSC for Ableton Live):
//! messages go to 127.0.0.1:11000 and replies come back on 11001. No dependencies.

use std::net::UdpSocket;
use std::time::{Duration, Instant};

pub const SEND_PORT: u16 = 11000;
pub const REPLY_PORT: u16 = 11001;

/// The two ports: LOOKOUT_OSC_PORT moves both (it, and the one after), so the stand-in for Live
/// (bench/fake-live.py) can run while Live is open.
fn ports() -> (u16, u16) {
    std::env::var("LOOKOUT_OSC_PORT").ok().and_then(|p| p.parse::<u16>().ok()).filter(|p| *p < u16::MAX).map(|p| (p, p + 1)).unwrap_or((SEND_PORT, REPLY_PORT))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Int(i32),
    Float(f32),
    Str(String),
}

impl Arg {
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Arg::Int(i) => Some(*i as f32),
            Arg::Float(f) => Some(*f),
            Arg::Str(_) => None,
        }
    }
    pub fn as_i32(&self) -> Option<i32> {
        match self {
            Arg::Int(i) => Some(*i),
            Arg::Float(f) => Some(*f as i32),
            Arg::Str(_) => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Arg::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Arg::Int(i) => (*i).into(),
            Arg::Float(f) => (*f as f64).into(),
            Arg::Str(s) => s.clone().into(),
        }
    }
    pub fn from_json(v: &serde_json::Value) -> Option<Arg> {
        match v {
            serde_json::Value::String(s) => Some(Arg::Str(s.clone())),
            serde_json::Value::Bool(b) => Some(Arg::Int(*b as i32)),
            serde_json::Value::Number(n) if n.is_i64() => Some(Arg::Int(n.as_i64()? as i32)),
            serde_json::Value::Number(n) => Some(Arg::Float(n.as_f64()? as f32)),
            _ => None,
        }
    }
}

fn pad(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

fn put_str(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    pad(buf);
}

pub fn encode(addr: &str, args: &[Arg]) -> Vec<u8> {
    let mut b = Vec::new();
    put_str(&mut b, addr);
    let tags: String = std::iter::once(',')
        .chain(args.iter().map(|a| match a {
            Arg::Int(_) => 'i',
            Arg::Float(_) => 'f',
            Arg::Str(_) => 's',
        }))
        .collect();
    put_str(&mut b, &tags);
    for a in args {
        match a {
            Arg::Int(i) => b.extend_from_slice(&i.to_be_bytes()),
            Arg::Float(f) => b.extend_from_slice(&f.to_be_bytes()),
            Arg::Str(s) => put_str(&mut b, s),
        }
    }
    b
}

fn take_str(d: &[u8], at: &mut usize) -> Option<String> {
    let end = *at + d.get(*at..)?.iter().position(|c| *c == 0)?;
    let s = String::from_utf8_lossy(&d[*at..end]).to_string();
    *at = (end + 4) & !3;
    Some(s)
}

/// Decode one OSC message (bundles are not used by AbletonOSC replies).
pub fn decode(d: &[u8]) -> Option<(String, Vec<Arg>)> {
    let mut at = 0;
    let addr = take_str(d, &mut at)?;
    let tags = take_str(d, &mut at)?;
    let mut args = Vec::new();
    for t in tags.chars().skip(1) {
        match t {
            'i' => {
                args.push(Arg::Int(i32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?)));
                at += 4;
            }
            'f' => {
                args.push(Arg::Float(f32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?)));
                at += 4;
            }
            's' => args.push(Arg::Str(take_str(d, &mut at)?)),
            'T' => args.push(Arg::Int(1)),
            'F' => args.push(Arg::Int(0)),
            'N' => {}
            'd' => {
                args.push(Arg::Float(f64::from_be_bytes(d.get(at..at + 8)?.try_into().ok()?) as f32));
                at += 8;
            }
            'h' => {
                args.push(Arg::Int(i64::from_be_bytes(d.get(at..at + 8)?.try_into().ok()?) as i32));
                at += 8;
            }
            _ => return None,
        }
    }
    Some((addr, args))
}

/// How long to wait for Live when it was there a moment ago.
const BUSY: Duration = Duration::from_secs(45);

/// The most to put on the wire before waiting for Live to catch up: well under the 64 KB a socket
/// holds, past which messages are lost without a word.
const FLIGHT: usize = 24_000;

/// Messages to send together (see `Daw::run`), in order.
#[derive(Default)]
pub struct Batch {
    msgs: Vec<(String, Vec<Arg>, bool)>,
    asks: usize,
}

impl Batch {
    /// Something Live gives no reply to.
    pub fn tell(&mut self, addr: &str, args: Vec<Arg>) {
        self.msgs.push((addr.into(), args, false));
    }
    /// Something Live replies to; returns where its reply will be in what `run` gives back.
    pub fn ask(&mut self, addr: &str, args: Vec<Arg>) -> usize {
        self.msgs.push((addr.into(), args, true));
        self.asks += 1;
        self.asks - 1
    }
}

/// Whether `reply` can be the answer to a question with these arguments: a getter repeats the
/// track, clip or device it was asked about.
fn answers(addr: &str, args: &[Arg], reply: &[Arg]) -> bool {
    !addr.contains("/get/") || args.iter().take(2).zip(reply).all(|(a, r)| !matches!((a, r), (Arg::Int(x), Arg::Int(y)) if x != y))
}

/// A connection to the DAW's remote script.
pub struct Daw {
    out: UdpSocket,
    replies: Option<UdpSocket>,
    /// it has answered on this connection, so silence means it is busy, not absent
    answered: std::cell::Cell<bool>,
}

impl Daw {
    pub fn connect() -> anyhow::Result<Daw> {
        Daw::connect_in(25)
    }

    /// `connect` that tries for the reply port this many times (40 ms apart). With 0 it never
    /// listens: for telling Live something on time while someone else is asking.
    pub fn connect_in(tries: usize) -> anyhow::Result<Daw> {
        let out = UdpSocket::bind("127.0.0.1:0")?;
        let (send, reply) = ports();
        out.connect(("127.0.0.1", send))?;
        // only one program can hear the replies; if another has the port we can still send
        // (a moment's wait if someone else is using it for a quick question, such as the song
        // conductor checking the time)
        let mut replies = None;
        for i in 0..tries {
            match UdpSocket::bind(("127.0.0.1", reply)) {
                Ok(s) => {
                    replies = Some(s);
                    break;
                }
                Err(_) if i + 1 < tries => std::thread::sleep(Duration::from_millis(40)),
                Err(_) => {}
            }
        }
        if let Some(r) = &replies {
            r.set_read_timeout(Some(Duration::from_millis(50)))?;
        }
        Ok(Daw { out, replies, answered: Default::default() })
    }

    /// Whether replies reach this connection.
    pub fn hears(&self) -> bool {
        self.replies.is_some()
    }

    pub fn send(&self, addr: &str, args: &[Arg]) -> anyhow::Result<()> {
        if std::env::var_os("LOOKOUT_OSC_DEBUG").is_some() {
            eprintln!("osc> {addr} {args:?}");
        }
        self.out.send(&encode(addr, args))?;
        Ok(())
    }

    /// Send and wait for the reply on the same address.
    pub fn query(&self, addr: &str, args: &[Arg]) -> anyhow::Result<Vec<Arg>> {
        self.query_for(addr, args, Duration::from_millis(1500))
    }

    /// `query` with a longer wait, for slow calls such as loading a big instrument.
    pub fn query_for(&self, addr: &str, args: &[Arg], wait: Duration) -> anyhow::Result<Vec<Arg>> {
        let Some(r) = &self.replies else {
            anyhow::bail!("another program is holding the reply port {REPLY_PORT}");
        };
        // drop anything stale
        let mut buf = [0u8; 65536];
        // (without waiting for more: a song asks Live hundreds of questions)
        r.set_nonblocking(true)?;
        while r.recv(&mut buf).is_ok() {}
        r.set_nonblocking(false)?;
        self.send(addr, args)?;
        // Live can stand still for many seconds (a big instrument loading, a menu held open): a
        // song half written waits for it. Only for calls that always get a reply.
        let sure = ["/get/", "/arrangement/", "/browser/"].iter().any(|w| addr.contains(w));
        let wait = if self.answered.get() && sure { wait.max(BUSY) } else { wait };
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if let Ok(n) = r.recv(&mut buf) {
                if let Some((a, v)) = decode(&buf[..n]) {
                    self.answered.set(true);
                    if a == addr {
                        return Ok(v);
                    }
                    if a == "/live/error" {
                        if std::env::var_os("LOOKOUT_OSC_DEBUG").is_some() {
                            eprintln!("osc< ERROR {v:?} (while waiting for {addr})");
                        }
                        anyhow::bail!("Live: {}", v.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "));
                    }
                }
            }
        }
        Err(no_reply(addr))
    }

    /// Send a whole batch and give back the replies to its questions, in order. AbletonOSC looks
    /// at its messages ten times a second and handles everything there is, so a hundred questions
    /// together take no longer than one.
    pub fn run(&self, batch: Batch) -> Vec<anyhow::Result<Vec<Arg>>> {
        let mut out = Vec::with_capacity(batch.asks);
        let mut at = 0;
        while at < batch.msgs.len() {
            let (mut end, mut size) = (at, 0);
            while end < batch.msgs.len() {
                size += encode(&batch.msgs[end].0, &batch.msgs[end].1).len();
                if end > at && size > FLIGHT {
                    break;
                }
                end += 1;
            }
            out.extend(self.flight(&batch.msgs[at..end]));
            at = end;
        }
        out
    }

    fn flight(&self, msgs: &[(String, Vec<Arg>, bool)]) -> Vec<anyhow::Result<Vec<Arg>>> {
        // asked last: once this is answered, whatever has no reply yet won't get one
        const LAST: &str = "/live/application/get/version";
        let asks: Vec<&(String, Vec<Arg>, bool)> = msgs.iter().filter(|m| m.2).collect();
        let mut got: Vec<Option<anyhow::Result<Vec<Arg>>>> = asks.iter().map(|_| None).collect();
        let Some(r) = &self.replies else {
            return asks.iter().map(|_| Err(anyhow::anyhow!("another program is holding the reply port {REPLY_PORT}"))).collect();
        };
        let mut buf = [0u8; 65536];
        let _ = r.set_nonblocking(true);
        while r.recv(&mut buf).is_ok() {}
        let _ = r.set_nonblocking(false);
        for (addr, args, _) in msgs {
            if let Err(e) = self.send(addr, args) {
                return asks.iter().map(|_| Err(anyhow::anyhow!("{e}"))).collect();
            }
        }
        let _ = self.send(LAST, &[]);
        // the replies come in the order asked, so a question passed over was refused, and the
        // refusal's words came just before
        let mut refused: Vec<String> = Vec::new();
        let mut until = Instant::now() + if self.answered.get() { BUSY } else { Duration::from_millis(1500) };
        while Instant::now() < until {
            let Ok(n) = r.recv(&mut buf) else { continue };
            let Some((a, v)) = decode(&buf[..n]) else { continue };
            if !self.answered.replace(true) {
                until = Instant::now() + BUSY;
            }
            if a == "/live/error" {
                refused.push(v.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "));
                continue;
            }
            match (0..asks.len()).find(|i| got[*i].is_none() && asks[*i].0 == a && answers(&a, &asks[*i].1, &v)) {
                Some(i) => {
                    for (j, g) in got.iter_mut().enumerate().take(i).filter(|(_, g)| g.is_none()) {
                        *g = Some(Err(anyhow::anyhow!("Live: {}", if refused.is_empty() { format!("no answer to {}", asks[j].0) } else { refused.remove(0) })));
                    }
                    got[i] = Some(Ok(v));
                    // all there: only the last one is still to come, and it is right behind
                    if got.iter().all(|g| g.is_some()) {
                        until = until.min(Instant::now() + Duration::from_millis(300));
                    }
                }
                None if a == LAST => break,
                None => {}
            }
        }
        let mut refused = refused.into_iter();
        got.into_iter().enumerate().map(|(i, g)| g.unwrap_or_else(|| Err(refused.next().map(|e| anyhow::anyhow!("Live: {e}")).unwrap_or_else(|| no_reply(&asks[i].0))))).collect()
    }
}

fn no_reply(addr: &str) -> anyhow::Error {
    anyhow::anyhow!("no reply from Live for {addr}: is Live open with the AbletonOSC control surface on?")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let args = vec![Arg::Int(3), Arg::Float(0.5), Arg::Str("Lookout bass".into()), Arg::Int(-1)];
        let b = encode("/live/clip/add/notes", &args);
        assert_eq!(b.len() % 4, 0);
        assert_eq!(decode(&b), Some(("/live/clip/add/notes".to_string(), args)));
    }

    /// A Live that handles whatever has arrived every 20 ms and refuses track 9.
    fn batch_against(lose: Option<i32>) -> Vec<Result<i32, String>> {
        let live = UdpSocket::bind("127.0.0.1:0").unwrap();
        let replies = UdpSocket::bind("127.0.0.1:0").unwrap();
        replies.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let out = UdpSocket::bind("127.0.0.1:0").unwrap();
        out.connect(live.local_addr().unwrap()).unwrap();
        let to = replies.local_addr().unwrap();
        live.set_nonblocking(true).unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 65536];
            for _ in 0..100 {
                std::thread::sleep(Duration::from_millis(20));
                while let Ok(n) = live.recv(&mut buf) {
                    let (a, v) = decode(&buf[..n]).unwrap();
                    let r = match v.first() {
                        _ if a.contains("/set/") => continue,
                        Some(Arg::Int(9)) => encode("/live/error", &[Arg::Str("Index out of range".into())]),
                        Some(Arg::Int(i)) if Some(*i) == lose => continue,
                        Some(Arg::Int(i)) => encode(&a, &[Arg::Int(*i), Arg::Int(i * 10)]),
                        _ => encode(&a, &[Arg::Int(12)]),
                    };
                    live.send_to(&r, to).unwrap();
                }
            }
        });
        let d = Daw { out, replies: Some(replies), answered: Default::default() };
        let mut b = Batch::default();
        for i in [1, 9, 3, 4, 9] {
            b.tell("/live/track/set/volume", vec![Arg::Int(i)]);
            b.ask("/live/track/get/volume", vec![Arg::Int(i)]);
        }
        d.run(b).into_iter().map(|r| r.map(|v| v[1].as_i32().unwrap()).map_err(|e| e.to_string())).collect()
    }

    #[test]
    fn a_batch_matches_replies_to_questions() {
        let no = || Err("Live: Index out of range".to_string());
        let t = Instant::now();
        assert_eq!(batch_against(None), vec![Ok(10), no(), Ok(30), Ok(40), no()]);
        // a lost message fails that question alone, without a long wait
        let r = batch_against(Some(3));
        assert!(r[0] == Ok(10) && r[1] == no() && r[2].is_err() && r[3] == Ok(40) && r[4] == no(), "{r:?}");
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn padding_matches_the_spec() {
        // "/a" + NUL pads to 4 bytes; ",i" + NUL pads to 4; then the int
        assert_eq!(encode("/a", &[Arg::Int(1)]), vec![b'/', b'a', 0, 0, b',', b'i', 0, 0, 0, 0, 0, 1]);
        // a 4-byte string still gets a NUL and is padded to 8
        assert_eq!(encode("/abc", &[]).len(), 8 + 4);
    }
}
