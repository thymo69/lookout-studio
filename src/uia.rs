//! Reads the target window through Windows UI Automation: a numbered list of the controls
//! the model may act on, plus a little visible text. This is Lookout's main "eye" for Act mode.

use uiautomation::types::ControlType;
use uiautomation::{UIAutomation, UIElement};

pub struct Control {
    pub kind: ControlType,
    pub name: String,
    pub value: String,
    pub password: bool,
    /// physical pixels: left, top, right, bottom
    pub rect: (i32, i32, i32, i32),
    pub el: UIElement,
}

impl Control {
    pub fn centre(&self) -> (i32, i32) {
        ((self.rect.0 + self.rect.2) / 2, (self.rect.1 + self.rect.3) / 2)
    }
}

pub struct Screen {
    pub title: String,
    pub controls: Vec<Control>,
    pub text: Vec<String>,
}

const MAX_CONTROLS: usize = 150;
const MAX_TEXT: usize = 40;
const MAX_VISITS: usize = 2500;

fn actionable(k: ControlType) -> bool {
    matches!(
        k,
        ControlType::Button
            | ControlType::SplitButton
            | ControlType::Edit
            | ControlType::Document
            | ControlType::Hyperlink
            | ControlType::ListItem
            | ControlType::MenuItem
            | ControlType::TabItem
            | ControlType::CheckBox
            | ControlType::RadioButton
            | ControlType::ComboBox
            | ControlType::TreeItem
            | ControlType::DataItem
            | ControlType::Slider
    )
}

fn clip(s: &str, n: usize) -> String {
    let s = s.replace(['\r', '\n', '\t'], " ");
    if s.chars().count() > n { s.chars().take(n).collect::<String>() + "..." } else { s }
}

pub fn read_window(auto: &UIAutomation, hwnd: isize) -> anyhow::Result<Screen> {
    let root = auto.element_from_handle(hwnd.into())?;
    let title = root.get_name().unwrap_or_default();
    let walker = auto.get_control_view_walker()?;
    let mut controls = Vec::new();
    let mut text = Vec::new();
    let mut stack: Vec<(UIElement, usize)> = Vec::new();
    if let Ok(c) = walker.get_first_child(&root) {
        stack.push((c, 1));
    }
    let mut visits = 0;
    while let Some((el, depth)) = stack.pop() {
        visits += 1;
        if visits > MAX_VISITS || controls.len() >= MAX_CONTROLS {
            break;
        }
        if let Ok(next) = walker.get_next_sibling(&el) {
            stack.push((next, depth));
        }
        let offscreen = el.is_offscreen().unwrap_or(false);
        if offscreen {
            continue;
        }
        let kind = match el.get_control_type() {
            Ok(k) => k,
            Err(_) => continue,
        };
        if depth < 30 {
            if let Ok(child) = walker.get_first_child(&el) {
                stack.push((child, depth + 1));
            }
        }
        let r = match el.get_bounding_rectangle() {
            Ok(r) => r,
            Err(_) => continue,
        };
        let rect = (r.get_left(), r.get_top(), r.get_right(), r.get_bottom());
        if rect.2 - rect.0 < 2 || rect.3 - rect.1 < 2 {
            continue;
        }
        let name = el.get_name().unwrap_or_default();
        if kind == ControlType::Text {
            if !name.trim().is_empty() && text.len() < MAX_TEXT {
                text.push(clip(&name, 100));
            }
            continue;
        }
        if !actionable(kind) {
            continue;
        }
        if !el.is_enabled().unwrap_or(true) {
            continue;
        }
        let password = el.is_password().unwrap_or(false);
        let mut value = String::new();
        if !password && matches!(kind, ControlType::Edit | ControlType::ComboBox | ControlType::Document) {
            if let Ok(p) = el.get_pattern::<uiautomation::patterns::UIValuePattern>() {
                value = clip(&p.get_value().unwrap_or_default(), 80);
            }
        }
        // state, so an agent can check its own work: on/off for toggles, numbers for sliders
        if value.is_empty() && matches!(kind, ControlType::CheckBox | ControlType::Button | ControlType::SplitButton) {
            if let Ok(p) = el.get_pattern::<uiautomation::patterns::UITogglePattern>() {
                if let Ok(st) = p.get_toggle_state() {
                    value = match st {
                        uiautomation::types::ToggleState::On => "on".into(),
                        uiautomation::types::ToggleState::Off => "off".into(),
                        _ => "mixed".into(),
                    };
                }
            }
        }
        if value.is_empty() && kind == ControlType::Slider {
            if let Ok(p) = el.get_pattern::<uiautomation::patterns::UIValuePattern>() {
                value = clip(&p.get_value().unwrap_or_default(), 40);
            }
            if value.is_empty() {
                if let Ok(p) = el.get_pattern::<uiautomation::patterns::UIRangeValuePattern>() {
                    if let Ok(v) = p.get_value() {
                        value = format!("{v}");
                    }
                }
            }
        }
        if name.trim().is_empty() && value.is_empty() && !matches!(kind, ControlType::Edit | ControlType::Document) {
            continue;
        }
        controls.push(Control { kind, name: clip(&name, 60), value, password, rect, el });
    }
    Ok(Screen { title, controls, text })
}

pub fn kind_name(k: ControlType) -> String {
    format!("{k:?}")
}

/// What the model sees: the window title, numbered controls and some visible text.
/// Control text on one line with no quotes of its own, so a name cannot fake extra controls or a
/// new "Request:" line in the prompt.
pub fn one_line(s: &str) -> String {
    clip(&s.replace(['\n', '\r', '\t'], " ").replace('"', "'"), 160)
}

pub fn describe(s: &Screen) -> String {
    let mut out = format!("Window: \"{}\"\nControls:\n", clip(&s.title, 80));
    if s.controls.is_empty() {
        out.push_str("(none readable; use press, type or point)\n");
    }
    for (i, c) in s.controls.iter().enumerate() {
        out.push_str(&format!("#{} {} \"{}\"", i + 1, kind_name(c.kind), one_line(&c.name)));
        if c.password {
            out.push_str(" [password field]");
        } else if !c.value.is_empty() {
            out.push_str(&format!(" = \"{}\"", one_line(&c.value)));
        }
        out.push('\n');
    }
    if !s.text.is_empty() {
        out.push_str("Visible text:\n");
        for t in &s.text {
            out.push_str(&format!("- {}\n", one_line(t)));
        }
    }
    out
}

/// Act on a control without touching the real mouse when the control supports it.
/// Returns false if no pattern fitted, so the caller can fall back to a real click.
pub fn press_without_mouse(c: &Control) -> bool {
    use uiautomation::patterns::*;
    if let Ok(p) = c.el.get_pattern::<UIInvokePattern>() {
        if p.invoke().is_ok() {
            return true;
        }
    }
    if let Ok(p) = c.el.get_pattern::<UITogglePattern>() {
        if p.toggle().is_ok() {
            return true;
        }
    }
    if let Ok(p) = c.el.get_pattern::<UISelectionItemPattern>() {
        if p.select().is_ok() {
            return true;
        }
    }
    if let Ok(p) = c.el.get_pattern::<UIExpandCollapsePattern>() {
        if p.expand().is_ok() {
            return true;
        }
    }
    false
}

/// Is the keyboard focus in a password box? Lookout never types there.
pub fn focus_is_password(auto: &UIAutomation) -> bool {
    auto.get_focused_element().and_then(|e| e.is_password()).unwrap_or(false)
}
