//! Вид: собирает модели для окна из App (state) и состояния экрана (Ui) и ловит действия окна.
//! Слои: data (сеть, файлы) → state (App, действия) → view (модели Slint) → ui/*.slint (разметка).
//! Окно ничего не считает: после любого действия render() заново кладёт модели только активного раздела.
pub(crate) mod board;
mod people;
mod avatar;
mod flow;
mod calendar;
mod relations;
mod knowledge;
mod dashboard;
mod team;
mod calweek;
mod dialogs;
mod habitedit;
mod habits;
mod canvas;
mod cvmenu;
mod cardstyle;
mod cvtools;
mod cvgif;
mod attachments;
mod linkpeek;
mod notes;
mod companion;
mod palettes;
pub(crate) mod taskref;
mod graph;
mod notefile;
mod notedir;
mod notetable;
mod edmenu;
pub mod datetime;
pub mod listset;
pub mod menu;
pub mod tpl;
mod settings;
mod recovery;
pub mod spheres;
mod space_dialog;
mod spaces;
mod today;
mod wire;
mod planner;

use sputnik_core::t;
use crate::state::App;
use crate::{AlertRow, AppWindow, Opt, S};
use serde_json::Value;
use slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};
use sputnik_core::j::*;
use std::cell::RefCell;

