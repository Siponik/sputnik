//! Для участников Opt.hint хранит компактный значок, label — подпись целиком.
use super::*;
use sputnik_core::{sharedcore as core, t};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn badge(icon: &str, name: &str) -> String {
    if !icon.trim().is_empty() {
        return icon.trim().to_owned();
    }
    name.split_whitespace().filter_map(|word| word.graphemes(true).next())
        .take(2).collect::<String>().to_uppercase()
}

pub(super) fn person(app: &App, list: &str, email: &str, empty: &str) -> Opt {
    if email.is_empty() || !(list.starts_with("sh:") || app.flags.demo) {
        return Opt { label: ss(empty), ..Default::default() };
    }
    let me = email == app.shared.me;
    let member = core::list_key(list)
        .and_then(|key| app.shared.cal_of_list(Some(key)))
        .and_then(|cal| app.shared.stores.get(&cal))
        .map(|store| &store["recs"][core::member_key(email)]["f"])
        .filter(|f| f["removed"] != true);
    let name = if me { s(app.setting("nickname")) } else { member.map(|m| s(&m["name"])).unwrap_or("") };
    let name = if name.trim().is_empty() { core::name_of(&json!(email)) } else { name.to_string() };
    let icon = if me { s(app.setting("avatar")) } else { member.map(|m| s(&m["avatar"])).unwrap_or("") };
    let palette = core::MEMBER_COLORS;
    let idx = email.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize)) % palette.len();
    let hue = member.and_then(|m| m["color"].as_u64()).and_then(|i| palette.get(i as usize)).copied().unwrap_or(palette[idx]);
    Opt { id: ss(email), hint: ss(badge(icon, &name)), label: ss(if me { t!("Я").to_string() } else { name }), hue: color(hue), on: false }
}

#[cfg(test)]
mod tests {
    #[test]
    fn compact_badges() {
        assert_eq!(super::badge("", "  иван   петров "), "ИП");
        assert_eq!(super::badge("👩‍💻", "Anna"), "👩‍💻");
        assert_eq!(super::badge("ABC", "Anna"), "ABC");
        assert_eq!(super::badge("^_^", "Anna"), "^_^");
        assert_eq!(super::badge("♥‿♥", "Anna"), "♥‿♥");
        assert_eq!(super::badge("OwO", "Anna"), "OwO");
        assert_eq!(super::badge("O_o", "Anna"), "O_o");
    }
}
