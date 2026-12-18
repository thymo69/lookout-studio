//! Instant commands: plain requests that need no model, matched before any model call.
//! Idea from Freefall's instant grammar (github.com/walidboulanouar/freefall, MIT); this is a
//! fresh, smaller Rust version. Anything that only looks like one of these ("open settings and
//! turn on dark mode", "type a reply to Anna") returns None and goes to the model as usual.
//! Matches run through the same executor and safety checks as model commands.

use crate::act::Cmd;

fn clean(s: &str) -> String {
    let s = s.trim().trim_end_matches(['.', '!', '?']).trim().to_lowercase();
    let s = s.strip_prefix("please ").unwrap_or(&s).to_string();
    let s = s.strip_suffix(" please").unwrap_or(&s).to_string();
    s.trim().to_string()
}

pub fn parse(request: &str) -> Option<Vec<Cmd>> {
    let raw = request.trim();
    let s = clean(raw);
    if s.is_empty() || s.contains(" and ") || s.contains(" then ") || s.contains(',') {
        return None;
    }
    let press = |k: &str| Some(vec![Cmd::Press(k.into())]);
    match s.as_str() {
        "new tab" | "open a new tab" | "open new tab" => return press("ctrl+t"),
        "close tab" | "close this tab" => return press("ctrl+w"),
        "next tab" => return press("ctrl+tab"),
        "previous tab" | "last tab" | "prev tab" => return press("ctrl+shift+tab"),
        "reopen tab" | "reopen closed tab" | "undo close tab" => return press("ctrl+shift+t"),
        "go back" | "back" => return press("alt+left"),
        "go forward" | "forward" => return press("alt+right"),
        "reload" | "refresh" | "reload page" | "refresh page" | "reload the page" | "refresh the page" => return press("f5"),
        "undo" => return press("ctrl+z"),
        "redo" => return press("ctrl+y"),
        "copy" | "copy that" => return press("ctrl+c"),
        "paste" | "paste it" => return press("ctrl+v"),
        "select all" => return press("ctrl+a"),
        "save" | "save it" | "save this" | "save the file" | "save file" => return press("ctrl+s"),
        "find" | "find on page" | "search this page" => return press("ctrl+f"),
        "zoom in" => return press("ctrl+="),
        "zoom out" => return press("ctrl+-"),
        "reset zoom" => return press("ctrl+0"),
        "page down" => return press("pagedown"),
        "page up" => return press("pageup"),
        "go to top" | "top" | "scroll to top" | "scroll to the top" => return press("ctrl+home"),
        "go to bottom" | "bottom" | "scroll to bottom" | "scroll to the bottom" => return press("ctrl+end"),
        "show desktop" | "show the desktop" => return press("win+d"),
        "switch window" | "switch windows" => return press("alt+tab"),
        "minimize" | "minimize this" | "minimize window" => return press("win+down"),
        "maximize" | "maximize this" | "maximize window" => return press("win+up"),
        _ => {}
    }
    // scroll up|down [N] [times]
    if let Some(rest) = s.strip_prefix("scroll ") {
        let mut w = rest.split_whitespace();
        let up = match w.next()? {
            "up" => true,
            "down" => false,
            _ => return None,
        };
        let n = match w.next() {
            None => 1,
            Some(x) => match x.parse::<usize>().ok().or_else(|| words(x)) {
                Some(n) => n.clamp(1, 20),
                None if matches!(x, "a" | "more" | "some") => 1,
                None => return None,
            },
        };
        if w.any(|x| !matches!(x, "times" | "time" | "bit" | "little" | "more" | "lot")) {
            return None;
        }
        return Some((0..n).map(|_| Cmd::Scroll { up }).collect());
    }
    // press <chord>
    if let Some(k) = s.strip_prefix("press ") {
        if !k.is_empty() && k.len() <= 30 && !k.contains(' ') {
            return press(k);
        }
    }
    // type "<text>" / type <text>  (keep the user's own case)
    if s.starts_with("type ") {
        let text = raw[5..].trim();
        let text = text.trim_matches(|c| c == '"' || c == '\'' || c == '“' || c == '”');
        if !text.is_empty() && text.len() <= 500 {
            return Some(vec![Cmd::Type(text.to_string())]);
        }
    }
    // open|launch|start <one app, site or folder>
    for verb in ["open ", "launch ", "start "] {
        if let Some(target) = s.strip_prefix(verb) {
            let target = target.trim_start_matches("the ").trim_start_matches("up ").trim();
            // only a bare app or site name: "the Windows Update page" or "my Downloads folder" need the model
            const PLACES: [&str; 12] = ["page", "folder", "file", "tab", "window", "settings", "menu", "mode", "my", "this", "that", "app"];
            if target.is_empty()
                || target.split_whitespace().count() > 2
                || target.split_whitespace().any(|w| PLACES.contains(&w))
                || target.contains(" to ")
                || target.contains(" in ")
            {
                return None;
            }
            let orig = raw[raw.len() - target.len()..].trim();
            return Some(vec![Cmd::Open(if orig.eq_ignore_ascii_case(target) { orig.to_string() } else { target.to_string() })]);
        }
    }
    None
}

fn words(x: &str) -> Option<usize> {
    Some(match x {
        "once" | "one" => 1,
        "twice" | "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar() {
        assert_eq!(parse("New tab"), Some(vec![Cmd::Press("ctrl+t".into())]));
        assert_eq!(parse("please scroll down 3 times"), Some(vec![Cmd::Scroll { up: false }; 3]));
        assert_eq!(parse("scroll up"), Some(vec![Cmd::Scroll { up: true }]));
        assert_eq!(parse("open Spotify"), Some(vec![Cmd::Open("Spotify".into())]));
        assert_eq!(parse("open youtube.com"), Some(vec![Cmd::Open("youtube.com".into())]));
        assert_eq!(parse("type \"Hello There\""), Some(vec![Cmd::Type("Hello There".into())]));
        assert_eq!(parse("press ctrl+shift+t"), Some(vec![Cmd::Press("ctrl+shift+t".into())]));
        // these need a model
        assert_eq!(parse("open settings and turn on dark mode"), None);
        assert_eq!(parse("open the file I was working on yesterday"), None);
        assert_eq!(parse("scroll down until you see Zebra"), None);
        assert_eq!(parse("add 12 and 30"), None);
        assert_eq!(parse("open the Windows Update page"), None);
        assert_eq!(parse("open my Downloads folder"), None);
        assert_eq!(parse("open Google Chrome"), Some(vec![Cmd::Open("Google Chrome".into())]));
        assert_eq!(parse("what is on my screen"), None);
    }
}
