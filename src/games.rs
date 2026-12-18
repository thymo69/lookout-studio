//! Per-game key maps. Games have no readable controls, and small vision models can't find their
//! buttons, but every game has hotkeys: "open the inventory" in Divinity is just `i`.
//! Maps are JSON files in `games/` (built in, plus any next to lookout.exe in a `games` folder).

use serde_json::Value;
use std::collections::HashMap;

const BUILT_IN: &[&str] = &[
    include_str!("../games/divinity-original-sin-ee.json"),
    include_str!("../daws/ableton-live.json"),
    include_str!("../daws/bitwig-studio.json"),
    include_str!("../daws/cubase.json"),
    include_str!("../daws/fl-studio.json"),
    include_str!("../daws/lmms.json"),
    include_str!("../daws/pro-tools.json"),
    include_str!("../daws/reaper.json"),
    include_str!("../daws/reason.json"),
    include_str!("../daws/studio-one.json"),
    include_str!("../video/capcut.json"),
    include_str!("../video/davinci-resolve.json"),
    include_str!("../video/kdenlive.json"),
    include_str!("../video/obs-studio.json"),
    include_str!("../video/premiere-pro.json"),
    include_str!("../video/shotcut.json"),
    include_str!("../video/vegas-pro.json"),
];

#[derive(Debug, Clone)]
pub struct Game {
    pub name: String,
    exe: Vec<String>,
    title: Vec<String>,
    pub keys: Vec<(String, String)>,
    aliases: HashMap<String, String>,
    #[allow(dead_code)] // documented in the map files; kept for future "open only if shut" logic
    toggles: Vec<String>,
    pub confirm: Vec<String>,
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.to_lowercase()).collect()).unwrap_or_default()
}

pub fn from_json(text: &str) -> Option<Game> {
    let v: Value = serde_json::from_str(text).ok()?;
    let keys = v["keys"].as_object()?.iter().filter_map(|(k, x)| Some((k.to_lowercase(), x.as_str()?.to_lowercase()))).collect();
    let aliases = v["aliases"].as_object().map(|o| o.iter().filter_map(|(k, x)| Some((k.to_lowercase(), x.as_str()?.to_lowercase()))).collect()).unwrap_or_default();
    Some(Game {
        name: v["name"].as_str()?.to_string(),
        exe: strs(&v["exe"]),
        title: strs(&v["title"]),
        keys,
        aliases,
        toggles: strs(&v["toggles"]),
        confirm: strs(&v["confirm"]),
    })
}

pub fn all() -> Vec<Game> {
    let mut out: Vec<Game> = BUILT_IN.iter().filter_map(|t| from_json(t)).collect();
    for sub in ["games", "daws", "video"] {
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(sub))) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                if let Some(g) = std::fs::read_to_string(e.path()).ok().and_then(|t| from_json(&t)) {
                    out.retain(|o| o.name != g.name);
                    out.push(g);
                }
            }
        }
    }
    }
    out
}

/// The game behind a window, by program name or title.
pub fn for_window(title: &str, exe: &str) -> Option<Game> {
    let t = title.to_lowercase();
    let e = exe.to_lowercase();
    let e = e.rsplit(['\\', '/']).next().unwrap_or("").to_string();
    // program name first (a browser tab titled "Ableton Live tips" is not Ableton), then title,
    // and never a browser
    let maps = all();
    if let Some(g) = maps.iter().find(|g| !e.is_empty() && g.exe.contains(&e)) {
        return Some(g.clone());
    }
    const BROWSERS: &[&str] = &["chrome.exe", "msedge.exe", "firefox.exe", "librewolf.exe", "brave.exe", "opera.exe", "vivaldi.exe"];
    if BROWSERS.contains(&e.as_str()) {
        return None;
    }
    maps.into_iter().find(|g| g.title.iter().any(|x| t.contains(x.as_str())))
}

impl Game {
    /// Game actions that need a yes when the model presses their key (end turn, quickload).
    pub fn confirm_key(&self, key: &str) -> Option<String> {
        let k = key.to_lowercase();
        self.keys.iter().find(|(a, kk)| *kk == k && self.confirm.contains(a)).map(|(a, _)| a.clone())
    }

    /// One line for the model: "inventory=i, map=m, ...".

    pub fn hint(&self) -> String {
        let list = self.keys.iter().map(|(a, k)| format!("{a}={k}")).collect::<Vec<_>>().join(", ");
        format!("This window is the game {}. Its keys: {list}. Use `press` with these keys; game buttons are hard to see.", self.name)
    }

    fn action(&self, words: &str) -> Option<String> {
        let w = words.trim();
        if self.keys.iter().any(|(a, _)| a == w) {
            return Some(w.to_string());
        }
        self.aliases.get(w).cloned()
    }