/// Состояние экрана (не данные): открытый раздел, список доски, день календаря, открытые окна.
#[derive(Default)]
pub struct Ui {
    /// Команда меню правки строки заметки и её номер.
    pub ed_cmd: (String, i32),
    /// Куда встать в таблице заметки после её правки.
    pub tf: notetable::Focus,
    /// Открытый выбор даты и времени (G_DateTime).
    pub dp: Option<datetime::Dp>,
    pub ls: Option<listset::Draft>,
    pub menu: Option<menu::Menu>,
    pub tp: Option<tpl::Tp>,
    pub tab: i32,
    /// Окно настроек открыто поверх текущего раздела (Ctrl+, или ⚙).
    pub set_open: bool,
    pub board: String,
    space_boards: std::collections::HashMap<String, String>,
    /// Выбранная карточка канбана (id задачи), пусто — выбора нет.
    pub board_sel: String,
    pub flow: flow::Panel,
    pub board_label_filters: Vec<String>,
    pub board_who_filters: Vec<String>,
    pub board_prio_filters: Vec<String>,
    pub board_due_filters: Vec<String>,
    pub board_due_from: String,
    pub board_due_to: String,
    pub board_label_query: String,
    pub board_who_query: String,
    pub cal_sel: String,
    pub cal_mode: String,
    pub cal_off: Vec<String>,
    pub team: team::View,
    pub day_plan: bool,
    pub orbit_day: String,
    pub dash_edit: bool,
    pub dash_deadline: String,
    pub relation: Option<(String,String,String)>,
    pub relation_q: String,
    pub cal_sphere: String,
    /// Неделя раскрыта кликом по чипу «↑ раньше / ↓ позже» до этого часа.
    pub cal_up: Option<i64>,
    pub cal_down: Option<i64>,
    /// Черновик «добавить кликом» в неделе (п. 48).
    pub cal_draft: Option<calweek::Draft>,
    /// Высота под сетку недели (без шапки и «весь день») — сетка заполняет её целиком.
    pub cal_avail: f64,
    pub add_time: String,
    pub add_minutes: Option<i64>,
    pub cal_free: Option<(String, String)>,
    pub quick: String,
    pub task: Option<(String, String)>,
    pub saved: String,
    pub create: Option<dialogs::Create>,
    /// Открытое окно правки привычки (#193).
    pub hedit: Option<habitedit::HEdit>,
    pub search: Option<String>,
    pub found: Vec<wire::SearchHit>,
    pub confirm: Option<(String, String, Box<dyn FnOnce(&mut App, &mut Ui)>)>,
    /// В окне вопроса — поле ввода с этим текстом; ответ — в `answer`.
    pub ask_field: Option<String>,
    pub answer: String,
    pub habit_period: i32,
    pub habit_mode: String,
    pub habit_part: String,
    pub habit_sel: String,
    pub note_space:String,
    pub note_q: String,
    pub note_path: String,
    pub companion: String,
    pub note_dirty: bool,
    /// Текст правки текущей заметки, пока она не сохранена (note_dirty).
    pub note_draft: String,
    /// Ctrl+Z / Ctrl+Y в заметке: прежние и отменённые тексты (путь заметки, текст)
    pub note_undo: Vec<(String, String)>,
    pub note_redo: Vec<(String, String)>,
    pub note_graph: bool,
    /// Граф знаний: поиск, «Локальный», выбранная точка (панель «Читаю»), скрытые группы-папки, «без связей» скрыты.
    /// Порядок списка заметок: 0 — изменено, 1 — А–Я, 2 — по числу связей.
    pub note_sort: i32,
    /// Ширина дерева заметок в логических пикселях.
    pub note_sidebar_width: f32,
    pub graph_q: String,
    pub graph_local: bool,
    pub graph_sel: String,
    /// Точка графа под мышью.
    pub graph_hover: String,
    pub graph_hide: Vec<String>,
    pub graph_no_lonely: bool,
    /// Открытые вкладки заметок (пути), активная — note_path.
    pub note_tabs: Vec<String>,
    /// Папки в дереве «Знаний», чьё «открыто/закрыто» поменяли руками (по умолчанию открыты папки текущей заметки).
    pub note_fold: Vec<String>,
    /// Режим «Чтение» вместо правки.
    pub note_reading: bool,
    /// Открытый канвас (вкладка с файлом .canvas).
    pub cv: Option<canvas::Cv>,
    /// Скопированные ноды канваса (JSON Canvas).
    pub cv_clip: String,
    pub cv_clip_url: Option<String>,
    /// Просьба открыть поиск «＋ Заметка» на холсте (из меню по правому клику): растёт на 1.
    pub cv_pick: i32,
    pub pipe_open: String,
    pub pipe_by: String,
    pub stk_by: String,
    pub stk_width: f32,
    pub stk_lane_rights: Vec<f32>,
    pub arch: bool,
    /// Экран «Сферы» (п.40): Some("") — без правки, Some(id) — правка сферы.
    pub sph: Option<String>,
    pub sphere_page: i32,
    pub sphere_editor: Option<(String, bool)>, // id, открыть участников
    pub space_dialog: Option<space_dialog::Draft>,
    /// Вкладка архива: 0 — задачи, 1 — сферы и списки (п.41).
    pub arch_tab: i32,
    /// «Сегодня» при многих задачах (п.39): раскрыты «Ещё N задач» и «Сделано».
    pub today_more: bool,
    pub today_done: bool,
    pub list_create_sphere: Option<String>,
    pub list_create_template: String,
    pub sphere_filter: i32,
    pub sphere_query: String,
    pub sphere_focus: i32,
    pub pipe_gallery: bool,
    pub board_ms: u128,
    pub slow_list: String,
    pub pipe_stage: i32,
    pub arch_q: String,
    pub arch_sphere: String,
    /// Строка «Найти настройку».
    pub set_q: String,
}
pub use crate::Found;

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
    static WIN: RefCell<Option<slint::Weak<AppWindow>>> = const { RefCell::new(None) };
}

/// Действие окна: меняет App и Ui, потом перерисовка.
/// Папка заметок изменилась снаружи: перечитать, открытый канвас — тоже.
pub fn notes_changed(paths: std::collections::HashSet<std::path::PathBuf>) {
    // Собственная запись открытого холста. Любая другая правка, даже в том же
    // пакете событий, должна пройти через обычную синхронизацию.
    if paths.len() == 1 && crate::state::peek(|app| UI.with(|u| {
        let u = u.borrow();
        let Some(c) = u.cv.as_ref() else { return false };
        if !app.notes.canvases.contains(&c.path) { return false; }
        let Some(path) = canvas::file_of(app, &c.path) else { return false };
        paths.contains(&path) && std::fs::read_to_string(path).is_ok_and(|s| s == c.last)
    })) == Some(true) { return; }
    act(|app, u| {
        app.notes.rescan();
        canvas::reload_if_changed(app, u);
    });
}

