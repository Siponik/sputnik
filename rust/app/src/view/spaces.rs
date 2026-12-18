use super::menu::{it, Menu};
use super::*;
use crate::MItem;
use serde_json::json;

pub fn items(app: &App, m: &Menu) -> (String, Vec<MItem>) {
    let names = app.space_names();
    let mut rows = vec![];
    let nick = app
        .setting("nickname")
        .as_str()
        .unwrap_or(t!("Мой профиль"));
    let icon = app.setting("avatar").as_str().unwrap_or("🛰");
    if matches!(m.sub.as_str(), "new" | "rename" | "nick" | "icon") {
        let title = match m.sub.as_str() {
            "nick" => t!("Новый ник"),
            "icon" => t!("Значок профиля"),
            "rename" => t!("Новое название"),
            _ => t!("Новое пространство"),
        };
        return (title.into(), rows);
    }
    if m.kind == "profile" {
        rows.push(it("sub:nick", t!("Изменить ник"), "edit", ""));
        rows.push(it("sub:icon", t!("Сменить значок"), "star", ""));
        rows.push(it("settings", t!("Настройки"), "settings", ""));
        return (format!("{icon}  {nick}"), rows);
    }
    if m.sub == "edit" {
        rows.push(it("done", t!("Готово"), "check", ""));
        let mut source = |key: String, title: &str, icon: &str| {
            let owner = app.space_owner(&key);
            let hint = names
                .iter()
                .find(|(id, _)| id == owner && *id != app.active_space)
                .map(|(_, name)| name.chars().take(9).collect::<String>())
                .unwrap_or_default();
            rows.push(MItem {
                on: owner == app.active_space,
                ..it(&format!("item:{key}"), title, icon, &hint)
            });
        };
        for x in app.spheres() {
            source(format!("s:{}", s(&x["id"])), s(&x["name"]), "spheres");
        }
        for l in app
            .browsable_lists()
            .filter(|l| app.list_sphere(l).is_none())
        {
            source(format!("l:{}", s(&l["id"])), s(&l["title"]), "board");
        }
        for c in app.calendars.iter().filter(|c| app.cal_shown(c)) {
            source(format!("c:{}", s(&c["id"])), s(&c["summary"]), "calendar");
        }
        for h in app.habits() {
            source(format!("h:{}", s(&h["id"])), s(&h["name"]), "habits");
        }
        for n in &app.notes.notes {
            if s(&app.layer["noteLinks"][&n.path]["sphere"]).is_empty() {
                source(format!("n:{}", n.path), &n.title, "notes");
            }
        }
        return (t!("Состав пространства").into(), rows);
    }
    for (i, (id, name)) in names.iter().enumerate() {
        rows.push(MItem {
            on: *id == app.active_space,
            sep: i == 1,
            hue: color(["#A590FA", "#679EF2", "#60BC9E", "#E29D69", "#E27CAE"][i % 5]),
            ..it(&format!("switch:{id}"), name, "", "")
        });
    }
    if app.layer["spaces"][&app.active_space]["name"].is_string() {
        rows.push(MItem {
            sep: true,
            ..it("sub:edit", t!("Настроить состав"), "settings", "")
        });
        rows.push(it("sub:rename", t!("Переименовать"), "edit", ""));
    }
    rows.push(MItem {
        sep: true,
        ..it("sub:new", t!("Новое пространство"), "plus", "")
    });
    rows.push(it("cloud", t!("Облачные сферы"), "share", "↗"));
    (t!("Пространства").into(), rows)
}

pub fn pick(app: &mut App, u: &mut Ui, mut m: Menu, id: &str) {
    if id == "settings" {
        u.set_open = true;
        return;
    }
    if id == "cloud" {
        u.team.open = true;
        return;
    }
    if matches!(m.sub.as_str(), "nick" | "icon") {
        let name = id.strip_prefix("name:").unwrap_or_default().trim();
        let icon = m.sub == "icon";
        if name.is_empty()
            || name.chars().count() > if icon { 8 } else { 32 }
            || name.chars().any(char::is_control)
        {
            app.say(if icon {
                t!("Введи значок до 8 символов")
            } else {
                t!("Введи ник до 32 символов")
            });
        } else {
            app.set_setting(if icon { "avatar" } else { "nickname" }, json!(name));
            m.sub = "profile".into();
        }
        u.menu = Some(m);
        return;
    }
    super::wire::save_draft(app, u);
    if u.note_dirty {
        return;
    }
    if let Some(key) = id.strip_prefix("item:") {
        let owner = if app.in_space(key) {
            String::new()
        } else {
            app.active_space.clone()
        };
        app.touch("spaceItems", key, json!({"space":owner}));
        u.menu = Some(m);
    } else if let Some(name) = id.strip_prefix("name:") {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 40
            || app
                .space_names()
                .iter()
                .any(|(_, n)| n.to_lowercase() == name.to_lowercase())
        {
            app.say(t!("Выбери уникальное название до 40 символов"));
            u.menu = Some(m);
            return;
        }
        if m.sub == "new" {
            app.active_space = crate::state::team::uid();
        }
        app.touch("spaces", &app.active_space.clone(), json!({"name":name}));
        if m.sub == "new" {
            app.seed_space(name.into());
            m.sub = "edit".into();
            u.menu = Some(m);
        }
    } else if let Some(next) = id.strip_prefix("switch:") {
        app.active_space = next.into();
    } else {
        return;
    }
    if !u.note_path.is_empty() && !app.space_note(&u.note_path) {
        super::wire::open_note_tab(app, u, "");
    }
    u.sph = None;
    u.arch = false;
    u.cal_sphere.clear();
    u.note_space.clear();
    u.board_sel.clear();
    super::wire::clear_board_filters(u);
}
