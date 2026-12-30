//! Модели «Настроек».
use super::*;
use super::dialogs::opt;
use crate::Opt;
use sputnik_core::t;

pub const STARTS: [(&str, &str); 4] = [("today", "Сегодня"), ("calendar", "Календарь"), ("board", "Сферы"), ("habits", "Привычки")];
pub const REMINDS: [(i64, &str); 5] = [(-1, "Не напоминать"), (0, "В момент начала"), (15, "За 15 минут"), (60, "За час"), (1440, "За день")];
pub const HOURS: [&str; 5] = ["08:00", "09:00", "10:00", "12:00", "off"];

/// Акценты «Вида»: название, акцент, акцент-светлый, подложка, линия, текст на акценте, шапка главной ноды.
pub const ACCENTS: [(&str, u32, u32, u32, u32, u32, u32); 6] = [
    ("Оранж", 0xF0A04B, 0xFFD29C, 0x2E2722, 0x6A5238, 0x2A1A0A, 0x9A5A22),
    ("Голубой", 0x6FA2F2, 0xB9D1FA, 0x222A38, 0x3A5170, 0x0A1626, 0x2F4F86),
    ("Фиолет", 0xB48CF0, 0xDBC4FA, 0x2A2238, 0x57407A, 0x17092A, 0x5E3F92),
    ("Зелень", 0x7FD18C, 0xBCE8C4, 0x222E24, 0x3E5E42, 0x0A220F, 0x2E6B3E),
    ("Золото", 0xE8C65A, 0xF6E2A4, 0x332E20, 0x6E5E2E, 0x2A220A, 0x7A6620),
    ("Красный", 0xF0785F, 0xFABDB0, 0x332320, 0x704338, 0x2A0F0A, 0x8A3A2E),
];
pub const ANIMS: [&str; 3] = ["Полные", "Минимум", "Выкл"];

/// Разделы настроек — по порядку в левой колонке.
pub const TABS: [&str; 7] = ["Вид", "Что показывать", "Напоминания", "Синхронизация", "Горячие клавиши", "Знания", "Обновления"];

/// Что ищет «Найти настройку»: раздел (номер в TABS), название, пояснение, слова для поиска.
fn index() -> serde_json::Value {
    let rows: [(i64, &str, &str, &str); 22] = [
        (0, t!("Тема"), t!("Тёмная"), t!("светлая как в системе оформление")),
        (0, t!("Ввод текста"), t!("плавный, обычный"), t!("печать")),
        (0, t!("Как применять"), t!("единый или по пространству"), t!("акцент цвет")),
        (0, t!("Язык"), t!("как в системе"), t!("language")),
        (0, t!("Акцент"), t!("цвет кнопок и выделения"), t!("акцентный цвет оформление палитра")),
        (0, t!("Анимации"), t!("полные, минимум, выкл"), t!("движение провода")),
        (0, t!("При запуске"), t!("какой раздел открыть первым"), t!("старт открывать")),
        (0, t!("Порядок вкладок"), t!("разделы в шапке и клавиши 1–5"), t!("шапка меню переставить перетащить")),
        (1, t!("Списки задач"), t!("какие списки видны"), t!("скрыть показывать")),
        (1, t!("Календари"), t!("какие календари Google показывать"), t!("скрыть показывать дни рождения праздники")),
        (2, t!("Напоминания задачам"), t!("за сколько напоминать"), t!("по умолчанию уведомления")),
        (2, t!("Напоминания событиям"), t!("за сколько напоминать"), t!("по умолчанию уведомления встречи")),
        (2, t!("Напоминания дням рождения"), t!("за сколько напоминать"), t!("по умолчанию уведомления др")),
        (2, t!("Задачи без времени"), t!("во сколько напоминать"), t!("час утро")),
        (2, t!("Каналы"), t!("Telegram и Windows"), t!("уведомления телеграм виндовс включить выключить")),
        (2, t!("Telegram-бот"), t!("подключить по коду"), t!("телеграм бот код отключить проверить")),
        (3, t!("Синхронизировать сейчас"), t!("Google Задачи и Календарь"), t!("синхронизация обновить")),
        (3, t!("Выйти из Google"), t!("аккаунт"), t!("войти выйти почта")),
        (3, t!("Резервные копии"), t!("раз в день, хранятся 14"), t!("бэкап копия папка")),
        (4, t!("Клавиши"), t!("горячие клавиши"), t!("сочетания хоткеи")),
        (6, t!("Обновления"), t!("проверить и поставить новую версию"), t!("версия обновить канал бета beta")),
        (5, t!("Папка заметок"), "Markdown, Obsidian", t!("знания заметки папка")),
    ];
    serde_json::Value::Array(rows.iter().map(|r| serde_json::json!({"tab": r.0, "title": r.1, "hint": r.2, "also": r.3})).collect())
}

