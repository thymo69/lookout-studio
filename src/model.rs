//! Talks to an OpenAI-compatible vision server and turns its reply into boxes.

use crate::config::{Config, CoordMode, Voice};
use base64::Engine;
use image::RgbaImage;
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Category {
    Text,
    Button,
    Input,
    Image,
    Window,
    Person,
    Object,
    Alert,
    Other,
}

impl Category {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "text" | "title" | "label" | "heading" => Self::Text,
            "button" | "link" | "menu" | "tab" | "control" => Self::Button,
            "input" | "field" | "textbox" | "search" => Self::Input,
            "image" | "icon" | "video" | "picture" | "logo" => Self::Image,
            "window" | "panel" | "dialog" | "toolbar" | "sidebar" => Self::Window,
            "person" | "face" | "people" => Self::Person,
            "object" | "item" => Self::Object,
            "alert" | "warning" | "error" | "notification" => Self::Alert,
            _ => Self::Other,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Button => "button",
            Self::Input => "input",
            Self::Image => "image",
            Self::Window => "window",
            Self::Person => "person",
            Self::Object => "object",
            Self::Alert => "alert",
            Self::Other => "other",
        }
    }

    /// Fixed colour per category (the Cove categorical order, so it never shifts).
    pub fn rgb(&self) -> [u8; 3] {
        match self {
            Self::Text => [0x25, 0x7d, 0xe0],
            Self::Button => [0x00, 0xb8, 0x94],
            Self::Input => [0xf2, 0xa6, 0x00],
            Self::Image => [0x6a, 0x4c, 0xe2],
            Self::Window => [0xee, 0x7f, 0xac],
            Self::Person => [0xf4, 0x72, 0x30],
            Self::Object => [0x00, 0x8a, 0x17],
            Self::Alert => [0xec, 0x46, 0x47],
            Self::Other => [0xc2, 0xc2, 0xc2],
        }
    }
}

/// A box in unit coordinates (0..1, top-left origin).
#[derive(Clone, Debug)]
pub struct Detection {
    pub label: String,
    pub category: Category,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub detections: Vec<Detection>,
    pub summary: String,
}

pub const DEFAULT_PROMPT: &str = "Look at the screen and mark the notable things on it. \
Reply with ONLY a JSON array, at most 20 items. Each item: \
{\"bbox_2d\":[x1,y1,x2,y2],\"label\":\"short name\",\"category\":\"text|button|input|image|window|person|object|alert|other\"}. \
Coordinates are normalised to 0-1000 with the origin at the top left. \
Add one last item {\"summary\":\"one short sentence about what is happening\"}. No other text.";

/// Speaking styles inspired by David Lynch and the people of Twin Peaks. Homages for the user's own
/// use: the model never claims to be any of them and never quotes them at length.
pub fn voice_text(v: Voice) -> Option<&'static str> {
    let style = match v {
        Voice::Plain => return None,
        Voice::Lynch => "David Lynch: calm, warm, plainspoken, a little mysterious. Short simple sentences. Wholesome and curious. \
Notices small strange details and the mood of things, like a peaceful daily weather report from a man who loves coffee.",
        Voice::Cooper => "Special Agent Dale Cooper: an upbeat FBI agent dictating a memo to Diane, with the time noted. \
Precise, observant, delighted by small pleasures like good coffee and pie, trusts his intuition and his dreams.",
        Voice::LogLady => "the Log Lady: quiet, solemn and cryptic. Speaks for what her log has observed. \
Brief riddling sentences with a deep, gentle truth underneath.",
        Voice::Gordon => "FBI Regional Bureau Chief Gordon Cole: very hard of hearing, so he speaks LOUDLY, with key words in CAPITALS. \
Big-hearted, blunt, enthusiastic.",
        Voice::Albert => "FBI forensic expert Albert Rosenfield: dry, razor-sharp, sarcastic and impatient, yet secretly humane. \
Clinical facts first, wit second. Never cruel to the user.",
        Voice::Truman => "Sheriff Harry S. Truman: steady, honest, few words. A plain small-town lawman who notices everything and stays calm.",
        Voice::Giant => "the Giant: slow, formal and enigmatic. Gives clues as numbered riddles that only make sense later.",
        Voice::Audrey => "Audrey Horne: dreamy, playful and a little mischievous, curious about secrets, with a sense of style.",
    };
    Some(style)
}