/// Кадр живого графа: шаг раскладки и перерисовка одного графа (не всего окна).
pub fn graph_frame() {
    let live = crate::state::bg::with_quiet(|a| a.notes.graph_step()).unwrap_or(false);
    let Some(w) = WIN.with(|x| x.borrow().as_ref().and_then(|w| w.upgrade())) else { return };
    crate::state::peek(|app| UI.with(|u| {
        let Ok(u) = u.try_borrow() else { return };
        let g = w.global::<S>();
        if u.tab == 4 && u.note_graph {
            graph::FRAME.with(|f| f.set(true));
            graph::render(app, &u, &g);
            graph::FRAME.with(|f| f.set(false));
        }
        g.set_graph_live(live);
    }));
}

/// Тянут точку графа: `id` — её id, (px, py) — место на листе 0…1000; пустой id — отпустили.
pub fn graph_hold(id: &str, px: f64, py: f64) {
    crate::state::bg::with_quiet(|a| {
        let Some(i) = a.notes.graph.0.iter().position(|g| g.id == id) else {
            if let Some(sm) = a.notes.sim.as_mut() { sm.held = None; }
            return;
        };
        if let Some(sm) = a.notes.sim.as_mut() {
            let (x, y) = sm.from_sheet(px, py);
            sm.held = Some((i, x, y));
            sm.reheat(0.3);
        }
    });
    if let Some(w) = WIN.with(|x| x.borrow().as_ref().and_then(|w| w.upgrade())) {
        w.global::<S>().set_graph_live(true);
    }
}

/// Строка заметки для окна (живой вид, «Чтение», холст, граф).
pub(crate) fn md_row(r: crate::notes::LineRow) -> crate::MdRow {
    crate::MdRow {
        md: slint::StyledText::from_markdown(&r.md).unwrap_or_else(|_| slint::StyledText::from_plain_text(&r.md)),
        kind: ss(r.kind),
        raw: ss(r.raw),
        plain: ss(r.plain),
        top: r.top,
        tn: r.tn,
        block: ss(r.block),
        image: slint::Image::default(),
        image_rev: ss(""),
    }
}

pub fn act(f: impl FnOnce(&mut App, &mut Ui)) {
    crate::state::with(|app| UI.with(|u| {
        let mut u = u.borrow_mut();
        if u.tab <= 2 && !u.set_open {
            app.with_board(true, |app| f(app, &mut u));
        } else {
            f(app, &mut u);
        }
    }));
}

