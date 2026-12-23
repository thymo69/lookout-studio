//! A pocket sky chart: where the Sun, Moon, planets and the galactic centre stand, from the clock
//! alone (no location), with math cheap enough to run every frame and simple enough that a small
//! model can follow it by hand.
//!
//! Planets: mean Keplerian elements at J2000 plus linear rates per Julian century, from Standish,
//! "Keplerian Elements for Approximate Positions of the Major Planets" (JPL Solar System
//! Dynamics, Table 1, valid 1800-2050; public domain, US government work). Kepler's equation is
//! solved with a few Newton steps. Accuracy: well under 1Â° for the planets in that range.
//! Moon: the low-precision series of the Astronomical Almanac (section D, about 0.3Â°).
//! Galactic centre (Sgr A*): RA 17h45.6m, ecliptic longitude 266.84Â°, latitude -5.54Â°.

use std::f64::consts::TAU;

/// Days since J2000.0 (2000-01-01 12:00 TT, taken as UTC: the minute's difference doesn't show).
pub fn days_j2000(now: std::time::SystemTime) -> f64 {
    let secs = match now.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(e) => -e.duration().as_secs_f64(),
    };
    (secs - 946_728_000.0) / 86_400.0
}

pub const GC_LON: f64 = 266.84;
const GC_RA_H: f64 = 17.761;

/// a (AU), e, I (Â°), L (Â°), Ï– long. of perihelion (Â°), Î© long. of node (Â°); then each per century.
struct Elements {
    name: &'static str,
    el: [f64; 6],
    rate: [f64; 6],
}

#[rustfmt::skip]
const PLANETS: [Elements; 9] = [
    Elements { name: "mercury", el: [0.38709927, 0.20563593, 7.00497902, 252.25032350, 77.45779628, 48.33076593], rate: [0.00000037, 0.00001906, -0.00594749, 149472.67411175, 0.16047689, -0.12534081] },
    Elements { name: "venus",   el: [0.72333566, 0.00677672, 3.39467605, 181.97909950, 131.60246718, 76.67984255], rate: [0.00000390, -0.00004107, -0.00078890, 58517.81538729, 0.00268329, -0.27769418] },
    Elements { name: "earth",   el: [1.00000261, 0.01671123, -0.00001531, 100.46457166, 102.93768193, 0.0], rate: [0.00000562, -0.00004392, -0.01294668, 35999.37244981, 0.32327364, 0.0] },
    Elements { name: "mars",    el: [1.52371034, 0.09339410, 1.84969142, -4.55343205, -23.94362959, 49.55953891], rate: [0.00001847, 0.00007882, -0.00813131, 19140.30268499, 0.44441088, -0.29257343] },
    Elements { name: "jupiter", el: [5.20288700, 0.04838624, 1.30439695, 34.39644051, 14.72847983, 100.47390909], rate: [-0.00011607, -0.00013253, -0.00183714, 3034.74612775, 0.21252668, 0.20469106] },
    Elements { name: "saturn",  el: [9.53667594, 0.05386179, 2.48599187, 49.95424423, 92.59887831, 113.66242448], rate: [-0.00125060, -0.00050991, 0.00193609, 1222.49362201, -0.41897216, -0.28867794] },
    Elements { name: "uranus",  el: [19.18916464, 0.04725744, 0.77263783, 313.23810451, 170.95427630, 74.01692503], rate: [-0.00196176, -0.00004397, -0.00242939, 428.48202785, 0.40805281, 0.04240589] },
    Elements { name: "neptune", el: [30.06992276, 0.00859048, 1.77004347, -55.12002969, 44.96476227, 131.78422574], rate: [0.00026291, 0.00005105, 0.00035372, 218.45945325, -0.32241464, -0.00508664] },
    Elements { name: "pluto",   el: [39.48211675, 0.24882730, 17.14001206, 238.92903833, 224.06891629, 110.30393684], rate: [-0.00031596, 0.00005170, 0.00004818, 145.20780515, -0.04062942, -0.01183482] },
];

