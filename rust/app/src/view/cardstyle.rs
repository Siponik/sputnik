//! Оформление отдельно от текста. Копирование и сброс никогда не меняют содержимое.
use crate::data::store;
use serde_json::{Map, Value};
use sputnik_core::canvas::Node;
use std::cell::RefCell;

const FILE: &str = "canvas-card-style.json";
const KEYS: &[&str] = &[
    "color",
    "sputnikInk",
    "sputnikOpacity",
    "sputnikPlain",
    "sputnikNoBorder",
    "sputnikHeading",
    "sputnikSize",
    "sputnikAlign",
];

#[derive(Clone, PartialEq)]
pub(super) struct Style(Map<String, Value>);

impl Default for Style {
    fn default() -> Self {
        Self(Map::from_iter([(
            "sputnikHeading".into(),
            Value::Bool(true),
        )]))
    }
}

impl Style {
    fn collect(fields: &Map<String, Value>) -> Self {
        Self(
            fields
                .iter()
                .filter(|(k, _)| KEYS.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        )
    }

    pub(super) fn apply(&self, n: &mut Node) {
        for k in KEYS {
            n.0.remove(*k);
        }
        n.0.extend(self.0.clone());
    }
}

thread_local! {
    static DEFAULT: RefCell<Style> = RefCell::new(store::read(FILE)
        .and_then(|v| v.as_object().map(Style::collect)).unwrap_or_default());
    static CLIP: RefCell<Option<Style>> = const { RefCell::new(None) };
}

pub(super) fn init(n: &mut Node) {
    DEFAULT.with_borrow(|style| style.apply(n));
}

pub(super) fn favorite(n: &Node) -> bool {
    DEFAULT.with_borrow(|style| *style != Style::default() && *style == Style::collect(&n.0))
}

pub(super) fn copied() -> bool {
    CLIP.with_borrow(Option::is_some)
}

pub(super) fn save(n: &Node, favorite: bool) -> std::io::Result<()> {
    let style = Style::collect(&n.0);
    if favorite {
        let style = if self::favorite(n) {
            Style::default()
        } else {
            style
        };
        store::write_json(FILE, &Value::Object(style.0.clone()))?;
        DEFAULT.set(style);
    } else {
        CLIP.set(Some(style));
    }
    Ok(())
}

pub(super) fn toggle(n: &mut Node, key: &str) {
    if n.0.remove(key).is_none() {
        n.0.insert(key.into(), Value::Bool(true));
    }
}

pub(super) fn edit(n: &mut Node, action: &str, x: f64) {
    match action {
        "wide" if matches!(n.visual_kind(), "sticker" | "note-sticker") => {
            toggle(n, "sputnikWide");
            if n.0.contains_key("sputnikWide") {
                n.set_rect(n.x(), n.y(), n.w(), (n.w() * 0.62).max(85.));
            }
        }
        "heading" => toggle(n, "sputnikHeading"),
        "border" => toggle(n, "sputnikNoBorder"),
        "plain" => toggle(n, "sputnikPlain"),
        "size" => n.set("sputnikSize", x.clamp(10., 48.)),
        "align" => n.set("sputnikAlign", x.clamp(0., 2.)),
        "auto" => {
            n.0.remove("sputnikInk");
        }
        "reset" => Style::default().apply(n),
        "paste" => CLIP.with_borrow(|v| {
            if let Some(style) = v {
                style.apply(n);
            }
        }),
        color if color.starts_with("bg:") => {
            let code = &color[3..];
            if !(code.is_empty()
                || matches!(code, "1" | "2" | "3" | "4" | "5" | "6")
                || (code.starts_with('#')
                    && code.len() == 7
                    && code[1..].bytes().all(|b| b.is_ascii_hexdigit())))
            {
                return;
            }
            n.0.remove("sputnikPlain");
            if n.0.get("sputnikOpacity").and_then(Value::as_i64) == Some(0) {
                n.0.remove("sputnikOpacity");
            }
            if code.is_empty() {
                n.0.remove("color");
            } else {
                n.set_str("color", code);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sputnik_core::canvas::Doc;
    #[test]
    fn styles_roundtrip_without_copying_content_or_geometry() {
        let mut d = Doc::default();
        let a = d.add("text", 0., 0., 300., 150., "Первая");
        let b = d.add("text", 340., 0., 300., 150., "Вторая");
        let n = d.node_mut(&a).unwrap();
        init(n);
        n.set_str("sputnikTitle", "Проект");
        edit(n, "bg:2", 0.);
        edit(n, "size", 24.);
        edit(n, "align", 2.);
        edit(n, "plain", 0.);
        edit(n, "border", 0.);
        save(n, false).unwrap();
        let n = d.node_mut(&b).unwrap();
        edit(n, "paste", 0.);
        let mut d = Doc::parse(&d.encode()).unwrap();
        let n = d.node_mut(&b).unwrap();
        assert_eq!(n.text(), "Вторая");
        assert_eq!(n.x(), 340.);
        assert!(!n.0.contains_key("sputnikTitle"));
        assert_eq!(n.0["sputnikAlign"], 2);
        assert_eq!(n.0["sputnikSize"], 24);
        assert_eq!(n.0["sputnikPlain"], true);
        assert_eq!(n.0["sputnikNoBorder"], true);
        edit(n, "plain", 0.);
        assert_eq!(n.color(), "2");
        edit(n, "reset", 0.);
        assert_eq!(n.color(), "");
        assert_eq!(n.text(), "Вторая");
    }
}