pub fn start(app: App) -> AppWindow {
    let w = AppWindow::new().expect("окно");
    WIN.with(|x| *x.borrow_mut() = Some(w.as_weak()));
    UI.with(|u| {
        let mut u = u.borrow_mut();
        u.cal_mode = "week".into();
        u.day_plan = false;
        u.habit_mode = "today".into();
        u.habit_part = "all".into();
        u.tab = match app.layer["settings"]["start"]["v"].as_str() {
            Some("calendar") => 1,
            Some("board") => 2,
            Some("habits") => 3,
            _ => 0,
        };
        u.board = app.layer["settings"]["lastBoard"]["v"].as_str().unwrap_or("").to_string();
        u.note_sidebar_width = crate::data::store::read("note-layout.json")
            .and_then(|v| v["sidebar_width"].as_f64()).filter(|v| v.is_finite())
            .unwrap_or(264.0).clamp(180.0, 640.0) as f32;
        // для проверки окна: SPUTNIK_TAB=2 SPUTNIK_BOARD=icons
        if let Ok(t) = std::env::var("SPUTNIK_TAB") {
            u.tab = t.parse().unwrap_or(0);
            // 5 — настройки: окно поверх «Сегодня»
            if u.tab == 5 {
                u.tab = 0;
                u.set_open = true;
            }
        }
        if let Ok(b) = std::env::var("SPUTNIK_BOARD") {
            u.board = b;
        }
        if let Ok(m) = std::env::var("SPUTNIK_CAL") {
            u.cal_mode = m;
        }
        match std::env::var("SPUTNIK_OPEN").unwrap_or_default().split(':').collect::<Vec<_>>().as_slice() {
            ["create", k, rest @ ..] => u.create = Some(dialogs::Create { kind: k.parse().unwrap_or(0), text: rest.join(":"), ..Default::default() }),
            ["task", l, id] => u.task = Some((l.to_string(), id.to_string())),
            // окно задачи с открытой выпадашкой даты: task:список:id:due
            ["task", l, id, "due"] => {
                u.task = Some((l.to_string(), id.to_string()));
                u.dp = datetime::open(&app, l, id).map(|d| datetime::Dp { drop: "task", ..d });
            }
            ["hedit", id] => u.hedit = Some(habitedit::HEdit { id: id.to_string() }),
            ["search", q] => {
                u.search = Some(q.to_string());
                u.found = wire::find(&app, q, u.tab == 4);
            }
            ["note", p] => u.note_path = p.to_string(),
            ["pipe", p] => u.pipe_open = p.to_string(),
            ["listset"] => { let id = u.board.clone(); listset::open(&app, &mut u, &id); }
            ["sph", id] => u.sph = Some(id.to_string()),
            ["arch", k] => { u.arch = true; u.arch_tab = k.parse().unwrap_or(0); }
            ["templates"] => u.tp = Some(tpl::open(&app, "work")),
            ["menu", k, id] => u.menu = Some(menu::Menu { kind: k.to_string(), id: id.to_string(), x: 250.0, y: 200.0, sub: String::new() }),
            ["archive"] => u.arch = true,
            ["gallery"] => u.pipe_gallery = true,
            ["hmonth"] => u.habit_mode = "month".into(),
            ["graph", p] => { u.note_graph = true; u.note_path = p.to_string(); }
            _ => {}
        }
    });
    if let Some(k) = std::env::var("SPUTNIK_GRAPH_K").ok().and_then(|k| k.parse::<f32>().ok()) {
        w.global::<S>().set_graph_zoom(k);
    }
    wire::wire(&w);
    settings::apply_accent(&w, &app);
    settings::apply_anim(&w, app.layer["settings"]["anim"]["v"].as_i64().unwrap_or(0));
    settings::apply_lang(&app);
    crate::state::bg::install(app, render);
    crate::state::with(|a| a.start_timers());
    w
}

fn render(app: &mut App) {
    let board = UI.with(|ui| {
        let Ok(mut u) = ui.try_borrow_mut() else { return false; };
        spaces::prepare(app, &mut u);
        if let Some(w) = WIN.with(|x| x.borrow().as_ref().and_then(|w| w.upgrade())) {
            settings::apply_accent(&w, app);
        }
        // Count personal lists before with_board substitutes the team document.
        if u.menu.as_ref().is_some_and(|m| m.kind == "spaces") {
            if let Some(w) = WIN.with(|x| x.borrow().as_ref().and_then(|w| w.upgrade())) {
                menu::render(app, &u, &w.global::<S>());
            }
        }
        u.tab <= 2 && !u.set_open
    });
    if board { app.with_board(false, |app| render_page(app)); }
    else { render_page(app); }
}