/// Heliocentric ecliptic x, y, z (AU) of a planet `d` days after J2000.
fn helio(p: &Elements, d: f64) -> [f64; 3] {
    let t = d / 36525.0;
    let [a, e, i, l, w, n]: [f64; 6] = std::array::from_fn(|k| p.el[k] + p.rate[k] * t);
    let om = (w - n).to_radians(); // argument of perihelion
    let m = ((l - w).to_radians()).rem_euclid(TAU); // mean anomaly
    let (i, n) = (i.to_radians(), n.to_radians());
    let mut ea = m + e * m.sin();
    for _ in 0..5 {
        ea -= (ea - e * ea.sin() - m) / (1.0 - e * ea.cos());
    }
    let (xp, yp) = (a * (ea.cos() - e), a * (1.0 - e * e).sqrt() * ea.sin());
    let (co, so, cn, sn, ci, si) = (om.cos(), om.sin(), n.cos(), n.sin(), i.cos(), i.sin());
    [
        (co * cn - so * sn * ci) * xp + (-so * cn - co * sn * ci) * yp,
        (co * sn + so * cn * ci) * xp + (-so * sn + co * cn * ci) * yp,
        (so * si) * xp + (co * si) * yp,
    ]
}

fn lon_lat(v: [f64; 3]) -> (f64, f64) {
    let lon = v[1].atan2(v[0]).to_degrees().rem_euclid(360.0);
    let lat = v[2].atan2((v[0] * v[0] + v[1] * v[1]).sqrt()).to_degrees();
    (lon, lat)
}

#[derive(Debug, Clone)]
pub struct Body {
    pub name: &'static str,
    /// geocentric ecliptic longitude and latitude, degrees
    pub lon: f64,
    pub lat: f64,
    /// heliocentric longitude (None for the Sun and Moon)
    pub helio_lon: Option<f64>,
    /// distance from Earth, AU (the Moon in AU too)
    pub dist: f64,
}

pub struct Sky {
    pub d: f64,
    /// Sun first, then Moon, then the planets out to Pluto
    pub bodies: Vec<Body>,
    /// fraction of the Moon's disc lit, 0..1, and whether it's waxing
    pub moon_lit: f64,
    pub moon_waxing: bool,
    /// galactic centre's hour angle at Greenwich, radians (0 = due south)
    pub gc_hour_angle: f64,
}

/// The Moon's geocentric longitude and latitude (degrees) and distance (AU).
fn moon(d: f64) -> (f64, f64, f64) {
    let t = d / 36525.0;
    let s = |a: f64, b: f64| (a + b * t).to_radians().sin();
    let c = |a: f64, b: f64| (a + b * t).to_radians().cos();
    let lon = 218.32 + 481267.881 * t + 6.29 * s(134.9, 477198.85) - 1.27 * s(259.2, -413335.38) + 0.66 * s(235.7, 890534.23) + 0.21 * s(269.9, 954397.70)
        - 0.19 * s(357.5, 35999.05)
        - 0.11 * s(186.6, 966404.05);
    let lat = 5.13 * s(93.3, 483202.03) + 0.28 * s(228.2, 960400.87) - 0.28 * s(318.3, 6003.18) - 0.17 * s(217.6, -407332.20);
    let par = 0.9508 + 0.0518 * c(134.9, 477198.85) + 0.0095 * c(259.2, -413335.38) + 0.0078 * c(235.7, 890534.23) + 0.0028 * c(269.9, 954397.70);
    let earth_radii = 1.0 / par.to_radians().sin();
    (lon.rem_euclid(360.0), lat, earth_radii * 6378.14 / 149_597_870.7)
}

/// General precession in longitude since J2000 (degrees): the JPL elements and the galactic
/// centre are fixed to the J2000 equinox; adding this measures from the equinox of the date, like
/// the Moon series and the seasons (about 0.38Â° by 2027).
pub fn precession(d: f64) -> f64 {
    1.396_971 * d / 36525.0
}