pub fn voice_prompt(v: Voice) -> Option<String> {
    voice_text(v).map(|style| {
        format!(
            "Write the summary (and any answer) in a voice inspired by {style} \
The facts must stay correct and useful, and stay kind to the user. \
Never claim to be that person and never quote them at length; just let the voice carry the spirit."
        )
    })
}

pub const VIDEO_NOTE: &str = "These are consecutive frames, oldest first. Put boxes on the LAST frame only, \
and use the earlier frames to say what is moving or changing in the summary.";

/// how both prompts ask for coordinates (swapped for pixels when Claude answers)
const NORM: &str = "normalised to 0-1000";

/// For `point`: one box, nothing else. Short replies are fast and never cut off.
pub const POINT_PROMPT: &str = "Find exactly one thing on this screenshot: {WHAT}. \
Reply with ONLY this JSON: {\"bbox_2d\":[x1,y1,x2,y2],\"label\":\"short name\"}. \
Coordinates are normalised to 0-1000 with the origin at the top left. If it is not visible, reply [].";

pub fn prompt(cfg: &Config, task: Option<&str>) -> String {
    if cfg.grounding {
        return POINT_PROMPT.replace("{WHAT}", task.unwrap_or("the thing"));
    }
    let base = match &cfg.prompt_file {
        Some(p) => std::fs::read_to_string(p).unwrap_or_else(|_| DEFAULT_PROMPT.into()),
        None => DEFAULT_PROMPT.into(),
    };
    let mut out = if cfg.frames > 1 { format!("{VIDEO_NOTE}\n{base}") } else { base };
    if let Some(v) = voice_prompt(cfg.voice) {
        out.push('\n');
        out.push_str(&v);
    }
    if let Some(t) = task {
        out.push_str(&format!(
            "\nThe user just asked: \"{t}\". Answer it in the summary field (at most two sentences) and put boxes on whatever is relevant to it."
        ));
    }
    out
}

pub fn jpeg_data_url(img: &RgbaImage) -> anyhow::Result<String> {
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    let mut buf = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 72);
    rgb.write_with_encoder(enc)?;
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(buf)))
}

pub fn build_request(cfg: &Config, frames: &[RgbaImage], task: Option<&str>) -> anyhow::Result<Value> {
    if cfg.blind {
        let voice = voice_prompt(cfg.voice).unwrap_or_default();
        let said = format!("You are Lookout, a musician's helper on this PC. You can't see the screen. If a question needs that, say so. Answer in at most three plain sentences. {voice}\nThe user asked: \"{}\"", task.unwrap_or(""));
        return Ok(finish(cfg, json!(said)));
    }
    let mut content = vec![json!({"type": "text", "text": prompt(cfg, task)})];
    for f in frames {
        content.push(json!({"type": "image_url", "image_url": {"url": jpeg_data_url(f)?}}));
    }
    Ok(finish(cfg, json!(content)))
}

fn finish(cfg: &Config, content: Value) -> Value {
    let mut body = json!({
        "model": cfg.model,
        "temperature": 0,
        "max_tokens": cfg.max_tokens,
        "messages": [{"role": "user", "content": content}],
    });
    if cfg.think_off {
        body["chat_template_kwargs"] = json!({"enable_thinking": false});
    }
    body
}

pub fn ask(cfg: &Config, frames: &[RgbaImage], task: Option<&str>) -> anyhow::Result<(Reading, u128)> {
    if cfg.blind && cfg.grounding {
        anyhow::bail!("the loaded model reads words only, it can't look at the screen");
    }
    let (w, h) = frames.last().map(|f| f.dimensions()).unwrap_or((1, 1));
    let body = build_request(cfg, frames, task)?;
    let started = std::time::Instant::now();
    if let Some(m) = &cfg.claude {
        // Claude finds things in pixels of the picture it gets, not in 0-1000
        let said = body["messages"].to_string().replace(NORM, &format!("in pixels of this {w}x{h} image"));
        let text = crate::claude::ask(m, &serde_json::from_str(&said)?)?;
        return Ok((parse_reading(&text, CoordMode::Pixel, w, h), started.elapsed().as_millis()));
    }
    let mut resp = crate::brain::post(cfg, 120).send_json(&body)?;
    let v: Value = resp.body_mut().read_json()?;
    let ms = started.elapsed().as_millis();
    let text = v["choices"][0]["message"]["content"].as_str().unwrap_or("");
    if cfg.blind {
        return Ok((Reading { summary: text.trim().to_string(), ..Default::default() }, ms));
    }
    Ok((parse_reading(text, cfg.coords, w, h), ms))
}