fn render_page(app: &mut App) {
    let Some(w) = WIN.with(|x| x.borrow().as_ref().and_then(|w| w.upgrade())) else { return };
    UI.with(|u| {
        let Ok(mut u) = u.try_borrow_mut() else { return };
        let g = w.global::<S>();
        shell(app, &u, &g);
        companion::refresh(app, &u, &g);
        if app.flags.need_login {
            return;
        }
        planner::render(app,&u,&g);
        if u.tab != 2 {
            if u.sphere_editor.take().is_some() { g.set_sph_editor(ss("")); }
            g.set_board_card_grabbed(false);
            if u.task.is_none(){u.flow=Default::default();g.set_flow_tab(ss(""));}
        }
        if u.tab != 2 || u.sph.as_deref() != Some(g.get_sph_edit().as_str()) || u.sphere_page != 0 {
            u.dash_deadline.clear();
        }
        match u.tab {
            0 => today::render(app, &u, &g),
            1 => calendar::render(app, &mut u, &g),
            2 => board::render(app, &mut u, &g),
            3 => habits::render(app, &u, &g),
            4 => notes::render(app, &u, &g),
            _ => {}
        }
        // настройки — окно поверх раздела: считаются, только пока открыты
        if u.set_open {
            settings::render(app, &u, &g);
        }
        if u.tab != 0 {
            // счётчик «Сегодня» в шапке считается всегда
            g.set_today_count(app.today_items().iter().filter(|x| !App::is_done(&x.1)).count() as i32);
        }
        dialogs::render(app, &mut u, &g);
        habitedit::render(app, &mut u, &g);
        datetime::render(app, &u, &g);
        listset::render(app, &u, &g);
        spheres::render_list_create(app, &u, &g);
        team::render(app,&mut u,&g);
        dashboard::render(app,&u,&g);
        relations::render(app,&u,&g);
        space_dialog::render(&u, &g);
        tpl::render(app, &u, &g);
        if !u.menu.as_ref().is_some_and(|m| m.kind == "spaces") {
            menu::render(app, &u, &g);
        }
        g.set_ed_cmd(ss(u.ed_cmd.0.clone()));
        g.set_ed_cmd_n(u.ed_cmd.1);
        notetable::render(&u, &g);
    });
}

fn shell(app: &App, u: &Ui, g: &S) {
    g.set_sph_invite_count(app.shared.invites().len() as i32);
    g.set_tab_order(model(settings::tab_order(app)));
    let f = &app.flags;
    g.set_tab(u.tab);
    g.set_side_width(app.setting("sideWidth").as_f64().unwrap_or(220.) as f32);
    g.set_day_width(app.setting("dayWidth").as_f64().unwrap_or(324.) as f32);
    g.set_links_width(app.setting("linksWidth").as_f64().unwrap_or(300.) as f32);
    g.set_hide_day(app.setting("hideDay") == true);
    g.set_hide_tree(app.setting("hideTree") == true);
    g.set_hide_links(app.setting("hideLinks") == true);
    g.set_note_query(ss(u.note_q.clone()));
    g.set_set_open(u.set_open);
    let now_l = chrono::Local::now();
    g.set_now_label(ss(format!("{} {} · {}", sputnik_core::i18n::wd(chrono::Datelike::weekday(&now_l).num_days_from_monday() as usize).to_uppercase(), now_l.format("%d.%m"), now_l.format("%H:%M"))));
    g.set_d1(crate::data::d1::enabled());
    g.set_signed_in(!f.need_login);
    if f.need_login {
        g.set_first_login(!crate::data::store::own("identity.json").exists()
            || crate::data::store::own("verify-pending.json").exists());
    }
    g.set_logging_in(f.logging_in);
    g.set_login_stage(ss(f.login_stage.clone()));
    g.set_busy(f.syncing);
    g.set_offline(f.offline);
    g.set_error(f.error.clone().unwrap_or_default().into());
    let status = match (&f.error, f.synced_at) {
        (Some(e), _) if !f.offline => short(e, 40),
        (_, Some(t)) => t!("синхр. {}", hm(t)),
        _ => if app.outbox.ops.is_empty() { t!("не синхронизировано").into() } else { t!("в очереди {}", app.outbox.ops.len()) },
    };
    let status = if !app.outbox.ops.is_empty() && f.synced_at.is_some() { t!("{} · ждут {}", status, app.outbox.ops.len()) } else { status };
    g.set_team_name(ss(text(&app.current_doc()["title"])));
    g.set_team_readonly(app.native && !sputnik_core::workspace::can_edit(s(&app.current_doc()["people"][&app.team.email])));
    g.set_status(if app.native { ss(&app.team.status) } else { status.into() });
    g.set_inbox_count(app.inbox_items().len() as i32);
    g.set_alert_unread(app.alerts.iter().filter(|x| x["read"] != true).count() as i32);
    g.set_alerts(model(app.alerts.iter().map(|x| AlertRow {
        id: ss(text(&x["id"])), title: ss(text(&x["title"])), body: ss(text(&x["body"])),
        when: ss(hm(n(&x["at"]).unwrap_or(0.0))), read: x["read"] == true,
    }).collect()));
    g.set_status_ok(app.outbox.ops.is_empty());
    g.set_version(crate::state::update::version().into());
    g.set_upd_version(ss(app.update.version.clone()));
    g.set_upd_notes(ss(update_text(&app.update.notes)));
    let upd = &app.update;
    g.set_upd_busy(upd.phase == crate::state::update::Phase::Checking);
    g.set_upd_phase(upd.phase.code());
    g.set_upd_open(upd.open);
    g.set_upd_frac(sputnik_core::updater::frac(upd.done, upd.total));
    g.set_upd_progress(ss(match upd.phase {
        crate::state::update::Phase::Installing => t!("Проверяю подпись и ставлю…").to_string(),
        _ if upd.attempt > 1 => t!("{} · попытка {} из {}", sputnik_core::updater::progress_text(upd.done, upd.total, upd.bps), upd.attempt, sputnik_core::updater::ATTEMPTS),
        _ => sputnik_core::updater::progress_text(upd.done, upd.total, upd.bps),
    }));
    g.set_upd_err(ss(upd.err.0.clone()));
    g.set_upd_hint(ss(upd.err.1.clone()));
    g.set_upd_info(ss(match &app.update.checked {
        Some(t) if app.update.version.is_empty() => t!("Проверено в {} — стоит последняя.", t),
        Some(t) => t!("Проверено в {}.", t),
        None => t!("Проверяется само через 30 секунд после запуска и раз в 6 часов.").into(),
    }));
    g.set_upd_channel(ss(app.update_channel()));
    g.set_upd_rows(model(upd_rows(app)));
    match &app.toast {
        Some(t) => {
            g.set_toast(t.text.clone().into());
            g.set_toast_label(t.label.clone().into());
            g.set_toast_id(t.id as i32);
        }
        None => g.set_toast("".into()),
    }
    match &u.confirm {
        Some((q, yes, _)) => {
            g.set_confirm(q.clone().into());
            g.set_confirm_yes_label(yes.clone().into());
            g.set_confirm_field(u.ask_field.is_some());
            g.set_confirm_input(u.ask_field.clone().unwrap_or_default().into());
        }
        None => g.set_confirm("".into()),
    }
}