    /// A plain one-action request ("open the inventory", "close the map", "toggle sneak") → its action.
    /// Anything longer or unknown → None, and the model handles it.
    pub fn parse(&self, request: &str) -> Option<(String, String)> {
        let mut r = request.to_lowercase();
        r.retain(|c| c.is_alphanumeric() || c == ' ');
        let mut words: Vec<&str> = r.split_whitespace().collect();
        if words.iter().any(|w| matches!(*w, "and" | "then")) {
            return None;
        }
        // the whole request may already be an action ("go to start", "start recording")
        let whole = words.join(" ");
        if let Some(a) = self.action(&whole) {
            return Some((a.clone(), self.keys.iter().find(|(x, _)| *x == a)?.1.clone()));
        }
        const LEAD: &[&str] = &["please", "can", "you", "open", "show", "toggle", "close", "hide", "bring", "up", "go", "to", "enter", "exit", "leave", "switch", "turn", "on", "off", "press", "check", "view", "look", "at", "do", "a", "an", "start", "use", "add", "create", "make", "insert", "set"];
        const FILL: &[&str] = &["the", "my", "our", "game", "games", "window", "screen", "panel", "menu", "for", "me", "please", "now"];
        let closing = words.iter().any(|w| matches!(*w, "close" | "hide" | "exit" | "leave"));
        while words.first().is_some_and(|w| LEAD.contains(w)) {
            words.remove(0);
        }
        // "turn the metronome off": the on/off at the end names the state, not the action
        while words.len() > 1 && words.last().is_some_and(|w| matches!(*w, "on" | "off" | "please" | "now")) {
            words.pop();
        }
        // try the phrase as is ("game menu", "world map"), then without filler words
        let phrase = words.join(" ");
        let lean = words.iter().filter(|w| !FILL.contains(w)).cloned().collect::<Vec<_>>().join(" ");
        let action = self.action(&phrase).or_else(|| self.action(&lean)).or_else(|| self.action(&phrase.trim_start_matches("the ").to_string()))?;
        // closing: Esc closes any open panel, while the toggle key would *open* it if it was shut
        // (only where the map itself uses Esc, i.e. games; in a DAW "close the mixer" is its toggle)
        let key = if closing && self.keys.iter().any(|(_, k)| k == "escape") {
            "escape".to_string()
        } else {
            self.keys.iter().find(|(a, _)| *a == action)?.1.clone()
        };
        Some((action, key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dos() -> Game {
        for_window("DOS EE (2560x1600) - (DX11) - (x64) - (7 WT)", "C:\\Games\\EoCApp.exe").unwrap()
    }
    #[test]
    fn trailing_on_off_is_dropped() {
        let live = for_window("Untitled - Ableton Live 12 Lite", "C:\\x\\Ableton Live 12 Lite.exe").unwrap();
        assert_eq!(live.parse("turn the metronome off").map(|a| a.0), Some("metronome".into()));
    }
    #[test]
    fn finds_the_game() {
        assert!(for_window("Calculator", "CalculatorApp.exe").is_none());
        assert_eq!(dos().name, "Divinity: Original Sin Enhanced Edition");
    }
    #[test]
    fn plain_requests_become_keys() {
        let g = dos();
        assert_eq!(g.parse("open the inventory"), Some(("inventory".into(), "i".into())));
        assert_eq!(g.parse("open the world map"), Some(("map".into(), "m".into())));
        assert_eq!(g.parse("open the quest journal"), Some(("journal".into(), "l".into())));
        assert_eq!(g.parse("close the map"), Some(("map".into(), "escape".into())));
        assert_eq!(g.parse("show my skillbook"), Some(("skills".into(), "k".into())));
        assert_eq!(g.parse("close all windows"), Some(("close windows".into(), "escape".into())));
        assert_eq!(g.parse("Quick save please"), Some(("quicksave".into(), "f5".into())));
        assert_eq!(g.parse("walk the party over to the wooden fence"), None);
        assert_eq!(g.parse("open the inventory and the map"), None);
    }
    #[test]
    fn every_map_loads_and_daws_parse() {
        let n = BUILT_IN.len();
        assert_eq!(all().len(), n, "a built-in map failed to parse");
        for g in all() {
            for (a, k) in &g.keys {
                assert!(crate::act::parse_keys(k).is_some(), "{}: {a} = {k} can't be sent", g.name);
            }
        }
        let live = for_window("Untitled - Ableton Live 12 Lite", "C:\\ProgramData\\Ableton\\Live 12 Lite\\Program\\Ableton Live 12 Lite.exe").unwrap();
        assert_eq!(live.parse("new midi track"), Some(("new midi track".into(), "ctrl+shift+t".into())));
        assert_eq!(live.parse("add a midi track"), Some(("new midi track".into(), "ctrl+shift+t".into())));
        assert_eq!(live.parse("turn on the metronome").map(|x| x.0), Some("metronome".into()));
        assert!(for_window("Ableton Live tips - Google Chrome", "chrome.exe").is_none());
    }
}
