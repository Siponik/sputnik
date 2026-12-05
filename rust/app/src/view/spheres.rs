//! Сферы (G_Spheres, п.40): обзор сфер, правка выбранной, меню сферы; архив сфер и списков (G_Archive, п.41).
use super::*;
use crate::{ArchSph, MItem, SphCard, SphList};
use sputnik_core::{spheres as sph, t};

/// Тёмная шапка ноды по цвету сферы (FILL макетов).
pub fn head(v: &str) -> Color {
    hex(match v.trim() {
        "var(--clay)" | "clay" | "accent" | "var(--type-creative)" => 0x8A5320,
        "var(--gold)" | "gold" => 0x7A6620,
        "var(--type-work)" | "work" | "blue" => 0x2F4F86,
        "var(--type-study)" | "study" | "violet" => 0x5E3F92,
        "var(--type-personal)" | "personal" | "green" => 0x2E6B3E,
        "var(--signal-done)" | "done" | "teal" => 0x2D5F6E,
        "red" => 0x8A3A2E,
        _ => 0x3D3E45,
    })
}

/// 1 сфера, 2 сферы, 5 сфер.
pub fn plural(k: usize, one: &str, few: &str, many: &str) -> String {
    format!("{k} {}", sputnik_core::habits::plural(k as i64, [one, few, many]))
}

fn since(rec: &Value) -> String {
    use chrono::TimeZone;
    n(&rec["archivedAt"]).and_then(|ms| chrono::Local.timestamp_millis_opt(ms as i64).single()).map(|d| d.format("%d.%m").to_string()).map(|d| t!("С {}", d)).unwrap_or_default()
}

fn letter(view: &str) -> &'static str {
    match view { "pipe" => t!("К"), "stickers" => t!("С"), "list" => t!("Л"), _ => t!("К") }
}

/// Списки сферы (без архивных), что видны на доске.
fn lists_of<'a>(app: &'a App, id: &str) -> Vec<&'a Value> {
    app.browsable_lists().filter(|list| app.list_sphere(list).as_deref() == Some(id)).collect()
}

fn open_n(app: &App, l: &str) -> usize {
    app.tasks_of(l).iter().filter(|t| App::top(t) && !App::is_done(t)).count()
}

/// Все списки сферы, включая скрытые архивом, — для подписи «2 списка · 31 задач».
fn all_lists_of(app: &App, id: &str) -> Vec<String> {
    app.lists.iter().map(|l| text(&l["id"])).filter(|l| s(&app.ll(l)["sphere"]) == id).collect()
}

fn arch_rows(app: &App, q: &str) -> Vec<ArchSph> {
    let q = q.to_lowercase().replace('ё', "е");
    let hit = |t: &str| q.is_empty() || t.to_lowercase().replace('ё', "е").contains(&q);
    let mut out = vec![];
    for x in sph::archived_spheres(&app.layer) {
        let id = text(&x["id"]);
        let name = text(&x["name"]);
        if !hit(&name) { continue }
        let ls = all_lists_of(app, &id);
        let tn: usize = ls.iter().map(|l| app.tasks_of(l).iter().filter(|t| App::top(t)).count()).sum();
        let first = out.is_empty();
        out.push(ArchSph { kind: ss("sphere"), id: ss(id), name: ss(name), group: ss(t!("Сферы")), first,
            meta: ss(format!("{} · {}{}", plural(ls.len(), "список", "списка", "списков"), plural(tn, "задача", "задачи", "задач"), if first { t!(" · все внутри вернутся вместе со сферой") } else { "" })),
            date: ss(since(&x)), head: head(&sph::sphere_color(&x)), letter: ss(t!("СФ")) });
    }
    let mut lf = true;
    for l in &app.lists {
        let id = text(&l["id"]);
        let ll = app.ll(&id);
        if !sph::is_archived(ll) || ll["gone"] == true { continue }
        let name = text(&l["title"]);
        if !hit(&name) { continue }
        let sp = s(&ll["sphere"]).to_string();
        let spr = &app.layer["spheres"][&sp];
        let tn = app.tasks_of(&id).iter().filter(|t| App::top(t)).count();
        let meta = if spr.is_object() { t!("был в сфере «{}» · {}", text(&spr["name"]), plural(tn, "задача", "задачи", "задач")) } else { plural(tn, "задача", "задачи", "задач") };
        out.push(ArchSph { kind: ss("list"), id: ss(id.clone()), name: ss(name), group: ss(t!("Списки")), first: lf, meta: ss(meta), date: ss(since(ll)),
            head: head(&if spr.is_object() { sph::sphere_color(spr) } else { String::new() }), letter: ss(letter(&super::board::view_of(app, &id))) });
        lf = false;
    }
    out
}

