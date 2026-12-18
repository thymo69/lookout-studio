//! The music in parts, for the lights around the orb: eighteen band-pass filters, log-spaced from
//! the sub (about 35 Hz) to the air (about 14 kHz), each with its own auto-gain so a quiet part
//! (a hi-hat, a pad) moves its light as much as the kick moves its own. Cheap: two biquads' worth
//! of maths per band per sample, on the audio thread; the overlay reads the 18 levels lock-free.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

pub const N: usize = 18;
const LO_HZ: f32 = 35.0;
const HI_HZ: f32 = 14000.0;

static LEVEL: [AtomicU32; N] = [const { AtomicU32::new(0) }; N];

/// Centre frequency of band `i`.
pub fn centre(i: usize) -> f32 {
    LO_HZ * (HI_HZ / LO_HZ).powf(i as f32 / (N - 1) as f32)
}

/// What each light listens to now, 0..1 (fast up, slower down).
pub fn levels() -> [f32; N] {
    std::array::from_fn(|i| f32::from_bits(LEVEL[i].load(Ordering::Relaxed)))
}

#[derive(Clone, Copy)]
struct Bp {
    b0: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}
impl Bp {
    /// RBJ band-pass (constant 0 dB peak gain).
    fn new(hz: f32, q: f32, sr: f32) -> Self {
        let w = std::f32::consts::TAU * (hz / sr).min(0.45);
        let al = w.sin() / (2.0 * q);
        let a0 = 1.0 + al;
        Bp { b0: al / a0, b2: -al / a0, a1: -2.0 * w.cos() / a0, a2: (1.0 - al) / a0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

struct Bank {
    sr: f32,
    f: [Bp; N],
    acc: [f32; N],
    n: usize,
    peak: [f32; N],
    out: [f32; N],
}

fn bank() -> &'static Mutex<Option<Bank>> {
    static B: OnceLock<Mutex<Option<Bank>>> = OnceLock::new();
    B.get_or_init(|| Mutex::new(None))
}

/// Feed mono samples (any rate).
pub fn feed(mono: &[f32], sr: f32) {
    let mut g = bank().lock().unwrap();
    if g.as_ref().map(|b| b.sr != sr).unwrap_or(true) {
        // about a third of an octave wide per band, so neighbours overlap a little
        *g = Some(Bank { sr, f: std::array::from_fn(|i| Bp::new(centre(i), 2.2, sr)), acc: [0.0; N], n: 0, peak: [1e-6; N], out: [0.0; N] });
    }
    let b = g.as_mut().unwrap();
    let hop = (sr / 100.0) as usize; // 10 ms
    for &x in mono {
        for i in 0..N {
            let y = b.f[i].run(x);
            b.acc[i] += y * y;
        }
        b.n += 1;
        if b.n >= hop {
            for i in 0..N {
                let e = (b.acc[i] / b.n as f32).sqrt();
                b.acc[i] = 0.0;
                // auto-gain: the band's loudest recent level is full, 24 dB under it is nothing
                b.peak[i] = (b.peak[i] * 0.997).max(e).max(1e-6);
                let db = 20.0 * (e / b.peak[i] + 1e-9).log10();
                // and below about -70 dBFS the part is silent, however the auto-gain feels about it
                let gate = ((20.0 * (e + 1e-9).log10() + 70.0) / 10.0).clamp(0.0, 1.0);
                let target = ((db + 24.0) / 24.0).clamp(0.0, 1.0).powf(1.6) * gate;
                let k = if target > b.out[i] { 0.6 } else { 0.12 };
                b.out[i] += (target - b.out[i]) * k;
                LEVEL[i].store(b.out[i].to_bits(), Ordering::Relaxed);
            }
            b.n = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_light_hears_its_own_part() {
        let sr = 48000.0;
        // a 70 Hz bass, then a 6 kHz hat: the low lights wake for the first, the high for the second
        let tone = |hz: f32| -> Vec<f32> { (0..24000).map(|n| (std::f32::consts::TAU * hz * n as f32 / sr).sin() * 0.3).collect() };
        feed(&vec![0.0; 4800], sr);
        feed(&tone(70.0), sr);
        let l = levels();
        let low = (0..N).max_by(|&a, &b| l[a].total_cmp(&l[b])).unwrap();
        assert!(centre(low) < 140.0, "bass lit band {low} at {} Hz", centre(low));
        // the high bands have only ever heard silence and a bass leak: give them a hat
        feed(&tone(6000.0), sr);
        let l = levels();
        let hi = (0..N).max_by(|&a, &b| l[a].total_cmp(&l[b])).unwrap();
        assert!(centre(hi) > 3000.0, "hat lit band {hi} at {} Hz", centre(hi));
        assert!(l[0] < 0.5, "the sub should fall away when the bass stops");
        feed(&vec![1e-5; 24000], sr); // half a second: long enough for the release
        assert!(levels().iter().all(|&x| x < 0.05), "silence lights nothing");
    }
}
