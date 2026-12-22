//! A tiny OSC client for talking to a DAW's remote script (AbletonOSC for Ableton Live):
//! messages go to 127.0.0.1:11000 and replies come back on 11001. No dependencies.

use std::net::UdpSocket;
use std::time::{Duration, Instant};

pub const SEND_PORT: u16 = 11000;
pub const REPLY_PORT: u16 = 11001;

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

/// A connection to the DAW's remote script.
pub struct Daw {
    out: UdpSocket,
    replies: Option<UdpSocket>,
    /// it has answered on this connection, so silence means it is busy, not absent
    answered: std::cell::Cell<bool>,
}

impl Daw {
    pub fn connect() -> anyhow::Result<Daw> {
        let out = UdpSocket::bind("127.0.0.1:0")?;
        out.connect(("127.0.0.1", SEND_PORT))?;
        // only one program can hear the replies; if another has the port we can still send
        // (a moment's wait if someone else is using it for a quick question, such as the song
        // conductor checking the time)
        let mut replies = None;
        for i in 0..25 {
            match UdpSocket::bind(("127.0.0.1", REPLY_PORT)) {
                Ok(s) => {
                    replies = Some(s);
                    break;
                }
                Err(_) if i < 24 => std::thread::sleep(Duration::from_millis(40)),
                Err(_) => {}
            }
        }
        if let Some(r) = &replies {
            r.set_read_timeout(Some(Duration::from_millis(50)))?;
        }
        Ok(Daw { out, replies, answered: Default::default() })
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
        anyhow::bail!("no reply from Live for {addr}: is Live open with the AbletonOSC control surface on?")
    }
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

    #[test]
    fn padding_matches_the_spec() {
        // "/a" + NUL pads to 4 bytes; ",i" + NUL pads to 4; then the int
        assert_eq!(encode("/a", &[Arg::Int(1)]), vec![b'/', b'a', 0, 0, b',', b'i', 0, 0, 0, 0, 0, 1]);
        // a 4-byte string still gets a NUL and is padded to 8
        assert_eq!(encode("/abc", &[]).len(), 8 + 4);
    }
}