/// The galactic centre's ecliptic longitude of date.
pub fn gc_lon(d: f64) -> f64 {
    GC_LON + precession(d)
}

pub fn at(d: f64) -> Sky {
    let pr = precession(d);
    let earth = helio(&PLANETS[2], d);
    let (sl, sb) = lon_lat([-earth[0], -earth[1], -earth[2]]);
    let sl = (sl + pr).rem_euclid(360.0);
    let mut bodies = vec![Body { name: "sun", lon: sl, lat: sb, helio_lon: None, dist: (earth[0].powi(2) + earth[1].powi(2) + earth[2].powi(2)).sqrt() }];
    let (ml, mb, md) = moon(d);
    bodies.push(Body { name: "moon", lon: ml, lat: mb, helio_lon: None, dist: md });
    for p in PLANETS.iter().filter(|p| p.name != "earth") {
        let h = helio(p, d);
        let g = [h[0] - earth[0], h[1] - earth[1], h[2] - earth[2]];
        let (lon, lat) = lon_lat(g);
        let lon = (lon + pr).rem_euclid(360.0);
        bodies.push(Body { name: p.name, lon, lat, helio_lon: Some((lon_lat(h).0 + pr).rem_euclid(360.0)), dist: (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt() });
    }
    let elong = (ml - sl).rem_euclid(360.0);
    let gmst_h = (18.697_374_558 + 24.065_709_824_419_08 * d).rem_euclid(24.0);
    Sky {
        d,
        bodies,
        moon_lit: (1.0 - elong.to_radians().cos()) / 2.0,
        moon_waxing: elong < 180.0,
        gc_hour_angle: ((gmst_h - GC_RA_H) / 24.0 * TAU).rem_euclid(TAU),
    }
}

pub fn now() -> Sky {
    at(days_j2000(std::time::SystemTime::now()))
}

/// Signed difference a - b in degrees, -180..180.
pub fn sep(a: f64, b: f64) -> f64 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

const SIGNS: [&str; 12] = ["aries", "taurus", "gemini", "cancer", "leo", "virgo", "libra", "scorpio", "sagittarius", "capricorn", "aquarius", "pisces"];

/// The tropical sign (30Â° sector of ecliptic longitude) and degrees into it.
pub fn sign(lon: f64) -> (&'static str, f64) {
    let l = lon.rem_euclid(360.0);
    (SIGNS[(l / 30.0) as usize % 12], l % 30.0)
}

impl Sky {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn body(&self, name: &str) -> Option<&Body> {
        self.bodies.iter().find(|b| b.name == name)
    }

    /// Pairs closer than `deg` on the sky (by longitude), closest first.
    pub fn conjunctions(&self, deg: f64) -> Vec<(&'static str, &'static str, f64)> {
        let mut out = Vec::new();
        for (i, a) in self.bodies.iter().enumerate() {
            for b in &self.bodies[i + 1..] {
                let s = sep(a.lon, b.lon).abs();
                if s < deg {
                    out.push((a.name, b.name, s));
                }
            }
        }
        out.sort_by(|a, b| a.2.total_cmp(&b.2));
        out
    }

    /// A short text table a small model can read: one line per body.
    pub fn chart(&self) -> String {
        let sun = self.bodies[0].lon;
        let mut s = format!("sky at J2000{:+.3} days (geocentric ecliptic, degrees)\nbody      lon    sign             lat   from sun  from galactic centre  dist AU  helio lon\n", self.d);
        for b in &self.bodies {
            let (sg, into) = sign(b.lon);
            s += &format!(
                "{:<8} {:6.1}  {:>2.0}Â° {:<12} {:+5.1}   {:+7.1}   {:+7.1}               {:7.3}  {}\n",
                b.name,
                b.lon,
                into,
                sg,
                b.lat,
                sep(b.lon, sun),
                sep(b.lon, gc_lon(self.d)),
                b.dist,
                b.helio_lon.map(|h| format!("{h:6.1}")).unwrap_or_else(|| "-".into())
            );
        }
        s += &format!(
            "moon {:.0}% lit, {}; galactic centre at {:.2}Â° ({}), hour angle at Greenwich {:.1} h",
            self.moon_lit * 100.0,
            if self.moon_waxing { "waxing" } else { "waning" },
            gc_lon(self.d),
            sign(gc_lon(self.d)).0,
            self.gc_hour_angle / TAU * 24.0
        );
        let cj = self.conjunctions(8.0);
        if !cj.is_empty() {
            s += &format!("\nclose together: {}", cj.iter().map(|(a, b, d)| format!("{a}â€“{b} {d:.1}Â°")).collect::<Vec<_>>().join(", "));
        }
        s
    }
}

/// The major aspects: (name, angle, widest orb in degrees).
pub const ASPECTS: [(&str, f64, f64); 5] = [("conjunct", 0.0, 8.0), ("sextile", 60.0, 5.0), ("square", 90.0, 7.0), ("trine", 120.0, 7.0), ("opposite", 180.0, 8.0)];

/// Two bodies in aspect: which, how far from exact (orb, degrees), and how strong (1 = exact,
/// 0 = at the edge of the orb).
#[derive(Debug, Clone)]
pub struct Aspect {
    pub a: &'static str,
    pub b: &'static str,
    pub kind: &'static str,
    pub orb: f64,
    pub strength: f64,
}

/// One entity's label on the chronograph: its name line (with sign, degree and retrograde), what
/// its position does, and how strongly (in %, degrees or hours).
#[derive(Debug, Clone)]
pub struct Reading {
    /// "sun", "moon", the planets, or "gc" (the galactic centre)
    pub name: &'static str,
    pub title: String,
    pub effect: String,
    pub degree: String,
    /// 0..1, for the gauge
    pub strength: f32,
}

/// Three letters for a sign: "SAG".
pub fn sign_short(lon: f64) -> String {
    sign(lon).0[..3].to_uppercase()
}

impl Sky {
    /// Every pair in a major aspect, strongest first.
    pub fn aspects(&self) -> Vec<Aspect> {
        let mut out = Vec::new();
        for (i, a) in self.bodies.iter().enumerate() {
            for b in &self.bodies[i + 1..] {
                let s = sep(a.lon, b.lon).abs();
                for (kind, angle, max) in ASPECTS {
                    let orb = (s - angle).abs();
                    if orb <= max {
                        out.push(Aspect { a: a.name, b: b.name, kind, orb, strength: 1.0 - orb / max });
                    }
                }
            }
        }
        out.sort_by(|x, y| y.strength.total_cmp(&x.strength));
        out
    }

    /// The chronograph's labels: the galactic centre, then every body. `before` is the sky a day
    /// earlier, to tell which planets are retrograde (moving backwards along the ecliptic).
    pub fn readings(&self, before: &Sky) -> Vec<Reading> {
        let aspects = self.aspects();
        let gc = gc_lon(self.d);
        let sun = self.bodies[0].lon;
        let mut out = Vec::new();
        // the galactic centre: where it stands in its daily turn (at Greenwich), and the Sun near it
        let ha = (self.gc_hour_angle / TAU * 24.0 + 12.0).rem_euclid(24.0) - 12.0; // -12..12 h, 0 = due south
        let effect = if ha.abs() < 1.0 {
            "culminating (due south)"
        } else if ha.abs() > 11.0 {
            "at its lowest"
        } else if ha > 0.0 {
            "westering, setting"
        } else {
            "climbing, rising"
        };
        let gc_sun = sep(sun, gc).abs();
        out.push(Reading {
            name: "gc",
            title: format!("GALACTIC CENTRE  {} {:.0}°", sign_short(gc), gc % 30.0),
            effect: effect.to_uppercase(),
            degree: format!("HOUR ANGLE {:+.1} h · SUN {:.1}°", ha, gc_sun),
            strength: (1.0 - ha.abs() / 12.0) as f32,
        });
        for (b, was) in self.bodies.iter().zip(&before.bodies) {
            let retro = !matches!(b.name, "sun" | "moon") && sep(b.lon, was.lon) < 0.0;
            let title = format!("{}  {} {:.0}°{}", b.name.to_uppercase(), sign_short(b.lon), b.lon % 30.0, if retro { "  RX" } else { "" });
            let best = aspects.iter().find(|x| x.a == b.name || x.b == b.name);
            let other = |x: &Aspect| if x.a == b.name { x.b } else { x.a };
            let (effect, degree, strength) = match b.name {
                // the Moon's phase is what the composer leans on: full = busier, new = darker
                "moon" => {
                    let elong = sep(b.lon, sun).rem_euclid(360.0);
                    let phase = match elong {
                        e if e < 22.5 || e >= 337.5 => "new",
                        e if e < 67.5 => "waxing crescent",
                        e if e < 112.5 => "first quarter",
                        e if e < 157.5 => "waxing gibbous",
                        e if e < 202.5 => "full",
                        e if e < 247.5 => "waning gibbous",
                        e if e < 292.5 => "last quarter",
                        _ => "waning crescent",
                    };
                    let lean = if self.moon_lit > 0.85 {
                        " · music busier"
                    } else if self.moon_lit < 0.15 {
                        " · music darker"
                    } else {
                        ""
                    };
                    let asp = best.map(|x| format!(" · {} {:.0}%", x.kind, x.strength * 100.0)).unwrap_or_default();
                    (format!("{phase}{lean}").to_uppercase(), format!("{:.0}% LIT{}", self.moon_lit * 100.0, asp.to_uppercase()), self.moon_lit as f32)
                }
                // the Sun: on the galactic centre (each December), else its strongest aspect
                "sun" if gc_sun < 15.0 => ("ON THE GALACTIC CENTRE".into(), format!("{:.0}% · {:.1}° OFF", (1.0 - gc_sun / 15.0) * 100.0, gc_sun), (1.0 - gc_sun / 15.0) as f32),
                _ => match best {
                    Some(x) => (format!("{} {}", x.kind, other(x)).to_uppercase(), format!("{:.0}% · ORB {:.1}°", x.strength * 100.0, x.orb), x.strength as f32),
                    None => ("NO MAJOR ASPECT".into(), format!("{:+.0}° FROM SUN", sep(b.lon, sun)), 0.0),
                },
            };
            out.push(Reading { name: b.name, title, effect, degree, strength });
        }
        out
    }
}

/// The sky the chronograph shows: now, or while the opus plays, the night it has reached.
pub fn shown() -> Sky {
    at(crate::skyplay::shown_day())
}

/// The chronograph's labels for what it shows, worked out at most once a second (the overlay asks every frame).
pub fn readings_now() -> (Vec<Reading>, Vec<Aspect>) {
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(std::time::Instant, Vec<Reading>, Vec<Aspect>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap();
    if let Some((at, r, a)) = c.as_ref() {
        if at.elapsed().as_secs_f32() < 1.0 {
            return (r.clone(), a.clone());
        }
    }
    let sky = shown();
    let d = sky.d;
    let r = sky.readings(&at(d - 1.0));
    let a = sky.aspects();
    *c = Some((std::time::Instant::now(), r.clone(), a.clone()));
    (r, a)
}

/// "YYYY-MM-DD" or "YYYY-MM-DD HH:MM" (UTC) as days since J2000.
pub fn parse_date(s: &str) -> Option<f64> {
    let s = s.trim();
    let (date, time) = s.split_once([' ', 'T']).unwrap_or((s, "00:00"));
    let mut p = date.splitn(3, '-').map(|x| x.parse::<i64>());
    let (y, m, d) = (p.next()?.ok()?, p.next()?.ok()?, p.next()?.ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let (hh, mm) = time.split_once(':').and_then(|(h, m)| Some((h.parse::<f64>().ok()?, m.trim_end_matches('Z').parse::<f64>().ok()?)))?;
    // days from 1970-01-01 (Howard Hinnant's civil-from-days, inverted)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let unix_days = era * 146_097 + doe - 719_468;
    Some(unix_days as f64 + (hh * 60.0 + mm) / 1440.0 - 10_957.5)
}

/// How to step it by hand (for the tool description, so a small model can check a number).
pub const METHOD: &str = "d = days since 2000-01-01 12:00 UTC, T = d/36525. Planet: each element = J2000 value + rate*T \
(JPL Standish Table 1); M = L - perihelion; solve E - e sinE = M (E0 = M + e sinM, 3-5 Newton steps); \
x' = a(cosE - e), y' = a sqrt(1-e^2) sinE; rotate by argument of perihelion, inclination, node into ecliptic x,y,z; \
geocentric = planet - earth; lon = atan2(y, x). Sun lon = earth lon + 180. Moon lon = 218.32 + 481267.881T \
+ 6.29 sin(134.9+477198.85T) - 1.27 sin(259.2-413335.38T) + 0.66 sin(235.7+890534.23T) + 0.21 sin(269.9+954397.70T) \
- 0.19 sin(357.5+35999.05T) - 0.11 sin(186.6+966404.05T). Moon lit = (1 - cos(moon - sun))/2. \
Add precession 1.397*T degrees to planet, Sun and galactic-centre longitudes (equinox of date). \
Galactic centre lon 266.84 (J2000). Signs: 30-degree sectors from aries at 0.";

#[cfg(test)]
mod tests {
    use super::*;

    fn jd(j: f64) -> f64 {
        j - 2_451_545.0
    }

    #[test]
    fn the_sun_meets_the_galactic_centre_at_the_december_solstice() {
        let at = |unix: u64| { let s = at(days_j2000(std::time::UNIX_EPOCH + std::time::Duration::from_secs(unix))); (s.gc_hour_angle as f32, sep(s.bodies[0].lon, gc_lon(s.d)).to_radians() as f32) };
        // 2026-12-18 12:00 UTC: within a few degrees (closest of the year); 2026-06-21: opposite
        assert!(at(1_797_595_200).1.to_degrees().abs() < 3.0, "{}", at(1_797_595_200).1.to_degrees());
        assert!(at(1_782_043_200).1.to_degrees().abs() > 170.0);
        // the hour angle turns once a sidereal day (23 h 56 m 4 s)
        let (a, _) = at(1_798_200_000);
        let (b, _) = at(1_798_200_000 + 86_164);
        let d = (a - b).abs();
        assert!(d < 0.01 || (std::f32::consts::TAU - d) < 0.01, "{a} {b}");
    }

    #[test]
    fn the_sun_sits_where_the_seasons_say() {
        // December solstice 2026-12-21 20:50 UTC (USNO): the Sun at 270Â°
        let s = at(jd(2_461_396.368));
        assert!(sep(s.body("sun").unwrap().lon, 270.0).abs() < 0.1, "{}", s.body("sun").unwrap().lon);
    }

    #[test]
    fn known_conjunctions_and_oppositions() {
        let lon = |j: f64, n: &str| at(jd(j)).body(n).unwrap().lon;
        // great conjunction 2020-12-21 18:00 UTC: Jupiter and Saturn 0.1Â° apart at ~0.3Â° Aquarius (300.3Â°)
        let (ju, sa) = (lon(2_459_205.25, "jupiter"), lon(2_459_205.25, "saturn"));
        assert!(sep(ju, sa).abs() < 0.5 && sep(ju, 300.3).abs() < 1.0, "{ju} {sa}");
        // transit of Mercury 2019-11-11 15:20 UTC and of Venus 2012-06-06 01:30 UTC: in line with the Sun
        assert!(sep(lon(2_458_799.139, "mercury"), lon(2_458_799.139, "sun")).abs() < 0.5);
        assert!(sep(lon(2_456_084.5625, "venus"), lon(2_456_084.5625, "sun")).abs() < 0.5);
        // oppositions: Mars 2020-10-13 23:00 UTC, Saturn 2023-08-27 08:00 UTC, Neptune 2023-09-19 12:00 UTC
        for (j, n) in [(2_459_136.458, "mars"), (2_460_183.833, "saturn"), (2_460_207.0, "neptune")] {
            let s = sep(lon(j, n), lon(j, "sun")).abs();
            assert!(s > 178.0, "{n} {s}");
        }
    }

    #[test]
    fn the_moon_keeps_its_phases() {
        // total solar eclipse 2024-04-08 18:21 UTC: new moon, on the ecliptic
        let s = at(jd(2_460_409.265));
        assert!(s.moon_lit < 0.01 && s.body("moon").unwrap().lat.abs() < 1.0, "{}", s.moon_lit);
        assert!(sep(s.body("moon").unwrap().lon, s.body("sun").unwrap().lon).abs() < 1.0);
        // total lunar eclipse 2025-03-14 06:55 UTC: full
        let s = at(jd(2_460_748.788));
        assert!(s.moon_lit > 0.99, "{}", s.moon_lit);
    }

    #[test]
    fn dates_read_as_days() {
        assert_eq!(parse_date("2000-01-01 12:00"), Some(0.0));
        assert!((parse_date("2020-12-21 18:00").unwrap() - 7660.25).abs() < 1e-9);
        assert_eq!(parse_date("2020-13-01"), None);
        assert_eq!(parse_date("soon"), None);
    }

    #[test]
    fn the_chart_reads_in_a_glance() {
        let s = at(jd(2_459_205.25));
        let c = s.chart();
        for n in ["sun", "moon", "mercury", "venus", "mars", "jupiter", "saturn", "uranus", "neptune", "pluto"] {
            assert!(c.lines().any(|l| l.starts_with(n)), "{n} missing:\n{c}");
        }
        assert!(c.contains("jupiterâ€“saturn"), "{c}");
        assert_eq!(sign(300.3), ("aquarius", 300.3 % 30.0));
    }

    #[test]
    fn readings_label_every_entity() {
        // 2026-12-19 00:00 UTC: the Sun sits on the galactic centre in December
        let d = parse_date("2026-12-19").unwrap();
        let sky = at(d);
        let r = sky.readings(&at(d - 1.0));
        assert_eq!(r.len(), 1 + sky.bodies.len());
        assert_eq!(r[0].name, "gc");
        let sun = r.iter().find(|x| x.name == "sun").unwrap();
        assert_eq!(sun.effect, "ON THE GALACTIC CENTRE", "{sun:?}");
        assert!(sun.strength > 0.8);
        for x in &r {
            assert!(!x.title.is_empty() && !x.effect.is_empty() && !x.degree.is_empty(), "{x:?}");
            assert!((0.0..=1.0).contains(&x.strength), "{x:?}");
        }
        // aspects: within their orbs, strongest first
        let a = sky.aspects();
        assert!(a.windows(2).all(|w| w[0].strength >= w[1].strength));
        assert!(a.iter().all(|x| ASPECTS.iter().any(|(k, _, max)| *k == x.kind && x.orb <= *max)));
    }

    #[test]
    fn retrograde_shows_when_a_planet_moves_backwards() {
        // Mercury was retrograde through 2024-04-10 (stationed 04-01, direct 04-25)
        let d = parse_date("2024-04-10").unwrap();
        let r = at(d).readings(&at(d - 1.0));
        let m = r.iter().find(|x| x.name == "mercury").unwrap();
        assert!(m.title.ends_with("RX"), "{m:?}");
        let sun = r.iter().find(|x| x.name == "sun").unwrap();
        assert!(!sun.title.contains("RX"));
    }
}
