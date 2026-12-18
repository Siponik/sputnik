//! «Что нового» у версии: текст заметок из latest.json → короткий список
//! понятных пунктов для карточки «Обновления» в настройках (#203).
use crate::{i18n::Lang, rx};
use serde_json::Value;

/// Сохраняем оба перевода, даже если язык сменится без доступа к сети.
pub fn from_feed(feed: &Value) -> Value {
    let mut notes = serde_json::Map::new();
    for lang in ["ru", "en"] {
        let text = &feed["notesI18n"][lang];
        if text.as_str().is_some_and(|s| !s.trim().is_empty()) {
            notes.insert(lang.into(), text.clone());
        }
    }
    if !notes.is_empty() {
        Value::Object(notes)
    } else if feed["notes"].as_str().is_some_and(|s| !s.trim().is_empty()) {
        feed["notes"].clone()
    } else {
        Value::Null
    }
}

pub fn localized(notes: &Value, lang: Lang) -> &str {
    // Старые ленты и updnotes.json содержат одну строку без указания языка.
    let key = match lang { Lang::Ru => "ru", Lang::En => "en" };
    notes[key].as_str().or_else(|| notes.as_str()).unwrap_or("")
}

/// Пункты из текста заметок: по строкам «- …», без пустых и служебных строк
/// («Merge…», «Слил свежую бету/main»), хвост «(#123)» снимается. Не больше `cap`.
pub fn items(notes: &str, cap: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in notes.lines() {
        let l = line.trim().trim_start_matches(['-', '•', '*', ' ']).trim();
        if l.is_empty() {
            continue;
        }
        let low = l.to_lowercase();
        if low.starts_with("merge") || low.starts_with("слил") || low.starts_with("слива") {
            continue;
        }
        let clean = rx::all(r"\s*\(#\d+\)\s*$", l, "").trim().to_string();
        if clean.is_empty() {
            continue;
        }
        out.push(clean);
        if out.len() >= cap {
            break;
        }
    }
    out
}