/// Применить акцент к токенам G (вызывается при старте и из настроек).
type Accent = (&'static str, u32, u32, u32, u32, u32, u32);

pub(super) fn base_accent(app: &App) -> Accent {
    let index = app.setting("accent").as_i64().unwrap_or(0).clamp(0, 5);
    ACCENTS[index as usize]
}

fn workspace_accent(rgb: u32) -> Accent {
    let mix = |base: u32, weight: u32| {
        [0u32, 8, 16].into_iter().fold(0, |result, shift| {
            let channel = ((rgb >> shift & 255) * weight + (base >> shift & 255) * (100 - weight)) / 100;
            result | (channel << shift)
        })
    };
    ("", rgb, mix(0xffffff, 50), mix(0x191a1e, 10), mix(0x191a1e, 38),
        mix(0x000000, 15), mix(0x080910, 54))
}

pub fn apply_accent(w: &crate::AppWindow, app: &App) {
    let by_space = app.setting("accentBySpace") == true;
    w.global::<S>().set_accent_by_space(by_space);
    w.global::<S>().set_typing_motion(app.setting("typingMotion") != false);
    let a = super::spaces::space_rgb(app, &super::spaces::current(app)).filter(|_| by_space)
        .map(workspace_accent).unwrap_or_else(|| base_accent(app));
    let g = w.global::<crate::G>();
    super::set_accent_hex(a.1);
    g.set_accent(hex(a.1));
    g.set_accent_ink(hex(a.2));
    g.set_accent_wash(hex(a.3));
    g.set_accent_line(hex(a.4));
    g.set_on_accent(hex(a.5));
    g.set_head_main(hex(a.6));
}

/// Анимации: 0 полные, 1 минимум, 2 выкл.
pub fn apply_anim(w: &crate::AppWindow, i: i64) {
    let g = w.global::<crate::G>();
    let (f, m) = match i {
        2 => (0, 0),
        1 => (60, 100),
        _ => (120, 200),
    };
    g.set_fast(f);
    g.set_mid(m);
    g.set_motion(i.clamp(0, 2) as i32);
}

/// Язык: «ru» | «en» | «sys» (по умолчанию — как в системе). Ставит язык и для Rust-строк, и для Slint.
pub fn apply_lang(app: &App) {
    // SPUTNIK_LANG=en|ru — для снимков и проверки
    let set = std::env::var("SPUTNIK_LANG").ok().unwrap_or_else(|| app.setting("lang").as_str().unwrap_or("sys").to_string());
    let l = sputnik_core::i18n::pick(&set, sys_locale::get_locale().as_deref());
    sputnik_core::i18n::set_lang(l);
    let _ = slint::select_bundled_translation(sputnik_core::i18n::slint_code(l));
}

pub const LANGS: [(&str, &str); 3] = [("ru", "Русский"), ("en", "English"), ("sys", "Как в системе")];

/// Порядок разделов в шапке. По умолчанию Доска перед Календарём.
pub fn tab_order(app: &App) -> Vec<i32> {
    let v: Vec<i32> = a(&app.layer["settings"]["tabOrder"]["v"]).iter().filter_map(|x| x.as_i64().map(|n| n as i32)).collect();
    if v.len() == 5 && (0..5).all(|i| v.contains(&i)) { v } else { vec![0, 2, 1, 3, 4] }
}

pub fn render(app: &App, u: &Ui, g: &S) {
    let st = &app.layer["settings"];
    let start = st["start"]["v"].as_str().unwrap_or("today");
    g.set_set_start(model(STARTS.iter().map(|(id, l)| opt(*id, sputnik_core::i18n::tr(l), *id == start)).collect()));
    let acc = st["accent"]["v"].as_i64().unwrap_or(0);
    g.set_set_accent(model(ACCENTS.iter().enumerate().map(|(i, a)| Opt { id: ss(i.to_string()), label: ss(sputnik_core::i18n::tr(a.0)), hint: ss(""), hue: hex(a.1), on: i as i64 == acc }).collect()));
    let anim = st["anim"]["v"].as_i64().unwrap_or(0);
    g.set_set_anim(model(ANIMS.iter().enumerate().map(|(i, l)| opt(i.to_string(), sputnik_core::i18n::tr(l), i as i64 == anim)).collect()));
    let lang = st["lang"]["v"].as_str().unwrap_or("sys");
    g.set_set_lang(model(LANGS.iter().map(|(id, l)| opt(*id, if *id == "sys" { sputnik_core::t!("Как в системе") } else { *l }, *id == lang)).collect()));
    // «Куда слать» в «Напоминаниях»
    let linked = t(&st["tgbot"]["key"]);
    g.set_set_flags(model(vec![
        Opt { id: ss("tgRemind"), label: ss("Telegram"), hint: ss(if linked { t!("напоминания о задачах, событиях и привычках") } else { t!("сначала подключи бота — ниже") }), hue: hex(0), on: st["tgRemind"]["v"] != false },
        Opt { id: ss("notify"), label: ss("Windows"), hint: ss(if linked { t!("окно привычки; задачи — если Telegram выключен") } else { t!("окно привычки и задачи, пока Спутник открыт") }), hue: hex(0), on: st["notify"]["v"] != false },
    ]));
    let found = sputnik_core::shell::search_in(&index(), &u.set_q);
    g.set_set_found(model(found.iter().map(|r| Opt { id: ss(r["tab"].to_string()), label: ss(text(&r["title"])), hint: ss(sputnik_core::i18n::tr(TABS[r["tab"].as_u64().unwrap_or(0) as usize])), hue: hex(0), on: false }).collect()));
    g.set_set_lists(model(app.lists.iter().filter(|l| !sputnik_core::templates::is_habit_list(l, &app.layer)).map(|l| {
        let id = s(&l["id"]);
        let ll = app.ll(id);
        Opt { id: ss(id), label: ss(text(&l["title"])), hint: ss(if ll["quiet"] == true { t!("тихий") } else { "" }), hue: list_hue(app, id), on: ll["hidden"] != true }
    }).collect()));
    g.set_set_cals(model(app.calendars.iter().filter(|c| !s(&c["summary"]).starts_with("Спутник · ") && !s(&c["description"]).contains("sputnik-sphere")).map(|c| {
        Opt { id: ss(text(&c["id"])), label: ss(text(&c["summary"])), hint: ss(if t(&c["primary"]) { t!("основной") } else { "" }), hue: color(s(&c["backgroundColor"])), on: app.cal_shown(c) }
    }).collect()));
    let cur: Vec<i64> = a(&sputnik_core::reminders::default_mins(st, "task")).iter().filter_map(|x| x.as_i64()).collect();
    // галочки: «не напоминать» = ничего не отмечено, отдельным пунктом не показываем
    g.set_set_remind_task(model(REMINDS.iter().filter(|(m, _)| *m >= 0).map(|(m, l)| opt(m.to_string(), sputnik_core::i18n::tr(l), cur.contains(m))).collect()));
    // умолчания напоминаний для событий и дней рождения — те же наборы, что в старом трекере (core::reminders::leads_for)
    let leads_model = |kind: &str| {
        let cur: Vec<i64> = a(&sputnik_core::reminders::default_mins(st, kind)).iter().filter_map(|x| x.as_i64()).collect();
        model(sputnik_core::reminders::leads_for(kind).iter().map(|(m, l)| opt(m.to_string(), sputnik_core::i18n::tr(l), cur.contains(m))).collect())
    };
    g.set_set_remind_event(leads_model("event"));
    g.set_set_remind_bday(leads_model("birthday"));
    let hour = st["remindHour"]["v"].as_str().unwrap_or("10:00");
    g.set_set_remind_hour(model(HOURS.iter().map(|h| opt(*h, if *h == "off" { t!("не напоминать") } else { *h }, *h == hour)).collect()));
    let tg = &st["tgbot"];
    g.set_bot_name(ss(if t(&tg["key"]) { text(&tg["name"]).max(t!("бот").into()) } else { String::new() }));
    g.set_bot_status(ss(if !app.bot_err.is_empty() { t!("Ошибка: {}", app.bot_err) } else if let Some(at) = app.bot_at { t!("Последний обмен — {}", super::hm(at)) } else { String::new() }));
    let f = &app.flags;
    g.set_notes_sync_info(ss(if app.notes.root.is_none() { t!("Папка заметок не выбрана").to_string() } else if app.notes_sync.text.is_empty() { t!("Ждёт первой сверки").to_string() } else { app.notes_sync.text.clone() }));
    g.set_notes_sync_ok(app.notes_sync.ok || app.notes_sync.text.is_empty() || app.notes_sync.busy);
    g.set_pending_info(ss(format!("{}\n{}", t!("Подготовка доски · {} мс",u.board_ms),super::recovery::summary(app))));
    g.set_sync_info(ss(t!(
        "Google: {}. Слой Спутника на Drive: {}. Правок в очереди: {}. Запуск за {} мс.",
        if f.need_login { t!("не выполнен вход").to_string() } else if f.offline { t!("нет связи").into() } else { f.synced_at.map(|x| t!("синхронизировано в {}", super::hm(x))).unwrap_or(t!("ещё не синхронизировано").into()) },
        f.cloud_err.clone().map(|e| t!("ошибка — {}", e)).unwrap_or_else(|| f.cloud_at.map(|x| t!("сверен в {}", super::hm(x))).unwrap_or(t!("ещё не сверялся").into())),
        app.outbox.ops.len(), f.load_ms)));
    if crate::data::d1::enabled(){
        let status=f.error.clone().or_else(||f.cloud_err.clone()).unwrap_or_else(||g.get_status().to_string());
        g.set_sync_info(ss(format!("Спутник · D1 · {status}")));
    }
    g.set_backup_info(ss(match crate::data::store::last_backup() {
        Some(b) => t!("Резервные копии слоя — раз в день, хранятся 14. Последняя: {}", b),
        None => t!("Резервные копии слоя — раз в день, хранятся 14. Пока ни одной.").into(),
    }));
    g.set_notes_root(ss(app.notes.root.as_ref().map(|p| p.display().to_string()).unwrap_or_default()));
}