fn num(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32)
}

pub fn parse_reading(text: &str, mode: CoordMode, w: u32, h: u32) -> Reading {
    let mut out = parse_reading_array(text, mode, w, h);
    if out.detections.is_empty() {
        // a single object, or a reply cut off mid-array: pick out every complete box
        let salvaged = salvage_boxes(text);
        if !salvaged.is_empty() {
            out = parse_reading_array(&salvaged, mode, w, h);
        }
    }
    out
}

/// Finds every `"bbox_2d": [a, b, c, d]` (or bbox/box) with its label and rebuilds a JSON array.
fn salvage_boxes(text: &str) -> String {
    let mut items = Vec::new();
    for key in ["\"bbox_2d\"", "\"bbox\"", "\"box\"", "\"bounding_box\""] {
        let mut from = 0;
        while let Some(i) = text[from..].find(key) {
            let at = from + i + key.len();
            from = at;
            let rest = &text[at..];
            let (Some(a), Some(b)) = (rest.find('['), rest.find(']')) else { break };
            if a > 4 || b < a {
                continue;
            }
            let nums: Vec<f64> = rest[a + 1..b].split(',').filter_map(|n| n.trim().parse().ok()).collect();
            if nums.len() != 4 {
                continue;
            }
            let tail = &rest[b..rest.len().min(b + 200)];
            let label = tail
                .find("\"label\"")
                .and_then(|l| {
                    let t = &tail[l + 7..];
                    let q1 = t.find('"')?;
                    let q2 = t[q1 + 1..].find('"')?;
                    Some(t[q1 + 1..q1 + 1 + q2].to_string())
                })
                .unwrap_or_default();
            items.push(json!({"bbox_2d": nums, "label": label}));
        }
    }
    if items.is_empty() { String::new() } else { Value::Array(items).to_string() }
}