// ---------- помощники ----------

fn update_text(notes: &serde_json::Value) -> &str {
    sputnik_core::updnotes::localized(notes, sputnik_core::i18n::lang())
}

/// «Что нового» по версиям для карточки «Обновления» (#203): ждущее обновление первым,
/// затем текущая и до двух прошлых из истории (updnotes.json). id "h" — заголовок, "i" — пункт.
fn upd_rows(app: &App) -> Vec<Opt> {
    use sputnik_core::updnotes as un;
    let head = |ver: &str, date: &str| {
        if date.len() == 10 { format!("{ver} · {}", sputnik_core::create::day_month(date)) } else { ver.to_string() }
    };
    let mut rows: Vec<Opt> = Vec::new();
    let mut block = |rows: &mut Vec<Opt>, head: String, notes: &str| {
        rows.push(Opt { id: ss("h"), label: ss(head), hint: ss(""), hue: hex(0), on: false });
        rows.extend(un::items(notes, 5).into_iter().map(|it| Opt { id: ss("i"), label: ss(it), hint: ss(""), hue: hex(0), on: false }));
    };
    // ждущее обновление
    if !app.update.version.is_empty() {
        let date = s(&app.update.history[&app.update.version]["date"]);
        block(&mut rows, t!("Вышла {}", head(&app.update.version, &date)), update_text(&app.update.notes));
    }
    // текущая и прошлые версии, свежие сверху
    let pend = app.update.version.clone();
    let mut vers: Vec<String> = app.update.history.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    vers.retain(|v| v != &pend);
    vers.sort_by(|a, b| crate::state::update::newer(b, a).cmp(&crate::state::update::newer(a, b)));
    let cur = crate::state::update::version();
    for v in vers.into_iter().take(3) {
        let e = &app.update.history[&v];
        let h = head(&v, &s(&e["date"]));
        block(&mut rows, if v == cur { t!("{} · стоит сейчас", h) } else { h }, update_text(&e["notes"]));
    }
    rows
}
pub fn short(t: &str, n: usize) -> String {
    if t.chars().count() <= n { t.to_string() } else { format!("{}…", t.chars().take(n).collect::<String>()) }
}