pub fn render(app: &App, u: &Ui, g: &S) {
    g.set_sph_invites(model(app.shared.invites().iter().map(|invite| Opt {
        id: ss(text(&invite["cal"])), label: ss(text(&invite["name"])),
        hint: ss(text(&invite["owner"]["name"])), hue: color(""), on: false,
    }).collect()));
    let arch = arch_rows(app, &u.arch_q);
    g.set_arch_tab(u.arch_tab);
    g.set_sph_arch3(model(arch.iter().take(3).cloned().collect()));
    g.set_arch_n(arch.len() as i32);
    g.set_sph_arch(model(arch));
    let open = u.sph.is_some();
    g.set_sph_open(open);
    if !open { return }
    let sps = app.spheres();
    let eid = u.sph.as_deref().unwrap_or_default();
    let rec = sps.iter().find(|x| x["id"] == eid).cloned().unwrap_or(Value::Null);
    if rec.is_null() {
        let mut cards = vec![];
        let mut nl = 0;
        for sphere in &sps {
            let id = s(&sphere["id"]);
            let count = lists_of(app, id).len();
            nl += count;
            let lists = plural(count, t!("список"), t!("списка"), t!("списков"));
            let aside = match sputnik_core::sharedcore::cal_of_sphere(id) {
                Some(cal) => format!("{lists} · {}", t!("ВМЕСТЕ · {}", app.shared.people(cal).len().max(1))),
                None => lists,
            };
            cards.push(SphCard { id: ss(id), name: ss(text(&sphere["name"])), head: head(&sph::sphere_color(sphere)), aside: ss(aside) });
        }
        let na = sph::archived_spheres(&app.layer).len();
        g.set_sph_info(ss(format!("{} · {}{}", plural(sps.len(), "СФЕРА", "СФЕРЫ", "СФЕР"), plural(nl, "СПИСОК", "СПИСКА", "СПИСКОВ"), if na > 0 { t!(" · {} В АРХИВЕ", na) } else { String::new() })));
        let (left, right): (Vec<_>, Vec<_>) = cards.into_iter().enumerate().partition(|(index, _)| index % 2 == 0);
        g.set_sph_cards_l(model(left.into_iter().map(|(_, card)| card).collect()));
        g.set_sph_cards_r(model(right.into_iter().map(|(_, card)| card).collect()));
    } else {
        g.set_sph_lists(model(lists_of(app, eid).iter().map(|list| {
            let id = s(&list["id"]);
            SphList { id: ss(id), name: ss(text(&list["title"])), letter: ss(letter(&super::board::view_of(app, id))), count: open_n(app, id) as i32 }
        }).collect()));
    }
    g.set_sph_ename(ss(text(&rec["name"])));
    let c = s(&rec["color"]);
    g.set_sph_ecolor(sph::PICKER.iter().position(|x| *x == c).map(|i| i as i32).unwrap_or(if c == "done" { -1 } else { 0 }));
    g.set_sph_colors(model(sph::PICKER.iter().map(|x| color(x)).collect()));
    g.set_sph_ehead(head(&sph::sphere_color(&rec)));
    let cal = sputnik_core::sharedcore::cal_of_sphere(eid).map(String::from);
    g.set_sph_shared(cal.is_some());
    g.set_sph_owner(cal.as_deref().is_some_and(|c| app.shared.is_owner(c)));
    g.set_sph_people(ss(match &cal {
        Some(c) => {
            let names: Vec<String> = app.shared.people(c).iter().map(sputnik_core::sharedcore::name_of).filter(|x| !x.is_empty()).collect();
            if names.is_empty() { t!("Общая сфера.").into() } else { t!("С тобой работают {}.", names.join(", ")) }
        }
        None => t!("Пока только ты.").into(),
    }));
    g.set_sph_edit(ss(if rec.is_null() { "" } else { eid }));
}

pub fn render_list_create(app: &App, u: &Ui, g: &S) {
    g.set_list_create_visible(u.list_create_sphere.is_some());
    let Some(sphere) = &u.list_create_sphere else { return };
    g.set_list_create_sphere(ss(sphere));
    let mut options = vec![Opt { label: ss(t!("Без сферы")), ..Default::default() }];
    options.extend(app.spheres().into_iter().filter(|item| item["lost"] != true).map(|item| Opt {
        id: ss(text(&item["id"])), label: ss(text(&item["name"])), ..Default::default()
    }));
    g.set_list_create_spheres(model(options));
    g.set_list_create_templates(model(sputnik_core::templates::templates_from(&app.layer).iter().map(|item| Opt {
        id: ss(text(&item["id"])), label: ss(text(&item["name"]).max(text(&item["title"]))), ..Default::default()
    }).collect()));
}

/// Пункты меню сферы (тот же вид, что меню списка).
pub fn menu_items(app: &App, id: &str) -> (String, Vec<MItem>) {
    let name = app.spheres().iter().find(|x| x["id"] == id).map(|x| text(&x["name"])).unwrap_or_default();
    let shared = sputnik_core::sharedcore::cal_of_sphere(id).is_some();
    let it = |id: &str, label: &str, icon: &str, key: &str| MItem { id: ss(id), label: ss(label), icon: ss(icon), key: ss(key), ..Default::default() };
    (name, vec![
        it("sph-edit", t!("Править сферу"), "settings", "Enter"),
        it("sph-list", t!("Новый список в сфере"), "plus", ""),
        MItem { off: !shared, ..it("sph-share", if shared { t!("Участники") } else { t!("Поделиться") }, "share", "") },
        MItem { sep: true, off: shared, ..it("sph-arch", t!("В архив"), "archive", "Ctrl E") },
        MItem { red: true, ..it("sph-del", t!("Удалить сферу"), "close", "") },
    ])
}

pub fn ask_delete(app: &App, u: &mut Ui, id: String) {
    let name = app.spheres().iter().chain(sph::archived_spheres(&app.layer).iter()).find(|x| x["id"] == id.as_str()).map(|x| text(&x["name"])).unwrap_or_default();
    super::wire::ask(u, t!("Удалить сферу «{}»? Её списки и задачи останутся — просто без сферы.", name), t!("Удалить"), move |app, u| {
        app.delete_sphere(&id);
        if u.sph.as_deref() == Some(id.as_str()) { u.sph = Some(String::new()); }
    });
}

pub fn archive(app: &mut App, u: &mut Ui, kind: &str, id: &str, on: bool) {
    app.set_archived(kind, id, on);
    if on && u.sph.as_deref() == Some(id) { u.sph = Some(String::new()); }
    app.say(if on { t!("Убрано в архив — вернуть можно в «Архив → Сферы и списки»") } else { t!("Возвращено из архива") });
}