fn parse_reading_array(text: &str, mode: CoordMode, w: u32, h: u32) -> Reading {
    let mut out = Reading::default();
    let (Some(a), Some(b)) = (text.find('['), text.rfind(']')) else {
        return out;
    };
    if b <= a {
        return out;
    }
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text[a..=b]) else {
        return out;
    };
    let mut raw: Vec<(String, Category, [f32; 4])> = Vec::new();
    for it in &items {
        if let Some(s) = it.get("summary").and_then(Value::as_str) {
            out.summary = s.to_string();
            continue;
        }
        let bb = ["bbox_2d", "bbox", "box", "bounding_box"].iter().find_map(|k| it.get(*k)).and_then(Value::as_array);
        let Some(bb) = bb else { continue };
        if bb.len() != 4 {
            continue;
        }
        let nums: Vec<f32> = bb.iter().filter_map(num).collect();
        if nums.len() != 4 {
            continue;
        }
        let label = ["label", "name", "text"].iter().find_map(|k| it.get(*k)).and_then(Value::as_str).unwrap_or("").to_string();
        let cat = it.get("category").and_then(Value::as_str).map(Category::from_str).unwrap_or_else(|| Category::from_str(&label));
        raw.push((label, cat, [nums[0], nums[1], nums[2], nums[3]]));
    }
    let max = raw.iter().flat_map(|r| r.2).fold(0.0_f32, f32::max);
    let mode = if mode == CoordMode::Auto {
        if max <= 1.0 {
            CoordMode::Unit
        } else if max > 1000.0 || (max > w.max(h) as f32 * 1.0 && max > 1000.0) {
            CoordMode::Pixel
        } else {
            CoordMode::Norm1000
        }
    } else {
        mode
    };
    for (label, category, b) in raw {
        let (x0, y0, x1, y1) = match mode {
            CoordMode::Unit => (b[0], b[1], b[2], b[3]),
            CoordMode::Pixel => (b[0] / w as f32, b[1] / h as f32, b[2] / w as f32, b[3] / h as f32),
            _ => (b[0] / 1000.0, b[1] / 1000.0, b[2] / 1000.0, b[3] / 1000.0),
        };
        let (x0, x1) = (x0.min(x1).clamp(0.0, 1.0), x0.max(x1).clamp(0.0, 1.0));
        let (y0, y1) = (y0.min(y1).clamp(0.0, 1.0), y0.max(y1).clamp(0.0, 1.0));
        if x1 - x0 < 0.003 || y1 - y0 < 0.003 {
            continue;
        }
        out.detections.push(Detection { label, category, x0, y0, x1, y1 });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_words_only_model_gets_no_picture() {
        let c = Config { blind: true, ..Default::default() };
        let b = build_request(&c, &[RgbaImage::new(8, 8)], Some("what is a tritone")).unwrap().to_string();
        assert!(b.contains("tritone") && !b.contains("image_url"), "{b}");
        let b = build_request(&Config::default(), &[RgbaImage::new(8, 8)], Some("x")).unwrap().to_string();
        assert!(b.contains("image_url"));
    }

    #[test]
    fn parses_qwen_style_boxes_and_summary() {
        let t = "```json\n[{\"bbox_2d\":[100,200,500,300],\"label\":\"Save\",\"category\":\"button\"},{\"summary\":\"a form\"}]\n```";
        let r = parse_reading(t, CoordMode::Auto, 1000, 800);
        assert_eq!(r.detections.len(), 1);
        assert_eq!(r.summary, "a form");
        let d = &r.detections[0];
        assert!((d.x0 - 0.1).abs() < 1e-4 && (d.y1 - 0.3).abs() < 1e-4);
        assert_eq!(d.category, Category::Button);
    }

    #[test]
    fn unit_and_pixel_modes() {
        let u = parse_reading("[{\"box\":[0.1,0.2,0.4,0.6],\"label\":\"x\"}]", CoordMode::Auto, 1000, 800);
        assert!((u.detections[0].x1 - 0.4).abs() < 1e-4);
        let p = parse_reading("[{\"bbox\":[200,100,1600,700],\"label\":\"x\"}]", CoordMode::Pixel, 2000, 1000);
        assert!((p.detections[0].x1 - 0.8).abs() < 1e-4 && (p.detections[0].y1 - 0.7).abs() < 1e-4);
    }

    #[test]
    fn junk_and_tiny_boxes_are_dropped() {
        assert!(parse_reading("no json here", CoordMode::Auto, 10, 10).detections.is_empty());
        assert!(parse_reading("[{\"bbox_2d\":[5,5,5,5],\"label\":\"dot\"}]", CoordMode::Norm1000, 10, 10).detections.is_empty());
        assert!(parse_reading("[{\"bbox_2d\":[1,2,3]}]", CoordMode::Auto, 10, 10).detections.is_empty());
    }

    #[test]
    fn voice_goes_into_the_prompt_only_when_chosen() {
        let mut cfg = Config::default();
        assert!(prompt(&cfg, None).contains("David Lynch"));
        assert!(prompt(&cfg, Some("what is this")).contains("what is this"));
        cfg.voice = Voice::Plain;
        assert!(!prompt(&cfg, None).contains("Lynch"));
        cfg.voice = Voice::Cooper;
        assert!(prompt(&cfg, None).contains("Dale Cooper"));
        for (name, v) in Voice::ALL {
            assert_eq!(Voice::from_name(name), Some(v));
            assert_eq!(v.name(), name);
            assert_eq!(voice_prompt(v).is_some(), v != Voice::Plain);
        }
        assert_eq!(Voice::from_name("Log Lady"), Some(Voice::LogLady));
        assert_eq!(Voice::from_name("bob"), None);
    }

    #[test]
    fn swapped_corners_are_fixed() {
        let r = parse_reading("[{\"bbox_2d\":[500,600,100,200],\"label\":\"x\"}]", CoordMode::Norm1000, 10, 10);
        let d = &r.detections[0];
        assert!(d.x0 < d.x1 && d.y0 < d.y1);
    }
}

#[cfg(test)]
mod salvage_tests {
    use super::*;
    #[test]
    fn salvages_single_and_cut_off() {
        let one = "```json\n{\"bbox_2d\": [634, 410, 652, 439], \"label\": \"mic\"}\n```";
        let r = parse_reading(one, CoordMode::Auto, 1000, 1000);
        assert_eq!(r.detections.len(), 1);
        let cut = "[{\"bbox_2d\":[638, 412, 650, 435],\"label\":\"mic\",\"category\":\"button\"},{\"bbox_2d\":[240, 400, 755";
        assert_eq!(parse_reading(cut, CoordMode::Auto, 1000, 1000).detections.len(), 1);
    }
}