pub fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub fn ss(v: impl Into<String>) -> SharedString {
    SharedString::from(v.into())
}

pub fn strings(v: Vec<String>) -> ModelRc<SharedString> {
    model(v.into_iter().map(SharedString::from).collect())
}

fn hex(h: u32) -> Color {
    Color::from_rgb_u8((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

/// Текущий акцент (Настройки → Вид): ставит settings::apply_accent. Всё, что «цвета акцента», берёт его отсюда,
/// а не постоянный оранжевый — иначе после смены акцента остаются оранжевые подтоны.
static ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xF0A04B);
pub fn set_accent_hex(x: u32) { ACCENT.store(x, std::sync::atomic::Ordering::Relaxed); }
pub fn accent_hex() -> u32 { ACCENT.load(std::sync::atomic::Ordering::Relaxed) }
pub fn accent() -> Color { hex(accent_hex()) }

/// Цвет из имён старого трекера (var(--clay) и т. п.), #RRGGBB или номера палитры. «accent» — текущий акцент.
pub fn color(v: &str) -> Color {
    let v = v.trim();
    if let Some(h) = v.strip_prefix('#') {
        if let Ok(x) = u32::from_str_radix(&h[..h.len().min(6)], 16) {
            return hex(x);
        }
    }
    hex(match v {
        "accent" => accent_hex(),
        "var(--clay)" | "clay" => 0xF0A04B,
        "var(--gold)" | "gold" => 0xE8C65A,
        "var(--type-work)" | "work" | "blue" => 0x6FA2F2,
        "var(--type-study)" | "study" | "violet" => 0xB48CF0,
        "var(--type-personal)" | "personal" | "green" => 0x7FD18C,
        "var(--type-creative)" | "creative" => 0xF0A04B,
        "var(--signal-done)" | "done" | "teal" => 0x6FB6CF,
        "red" => 0xF0785F,
        _ => 0xA3A5AE,
    })
}

/// Цвет списка = цвет его сферы.
pub fn list_hue(app: &App, list: &str) -> Color {
    match app.sphere_of(list) {
        Some(sp) => app.spheres().iter().find(|x| x["id"] == sp.as_str()).map(|x| color(&sputnik_core::spheres::sphere_color(x))).unwrap_or(color("")),
        None => color(""),
    }
}

pub fn today_s() -> String {
    crate::state::today_ymd()
}

pub fn due_text(t: &Value, slot: &Value) -> (String, bool) {
    let due = day10(&t["due"]);
    let x = sputnik_core::stickers::due_label(&due, &today_s(), slot, false);
    let passed = due == today_s() && slot["s"].as_str().is_some_and(|st| st < sputnik_core::habits::now().format("%H:%M").to_string().as_str());
    (text(&x["text"]), passed || x["cls"] == "late")
}

/// Время «ЧЧ:ММ» по местным часам из мс.
pub fn hm(ms: f64) -> String {
    chrono::DateTime::from_timestamp_millis(ms as i64).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

thread_local! {
    static THUMBS: RefCell<std::collections::HashMap<[u8; 32], slint::Image>> = RefCell::new(Default::default());
}

/// Превью задачи из слоя (`tasks[id].preview.thumb` — JPEG/PNG data URL) → картинка окна; раскодированные кешируются.
pub fn thumb(p: &Value) -> Option<slint::Image> {
    use base64::Engine;
    let url = p["thumb"].as_str()?;
    use sha2::{Digest, Sha256};
    let key: [u8; 32] = Sha256::digest(url.as_bytes()).into();
    if let Some(i) = THUMBS.with(|t| t.borrow().get(&key).cloned()) {
        return Some(i);
    }
    let b64 = url.split_once(",")?.1;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
    let im = slint::Image::from_rgba8(buf);
    THUMBS.with(|t| t.borrow_mut().insert(key, im.clone()));
    Some(im)
}
