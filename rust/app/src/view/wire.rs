//! Действия окна → App. Каждое действие сразу меняет память (и очередь в Google), потом окно перерисовывается.
use chrono::Datelike;
use super::dialogs::{default_mins, dest_of, lead_mins, Create};
use super::*;
use sputnik_core::{create as cr, habits as hb, route, search, today as td, when};

// Постоянные условия источников хранятся в данных списка и не сбрасываются.
pub(super) fn clear_board_filters(u: &mut Ui) {
    if !u.slow_list.is_empty() {
        u.slow_list.clear();
        u.pipe_open.clear();
    }
    u.board_label_filters.clear();
    u.board_who_filters.clear();
    u.board_prio_filters.clear();
    u.board_due_filters.clear();
    u.board_due_from.clear();
    u.board_due_to.clear();
    u.board_label_query.clear();
    u.board_who_query.clear();
}

#[test]
fn reset_filters_keeps_grouping() {
    let mut u = Ui::default();
    u.pipe_by = "source".into();
    u.slow_list = "art".into();
    u.board_label_filters.push("ui".into());
    u.board_due_from = "2026-12-15".into();
    u.board_who_query = "Лена".into();
    clear_board_filters(&mut u);
    assert!(u.slow_list.is_empty() && u.board_label_filters.is_empty());
    assert!(u.board_due_from.is_empty() && u.board_who_query.is_empty());
    assert_eq!(u.pipe_by, "source");
}

fn toggle_filter(filters: &mut Vec<String>, value: String) {
    if let Some(i) = filters.iter().position(|filter| filter == &value) { filters.remove(i); }
    else { filters.push(value); }
}

fn focus_navigation_keys() {
    WIN.with(|w| if let Some(win) = w.borrow().as_ref().and_then(|w| w.upgrade()) {
        let keys = win.global::<S>();
        keys.set_focus_keys(keys.get_focus_keys().wrapping_add(1));
    });
}

fn task_of(app: &App, list: &str, id: &str) -> Option<Value> {
    app.task(list, id).cloned()
}

fn habit_by(app: &App, id: &str) -> Option<Value> {
    let hs = app.space_habits();
    if let Some(k) = id.strip_prefix('#') {
        let i: usize = k.parse().unwrap_or(0);
        return hs.get(i.wrapping_sub(1)).cloned();
    }
    hs.into_iter().find(|h| h["id"] == id)
}

/// Изменить Ui из колбэка App (после фоновой работы): App уже занят, Ui — свободен.
pub(super) fn ui_now(f: impl FnOnce(&mut Ui)) {
    super::UI.with(|u| {
        if let Ok(mut u) = u.try_borrow_mut() {
            f(&mut u)
        }
    });
}

pub(super) fn ask(u: &mut Ui, q: impl Into<String>, yes: &str, f: impl FnOnce(&mut App, &mut Ui) + 'static) {
    u.confirm = Some((q.into(), yes.into(), Box::new(f)));
}

fn remind_toggle(app: &mut App, id: &str, m: &str) {
    let m: i64 = m.parse().unwrap_or(60);
    let mut mins = lead_mins(&app.lt(id)["remind"]);
    if let Some(i) = mins.iter().position(|x| *x == m) { mins.remove(i); } else { mins.push(m); }
    let r = sputnik_core::reminders::mins_to_rule(&mins.iter().map(|x| json!(x)).collect::<Vec<_>>());
    app.set_task(id, json!({"remind": r}));
}

/// Точное время сдачи. Без даты — на сегодня.
fn time_set(app: &mut App, l: &str, id: &str, t: &str) {
    let Some(tk) = app.task(l, id).cloned() else { return };
    if t.is_empty() { app.set_task(id, json!({"slot": null})); return; }
    let day = { let d = day10(&tk["due"]); if d.is_empty() { crate::view::today_s() } else { d } };
    app.schedule(l, &tk, &day, json!({"s": t}));
}

fn str_(x: &slint::SharedString) -> String {
    x.as_str().to_string()
}

/// Минимальный размер окна при своей рамке (no-frame): иначе winit даёт сжать окно так,
/// что обрезается шапка с кнопками. Держим в двух местах: min-width/min-height в ui/app.slint и здесь.
/// При масштабе Windows 125–150 % экран в логических точках маленький — минимум не больше экрана.
const MIN_W: f64 = 960.0;
const MIN_H: f64 = 540.0;

fn set_min_size(w: &slint::Weak<AppWindow>) {
    if let Some(w) = w.upgrade() {
        use slint::winit_030::{winit::dpi::LogicalSize, WinitWindowAccessor};
        w.window().with_winit_window(|ww| {
            let (mut mw, mut mh) = (MIN_W, MIN_H);
            if let Some(m) = ww.current_monitor() {
                let sf = m.scale_factor().max(0.5);
                let s = m.size().to_logical::<f64>(sf);
                mw = mw.min(s.width - 20.0);
                mh = mh.min(s.height - 60.0);
            }
            ww.set_min_inner_size(Some(LogicalSize::new(mw.max(640.0), mh.max(400.0))));
        });
    }
}

/// Окно больше экрана (масштаб 125–150 %, ноутбук) — ужимаем до экрана и разворачиваем,
/// иначе низ и правый край окна уходят за экран и «половину не видно».
fn fit_screen(w: &slint::Weak<AppWindow>) {
    let Some(w) = w.upgrade() else { return };
    use slint::winit_030::{winit::dpi::{PhysicalPosition, PhysicalSize}, WinitWindowAccessor};
    let big = w.window().with_winit_window(|ww| {
        let m = ww.current_monitor()?;
        let sf = m.scale_factor().max(0.5);
        let (ms, os) = (m.size(), ww.outer_size());
        let (mw, mh) = (ms.width as f64 - 20.0 * sf, ms.height as f64 - 60.0 * sf);
        if os.width as f64 <= mw && os.height as f64 <= mh {
            return Some(false);
        }
        // размер «не развёрнутого» окна — тоже в пределах экрана
        let (nw, nh) = ((os.width as f64).min(mw) as u32, (os.height as f64).min(mh) as u32);
        let _ = ww.request_inner_size(PhysicalSize::new(nw, nh));
        let p = m.position();
        ww.set_outer_position(PhysicalPosition::new(p.x + (ms.width.saturating_sub(nw) / 2) as i32, p.y + 8));
        Some(true)
    });
    if big.flatten() == Some(true) && !w.window().is_maximized() {
        w.window().set_maximized(true);
        w.global::<S>().set_win_maxed(true);
    }
}

pub fn wire(w: &AppWindow) {
    let g = w.global::<S>();
    super::planner::wire(w);
    g.on_avatar_parts(|raw| strings(super::avatar::parts(raw.as_str())));
    {
        use rand::seq::SliceRandom;
        let shuffle = |faces: &mut [&'static str]| faces.shuffle(&mut rand::thread_rng());
        let deck = std::cell::RefCell::new(super::avatar::Deck::new(shuffle));
        g.set_face_choices(strings(deck.borrow().current()));
        let window = w.as_weak();
        g.on_roll_faces(move || {
            if let Some(window) = window.upgrade() {
                let mut deck = deck.borrow_mut();
                deck.advance(shuffle);
                window.global::<S>().set_face_choices(strings(deck.current()));
            }
        });
    }

    // ---------- оболочка ----------
    // своя рамка окна (no-frame): перетаскивание, свернуть, развернуть, закрыть
    let ww = w.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(50), move || { set_min_size(&ww); fit_screen(&ww); }); // при старте, когда окно уже показано
    // и ещё раз чуть позже: на медленном старте окно и монитор появляются не сразу
    let ww = w.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(600), move || { set_min_size(&ww); fit_screen(&ww); });
    let ww = w.as_weak();
    g.on_win_drag(move || {
        set_min_size(&ww);
        if let Some(w) = ww.upgrade() {
            use slint::winit_030::WinitWindowAccessor;
            w.window().with_winit_window(|ww| { let _ = ww.drag_window(); });
        }
    });
    let ww = w.as_weak();
    g.on_win_resize(move |k| {
        set_min_size(&ww);
        if let Some(w) = ww.upgrade() {
            use slint::winit_030::{winit::window::ResizeDirection as R, WinitWindowAccessor};
            let d = match k { 1 => R::East, 2 => R::South, 3 => R::West, _ => R::SouthEast };
            w.window().with_winit_window(|ww| { let _ = ww.drag_resize_window(d); });
        }
    });
    let ww = w.as_weak();
    g.on_win_min(move || { if let Some(w) = ww.upgrade() { w.window().set_minimized(true); } });
    let ww = w.as_weak();
    g.on_win_max(move || { if let Some(w) = ww.upgrade() { let m = w.window().is_maximized(); w.window().set_maximized(!m); w.global::<S>().set_win_maxed(!m); } });
    let ww = w.as_weak();
    fn saved_before_exit() -> bool {
        act(|app,u| canvas::flush_draft(app,u));
        if !super::companion::commit_all() { return false; }
        if crate::state::peek(|app| app.team.saving) == Some(true) {
            act(|app, _| app.say(t!("Дождись сохранения локальной копии")));
            return false;
        }
        if super::UI.with(|u| u.borrow().space_dialog.as_ref().is_some_and(|d| d.busy)) {
            act(|app, _| app.say(t!("Дождись завершения создания сферы")));
            return false;
        }
        if crate::state::peek(App::flush_files) == Some(true) { return true; }
        act(|_, u| ask(u, t!("Не удалось сохранить данные на диске. Выйти с потерей несохранённых правок?"), t!("Всё равно выйти"), |_, _| { let _ = slint::quit_event_loop(); }));
        false
    }
    w.window().on_close_requested(|| if saved_before_exit() { slint::CloseRequestResponse::HideWindow } else { slint::CloseRequestResponse::KeepWindowShown });
    g.on_win_close(move || { if !saved_before_exit() { return; } if let Some(w) = ww.upgrade() { let _ = w.hide(); } let _ = slint::quit_event_loop(); });
    // 5 — настройки: не раздел, а окно поверх текущего раздела
    g.on_go(|i| {
        act(|app, u| {
            if i == 5 {
                u.set_open = true;
                return;
            }
            u.set_open = false;
            u.dash_edit = false;
            u.tab = i;
            if i == 4 { app.notes.rescan(); }
        });
        // После клика по вкладке фокус может остаться в поле предыдущего раздела.
        // Вернуть его общей области клавиш после перерисовки нового раздела.
        if i != 5 { focus_navigation_keys(); }
    });
    g.on_set_close(|| { act(|_, u| u.set_open = false); focus_navigation_keys(); });
    g.on_tab_step(|cur, dir| {
        let mut out = cur as i64;
        crate::state::with(|app| {
            let order: Vec<i64> = super::settings::tab_order(app).into_iter().map(|x| x as i64).collect();
            out = sputnik_core::shell::tab_step(&order, cur as i64, dir as i64);
        });
        out as i32
    });
    g.on_password_login(|name, password, register| act(|app, _| {
        if crate::data::d1::enabled() && app.flags.need_login {
            app.authenticate(Some((name.to_string(), password.to_string(), register)));
        }
    }));
    g.on_login(|| act(|app, _| {crate::data::d1::request_import(false); app.login();}));
    g.on_import_login(|| act(|app, _| {crate::data::d1::request_import(true); app.login();}));
    g.on_cancel_login(|| act(|app, _| {
        crate::data::google::cancel_login();
        app.flags.login_stage = "Отменяю вход…".into();
    }));
    g.on_drive_connect(|| act(|app, _| {
        if app.flags.need_login || app.notes_sync.busy || !crate::data::d1::enabled() { return; }
        app.notes_sync.busy = true;
        app.notes_sync.text = t!("Жду подтверждения Google Drive…").into();
        crate::data::google::begin_login();
        crate::state::run(crate::data::google::connect_drive, |app, result| {
            app.notes_sync.busy = false;
            match result {
                Ok(()) => {
                    app.notes_sync.text = t!("Google Drive подключён").into();
                    crate::notesync::sync_now(app);
                }
                Err(message) => app.notes_sync.text = message,
            }
        });
    }));
    g.on_refresh(|| act(|app, _| { app.refresh(); crate::notesync::sync_now(app); }));
    g.on_toast_act(|| {
        act(|app, _| app.toast_act());
    });
    g.on_confirm_yes(|v| act(|app, u| {
        u.answer = v.to_string();
        u.ask_field = None;
        if let Some((_, _, f)) = u.confirm.take() {
            f(app, u);
        }
    }));
    g.on_confirm_no(|| act(|_, u| { u.confirm = None; u.ask_field = None; }));

    // ---------- Сегодня ----------
    g.on_quick_changed(|t| act(|_, u| u.quick = str_(&t)));
    g.on_quick_add(|t| act(|app, u| {
        u.quick.clear();
        match app.add_line(&t, None, true) {
            Some((l, title)) => app.say(format!("«{}» → {}", short(&title, 30), app.list_name(&l))),
            None => app.say(t!("Нет ни одного списка — создай его на «Доске»")),
        }
    }));
    g.on_quick_full(|t| act(|_, u| {
        u.quick.clear();
        let mut c = Create { text: str_(&t), cur: cur_list(u), ..Default::default() };
        if super::dialogs::resolved(&c)["day"].is_null() { c.plan = json!({"planDay":today_s()}); }
        u.create = Some(c);
    }));
    g.on_toggle(|l, id| act(|app, _| {
        if let Some(t) = task_of(app, &l, &id) {
            app.toggle_done(&l, &t);
        }
    }));
    g.on_open_task(|l, id| act(|_, u| {
        u.task = Some((str_(&l), str_(&id)));
        u.saved.clear();
    }));
    g.on_habit_tap(|id| act(|app, _| {
        if let Some(h) = habit_by(app, &id) {
            app.toggle_habit(&h);
        }
    }));
    g.on_accept(|_, id| act(|app, _| {
        let it: Vec<Value> = app.inbox_items().into_iter().filter(|x| x["task"]["id"] == id.as_str()).collect();
        app.accept_inbox(&it);
    }));
    g.on_reject(|_, id| act(|app, _| {
        if let Some(x) = app.inbox_items().into_iter().find(|x| x["task"]["id"] == id.as_str()) {
            app.reject_inbox(&x);
        }
    }));
    g.on_accept_all(|| act(|app, _| {
        let it = app.inbox_items();
        app.accept_inbox(&it);
    }));

    // ---------- Доска ----------
    g.on_demo_task(|| act(|app,u|{
        if app.flags.demo {
            u.board="game".into();
            u.task=Some(("game".into(),"launch".into()));
            return
        }
        let opened=std::env::current_exe().and_then(|exe| std::process::Command::new(exe)
            .env("SPUTNIK_DEMO","1").env("SPUTNIK_TAB","2")
            .env("SPUTNIK_BOARD","game").env("SPUTNIK_OPEN","task:game:launch")
            .env_remove("SPUTNIK_NOTES")
            .env("APPDATA",std::env::temp_dir().join(format!("sputnik-demo-{}",std::process::id())))
            .spawn());
        if opened.is_err(){app.say(t!("Не удалось открыть пример"));}
    }));
    g.on_pick_list(|id| act(|app, u| {
        u.arch = false; u.sph = None;
        let ls: Vec<_> = app.space_lists().collect();
        let id = str_(&id);
        let i = ls.iter().position(|l| l["id"] == u.board.as_str()).unwrap_or(0);
        let next = match id.as_str() {
            "<" => ls.get((i + ls.len().max(1) - 1) % ls.len().max(1)).map(|l| text(&l["id"])),
            ">" => ls.get((i + 1) % ls.len().max(1)).map(|l| text(&l["id"])),
            _ => Some(id),
        };
        if let Some(n0) = next {
            u.board = n0.clone();
            u.board_sel.clear();
            clear_board_filters(u);
            app.set_setting("lastBoard", json!(n0));
        }
    }));
    g.on_board_label_filter_set(|id| act(|app, u| {
        let id = str_(&id);
        if id.is_empty() { u.board_label_filters.clear(); }
        else if a(&app.board(&u.board)["labels"]).iter().any(|label| s(&label["id"]) == id) {
            toggle_filter(&mut u.board_label_filters, id);
        }
    }));
    g.on_board_who_filter_set(|id| act(|_, u| {
        let id = str_(&id);
        // render валидирует выбор по всем видимым источникам, включая прикреплённые задачи.
        if id.is_empty() { u.board_who_filters.clear(); }
        else { toggle_filter(&mut u.board_who_filters, id); }
    }));
    g.on_board_prio_filter_set(|value| act(|_, u| { toggle_filter(&mut u.board_prio_filters, str_(&value)); }));
    g.on_board_due_filter_set(|value| act(|_, u| { toggle_filter(&mut u.board_due_filters, str_(&value)); }));
    g.on_board_due_from_set(|value| act(|_, u| { u.board_due_from = str_(&value); }));
    g.on_board_due_to_set(|value| act(|_, u| { u.board_due_to = str_(&value); }));
    g.on_board_due_date_open(|which| act(|_, u| {
        let from = str_(&which) == "from";
        let value = if from { &u.board_due_from } else { &u.board_due_to };
        let drop = if from { "board-from" } else { "board-to" };
        u.dp = Some(super::datetime::for_filter(value, drop));
    }));
    g.on_board_filter_label_query_set(|value| act(|_, u| { u.board_label_query = str_(&value); }));
    g.on_board_filter_who_query_set(|value| act(|_, u| { u.board_who_query = str_(&value); }));
    g.on_board_filter_preset(|preset| act(|app, u| {
        clear_board_filters(u);
        match str_(&preset).as_str() {
            "mine" if !app.shared.me.is_empty() => u.board_who_filters.push(app.shared.me.clone()),
            "overdue" => u.board_due_filters.push("overdue".into()),
            "unassigned" => u.board_who_filters.push("__none__".into()),
            _ => {}
        }
    }));
    g.on_board_filters_clear(|| act(|_, u| clear_board_filters(u)));
    g.on_board_colw_set(|w| act(|app, u| {
        let b = u.board.clone();
        if !b.is_empty() {
            app.set_list_field(&b, json!({"colw": (w.clamp(200.0, 360.0)).round()}));
        }
    }));
    super::flow::wire(&g);
    g.on_board_card_release(|| act(|_, _| {}));
    g.on_move_card(|l, id, ci, pos| act(|app, _| {
        if super::board::view_of(app,&l)=="pipe" || app.task(&l,&id).is_none(){
            app.flow_move(&l,&id,ci.max(0) as usize,pos.max(0) as usize);return;
        }
        let cols = app.columns(&l);
        let Some(c) = cols.get(ci.max(0) as usize) else { return };
        let col = text(&c.0["id"]);
        let ids: Vec<String> = c.1.iter().map(|t| text(&t["id"])).collect();
        let Some(t) = task_of(app, &l, &id) else { return };
        let cur = app.col_of(&t, &cols.iter().map(|x| x.0.clone()).collect::<Vec<_>>());
        let after = sputnik_core::kanban::insert_at(&ids, id.as_str(), pos.max(0) as usize);
        if cur != col {
            app.set_stage(&l, &t, &col);
        }
        app.set_order(&after);
    }));
    // Стикер бросили в другую колонку: по меткам — меняем основную метку, по срокам — срок.
    g.on_stk_drop(|l, id, lane| act(|app, u| {
        let lane = str_(&lane);
        let Some(t) = task_of(app, &l, &id) else { return };
        if u.stk_by == "due" {
            let d0 = sputnik_core::dates::parse_ymd(&crate::view::today_s()).unwrap();
            let day = |k| sputnik_core::dates::ymd(sputnik_core::dates::add_days(d0, k));
            match lane.as_str() {
                "today" => app.set_due(&l, &t, Some(&day(0))),
                "tmr" => app.set_due(&l, &t, Some(&day(1))),
                "week" => app.set_due(&l, &t, Some(&day(3))),
                "later" => app.set_due(&l, &t, Some(&day(14))),
                "none" => app.set_due(&l, &t, None),
                _ => {}
            }
        } else {
            let definitions = a(&app.board(&l)["labels"]).to_vec();
            if !lane.is_empty() && !definitions.iter().any(|label| s(&label["id"]) == lane) { return; }
            let mut selected = a(&app.lt(&id)["labels"]).to_vec();
            let source = if u.board_label_filters.is_empty() {
                selected.iter().position(|label| definitions.iter().any(|d| s(&d["id"]) == s(label)))
            } else {
                selected.iter().position(|label| u.board_label_filters.contains(&s(label).to_string()))
            };
            if let Some(primary) = source { selected.remove(primary); }
            selected.retain(|label| s(label) != lane);
            if !lane.is_empty() { selected.insert(0, json!(lane)); }
            app.set_task(&id, json!({"labels": selected}));
        }
    }));
    g.on_card_select(|_, id| {
        act(|_, u| u.board_sel = str_(&id));
        focus_navigation_keys();
    });
    g.on_card_key(|k| act(|app, u| {
        let l = u.board.clone();
        if l.is_empty() {
            return;
        }
        let k = str_(&k);
        if k == "esc" {
            u.board_sel.clear();
            return;
        }
        let mut cols = app.projected_columns(&l, &app.linked(&l));
        for (_, tasks) in &mut cols {
            tasks.retain(|t| super::board::board_filter_matches(app, t, u));
        }
        let sel = u.board_sel.clone();
        let mut pos: Option<(usize, usize)> = None;
        for (ci, (_, ts)) in cols.iter().enumerate() {
            if let Some(i) = ts.iter().position(|t| s(&t["id"]) == sel.as_str()) {
                pos = Some((ci, i));
                break;
            }
        }
        if k == "open" {
            if pos.is_some() {
                u.task = Some((app.list_of_task(&sel).unwrap_or(l), sel));
                u.saved.clear();
            }
            return;
        }
        let first_card = |u: &mut Ui| {
            if let Some((_, ts)) = cols.iter().find(|c| !c.1.is_empty()) {
                u.board_sel = text(&ts[0]["id"]);
            }
        };
        match k.as_str() {
            "peek" if pos.is_none() => first_card(u),
            "left" | "right" => {
                let dir = if k == "left" { -1 } else { 1 };
                match pos {
                    Some((ci, _)) => {
                        let ids: Vec<String> = cols.iter().map(|c| text(&c.0["id"])).collect();
                        let cur = text(&cols[ci].0["id"]);
                        if let Some(nx) = sputnik_core::kanban::neighbor(&ids, &cur, dir) {
                            if app.task(&l,&sel).is_none(){
                                if let Some(i)=ids.iter().position(|k|k==&nx){app.flow_move(&l,&sel,i,999);}
                            }else if let Some(t) = task_of(app, &l, &sel) {
                                app.set_stage(&l, &t, &nx);
                                if app.blocked(&l, &sel) && dir > 0 { return; }
                                if let Some(nc) = cols.iter().find(|c| s(&c.0["id"]) == nx.as_str()) {
                                    app.say(format!("→ {}", text(&nc.0["name"])));
                                }
                            }
                        }
                    }
                    None => first_card(u),
                }
            }
            "up" | "down" => {
                let dir = if k == "up" { -1 } else { 1 };
                match pos {
                    Some((ci, _)) => {
                        let ids: Vec<String> = cols[ci].1.iter().map(|t| text(&t["id"])).collect();
                        if let Some(nx) = sputnik_core::kanban::neighbor_card(&ids, &sel, dir) {
                            u.board_sel = nx;
                        }
                    }
                    None => first_card(u),
                }
            }
            _ => {}
        }
    }));
    g.on_next_stage(|l, id| act(|app, _| {
        if app.task(&l,&id).is_none() {
            if let Some(i)=app.projected_columns(&l,&app.linked(&l)).iter().position(|c|c.1.iter().any(|t|t["id"]==id.as_str())){
                app.flow_move(&l,&id,i+1,999);
            }
            return;
        }
        let cols: Vec<Value> = app.columns(&l).into_iter().map(|x| x.0).collect();
        if let Some(t) = task_of(app, &l, &id) {
            let cur = app.col_of(&t, &cols);
            if let Some(i) = cols.iter().position(|c| c["id"] == cur.as_str()) {
                if let Some(nx) = cols.get(i + 1) {
                    app.set_stage(&l, &t, s(&nx["id"]));
                    app.say(format!("→ {}", text(&nx["name"])));
                }
            }
        }
    }));
    g.on_add_card(|l, col, t| act(|app, u| {
        let l = str_(&l);
        let view = super::board::view_of(app, &l);
        let p = route::parse_line(&t, hb::now().date(), &json!({}));
        let x = td::quick_task(&p, &today_s(), &l, false);
        let mut patch = if x["layer"].is_object() { x["layer"].clone() } else { json!({}) };
        if !x["slot"].is_null() {
            patch["slot"] = x["slot"].clone();
        }
        let col = str_(&col);
        let title = text(&p["title"]);
        if title.trim().is_empty() {
            return;
        }
        if view == "stickers" {
            let mut due = x["due"].as_str().map(str::to_string);
            if u.stk_by == "due" && due.is_none() {
                let today = crate::view::today_s();
                let d0 = sputnik_core::dates::parse_ymd(&today).unwrap();
                due = match col.as_str() {
                    "late" | "today" => Some(today),
                    "tmr" => Some(sputnik_core::dates::ymd(sputnik_core::dates::add_days(d0, 1))),
                    "week" => Some(sputnik_core::dates::ymd(sputnik_core::dates::add_days(d0, 3))),
                    "later" => Some(sputnik_core::dates::ymd(sputnik_core::dates::add_days(d0, 14))),
                    _ => None,
                };
            } else if u.stk_by != "due" && !col.is_empty() && a(&app.board(&l)["labels"]).iter().any(|label| s(&label["id"]) == col) {
                patch["labels"] = json!([col]);
            }
            app.add_task(&l, &title, due.as_deref(), patch, None, "");
        } else {
            app.add_task(&l, &title, x["due"].as_str(), patch, if col.is_empty() { None } else { Some(&col) }, "");
        }
    }));
    g.on_create_in_column(|list, col| act(|_, u| {
        let list = str_(&list);
        u.create = Some(Create { cur: Some(list.clone()), dest: Some(list), col: Some(str_(&col)), ..Default::default() });
    }));
    g.on_list_create_open(|sphere| act(|_, u| super::spheres::open_list_create(u, &sphere, sputnik_core::templates::BLANK_LIST)));
    g.on_list_create_seed(|sphere, template| act(|app, u| {
        if template == "choose-template" {
            let options = sputnik_core::templates::creation_templates(&app.layer);
            let preset = options.iter().find(|t| t["id"] != sputnik_core::templates::BLANK_LIST)
                .map(|t| s(&t["id"])).unwrap_or(sputnik_core::templates::BLANK_LIST);
            super::spheres::open_list_create(u, &sphere, preset);
        } else {
            super::spheres::open_list_create(u, &sphere, &template);
        }
    }));
    g.on_choose_preset(|v| act(|app,u|{
        if let Some(kind)=v.as_str().strip_prefix("type/"){
            if let Some(option)=sputnik_core::templates::creation_templates(&app.layer).iter().find(|t|t["view"]==kind){
                u.list_create_template=text(&option["id"]);
            }
        }else{u.list_create_template=str_(&v);}
    }));
    g.on_list_create_close(|| act(|_, u| { u.list_create_sphere = None; }));
    g.on_new_list(|title, sphere, template| act(|app, u| {
        if u.list_create_sphere.is_none() { return; }
        let title = title.trim();
        if title.is_empty() { return; }
        let sphere = if u.sph.is_some() {
            u.list_create_sphere.clone().filter(|id| !id.is_empty()).unwrap_or_else(||str_(&sphere))
        } else { str_(&sphere) };
        if !sphere.is_empty() && !app.spheres().iter().any(|item| item["id"] == sphere.as_str() && item["lost"] != true) {
            app.say(t!("Выбранная сфера недоступна"));
            return;
        }
        if template != sputnik_core::templates::BLANK_LIST
            && !sputnik_core::templates::creation_templates(&app.layer).iter().any(|item| item["id"] == template.as_str()) { return; }
        let sphere = (!sphere.is_empty()).then_some(sphere);
        u.list_create_sphere = None;
        let shape=sputnik_core::templates::template_of(&json!(template.as_str()),&app.layer);
        if app.native {
            let mut fields = json!({"template":template.as_str(),"view":shape["view"],"sphere":sphere});
            if matches!(template.as_str(),"flow-code"|"flow-game"|"flow-ui"|"notes-ideas"|"notes-week") {
                extend(fields.as_object_mut().unwrap(),o(&sputnik_core::templates::own_patch(&shape)));
            }
            u.board = app.native_list(title,fields);
            u.sph = None;
            u.arch = false;
            return;
        }
        app.create_list(title, &template, sphere, Some(text(&shape["view"])), Some(Box::new(|app: &mut App, id: String| {
            app.say(t!("Список создан"));
            ui_now(|u| { u.board = id; u.sph = None; u.arch = false; });
        })));
    }));
    g.on_rename_list(|id, t| act(|app, _| {
        if !t.trim().is_empty() {
            app.rename_list(&id, t.trim());
        }
    }));
    g.on_delete_list(|id| act(|app, u| {
        let id = str_(&id);
        let n0 = app.tasks_of(&id).len();
        ask(u, t!("Удалить список «{}» и {} задач в нём? В Google Tasks он удалится насовсем.", app.list_name(&id), n0), t!("Удалить"), move |app, u| {
            app.delete_list(&id);
            u.board.clear();
        });
    }));
    g.on_list_open_settings(|id| act(|app, u| super::listset::open(app, u, &str_(&id))));
    g.on_pin_card(|l, id| act(|app, _| {
        let pin = sputnik_core::j::t(&app.lt(&id)["pin"]);
        let _ = l;
        app.set_task(&id, json!({"pin": !pin}));
    }));
    g.on_pipe_toggle(|id| act(|_, u| { let id = str_(&id); u.pipe_open = if u.pipe_open == id { String::new() } else { id }; }));
    g.on_stk_by_set(|v| act(|_, u| u.stk_by = str_(&v)));
    g.on_stk_width_set(|width| act(|_, u| {
        if (u.stk_width - width).abs() > 0.5 { u.stk_width = width; }
    }));
    g.on_stk_lane_at(|x| UI.with(|state| {
        let state = state.borrow();
        state.stk_lane_rights.iter().position(|right| x < *right + 11.0)
            .unwrap_or_else(|| state.stk_lane_rights.len().saturating_sub(1)) as i32
    }));
    g.on_open_archive(|| act(|_, u| { u.tab = 2; u.arch = true; }));
    g.on_arch_close(|| act(|_, u| u.arch = false));
    g.on_today_star(|key| act(|app,_| super::today::toggle_pick(app,&key)));
    g.on_today_fold(|i| act(|_, u| if i == 0 { u.today_more = !u.today_more } else { u.today_done = !u.today_done }));
    g.on_arch_tab_set(|i| act(|_, u| u.arch_tab = i));
    // ---------- Сферы (п.40) и архив сфер и списков (п.41) ----------
    g.on_sph_focus_set(|i| act(|_, u| u.sphere_focus = i.clamp(0, 3)));
    g.on_sph_search(|q| act(|_, u| u.sphere_query = q.to_string()));
    g.on_sph_filter(|filter| act(|_, u| u.sphere_filter = filter.clamp(0, 2)));
    g.on_sph_visibility(|id, kind, visible| act(|app, _| {
        super::spheres::set_visibility(app, id.as_str(), kind.as_str(), visible);
    }));
    g.on_sph_navigate(|id, page| act(|_, u| { u.dash_edit = false; u.tab = 2; u.arch = false; u.sphere_page = page; u.sph = Some(str_(&id)); }));
    g.on_sph_show(|id| act(|_, u| { u.dash_edit = false; u.tab = 2; u.arch = false; u.sphere_page = 0; u.sph = Some(str_(&id)); }));
    g.on_sph_close(|| act(|_, u| { u.sph = None; }));
    g.on_sph_configure(|id, members| act(|_, u| {
        u.tab = 2;
        u.sphere_editor = Some((str_(&id), members));
    }));
    g.on_sph_dismiss(|| act(|_, u| u.sphere_editor = None));
    g.on_sph_save(|name, ci| act(|app, u| {
        let Some((id, _)) = u.sphere_editor.clone() else { return };
        let name = name.trim().to_string();
        if name.is_empty() { app.say(t!("Нужно название сферы")); return; }
        let c = sputnik_core::spheres::PICKER.get(ci.max(0) as usize).copied().unwrap_or("clay");
        let keep = ci < 0;  // старый бирюзовый цвет, которого нет в правке: не трогаем
        let mut fields = json!({"name": name});
        if !keep { fields["color"] = json!(c); }
        app.save_sphere(Some(&id), fields);
        u.sphere_editor = None;
        app.say(t!("Сфера сохранена"));
    }));
    super::space_dialog::wire(&g);
    g.on_sph_invite(|id, email| act(|app, _| {
        let Some(cal) = sputnik_core::sharedcore::cal_of_sphere(&id) else { return };
        let email = email.trim();
        if !app.shared.is_owner(cal) || !email.contains('@') { app.say(t!("Укажи email участника")); return; }
        app.invite_person(cal, email);
    }));
    g.on_sph_remove_member(|id, email| act(|app, u| {
        let Some(cal) = sputnik_core::sharedcore::cal_of_sphere(&id).map(str::to_string) else { return };
        let email = str_(&email).trim().to_lowercase();
        if !app.shared.is_owner(&cal) || email.is_empty() || email == app.shared.me { return; }
        let name = app.shared.people(&cal).iter().find(|person| person["email"] == email)
            .map(|person| text(&person["name"])).unwrap_or_else(|| email.clone());
        ask(u, t!("Убрать {} из сферы? Доступ к общей сфере закроется.", name), t!("Убрать"), move |app, _| app.remove_person(&cal, &email));
    }));
    g.on_sph_join(|code| act(|app, _| {
        if !code.trim().is_empty() { app.join_sphere(code.trim()); }
    }));
    g.on_sph_accept(|cal| act(|app, _| app.accept_invite(&cal)));
    g.on_sph_decline(|cal| act(|app, _| app.decline_invite(&cal)));
    g.on_sph_archive(|k, id, on| act(|app, u| super::spheres::archive(app, u, &k, &id, on)));
    g.on_sph_delete(|k, id| act(|app, u| {
        let id = str_(&id);
        if k == "sphere" { super::spheres::ask_delete(app, u, id); return; }
        let n0 = app.tasks_of(&id).len();
        ask(u, t!("Удалить список «{}» и {} задач в нём? В Google Tasks он удалится насовсем.", app.list_name(&id), n0), t!("Удалить навсегда"), move |app, _| app.delete_list(&id));
    }));
    g.on_arch_q_set(|q| act(|_, u| u.arch_q = str_(&q)));
    g.on_arch_sphere_set(|v| act(|_, u| u.arch_sphere = str_(&v)));
    g.on_pipe_gallery_set(|v| act(|_, u| u.pipe_gallery = v));
    g.on_slow_toggle(|list| act(|_, u| {
        u.slow_list = if u.slow_list == list.as_str() { String::new() } else { str_(&list) };
        u.pipe_open.clear();
    }));
    g.on_pipe_stage_set(|v| act(|_, u| u.pipe_stage = v + 1));
    g.on_pipe_by_set(|v| act(|_, u| u.pipe_by = str_(&v)));
    g.on_sub_move(|l, p, id, before| act(|app, _| app.move_subtask(&l, &p, &id, &before)));
    g.on_pipe_prio_set(|_, id, p| act(|app, _| app.set_priority(&id, Some(p as i64))));
    g.on_pipe_back(|l, id| act(|app, _| {
        let cols = app.columns(&l);
        let Some(t) = task_of(app, &l, &id) else { return };
        let ids: Vec<String> = cols.iter().map(|c| text(&c.0["id"])).collect();
        let cur = app.col_of(&t, &cols.iter().map(|c| c.0.clone()).collect::<Vec<_>>());
        if let Some(i) = ids.iter().position(|x| *x == cur).filter(|&i| i > 0) {
            app.set_stage(&l, &t, &ids[i - 1]);
        }
    }));
    g.on_card_menu(|l, id, what| act(|app, _| {
        let Some(t) = task_of(app, &l, &id) else { return };
        match what.as_str() {
            "dup" => app.duplicate(&l, &t),
            "del" => app.remove(&l, &t),
            "today" => app.set_task(&id, json!({"planDay":today_s()})),
            "tomorrow" => {
                let d = sputnik_core::dates::ymd(sputnik_core::dates::add_days(sputnik_core::dates::parse_ymd(&today_s()).unwrap(), 1));
                app.set_task(&id, json!({"planDay":d}));
                app.say(t!("План на завтра · срок сохранён"));
            }
            _ => {}
        }
    }));

    // ---------- Календарь ----------
    g.on_cal_shift(|d| act(|_, u| {
        let mode = calendar::mode(u);
        u.cal_sel = sputnik_core::calendar::shift_period(&u.cal_sel, mode, d as i64);
        u.cal_up = None;
        u.cal_down = None;
        u.cal_draft = None;
    }));
    g.on_cal_today(|| act(|_, u| {
        u.cal_sel = today_s();
        u.cal_up = None;
        u.cal_down = None;
        u.cal_draft = None;
    }));
    g.on_cal_goto(|y, m| act(|_, u| {
        use chrono::Datelike;
        let cur = chrono::NaiveDate::parse_from_str(&u.cal_sel, "%Y-%m-%d").unwrap_or_default();
        let first = chrono::NaiveDate::from_ymd_opt(y, (m + 1) as u32, 1).unwrap_or(cur);
        let last = (first + chrono::Months::new(1)).pred_opt().unwrap_or(first);
        let day = cur.day().min(last.day());
        if u.cal_mode == "year" { u.cal_mode = "month".into(); }
        u.cal_sel = first.with_day(day).unwrap_or(first).format("%Y-%m-%d").to_string();
        u.cal_up = None;
        u.cal_down = None;
        u.cal_draft = None;
    }));
    g.on_cal_mode_set(|m| act(|_, u| u.cal_mode = str_(&m)));
    g.on_cal_pick(|d| act(|_, u| u.cal_sel = str_(&d)));
    g.on_cal_filter(|f| act(|_, u| {
        let f = str_(&f);
        if let Some(i) = u.cal_off.iter().position(|x| *x == f) { u.cal_off.remove(i); } else { u.cal_off.push(f); }
    }));
    g.on_cal_sphere_pick(|id| act(|_, u| u.cal_sphere = str_(&id)));
    g.on_cal_free_take(|| act(|_, u| {
        if let Some((d, t)) = u.cal_free.clone() { u.cal_sel = d; u.add_time = t; u.add_minutes = None; }
    }));
    g.on_cal_add_close(|| act(|_, u| { u.add_time.clear(); u.add_minutes = None; }));
    g.on_cal_edge(|up, h| act(|_, u| {
        let slot = if up { &mut u.cal_up } else { &mut u.cal_down };
        *slot = if slot.is_some() || h < 0 { None } else { Some(h as i64) };
    }));
    g.on_cal_add(|d, tm, title, ev| act(|app, u| {
        let day = if d.is_empty() { u.cal_sel.clone() } else { str_(&d) };
        let tm = tm.trim().replace('.', ":");
        let time = if tm.is_empty() { None } else {
            let Some(st) = sputnik_core::compose::time_input(&tm,"","00:00") else {
                app.say(t!("Проверьте время в календаре"));
                return;
            };
            Some(st)
        };
        let minutes = u.add_minutes.take().filter(|_| tm == u.add_time).unwrap_or(60);
        add_on_day(app, u, &day, time.map(|st| { let en = cr::add_min(&st, minutes); (st, en) }), &title, ev);
        u.add_time.clear();
    }));
    g.on_cal_drop(|index, l, id, d, y| act(|app, u| {
        let Some(t) = task_of(app, &l, &id) else { return };
        let mut blocks = sputnik_core::planning::sessions(app.lt(&id)).to_vec();
        let Some(b) = blocks.get_mut(index as usize) else { return };
        if y < 0.0 {
            blocks.remove(index as usize);
            app.set_task(&id, json!({"planDay":d.as_str(),"sessions":blocks}));
            return;
        }
        let len = cr::to_min(s(&b["e"])) - cr::to_min(s(&b["s"]));
        let m = super::calweek::min_at(app, u, y as f64).min(1439-len);
        let st = sputnik_core::calendar::from_min(m);
        let en = sputnik_core::calendar::from_min(m + len);
        let Some(new) = sputnik_core::planning::session(&d,&st,&en) else { return };
        *b = new;
        if sputnik_core::planning::after_due(b,&day10(&t["due"]),s(&app.lt(&id)["slot"]["s"])) {
            app.say(t!("Работа запланирована после срока сдачи"));
        }
        app.set_task(&id,json!({"sessions":blocks}));
    }));
    super::team::wire(&g);
    super::dashboard::wire(&g);
    super::knowledge::wire(&g);
    super::relations::wire(&g);

    // ---------- Привычки ----------
    g.on_habit_pick(|id| act(|_, u| u.habit_sel = str_(&id)));
    g.on_habit_mode_set(|m| act(|_, u| {
        u.habit_mode = str_(&m);
        u.habit_period = 0;
    }));
    g.on_habit_part(|p| act(|_, u| u.habit_part = str_(&p)));
    g.on_habit_period_step(|step| act(|_, u| {
        let span = if u.habit_mode == "year" { 12 } else { 1 };
        u.habit_period = (u.habit_period + step.clamp(-1, 1) * span).clamp(-1200, 0);
    }));
    g.on_habit_month_open(|month| act(|_, u| {
        if u.habit_mode != "year" || !(0..12).contains(&month) { return; }
        let date = super::habits::period_date(u.habit_period);
        let now = hb::now().date();
        let offset = (date.year() - now.year()) * 12 + month - now.month0() as i32;
        if offset <= 0 {
            u.habit_period = offset;
            u.habit_mode = "month".into();
        }
    }));
    g.on_habit_excuse(|id, excuse| act(|app, u| {
        if u.tab != 3 || u.habit_mode != "today" { return; }
        let Some(h) = habit_by(app, &id) else { return };
        let day = today_s();
        let log = app.habit_log();
        let state = hb::day_state(&h, log, &day, None);
        if (excuse && matches!(state, "w" | "p") && hb::in_day_plan(&h, log, &day))
            || (!excuse && state == "k")
        {
            // Сохраняем сделанные повторения: при отмене они снова видны.
            let count = hb::count_on(log, &h, &day);
            app.touch("log", &hb::log_key(&h["id"], &day),
                json!({"done": false, "skip": excuse, "rest": false, "n": count}));
        }
    }));
    g.on_habit_day_set(|id, day, st| act(|app, u| {
        if u.habit_mode != "month" || !matches!(st.as_str(), "done" | "none") { return; }
        let Some(h) = habit_by(app, &id) else { return };
        let Some(date) = super::habits::period_date(u.habit_period).with_day(day as u32) else { return };
        let d = sputnik_core::dates::ymd(date);
        if d > today_s() || hb::is_off(app.habit_log(), &h["id"], &d) { return; }
        app.set_habit_day(&h, &d, &str_(&st));
    }));
    g.on_habit_remove(|id| act(|app, u| {
        let Some(h) = habit_by(app, &id) else { return };
        let id = text(&h["id"]);
        ask(u, t!("Удалить привычку «{}»? История отметок тоже пропадёт.", text(&h["name"])), t!("Удалить"), move |app, _| app.remove_habit(&id));
    }));

    // ---------- Окно правки привычки (#193): каждое действие сразу пишется в слой ----------
    g.on_habit_edit(|id| act(|_, u| u.hedit = Some(super::habitedit::HEdit { id: str_(&id) })));
    g.on_he_close(|| act(|_, u| u.hedit = None));
    g.on_he_name_set(|t| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        if !t.trim().is_empty() {
            app.rename_habit(&he.id, t.trim());
        }
    }));
    g.on_he_icon_set(|ic| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        let Some(h) = habit_by(app, &he.id) else { return };
        // повторный клик по выбранному значку снимает его
        let ic = str_(&ic);
        app.save_habit(&he.id, json!({"icon": if s(&h["icon"]) == ic { Value::Null } else { json!(ic) }}));
    }));
    g.on_he_freq_set(|k| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        let Some(h) = habit_by(app, &he.id) else { return };
        let f = cr::habit_freq_of(&h, &Value::Null);
        let days: Vec<i64> = a(&f["days"]).iter().filter_map(|x| x.as_i64()).collect();
        let days = if days.is_empty() { vec![hb::dow(hb::now().date())] } else { days };
        let per = n(&f["perWeek"]).unwrap_or(3.0) as i64;
        app.save_habit(&he.id, hb::edit_schedule(&str_(&k), &days, per));
    }));
    g.on_he_day(|d| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        let Some(h) = habit_by(app, &he.id) else { return };
        let f = cr::habit_freq_of(&h, &Value::Null);
        let mut days: Vec<i64> = a(&f["days"]).iter().filter_map(|x| x.as_i64()).collect();
        if days.is_empty() {
            days = vec![hb::dow(hb::now().date())];
        }
        if let Some(i) = days.iter().position(|x| *x == d as i64) {
            if days.len() > 1 {
                days.remove(i);
            }
        } else {
            days.push(d as i64);
            days.sort();
        }
        app.save_habit(&he.id, hb::edit_schedule("days", &days, 0));
    }));
    g.on_he_per_set(|p| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        app.save_habit(&he.id, hb::edit_schedule("week", &[], str_(&p).parse().unwrap_or(3)));
    }));
    g.on_he_part_set(|p| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        app.save_habit(&he.id, hb::edit_when(&str_(&p), &Value::Null, &Value::Null));
    }));
    g.on_he_win_s_set(|v| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        let Some(h) = habit_by(app, &he.id) else { return };
        let st = str_(&v);
        if st.is_empty() {
            // «Без времени» — обратно на часть дня
            app.save_habit(&he.id, hb::edit_when(&hb::part_of(&h), &Value::Null, &Value::Null));
            return;
        }
        let w = hb::habit_win(&h);
        let mut e = s(&w["e"]).to_string();
        if e.is_empty() || cr::to_min(&e) <= cr::to_min(&st) {
            e = cr::from_min((cr::to_min(&st) + 60).min(1439));
        }
        app.save_habit(&he.id, hb::edit_when("", &json!(st), &json!(e)));
    }));
    g.on_he_win_e_set(|v| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        let Some(h) = habit_by(app, &he.id) else { return };
        let e = str_(&v);
        if e.is_empty() {
            return; // у поля «до» очистки нет
        }
        let w = hb::habit_win(&h);
        let mut st = s(&w["s"]).to_string();
        if st.is_empty() || cr::to_min(&st) >= cr::to_min(&e) {
            st = cr::from_min((cr::to_min(&e) - 60).max(0));
        }
        app.save_habit(&he.id, hb::edit_when("", &json!(st), &json!(e)));
    }));
    g.on_he_goal_set(|v| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        app.save_habit(&he.id, hb::edit_goal(str_(&v).parse().unwrap_or(0)));
    }));
    g.on_he_remind(|k, on| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        let Some(h) = habit_by(app, &he.id) else { return };
        let k = str_(&k);
        let tg = if k == "tg" { on } else { h["remind"]["tg"] != false };
        let win = if k == "win" { on } else { h["remind"]["win"] != false };
        app.save_habit(&he.id, json!({"remind": {"tg": tg, "win": win}}));
    }));
    g.on_he_notes_set(|t| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        let Some(l) = app.habit_list() else { return };
        let lid = s(&l["id"]).to_string();
        if let Some(tk) = task_of(app, &lid, &he.id) {
            app.set_notes(&lid, &tk, &str_(&t));
        }
    }));
    g.on_he_delete(|| act(|app, u| {
        let Some(he) = u.hedit.clone() else { return };
        let Some(h) = habit_by(app, &he.id) else { return };
        let id = text(&h["id"]);
        ask(u, t!("Удалить привычку «{}»? История отметок тоже пропадёт.", text(&h["name"])), t!("Удалить"), move |app, u| {
            app.remove_habit(&id);
            u.hedit = None;
        });
    }));

    // ---------- Окно задачи ----------
    fn cur(u: &Ui) -> Option<(String, String)> {
        u.task.clone()
    }
    g.on_t_close(|| act(|_, u| u.task = None));
    g.on_alert_pick(|id| act(|app, u| {
        if let Some((list, task)) = app.read_alert(&id) {
            if id.starts_with("review:") && app.task(&list, &task).is_some() {
                if let Some(event) = a(&app.lt(&task)["pipeReviews"]).last() {
                    let track = s(&event["track"]);
                    if app.space_lists().any(|l| l["id"] == track) && app.board(track)["view"] == "pipe" {
                        u.tab = 2;
                        u.arch = false;
                        u.sph = None;
                        u.task = None;
                        u.board = track.to_owned();
                        u.pipe_open = task;
                        u.pipe_gallery = false;
                        u.slow_list.clear();
                        clear_board_filters(u);
                        return;
                    }
                }
            }
            if app.task(&list, &task).is_some() { u.task = Some((list, task)); }
        }
    }));
    g.on_alerts_read_all(|| act(|app, _| app.read_all_alerts()));
    g.on_t_title_set(|t| act(|app, u| {
        let Some((l, id)) = cur(u) else { return };
        if let Some(tk) = task_of(app, &l, &id) {
            if !t.trim().is_empty() && tk["title"] != t.as_str() {
                app.rename(&l, &tk, &t);
            }
        }
    }));
    g.on_t_notes_set(|t| act(|app, u| {
        let Some((l, id)) = cur(u) else { return };
        if let Some(tk) = task_of(app, &l, &id) {
            app.set_notes(&l, &tk, &t);
        }
    }));
    g.on_t_note_find(|q| {
        let query = q.to_string();
        model(crate::state::peek(|app| {
            let found: Vec<&crate::notes::Note> = if query.trim().is_empty() {
                app.notes.notes.iter().collect()
            } else {
                app.notes.search(&query)
            };
            found.into_iter().filter(|n| !n.path.starts_with("Шаблоны/"))
                .take(5).map(|n| crate::Opt {
                    id: ss(n.path.clone()), label: ss(n.title.clone()),
                    hint: ss(n.path.rsplit_once('/').map(|p| p.0).unwrap_or("")),
                    hue: color(""), on: false,
                }).collect()
        }).unwrap_or_default())
    });
    g.on_t_note_link(|path| act(|app, u| {
        let Some((list, id)) = cur(u) else { return };
        let Some(title) = app.notes.notes.iter().find(|n| n.path == path.as_str()).map(|n| n.title.clone()) else { return };
        let Some(task) = task_of(app, &list, &id) else { return };
        let current = text(&task["notes"]);
        if sputnik_core::wikilink::links(&current).iter().any(|name| name.eq_ignore_ascii_case(&title)) { return }
        let separator = if current.is_empty() || current.ends_with('\n') { "" } else { "\n" };
        app.set_notes(&list, &task, &format!("{current}{separator}[[{title}]]"));
    }));
    g.on_t_col(|c| act(|app, u| {
        let Some((l, id)) = cur(u) else { return };
        if let Some(tk) = task_of(app, &l, &id) {
            if super::board::view_of(app,&l)=="pipe" {
                if let Some(i)=a(&app.board(&l)["cols"]).iter().position(|col|col["id"]==c.as_str()){
                    app.flow_move(&l,&id,i,999);
                }
            }else{app.set_stage(&l, &tk, &c);}
        }
    }));
    g.on_t_prio_set(|p| act(|app, u| {
        let Some((_, id)) = cur(u) else { return };
        app.set_priority(&id, if p == 0 { None } else { Some(p as i64) });
    }));
    g.on_t_person_set(|field, email| act(|app, u| {
        let Some((list, id)) = cur(u) else { return };
        set_person(app, &list, &id, &field, &email);
    }));
    g.on_pipe_person(|list, id, field, email| act(|app, u| {
        if u.pipe_open == id.as_str() && app.task(&list, &id).is_some() {
            set_person(app, &list, &id, &field, &email);
        }
    }));
    g.on_t_label_toggle(|label| act(|app, u| {
        let Some((list, id)) = cur(u) else { return };
        let label = str_(&label);
        if !a(&app.board(&list)["labels"]).iter().any(|x| s(&x["id"]) == label) { return; }
        let mut selected = a(&app.lt(&id)["labels"]).to_vec();
        if let Some(i) = selected.iter().position(|x| s(x) == label) { selected.remove(i); }
        else { selected.push(json!(label)); }
        app.set_task(&id, json!({"labels": selected}));
    }));
    g.on_dp_open_task(|| act(|app, u| {
        if let Some((l, id)) = cur(u) { u.dp = super::datetime::open(app, &l, &id).map(|d| super::datetime::Dp { drop: "task", ..d }); }
    }));
    g.on_dp_words(|t| act(|_, u| if let Some(d) = u.dp.as_mut() { super::datetime::words(d, &t) }));
    g.on_dp_day(|t| act(|_, u| if let Some(d) = u.dp.as_mut() {
        d.day = chrono::NaiveDate::parse_from_str(&t, "%Y-%m-%d").ok();
        if let Some(x) = d.day { d.month = chrono::Datelike::with_day(&x, 1).unwrap_or(x); }
    }));
    g.on_dp_quick_set(|q| act(|_, u| if let Some(d) = u.dp.as_mut() {
        let t = sputnik_core::habits::now().date();
        use chrono::Datelike;
        d.day = match q.as_str() {
            "today" => Some(t),
            "tomorrow" => Some(t + chrono::Duration::days(1)),
            "weekend" => Some(t + chrono::Duration::days(((5 - t.weekday().num_days_from_monday() as i64) + 7) % 7)),
            "week" => Some(t + chrono::Duration::days(7)),
            "mon" => Some(t + chrono::Duration::days(7 - t.weekday().num_days_from_monday() as i64)),
            _ => { d.hour = None; None }
        };
        if let Some(x) = d.day { d.month = x.with_day(1).unwrap_or(x); }
    }));
    g.on_dp_month_step(|k| act(|_, u| if let Some(d) = u.dp.as_mut() {
        use chrono::Datelike;
        let (y, m) = (d.month.year(), d.month.month0() as i32 + k);
        let (y, m) = (y + m.div_euclid(12), m.rem_euclid(12) as u32 + 1);
        if let Some(x) = chrono::NaiveDate::from_ymd_opt(y, m, 1) { d.month = x; }
    }));
    g.on_dp_hour_set(|h| act(|_, u| if let Some(d) = u.dp.as_mut() {
        d.hour = if d.hour == Some(h as u32) { None } else { Some(h as u32) };
        if d.day.is_none() { d.day = Some(sputnik_core::habits::now().date()); }
    }));
    g.on_dp_min_set(|m| act(|_, u| if let Some(d) = u.dp.as_mut() {
        d.min = m as u32;
        if d.hour.is_none() { d.hour = Some(10); }
    }));
    g.on_dp_exact_set(|t| act(|_, u| if let Some(d) = u.dp.as_mut() {
        let t = t.trim().replace('.', ":");
        if let Some((a0, b0)) = t.split_once(':') {
            if let (Ok(h), Ok(m)) = (a0.parse::<u32>(), b0.parse::<u32>()) {
                if h < 24 && m < 60 { d.hour = Some(h); d.min = m; if d.day.is_none() { d.day = Some(sputnik_core::habits::now().date()); } }
            }
        }
    }));
    g.on_dp_dur_set(|m| act(|_, u| if let Some(d) = u.dp.as_mut() { d.dur = m as i64 }));
    g.on_dp_done(|| act(|app, u| dp_done(app, u)));
    // Клик мимо окна «Когда»: выбранное сохраняется, если его меняли; не трогали — просто закрыть.
    g.on_dp_dismiss(|| act(|app, u| {
        if u.dp.as_ref().is_some_and(|d| super::datetime::picked(d) != d.start) {
            dp_done(app, u);
        } else {
            u.dp = None;
        }
    }));
    fn dp_done(app: &mut App, u: &mut Ui) {
        if let Some(d) = u.dp.take() {
            if d.drop == "board-from" {
                u.board_due_from = d.day.map(|day| day.format("%d.%m.%Y").to_string()).unwrap_or_default();
                return;
            }
            if d.drop == "board-to" {
                u.board_due_to = d.day.map(|day| day.format("%d.%m.%Y").to_string()).unwrap_or_default();
                return;
            }
            if d.for_create {
                if let Some(c) = u.create.as_mut() {
                    if c.kind == 1 && d.hour.is_some() { c.dur = d.dur; }
                    c.m.when = Some(super::datetime::picked(&d));
                }
            } else {
                super::datetime::apply(app, &d);
            }
        }
    }
    g.on_dp_cancel(|| act(|_, u| u.dp = None));
    g.on_ls_show(|| act(|app, u| { let id = u.board.clone(); super::listset::open(app, u, &id); }));
    g.on_tp_show(|| act(|app, u| u.tp = Some(super::tpl::open(app, &sputnik_core::j::text(&sputnik_core::templates::board_of(&u.board, &app.layer)["id"])))));
    g.on_tp_close(|| act(|_, u| u.tp = None));
    g.on_tp_pick(|id| act(|app, u| u.tp = Some(super::tpl::open(app, &id))));
    g.on_tp_set(|k, v| act(|_, u| super::tpl::set(u, &k, &v)));
    g.on_tp_col(|i, k, v| act(|_, u| super::tpl::col(u, i, &k, &v)));
    g.on_tp_save(|| act(|app, u| super::tpl::save(app, u)));
    g.on_tp_dismiss(|| act(|app, u| {
        super::tpl::save_if_changed(app, u);
        u.tp = None;
    }));
    g.on_tp_new(|| act(|_, u| super::tpl::new(u)));
    g.on_tp_dup(|| act(|_, u| super::tpl::dup(u)));
    g.on_tp_reset(|| act(|app, u| super::tpl::reset(app, u)));
    g.on_ls_close(|| act(|_, u| super::listset::close(u)));
    g.on_ls_save(|| act(super::listset::save));
    g.on_space_submit(|name, icon| {
        let mut error = "";
        crate::state::with(|app| UI.with(|u| error = super::spaces::submit(app, &mut u.borrow_mut(), &name, &icon)));
        ss(error)
    });
    g.on_menu_ctx(|k, id, x, y| act(|_, u| {
        u.menu = Some(super::menu::Menu { kind: str_(&k), id: str_(&id), x, y, sub: String::new() })
    }));
    g.on_note_mention_link(|p| act(|app, u| super::notefile::link_mention(app, u, &p)));
    g.on_menu_close(|| act(|_, u| u.menu = None));
    let editor = w.as_weak();
    g.on_edit_toggle(move |index| {
        use slint::Model;
        let Some(w) = editor.upgrade() else { return };
        let rows = w.global::<S>().get_edit_rows();
        if let Some(mut row) = rows.row_data(index as usize) {
            row.on = !row.on;
            row.sub = !row.sub;
            rows.set_row_data(index as usize,row);
        }
    });
    g.on_edit_matches(|label, query| label.to_lowercase().contains(&query.trim().to_lowercase()));
    let editor = w.as_weak();
    g.on_edit_save(move |name,icon,color,action| {
        let mut error = "";
        if let Some(w) = editor.upgrade() {
            crate::state::with(|app| UI.with(|u| {
                error = super::spaces::save_editor(app,&mut u.borrow_mut(),&w.global::<S>(),&name,&icon,color,&action);
            }));
        }
        ss(error)
    });
    let editor = w.as_weak();
    g.on_menu_pick(move |id| {
        if let Some(target) = id.strip_prefix("manage:") {
            if let Some(w) = editor.upgrade() {
                crate::state::with(|app| UI.with(|u| {
                    super::spaces::open_editor(app,&mut u.borrow_mut(),&w.global::<S>(),target);
                }));
            }
        } else if id.starts_with("switch:") {
            crate::state::with(|app| UI.with(|u| super::menu::pick(app, &mut u.borrow_mut(), &id)));
        } else { act(|app, u| super::menu::pick(app, u, &id)); }
    });
    let list_settings_window = w.as_weak();
    g.on_ls_set(move |k, v| {
        // Пока правки в черновике, нет причин пересчитывать доску и список сфер.
        crate::state::bg::with_quiet(|app| UI.with(|ui| {
            let Ok(mut u) = ui.try_borrow_mut() else { return };
            app.with_board(true, |app| {
            super::listset::set(app, &mut u, &k, &v);
            if let Some(window) = list_settings_window.upgrade() {
                super::listset::render(app, &u, &window.global::<S>());
            }
            });
        }));
    });
    g.on_t_due_set(|t| act(|app, u| {
        let Some((l, id)) = cur(u) else { return };
        let Some(tk) = task_of(app, &l, &id) else { return };
        if t.trim().is_empty() {
            app.set_due(&l, &tk, None);
            app.set_task(&id, json!({"slot": null}));
            return;
        }
        let w = when::parse_when(&t, hb::now().date());
        match (w.day, w.time) {
            (day, Some(tm)) => {
                let day = day.unwrap_or_else(today_s);
                app.schedule(&l, &tk, &day, json!({"s": tm}));
            }
            (Some(day), None) => app.schedule(&l, &tk, &day, if w.all_day { Value::Null } else { app.lt(&id)["slot"].clone() }),
            (None, None) => app.say(t!("Не понял срок — напиши «завтра», «пт 15:00» или «25.11»")),
        }
    }));
    g.on_t_sub_add(|t| act(|app, u| {
        let Some((l, id)) = cur(u) else { return };
        app.add_subtask(&l, &id, &t);
    }));
    g.on_t_sub_toggle(|sid| act(|app, u| {
        let Some((l, _)) = cur(u) else { return };
        if let Some(tk) = task_of(app, &l, &sid) {
            app.toggle_done(&l, &tk);
        }
    }));
    g.on_t_sub_delete(|sid| act(|app, u| {
        let Some((list, parent)) = cur(u) else { return };
        let sid = str_(&sid);
        if !app.subtasks(&list, &parent).iter().any(|sub| s(&sub["id"]) == sid) { return; }
        if let Some(task) = task_of(app, &list, &sid) { app.remove_subtask(&list, &parent, &task); }
    }));
    g.on_t_time_set(|t| act(|app, u| { if let Some((l, id)) = cur(u) { time_set(app, &l, &id, &str_(&t)); } }));
    // те же поля в раскрытой строке конвейера (п.42)
    g.on_w_time(|l, id, t| act(|app, _| time_set(app, &l, &id, &str_(&t))));
    g.on_w_date(|l, id| act(|app, u| { u.dp = super::datetime::open(app, &l, &id).map(|d| super::datetime::Dp { drop: "pipe", ..d }); }));
    g.on_w_remind(|_, id, m| act(|app, _| remind_toggle(app, &id, &m)));
    g.on_t_remind(|m| act(|app, u| {
        let Some((_, id)) = cur(u) else { return };
        remind_toggle(app, &id, &m);
    }));
    g.on_t_repeat(|e| act(|app, u| {
        let Some((_, id)) = cur(u) else { return };
        app.set_task(&id, json!({"repeat": if e.is_empty() { Value::Null } else { json!({"every": str_(&e)}) }}));
    }));
    g.on_t_move(|to| act(|app, u| {
        let Some((l, id)) = cur(u) else { return };
        if to.as_str() == l {
            return;
        }
        if let Some(tk) = task_of(app, &l, &id) {
            if let Some(nid) = app.move_to_list(&l, &tk, &to) {
                u.task = Some((str_(&to), nid));
                app.say(t!("Перенесено в «{}»", app.list_name(&to)));
            }
        }
    }));
    g.on_t_delete(|| act(|app, u| {
        let Some((l, id)) = u.task.take() else { return };
        if let Some(tk) = task_of(app, &l, &id) {
            app.remove(&l, &tk);
        }
    }));
    g.on_t_dup(|| act(|app, u| {
        let Some((l, id)) = cur(u) else { return };
        if let Some(tk) = task_of(app, &l, &id) {
            app.duplicate(&l, &tk);
        }
    }));

    // ---------- Создать ----------
    g.on_create(|t| act(|_, u| {
        let kind = if u.tab == 3 { 2 } else { 0 };
        u.create = Some(Create { text: str_(&t), kind, cur: cur_list(u), ..Default::default() });
    }));
    g.on_c_close(|| act(|_, u| u.create = None));
    g.on_c_changed(|t| act(|_, u| if let Some(c) = u.create.as_mut() { c.text = str_(&t) }));
    g.on_c_tok_off(|k| act(|_, u| if let Some(c) = u.create.as_mut() {
        let k = str_(&k);
        // «×» у срока, приоритета, повтора: сначала снимаем выбранное кнопкой, потом возвращаем кусок в название
        let manual = match k.as_str() { "when" => c.m.when.take().is_some(), "prio" => c.m.prio.take().is_some(), "repeat" => c.m.repeat.take().is_some(), _ => false };
        if !manual && !c.m.off.contains(&k) { c.m.off.push(k); }
    }));
    g.on_c_quick_set(|id| act(|_, u| if let Some(c) = u.create.as_mut() {
        let x = super::dialogs::resolved(c);
        c.m.when = sputnik_core::compose::pick_quick(&id, &x["slot"], sputnik_core::habits::now().date());
    }));
    g.on_c_pick_date(|| act(|_, u| if let Some(c) = u.create.as_ref() {
        let x = super::dialogs::resolved(c);
        u.dp = Some(super::datetime::for_create(&x, c.kind));
    }));
    g.on_c_prio_set(|n| act(|_, u| if let Some(c) = u.create.as_mut() { c.m.prio = Some(n as i64) }));
    g.on_c_rep_set(|r| act(|_, u| if let Some(c) = u.create.as_mut() {
        c.m.repeat = Some(if r.is_empty() { Value::Null } else { json!({"every": str_(&r)}) });
    }));
    g.on_c_notes_set(|t| act(|_, u| if let Some(c) = u.create.as_mut() { c.notes = str_(&t) }));
    g.on_c_kind_set(|k| act(|_, u| if let Some(c) = u.create.as_mut().filter(|c| c.birthday.is_none() && c.event.is_none()) { c.kind = k; c.remind = None; c.popen.clear(); }));
    g.on_c_dest_set(|d| act(|_, u| if let Some(c) = u.create.as_mut() { c.dest = Some(str_(&d)); c.labels.clear(); c.who = None; c.watcher = None; }));
    g.on_c_end_day_set(|v| act(|_,u| if let Some(c) = &mut u.create { c.end_day = str_(&v); }));
    g.on_c_dur_set(|d| act(|_, u| if let Some(c) = u.create.as_mut() {
        let x = super::dialogs::resolved(c);
        c.dur = d.parse().unwrap_or(60);
        let st = x["slot"]["s"].as_str().unwrap_or("09:00");
        let slot = (c.dur > 0).then(|| (st.to_owned(),cr::add_min(st,c.dur)));
        if c.dur > 0 { c.end_day.clear(); }
        c.m.when = Some(sputnik_core::compose::Picked {day:Some(text(&x["day"])),slot});
    }));
    g.on_c_remind(|m| act(|app, u| {
        let Some(c) = u.create.as_mut() else { return };
        let m: i64 = m.parse().unwrap_or(0);
        let mut mins = c.remind.clone().unwrap_or_else(|| default_mins(app, c.kind));
        if let Some(i) = mins.iter().position(|x| *x == m) { mins.remove(i); } else { mins.push(m); }
        c.remind = Some(mins);
    }));
    g.on_c_time_set(|t| act(|_, u| if let Some(c) = u.create.as_mut() {
        let x = super::dialogs::resolved(c);
        let t = str_(&t);
        if c.kind == 1 {
            if t.is_empty() { c.dur = -1; }
            else if c.dur < 1 { c.dur = 60; }
            let end = x["slot"]["e"].as_str().filter(|en| *en > t.as_str() || !c.end_day.is_empty())
                .map(str::to_string).unwrap_or_else(|| cr::add_min(&t,c.dur));
            if !t.is_empty() && c.end_day.is_empty() { c.dur = cr::to_min(&end) - cr::to_min(&t); }
            c.m.when = Some(sputnik_core::compose::Picked {day:Some(text(&x["day"])),slot:(!t.is_empty()).then_some((t,end))});
            return;
        }
        let day = x["day"].as_str().map(|d| d.to_string()).or_else(|| (!t.is_empty()).then(today_s));
        c.m.when = Some(sputnik_core::compose::Picked { day, slot: (!t.is_empty()).then(|| (t.clone(),t)) });
    }));
    g.on_c_strip_set(|d| act(|_, u| if let Some(c) = u.create.as_mut() {
        let x = super::dialogs::resolved(c);
        let slot = x["slot"]["s"].as_str().map(|st| (st.to_string(), x["slot"]["e"].as_str().unwrap_or(st).to_string()));
        c.m.when = Some(sputnik_core::compose::Picked { day: Some(str_(&d)), slot });
        c.cal_step = 0;
    }));
    g.on_c_end_set(|e| act(|_, u| if let Some(c) = u.create.as_mut() {
        let x = super::dialogs::resolved(c);
        let e = str_(&e);
        let st = x["slot"]["s"].as_str().map(str::to_owned).unwrap_or_else(|| cr::from_min((cr::to_min(&e)-60).max(0)));
        if st.is_empty() || e.is_empty() { return; }
        let mut d = sputnik_core::create::to_min(&e) - sputnik_core::create::to_min(&st);
        if d <= 0 && c.end_day.is_empty() {
            if let Some(date) = x["day"].as_str().and_then(sputnik_core::dates::parse_ymd) {
                c.end_day = (date + chrono::Duration::days(1)).format("%d.%m.%Y").to_string();
            }
        }
        if d <= 0 { d += 1440; }
        c.dur = d;
        let day = x["day"].as_str().map(|v| v.to_string());
        c.m.when = Some(sputnik_core::compose::Picked { day, slot: Some((st, e)) });
    }));
    g.on_c_tnorm(|raw, cur| {
        let now = chrono::Local::now().format("%H:%M").to_string();
        ss(sputnik_core::compose::time_input(&raw, &cur, &now).unwrap_or_default())
    });
    g.on_c_cal_step(|k| act(|_, u| if let Some(c) = u.create.as_mut() { c.cal_step += k }));
    g.on_c_prop(|k| act(|_, u| if let Some(c) = u.create.as_mut() {
        let k = str_(&k);
        c.popen = if c.popen == k || ["color", "image"].contains(&k.as_str()) { String::new() } else { k };
    }));
    g.on_c_prop_set(|k, v| act(|app, u| {
        let Some(c) = u.create.as_mut() else { return };
        let v = str_(&v);
        match k.as_str() {
            "space" if !app.native && c.event.is_none() && c.birthday.is_none() => {
                if !app.space_names().iter().any(|(id,_)| *id == v) { return; }
                c.space = Some(v);
                c.dest = None;
                c.cur = None;
                c.col = None;
                c.who = None;
                c.watcher = None;
                c.event_sphere.clear();
                c.labels.clear();
            }
            "list" => { c.dest = Some(v); c.col = None; c.labels.clear(); c.who = None; c.watcher = None; }
            "col" => c.col = Some(v),
            "who" | "watcher" if c.kind == 0 => {
                let (dest, _) = super::dialogs::with_destination(app,c,|app| dest_of(app,c));
                let Some(cal) = sputnik_core::sharedcore::list_key(&dest).and_then(|key| app.shared.cal_of_list(Some(key))) else { return };
                if !v.is_empty() && !app.shared.people(&cal).iter().any(|p| p["email"] == v && p["joined"] == true) { return; }
                if k.as_str() == "who" { c.who = Some(v); } else { c.watcher = Some(v); }
            }
            "prio" => c.m.prio = Some(v.parse().unwrap_or(0)),
            "repeat" => c.m.repeat = Some(if v.is_empty() { Value::Null } else { json!({"every": v}) }),
            "remind" => {
                let m: i64 = v.parse().unwrap_or(0);
                let mut mins = c.remind.clone().unwrap_or_else(|| default_mins(app, c.kind));
                if let Some(i) = mins.iter().position(|x| *x == m) { mins.remove(i); } else { mins.push(m); }
                c.remind = Some(mins);
                return; // несколько напоминаний — список остаётся открытым
            }
            _ => {}
        }
        c.popen.clear();
    }));
    // ---------- Окно «Создать»: событие / привычка / день рождения ----------
    g.on_c_place_set(|t| act(|_, u| if let Some(c) = u.create.as_mut() { c.place = str_(&t) }));
    g.on_c_year_set(|t| act(|_, u| if let Some(c) = u.create.as_mut() { c.year = str_(&t) }));
    g.on_c_gift_set(|n| act(|_, u| if let Some(c) = u.create.as_mut() {
        c.gift = Some(str_(&n).parse().unwrap_or(7));
    }));
    g.on_c_hfreq_set(|k| act(|_, u| if let Some(c) = u.create.as_mut() {
        let f = cr::habit_freq_of(&cr::parse_habit(&c.text, &c.m.off_json()), &c.hfreq);
        c.hfreq = match k.as_str() {
            "weekdays" => json!({"freq": "days", "days": [0, 1, 2, 3, 4]}),
            "days" => json!({"freq": "days", "custom": true, "days": if matches!(s(&f["kind"]), "days" | "weekdays") { f["days"].clone() } else { json!([0, 1, 2, 3, 4]) }}),
            "week" => json!({"freq": "week", "perWeek": if s(&f["kind"]) == "week" { f["perWeek"].as_i64().unwrap_or(3).max(2) } else { 3 }}),
            _ => json!({"freq": "daily"}),
        };
    }));
    g.on_c_hday(|i| act(|_, u| if let Some(c) = u.create.as_mut() {
        let f = cr::habit_freq_of(&cr::parse_habit(&c.text, &c.m.off_json()), &c.hfreq);
        let mut d: Vec<i64> = if matches!(s(&f["kind"]), "days" | "weekdays") {
            f["days"].as_array().map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default()
        } else {
            vec![0, 1, 2, 3, 4]
        };
        match d.iter().position(|x| *x == i as i64) {
            Some(p) if d.len() > 1 => { d.remove(p); }
            Some(_) => {}
            None => { d.push(i as i64); d.sort_unstable(); }
        }
        c.hfreq = json!({"freq": "days", "custom": true, "days": d});
    }));
    g.on_c_hper_set(|n| act(|_, u| if let Some(c) = u.create.as_mut() {
        c.hfreq = json!({"freq": "week", "perWeek": str_(&n).parse::<i64>().unwrap_or(3).clamp(1, 6)});
    }));
    g.on_c_hpart_set(|p| act(|_, u| if let Some(c) = u.create.as_mut() {
        c.hpart = str_(&p);
        c.hwin = None; // часть дня сбрасывает своё окно
    }));
    g.on_c_hwin_s_set(|t| act(|_, u| if let Some(c) = u.create.as_mut() {
        let (_, en) = habit_win_base(c);
        let st = str_(&t);
        // конец раньше начала — пододвигаем: окно не короче часа
        let en = if cr::to_min(&en) <= cr::to_min(&st) { cr::from_min((cr::to_min(&st) + 60).min(1439)) } else { en };
        c.hwin = Some((st, en));
    }));
    g.on_c_hwin_e_set(|t| act(|_, u| if let Some(c) = u.create.as_mut() {
        let (st, _) = habit_win_base(c);
        let en = str_(&t);
        let st = if cr::to_min(&st) >= cr::to_min(&en) { cr::from_min((cr::to_min(&en) - 60).max(0)) } else { st };
        c.hwin = Some((st, en));
    }));
    g.on_c_hicon(|t| act(|_, u| if let Some(c) = u.create.as_mut() {
        let t = str_(&t);
        c.hicon = if c.hicon == t { String::new() } else { t };
    }));
    g.on_c_sub_add(|t| act(|_, u| if let Some(c) = u.create.as_mut() {
        let t = str_(&t);
        if !t.trim().is_empty() { c.subs.push(t.trim().to_string()); }
    }));
    g.on_c_sub_del(|i| act(|_, u| if let Some(c) = u.create.as_mut() {
        if (i as usize) < c.subs.len() { c.subs.remove(i as usize); }
    }));
    g.on_c_label_toggle(|id| act(|app, u| if let Some(c) = u.create.as_mut() {
        let id = str_(&id);
        let (dest, _) = super::dialogs::with_destination(app,c,|app| dest_of(app,c));
        if !a(&app.board(&dest)["labels"]).iter().any(|label| s(&label["id"]) == id) { return; }
        if let Some(i) = c.labels.iter().position(|label| label == &id) { c.labels.remove(i); }
        else { c.labels.push(id); }
    }));
    // Клик мимо окна «Создать»: набранное создаётся, если его можно создать, окно закрывается в любом случае.
    g.on_c_dismiss(|t| act(|app, u| {
        if let Some(mut c) = u.create.take() {
            c.text = str_(&t);
            if c.birthday.is_none() && c.event.is_none() && !c.text.trim().is_empty() && !submit(app, &c) {
                u.create = Some(c);
            }
        }
    }));
    g.on_c_submit(|t, more| act(|app, u| {
        let Some(mut c) = u.create.clone() else { return };
        c.text = str_(&t);
        if submit(app, &c) {
            if more && c.birthday.is_none() && c.event.is_none() {
                // «и ещё»: список и срок остаются, остальное — с чистого листа
                c.text.clear();
                c.notes.clear();
                c.subs.clear();
                c.plan = Value::Null;
                c.who = None;
                c.watcher = None;
                c.popen.clear();
                c.place.clear();
                c.year.clear();
                c.hfreq = Value::Null;
                c.hpart.clear();
                c.hwin = None;
                c.hicon.clear();
                c.gift = None;
                let when = c.m.when.take();
                c.m = Default::default();
                c.m.when = when;
                u.create = Some(c);
            } else {
                u.create = None;
            }
        }
    }));

    // ---------- Поиск ----------
    g.on_search_open_set(|b| act(|_, u| {
        u.search = b.then(String::new);
        u.found = if b { commands("") } else { Vec::new() };
    }));
    g.on_search(|q| act(|app, u| {
        u.search = Some(str_(&q));
        u.found = find(app, &q, u.tab == 4);
    }));
    g.on_search_go(|i| act(|app, u| {
        let found = std::mem::take(&mut u.found);
        if let Some(x) = found.get(i.max(0) as usize) {
            u.search = None;
            (x.1)(app, u);
        }
    }));

    // ---------- Настройки ----------
    g.on_set_toggle(|sec, id| act(|app, _| {
        let id = str_(&id);
        match sec.as_str() {
            key @ ("typingMotion" | "accentBySpace" | "hideDay" | "hideTree" | "hideLinks") =>
                app.set_setting(key, json!(id == "on")),
            "sphereView" => {
                app.set_setting("sphereOrbit", json!(id == "orbit"));
            }
            "start" => app.set_setting("start", json!(id)),
            // «Куда слать»: notify — Windows, tgRemind — Telegram
            "flag" if id == "notify" || id == "tgRemind" => {
                let on = app.layer["settings"][id.as_str()]["v"] != false;
                app.set_setting(&id, json!(!on));
                if id == "tgRemind" {
                    app.bot_sync();
                }
            }
            "list" => {
                let hid = app.ll(&id)["hidden"] == true;
                app.set_list_field(&id, json!({"hidden": !hid}));
            }
            "cal" => {
                let shown = app.calendars.iter().find(|c| c["id"] == id.as_str()).map(|c| app.cal_shown(c)).unwrap_or(true);
                app.touch("cals", &id, json!({"hidden": shown}));
                app.refresh();
            }
            s if s == "remind" || s.starts_with("remind-") => {
                let kind = if s == "remind" { "task" } else { &s["remind-".len()..] };
                let m: i64 = id.parse().unwrap_or(60);
                let mut r = app.layer["settings"]["remind"].clone();
                if !r.is_object() {
                    r = json!({});
                }
                let cur: Vec<i64> = a(&sputnik_core::reminders::default_mins(&app.layer["settings"], kind)).iter().filter_map(|x| x.as_i64()).collect();
                r[kind] = json!(sputnik_core::reminders::toggle_min(&cur, m));
                r.as_object_mut().unwrap().shift_remove("t");
                app.touch("settings", "remind", r);
            }
            "hour" => {
                app.set_setting("remindHour", json!(id));
                sputnik_core::reminders::set_default_time(Some(&id));
            }
            _ => {}
        }
    }));
    // акцент и анимации применяются сразу к токенам G и сохраняются
    g.on_accent_set(move |id| {
        let i: i64 = id.parse().unwrap_or(0);
        act(|app, _| app.set_setting("accent", json!(i)));
    });
    let ww = w.as_weak();
    g.on_anim_set(move |id| {
        let i: i64 = id.parse().unwrap_or(0);
        act(|app, _| app.set_setting("anim", json!(i)));
        if let Some(w) = ww.upgrade() { settings::apply_anim(&w, i); }
    });
    g.on_lang_set(|id| act(|app, _| {
        app.set_setting("lang", json!(str_(&id)));
        settings::apply_lang(app);
    }));
    g.on_tab_move(|from, to| act(|app, _| {
        let mut v = settings::tab_order(app);
        if from >= 0 && to >= 0 && (from as usize) < v.len() && (to as usize) < v.len() {
            let x = v.remove(from as usize);
            v.insert(to as usize, x);
            app.set_setting("tabOrder", json!(v));
        }
    }));
    g.on_set_find(|q| act(|_, u| u.set_q = str_(&q)));
    g.on_bot_link(|c| act(|app, _| app.bot_link(&c)));
    g.on_bot_test(|| act(|app, _| app.bot_test()));
    g.on_bot_unlink(|| act(|app, u| ask(u, t!("Отключить Telegram? Напоминания перестанут приходить."), t!("Отключить"), |app, _| app.bot_unlink())));
    g.on_sign_out(|| act(|_, u| ask(u, t!("Выйти из аккаунта на этом компьютере? Правки, которые ещё не ушли, останутся в очереди."), t!("Выйти"), |app, _| app.sign_out())));
    g.on_cloud_open(|| act(|app, _| { if app.team.busy { return; } app.team.disconnect(); if let Err(e) = crate::cloud::launch() { app.say(e); } }));
    super::recovery::wire_controls(&g);
    g.on_open_backups(|| act(|_, _| {
        let _ = open::that(crate::data::store::own("backups"));
    }));
    g.on_notes_root_set(|p| act(|app, u| {
        let p = p.trim().to_string();
        set_notes_root(app, u, if p.is_empty() { None } else { Some(p) });
    }));


    // ---------- Знания ----------
    g.on_note_search(|q| act(|_, u| u.note_q = str_(&q)));
    // заметка из списка открывается и поверх графа
    g.on_note_open(|p| act(|app, u| { u.tab = 4; u.note_graph = false; open_note_tab(app, u, &str_(&p)); }));
    // [[ в заметке задачи (п.37): подсказка по «Знаниям» и вставка ссылки
    let ww2 = w.as_weak();
    g.on_link_search(move |t| {
        let Some(w2) = ww2.upgrade() else { return };
        let g = w2.global::<S>();
        let found: Vec<crate::Opt> = match sputnik_core::wikilink::query(t.as_str()) {
            Some(q) => crate::state::peek(|app| app.notes.search(&q).into_iter().take(8).map(|n| crate::Opt { id: ss(n.path.clone()), label: ss(n.title.clone()), hint: ss(""), hue: color(""), on: false }).collect()).unwrap_or_default(),
            None => vec![],
        };
        g.set_link_found(model(found));
    });
    super::notetable::wire(&g);
    g.on_md_rows(|t| {
        // [[ссылка]] показываем акцентом, без скобок
        let re = |l: &str| {
            let mut out = String::new(); let mut rest = l;
            while let Some(a) = rest.find("[[") {
                match rest[a + 2..].find("]]") {
                    Some(b) => { out.push_str(&rest[..a]); let inner = &rest[a + 2..a + 2 + b];
                        let shown = inner.split('|').next_back().unwrap_or(inner);
                        out.push_str(&format!("<font color=\"#{:06X}\">{shown}</font>", super::accent_hex())); rest = &rest[a + 4 + b..]; }
                    None => break,
                }
            }
            out.push_str(rest); out
        };
        let body = t.lines().map(re).collect::<Vec<_>>().join("\n");
        model(crate::notes::line_rows(&body).into_iter().map(super::md_row).collect())
    });
    g.on_link_chips(|t| model(crate::state::peek(|app| sputnik_core::wikilink::links(t.as_str()).into_iter().map(|title| {
        let path = app.notes.notes.iter().find(|n| n.title.to_lowercase() == title.to_lowercase()).map(|n| n.path.clone()).unwrap_or_default();
        crate::Opt { id: ss(path), label: ss(title), hint: ss(""), hue: color(""), on: false }
    }).collect()).unwrap_or_default()));
    g.on_pipe_notes_set(|l, id, t| act(move |app, _| {
        if let Some(tk) = task_of(app, &l, &id) { app.set_notes(&l, &tk, &t); }
    }));
    g.on_link_insert(|t, title| ss(sputnik_core::wikilink::insert(t.as_str(), title.as_str())));
    let ww3 = w.as_weak();
    g.on_note_link_q(move |t, at| {
        let Some(w3) = ww3.upgrade() else { return };
        let head = t.as_str().get(..at.max(0) as usize).unwrap_or("");
        let found: Vec<crate::Opt> = match sputnik_core::wikilink::query(head) {
            Some(q) => crate::state::peek(|app| app.notes.search(&q).into_iter().filter(|n| !n.path.starts_with("Шаблоны/")).take(6)
                .map(|n| crate::Opt { id: ss(n.path.clone()), label: ss(n.title.clone()), hint: ss(""), hue: color(""), on: false }).collect()).unwrap_or_default(),
            None => vec![],
        };
        w3.global::<S>().set_link_found(model(found));
    });
    let ww4 = w.as_weak();
    g.on_note_peek_at(move |t, at| {
        let Some(w4) = ww4.upgrade() else { return };
        let g = w4.global::<S>();
        let link = sputnik_core::notefile::link_at(t.as_str(), at.max(0) as usize);
        let (title, sub, rows) = match &link {
            Some(l) => crate::state::peek(|app| super::notefile::peek(app, l)).unwrap_or_default(),
            None => Default::default(),
        };
        g.set_peek_title(ss(title));
        g.set_peek_sub(ss(sub));
        g.set_peek_rows(model(rows));
    });
    g.on_note_link_put(|t, at, title| {
        let at = (at.max(0) as usize).min(t.len());
        let at = if t.is_char_boundary(at) { at } else { t.len() };
        let (head, tail) = t.as_str().split_at(at);
        // «]]», которые редактор мог уже дописать, не удваивать
        let tail = tail.strip_prefix("]]").unwrap_or(tail);
        ss(format!("{}{}", sputnik_core::wikilink::insert(head, title.as_str()), tail))
    });
    g.on_upd_check(|| act(|app, _| app.update_check(true)));
    g.on_upd_channel_set(|channel| act(|app, _| {
        if matches!(app.update.phase, crate::state::update::Phase::Downloading | crate::state::update::Phase::Installing) { return; }
        let channel = if str_(&channel) == "beta" { "beta" } else { "main" };
        if app.setting("updateChannel").as_str() == Some(channel) { return; }
        app.set_setting("updateChannel", json!(channel));
        app.update.request_id = app.update.request_id.wrapping_add(1);
        app.update.phase = crate::state::update::Phase::Idle;
        app.update.version.clear();
        app.update.notes = serde_json::Value::Null;
        app.update.url.clear();
        app.update.sig.clear();
        app.update.gz = false;
        app.update.checked = None;
        app.update.popped.clear();
        app.update_check(true);
    }));
    g.on_upd_install(|| act(|app, _| app.update_install()));
    g.on_upd_later(|| act(|app, _| app.update.open = false));
    g.on_upd_toggle(|| act(|app, _| app.update.open = !app.update.open));
    g.on_upd_cancel(|| act(|app, _| app.update_cancel()));
    g.on_note_graph_set(|v| act(|_, u| u.note_graph = v));
    // переключатель «Заметки · Граф»
    g.on_note_mode(|m| act(|app, u| match m {
        0 => u.note_graph = false,
        _ => { u.graph_sel.clear(); u.note_graph = true; }
    }));
    g.on_note_sort_set(|i| act(|_, u| u.note_sort = i));
    g.on_panel_size(|panel, width| act(|app, _| {
        let key = match panel.as_str() {
            "side" => return app.set_setting("sideWidth", json!(width.round().clamp(180., 460.))),
            "day" => "dayWidth",
            "links" => "linksWidth",
            _ => return,
        };
        app.set_setting(key, json!(width.round().clamp(260., 480.)));
    }));
    g.on_note_sidebar_set(|width| act(|app, u| {
        u.note_sidebar_width = width.clamp(180.0, 640.0);
        if let Err(e) = crate::data::store::write_json("note-layout.json", &json!({"sidebar_width": u.note_sidebar_width})) {
            app.say(t!("Ширина панели не сохранилась: {}", e));
        }
    }));
    g.on_note_drop(|source, target, kind, after| act(|app, u| {
        super::notes::drop_note(app, u, source.as_str(), target.as_str(), kind.as_str(), after);
    }));
    g.on_note_retitle(|t| act(|app, u| {
        let p = u.note_path.clone();
        if !p.is_empty() {
            super::notefile::rename(app, u, &p, &super::notefile::clean(&t));
        }
    }));
    g.on_graph_tick(super::graph_frame);
    g.on_graph_rebuild(|| act(|app, _| app.notes.graph_rebuild()));
    g.on_graph_hold(|id, x, y| super::graph_hold(id.as_str(), x as f64, y as f64));
    g.on_note_fold(|d| act(|_, u| {
        let d = str_(&d);
        if let Some(i) = u.note_fold.iter().position(|x| *x == d) { u.note_fold.remove(i); } else { u.note_fold.push(d); }
    }));
    g.on_graph_pick(|id| act(|_, u| u.graph_sel = str_(&id)));
    g.on_graph_hover(|id| act(|_, u| u.graph_hover = str_(&id)));
    g.on_graph_search(|q| act(|_, u| u.graph_q = str_(&q)));
    g.on_graph_local_set(|v| act(|_, u| u.graph_local = v));
    g.on_graph_group(|f| act(|_, u| {
        let f = str_(&f);
        if let Some(i) = u.graph_hide.iter().position(|x| *x == f) { u.graph_hide.remove(i); } else { u.graph_hide.push(f); }
    }));
    g.on_graph_show_set(|i| act(|app, u| {
        let o = &mut app.notes.graph_opts;
        match i {
            0 => o.tags = !o.tags,
            1 => o.files = !o.files,
            2 => { u.graph_no_lonely = !u.graph_no_lonely; return; }
            _ => o.missing = !o.missing,
        }
        app.notes.relayout(); if let Some(sm) = app.notes.sim.as_mut() { sm.reheat(0.5); }
    }));
    g.on_graph_force(|i, v| act(|app, _| {
        let f = &mut app.notes.graph_opts.forces;
        let v = (v as f64).clamp(0.0, 1.0);
        match i { 0 => f.repel = v, 1 => f.dist = v, _ => f.grav = v }
        app.notes.relayout(); if let Some(sm) = app.notes.sim.as_mut() { sm.reheat(0.5); }
    }));
    super::companion::wire(&g);
    super::palettes::wire(&g);
    super::taskref::wire(&g);
    g.on_note_tab_open(|p| act(|app, u| open_note_tab(app, u, &str_(&p))));
    g.on_note_tab_close(|p| act(|app, u| {
        let p = str_(&p);
        if u.note_path == p {
            save_draft(app, u);
        }
        u.note_tabs.retain(|t| t != &p);
        if u.note_path == p {
            u.note_path = u.note_tabs.last().cloned().unwrap_or_default();
            u.note_dirty = false;
        }
    }));
    g.on_note_line_set(|i, t| act(|app, u| note_set_lines(app, u, i as usize, &str_(&t), 1)));
    g.on_note_image_paste(|i, t, a, b| {
        let mut handled = false;
        act(|app, u| {
            match super::attachments::paste_image(app, false) {
                Ok(Some(path)) => {
                    let source = t.as_str();
                    let start = (a.min(b).max(0) as usize).min(source.len());
                    let end = (a.max(b).max(0) as usize).min(source.len());
                    if let (Some(before), Some(after)) = (source.get(..start), source.get(end..)) {
                        let before_break = if before.is_empty() { "" } else { "\n" };
                        let after_break = if after.is_empty() { "" } else { "\n" };
                        let replacement = format!("{before}{before_break}![[{path}]]{after_break}{after}");
                        note_set_lines(app, u, i.max(0) as usize, &replacement, 1);
                        save_draft(app, u);
                        handled = true;
                    }
                }
                Ok(None) => {}
                Err(e) => { app.say(t!("Картинка не вставилась: {}", e)); handled = true; }
            }
        });
        handled
    });
    g.on_note_commit(|| act(|app, u| save_draft(app, u)));
    g.on_note_undo(|redo| act(|app, u| note_undo(app, u, redo)));
    super::canvas::wire(&g);
    super::calweek::wire(&g);
    g.on_note_hit(|i, at, ctrl| {
        let mut caret = 0;
        act(|app, u| {
            let body = note_text(app, u);
            match crate::notes::line_hit(&body, i.max(0) as usize, at.max(0) as usize) {
                Ok(c) => caret = c as i32,
                // клик по ссылке — переход, Ctrl+клик — курсор в неё, чтобы поправить
                Err(_) if ctrl => caret = crate::notes::line_caret(&body, i.max(0) as usize, at.max(0) as usize) as i32,
                Err(link) => {
                    caret = -1;
                    if link.contains("://") {
                        let _ = open::that(&link);
                    } else {
                        let title = link.split('#').next().unwrap_or("").trim().to_string();
                        match app.notes.find(&title).map(|n0| n0.path.clone()) {
                            Some(p) => open_note_tab(app, u, &p),
                            None => new_note(app, u, &title),
                        }
                    }
                }
            }
        });
        caret
    });
    g.on_note_col(|_from, t, byte, to| {
        crate::state::peek(|app| super::UI.with(|u| {
            let body = note_text(app, &u.borrow());
            let rows = crate::notes::line_rows(&body);
            let Some(r) = rows.get(to.max(0) as usize) else { return 0 };
            // колонка — по видимому тексту: значки «- », «## » не считаются
            let from_pre = crate::notes::line_rows(t.as_str()).first().map_or(0, |x| x.pre);
            let b = (byte.max(0) as usize).saturating_sub(from_pre);
            let to_pre = if r.kind == "empty" { 0 } else { r.pre.min(r.raw.len()) };
            (to_pre + sputnik_core::mdline::same_col(&t.as_str()[from_pre.min(t.len())..], b, &r.raw[to_pre..])) as i32
        })).unwrap_or(-1)
    });
    g.on_byte_len(|t| t.len() as i32);
    g.on_ed_shortcut(|key, ctrl, shift, alt| ss(sputnik_core::edcmd::shortcut(&key, ctrl, shift, alt)));
    g.on_ed_apply(|t, a, b, c| {
        let (t2, a2, b2) = sputnik_core::edcmd::apply(&t, a.max(0) as usize, b.max(0) as usize, &c);
        crate::EdOut { text: ss(t2), a: a2 as i32, b: b2 as i32 }
    });
    g.on_ed_apply_document(|t, a, b, c| {
        let body = t.as_str();
        let (a, b) = (a.max(0) as usize, b.max(0) as usize);
        let paragraph = matches!(c.as_str(), "h1" | "h2" | "h3" | "p" | "li" | "ol" | "todo" | "quote");
        let (result, start, end) = if paragraph {
            let caret = a.min(b).min(body.len());
            let start = body[..caret].rfind('\n').map_or(0, |i| i + 1);
            let end = body[caret..].find('\n').map_or(body.len(), |i| caret + i);
            let (line, x, y) = sputnik_core::edcmd::apply(&body[start..end], a.saturating_sub(start), b.saturating_sub(start), &c);
            (format!("{}{}{}", &body[..start], line, &body[end..]), start + x, start + y)
        } else {
            sputnik_core::edcmd::apply(body, a, b, &c)
        };
        crate::EdOut { text: ss(result), a: start as i32, b: end as i32 }
    });
    g.on_ed_sel(|t, a, b| {
        let (a, b) = ((a.min(b).max(0) as usize).min(t.len()), (a.max(b).max(0) as usize).min(t.len()));
        ss(t.get(a..b).unwrap_or("").to_string())
    });
    g.on_note_todo(|i| act(|app, u| {
        let body = note_text(app, u);
        if let Some(r) = crate::notes::line_rows(&body).get(i.max(0) as usize) {
            let t = crate::notes::toggle_todo(&r.raw);
            note_set_lines(app, u, i as usize, &t, 1);
            save_draft(app, u);
        }
    }));
    g.on_note_line_split(|i, t, at| {
        let mut caret = 0;
        act(|app, u| {
            let (lines, c) = sputnik_core::mdedit::split(&str_(&t), at.max(0) as usize);
            note_set_lines(app, u, i as usize, &lines, 1);
            caret = c as i32;
        });
        caret
    });
    g.on_note_line_join(|i| {
        let mut caret = 0;
        act(|app, u| {
            if i <= 0 { return; }
            let body = note_text(app, u);
            let ls = crate::notes::line_blocks(&body);
            let (Some(p), Some(c)) = (ls.get(i as usize - 1), ls.get(i as usize)) else { return };
            caret = p.1.len() as i32;
            note_set_lines(app, u, i as usize - 1, &format!("{}{}", p.1, c.1), 2);
        });
        caret
    });
    g.on_notes_pick(|| act(|app, u| {
        if let Some(dir) = rfd::FileDialog::new().set_title(t!("Папка заметок")).pick_folder() {
            set_notes_root(app, u, Some(dir.to_string_lossy().to_string()));
        }
    }));

    g.on_graph_open(|p, t| act(|app, u| {
        u.note_graph = false;
        u.graph_sel.clear();
        if p.is_empty() { new_note(app, u, &t) } else { open_note_tab(app, u, &str_(&p)); }
    }));
    g.on_note_edited(|t| act(|_, u| {
        u.note_dirty = true;
        u.note_draft = str_(&t);
    }));
    g.on_note_save(|b| act(|app, u| {
        let p = u.note_path.clone();
        match app.notes.save(&p, &b) {
            Ok(()) => {
                u.note_dirty = false;
                app.say(t!("Заметка сохранена"));
            }
            Err(e) => app.say(t!("Не сохранилось: {}", e)),
        }
    }));
    g.on_note_new(|t| act(|_, u| ask_note(u, t.trim())));
    // заметка задачи правится по строкам, как в «Знаниях»: всё считается по её тексту (окно задачи, Конвейер)
    g.on_md_replace(|t, i, line, drop| {
        let parts: Vec<&str> = line.split('\n').collect();
        ss(crate::notes::replace_line(t.as_str(), i.max(0) as usize, &parts, drop.max(0) as usize))
    });
    g.on_md_split(|t, i, line, at| {
        let (lines, c) = sputnik_core::mdedit::split(line.as_str(), at.max(0) as usize);
        let parts: Vec<&str> = lines.split('\n').collect();
        crate::EdOut { text: ss(crate::notes::replace_line(t.as_str(), i.max(0) as usize, &parts, 1)), a: c as i32, b: c as i32 }
    });
    g.on_md_join(|t, i, line| {
        let i = i.max(1) as usize;
        let ls = crate::notes::line_blocks(t.as_str());
        let prev = ls.get(i - 1).map(|p| p.1.clone()).unwrap_or_default();
        let c = prev.len() as i32;
        crate::EdOut { text: ss(crate::notes::replace_line(t.as_str(), i - 1, &[&format!("{prev}{line}")], 2)), a: c, b: c }
    });
    g.on_md_todo(|t, i| {
        let rows = crate::notes::line_rows(t.as_str());
        match rows.get(i.max(0) as usize) {
            Some(r) => ss(crate::notes::replace_line(t.as_str(), i as usize, &[&crate::notes::toggle_todo(&r.raw)], 1)),
            None => t.clone(),
        }
    });
    g.on_md_col(|t, from, byte, to| {
        let rows = crate::notes::line_rows(t.as_str());
        let Some(r) = rows.get(to.max(0) as usize) else { return 0 };
        let from_pre = crate::notes::line_rows(from.as_str()).first().map_or(0, |x| x.pre);
        let b = (byte.max(0) as usize).saturating_sub(from_pre);
        let to_pre = if r.kind == "empty" { 0 } else { r.pre.min(r.raw.len()) };
        (to_pre + sputnik_core::mdline::same_col(&from.as_str()[from_pre.min(from.len())..], b, &r.raw[to_pre..])) as i32
    });
    // клик по тексту строки: курсор в строке (≥ 0) или ссылка — её адрес в `md-link` (тогда -1)
    g.on_md_hit(|t, i, at, ctrl| {
        let body = t.as_str();
        match crate::notes::line_hit(body, i.max(0) as usize, at.max(0) as usize) {
            Ok(c) => c as i32,
            Err(_) if ctrl => crate::notes::line_caret(body, i.max(0) as usize, at.max(0) as usize) as i32,
            Err(link) => {
                MD_LINK.with(|l| *l.borrow_mut() = link);
                -1
            }
        }
    });
    g.on_md_last_link(|| ss(MD_LINK.with(|l| l.borrow().clone())));
    // ссылка из заметки задачи: адрес — в браузере, [[заметка]] — открыть в «Знаниях» (true — окно задачи закрыть)
    g.on_md_open(|t| {
        if t.contains("://") {
            let _ = open::that(t.as_str());
            return false;
        }
        act(|app, u| {
            u.tab = 4;
            u.note_graph = false;
            let title = t.split('#').next().unwrap_or("").trim().to_string();
            match app.notes.find(&title).map(|n0| n0.path.clone()) {
                Some(p) => open_note_tab(app, u, &p),
                None => new_note(app, u, &title),
            }
        });
        true
    });
    // Ctrl+Z / Ctrl+Y в заметке задачи: свой журнал на каждую заметку (ключ — список|задача)
    g.on_md_mark(|k, t| MD_UNDO.with(|m| {
        let mut m = m.borrow_mut();
        let e = m.entry(k.to_string()).or_default();
        if e.0.last().map(|x| x.as_str()) != Some(t.as_str()) {
            e.0.push(t.to_string());
            if e.0.len() > 200 { e.0.remove(0); }
            e.1.clear();
        }
    }));
    g.on_md_undo(|k, t, redo| MD_UNDO.with(|m| {
        let mut m = m.borrow_mut();
        let e = m.entry(k.to_string()).or_default();
        let (from, to) = if redo { (&mut e.1, &mut e.0) } else { (&mut e.0, &mut e.1) };
        match from.pop() {
            Some(x) => { to.push(t.to_string()); ss(x) }
            None => t.clone(),
        }
    }));
    g.on_note_link(|t| act(|app, u| {
        if t.contains("://") {
            let _ = open::that(t.as_str());
            return;
        }
        match app.notes.find(&t).map(|n0| n0.path.clone()) {
            Some(p) => open_note_tab(app, u, &p),
            None => new_note(app, u, &t),
        }
    }));
}

/// Несохранённую правку текущей заметки — сохранить, прежде чем уйти с неё (на другую вкладку,
/// заметку из списка, по ссылке). Иначе правка терялась или, хуже, текст одной заметки попадал в другую.
/// Текст заметки с учётом несохранённой правки.
pub(super) fn note_text(app: &App, u: &Ui) -> String {
    if u.note_dirty { return u.note_draft.clone(); }
    app.notes.notes.iter().find(|x| x.path == u.note_path).map(|x| x.body.clone()).unwrap_or_default()
}

/// Заменить `drop` строк тела, начиная с `i`, на `t` (строки через \n). Пишет в черновик.
pub(super) fn note_set_lines(app: &App, u: &mut Ui, i: usize, t: &str, drop: usize) {
    note_set_parts(app, u, i, &t.split('\n').collect::<Vec<_>>(), drop);
}

/// Строки заметки с `i`-й: `drop` прежних заменяются на `parts` (пусто — просто убрать).
pub(super) fn note_set_parts(app: &App, u: &mut Ui, i: usize, parts: &[&str], drop: usize) {
    if u.note_path.is_empty() { return; }
    let base = note_text(app, u);
    let new = crate::notes::replace_line(&base, i, parts, drop);
    if new != base {
        u.note_undo.push((u.note_path.clone(), base));
        if u.note_undo.len() > 300 { u.note_undo.remove(0); }
        u.note_redo.clear();
        u.note_draft = new;
        u.note_dirty = true;
    }
}

/// Ctrl+Z (redo = false) / Ctrl+Y: вернуть прежний текст открытой заметки и сохранить.
fn note_undo(app: &mut App, u: &mut Ui, redo: bool) {
    let p = u.note_path.clone();
    let (from, to) = if redo { (&mut u.note_redo, &mut u.note_undo) } else { (&mut u.note_undo, &mut u.note_redo) };
    let Some(k) = from.iter().rposition(|(q, _)| *q == p) else { return };
    let (_, text) = from.remove(k);
    let cur = if u.note_dirty { u.note_draft.clone() } else { app.notes.notes.iter().find(|x| x.path == p).map(|x| x.body.clone()).unwrap_or_default() };
    to.push((p, cur));
    u.note_draft = text;
    u.note_dirty = true;
    save_draft(app, u);
}

pub(super) fn save_draft(app: &mut App, u: &mut Ui) {
    canvas::flush_draft(app,u);
    if !u.note_dirty || u.note_path.is_empty() {
        return;
    }
    match app.notes.save(&u.note_path, &u.note_draft) {
        Ok(()) => u.note_dirty = false,
        Err(e) => app.say(t!("Не сохранилось: {}", e)),
    }
}

/// Сменить папку заметок: вкладки прежней папки закрываются.
fn set_notes_root(app: &mut App, u: &mut Ui, p: Option<String>) {
    save_draft(app, u);
    if u.note_dirty {return}
    if super::companion::has_edits(None) {
        app.say(t!("Сохрани правки в отдельных окнах перед сменой папки"));
        return;
    }
    u.cv = None;
    app.notes.root = p.as_ref().map(std::path::PathBuf::from);
    let _ = crate::data::store::write_json("notes.json", &json!({"root": p.unwrap_or_default()}));
    app.notes.rescan();
    app.notes.watch();
    u.note_tabs.clear();
    u.companion.clear();
    u.note_path.clear();
    u.note_dirty = false;
    app.say(t!("Заметок в папке: {}", app.notes.notes.len()));
}

/// Открыть заметку вкладкой: запоминает в списке открытых и делает активной.
pub(super) fn open_note_tab(app: &mut App, u: &mut Ui, path: &str) {
    if path == u.note_path {
        return;
    }
    save_draft(app, u);
    if u.note_dirty {
        return; // не сохранилось — остаёмся на заметке, чтобы правка не пропала
    }
    if !path.is_empty() && !u.note_tabs.iter().any(|t| t == path) {
        u.note_tabs.push(path.to_string());
    }
    u.note_path = path.to_string();
    u.note_dirty = false;
    // папки этой заметки в дереве — раскрыть (остальные не трогаем)
    let mut cur = String::new();
    for part in path.split('/').rev().skip(1).collect::<Vec<_>>().into_iter().rev() {
        cur = if cur.is_empty() { part.to_string() } else { format!("{cur}/{part}") };
        if !u.note_fold.contains(&cur) {
            u.note_fold.push(cur.clone());
        }
    }
    super::canvas::ensure(app, u);
}

fn ask_note(u: &mut Ui, title: &str) {
    u.ask_field = Some(title.to_owned());
    ask(u, t!("Название новой заметки"), t!("Создать"), |app, u| {
        let title = u.answer.trim().to_owned();
        if title.is_empty() { return; }
        u.tab = 4;
        u.note_graph = false;
        u.note_q.clear();
        new_note(app, u, &title);
    });
}

fn new_note(app: &mut App, u: &mut Ui, title: &str) {
    new_note_with(app, u, title, &format!("# {}\n\n", title.trim()));
}

pub(super) fn new_note_with(app: &mut App, u: &mut Ui, title: &str, body: &str) {
    let name: String = title.chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).collect();
    if app.notes.root.is_none() {
        app.notes.root = Some(crate::data::store::own("notes"));
        let _ = std::fs::create_dir_all(crate::data::store::own("notes"));
        app.notes.watch();
    }
    // такой файл уже есть (дважды «+» → «Новая заметка») — не затирать, а взять «Имя 2», «Имя 3»…
    let root = app.notes.root.clone().unwrap_or_default();
    let path = crate::notes::free_name(name.trim(), |p| root.join(p).exists());
    match app.notes.save(&path, body) {
        Ok(()) => {
            app.place_new(format!("n:{path}"),&app.active_space.clone());
            open_note_tab(app, u, &path);
        }
        Err(e) => app.say(t!("Заметка не создалась: {}", e)),
    }
}

/// Окно времени привычки для полей «с … до …»: своё → окно выбранной части дня → из строки → 07:00–09:00.
fn habit_win_base(c: &Create) -> (String, String) {
    if let Some(w) = &c.hwin {
        return w.clone();
    }
    let part = if c.hpart.is_empty() { text(&cr::parse_habit(&c.text, &c.m.off_json())["part"]) } else { c.hpart.clone() };
    let w = hb::part_win(&json!(part));
    match (w["s"].as_str(), w["e"].as_str()) {
        (Some(a), Some(b)) => (a.to_string(), b.to_string()),
        _ => ("07:00".into(), "09:00".into()),
    }
}



/// Создать по виду окна. false — не получилось (окно остаётся).
fn submit(app: &mut App, c: &Create) -> bool {
    if let Some(id) = &c.space {
        if app.native || !app.space_names().iter().any(|(key,_)| key == id) {
            app.say(t!("Выбери пространство"));
            return false;
        }
    }
    super::dialogs::with_destination(app,c,|app| submit_here(app,c))
}

fn submit_here(app: &mut App, c: &Create) -> bool {
    let mins = c.remind.clone().unwrap_or_else(|| default_mins(app, c.kind));
    if c.kind == 2 {
        let h = cr::parse_habit(&c.text, &c.m.off_json());
        let name = text(&h["name"]);
        if name.trim().is_empty() {
            app.say(t!("Напиши название"));
            return false;
        }
        let win = c.hwin.clone().map(|(a, b)| json!({ "s": a, "e": b })).unwrap_or(Value::Null);
        let f = cr::habit_fields(&h, &c.hfreq, &c.hpart, &win, &c.hicon);
        app.add_habit(name.clone(), f, c.notes.trim());
        app.say(t!("Привычка «{}» заведена", name));
        return true;
    }
    let x = super::dialogs::resolved(c);
    let title = text(&x["title"]);
    if title.trim().is_empty() {
        app.say(if c.kind == 3 { t!("Нужно имя: «Мама 12 марта»") } else { t!("Напиши название") });
        return false;
    }
    let slot = x["slot"]["s"].as_str().map(|st| (st.to_string(), x["slot"]["e"].as_str().unwrap_or(st).to_string()));
    match c.kind {
        3 => {
            let Some(day) = x["day"].as_str() else {
                app.say(t!("Нужна дата: «Мама 12 марта» или кнопка «Выбрать…»"));
                return false;
            };
            let year = cr::bday_year(&c.year);
            if !c.year.trim().is_empty() && year.is_none() {
                app.say(t!("Проверь год рождения"));
                return false;
            }
            if let Some(e) = &c.birthday {
                app.edit_birthday(e, &title, day, year, &mins, c.gift.unwrap_or(0), &c.notes);
                return true;
            }
            app.create_birthday(&title, day, year, &mins, c.gift.unwrap_or(7), &c.notes);
            true
        }
        1 => {
            let day = text(&x["day"]);
            let last = if c.end_day.trim().is_empty() { day.clone() }
                else if let Some(last) = sputnik_core::planning::day(&c.end_day) { last }
                else { app.say(t!("Проверьте дату окончания")); return false };
            let (dest,_) = dest_of(app,c);
            app.save_event(c.event.as_ref(),&title,&day,&last,slot,c.notes.trim(),&mins,c.place.trim(),
                &x["repeat"],&dest,&c.labels,&c.event_sphere)
        }
        _ => {
            let (dest, _) = dest_of(app, c);
            if dest.is_empty() {
                app.say(t!("Сначала создай список на «Доске»"));
                return false;
            }
            let p = &x["parsed"];
            let tdy = today_s();
            let from = td::quick_task(p, &tdy, &dest, false);
            let mut patch = if from["layer"].is_object() { from["layer"].clone() } else { json!({}) };
            patch["labels"] = json!(c.labels.iter().filter(|id| a(&app.board(&dest)["labels"]).iter().any(|label| s(&label["id"]) == id.as_str())).collect::<Vec<_>>());
            if dest.starts_with("sh:") {
                if let Some(who) = &c.who { patch["who"] = json!(who); }
                if let Some(watcher) = &c.watcher { patch["watcher"] = json!(watcher); }
            }
            // приоритет и повтор — итоговые (кнопки главнее текста)
            match x["priority"].as_i64().filter(|p| *p > 0) { Some(pr) => patch["priority"] = json!(pr), None => { patch.as_object_mut().map(|o| o.remove("priority")); } }
            match &x["repeat"] { r if r.is_object() => patch["repeat"] = r.clone(), _ => { patch.as_object_mut().map(|o| o.remove("repeat")); } }
            if x["slot"].is_object() {
                patch["slot"] = x["slot"].clone();
            }
            patch["sessions"] = json!(sputnik_core::planning::sessions(&c.plan));
            patch["planDay"] = c.plan["planDay"].clone();
            patch["planTime"] = c.plan["planTime"].clone();
            let due = x["day"].as_str();
            if due.is_some() {
                let r = sputnik_core::reminders::mins_to_rule(&mins.iter().map(|m| json!(m)).collect::<Vec<_>>());
                if !r.is_null() {
                    patch["remind"] = r;
                }
            }
            let col = c.col.clone().filter(|k| app.columns(&dest).first().is_some_and(|f| f.0["id"] != k.as_str()));
            let t0 = app.add_task(&dest, &title, due, patch, col.as_deref(), c.notes.trim());
            for st in &c.subs {
                app.add_subtask(&dest, s(&t0["id"]), st);
            }
            if c.dest.is_some() {
                app.learn_route(&title, &dest, &Value::Null);
            }
            let (l, id) = (dest.clone(), text(&t0["id"]));
            app.say_act(t!("Создано в «{}»", app.list_name(&dest)), t!("Открыть"), Some(Box::new(move |_app: &mut App| {
                ui_now(|u| u.task = Some((l, id)));
            })));
            true
        }
    }
}

/// Название с подсвеченными словами запроса (ё = е, без регистра).
fn mark(title: &str, q: &str) -> slint::StyledText {
    let esc = |x: &str| x.replace('\\', "\\\\").replace(['*', '_', '[', ']', '<', '>', '`', '#'], " ");
    let low: Vec<char> = title.to_lowercase().replace('ё', "е").chars().collect();
    let chars: Vec<char> = title.chars().collect();
    let mut on = vec![false; chars.len()];
    for w in q.to_lowercase().replace('ё', "е").split_whitespace() {
        let wc: Vec<char> = w.chars().collect();
        if wc.is_empty() || wc.len() > low.len() { continue; }
        for i in 0..=low.len() - wc.len() {
            if low[i..i + wc.len()] == wc[..] { for k in i..i + wc.len() { on[k] = true; } }
        }
    }
    let mut md = String::new();
    let mut i = 0;
    while i < chars.len() {
        let st = on[i];
        let mut j = i;
        while j < chars.len() && on[j] == st { j += 1; }
        let part: String = chars[i..j].iter().collect();
        if st { md.push_str(&format!("<font color=\"#{:06X}\">**{}**</font>", super::accent_hex(), esc(&part))); } else { md.push_str(&esc(&part)); }
        i = j;
    }
    slint::StyledText::from_markdown(&md).unwrap_or_else(|_| slint::StyledText::from_plain_text(title))
}

pub(super) type SearchHit = (Found, Box<dyn Fn(&mut App, &mut Ui)>);

/// Команды показывают форму. Даже при пустом запросе Enter не пишет на диск.
fn commands(query: &str) -> Vec<SearchHit> {
    let mut hits: Vec<SearchHit> = Vec::new();
    let needle = search::norm(query);
    let actions: [(&str, fn(&mut Ui)); 6] = [
        (t!("Создать задачу"), |u| start_create(u, 0)),
        (t!("Создать событие"), |u| start_create(u, 1)),
        (t!("Создать привычку"), |u| start_create(u, 2)),
        (t!("Создать день рождения"), |u| start_create(u, 3)),
        (t!("Создать список"), |u| super::spheres::open_list_create(u, "", sputnik_core::templates::BLANK_LIST)),
        (t!("Создать заметку"), |u| ask_note(u, "")),
    ];
    for (title, action) in actions {
        if search::norm(title).contains(&needle) {
            hits.push((Found {
                kind: ss("действие"), title: ss(title), mark: mark(title, query),
                hue: color("accent"), ..Default::default()
            }, Box::new(move |_, u| action(u))));
        }
    }
    if let Some((first, _)) = hits.first_mut() {
        first.head = ss(t!("Действия"));
    }
    hits
}

fn start_create(u: &mut Ui, kind: i32) {
    u.create = Some(Create { kind, cur: cur_list(u), ..Default::default() });
}

/// Поиск: разделы, списки, задачи.
pub fn find(app: &App, q: &str, notes_first: bool) -> Vec<SearchHit> {
    let mut out: Vec<SearchHit> = vec![];
    if q.is_empty() { return commands(""); }
    if q.trim().is_empty() { return out; }
    let nq = search::norm(q);
    // порядок групп по макету G_Search: задачи, заметки, разделы; head — заголовок с числом у первой в группе
    let boards = app.space_boards();
    let mut results = search::find_tasks(q, &boards, &app.tasks, 8);
    let query = q.trim().to_ascii_uppercase();
    if let Some(code) = sputnik_core::taskcodes::normalize(&query) {
        for list in &boards {
            for task in app.tasks_of(s(&list["id"])).iter().filter(|t|App::top(t)) {
                if app.task_code(s(&task["id"])) == code && !results.iter().any(|r| r.task["id"]==task["id"]) {
                    results.insert(0, search::Found { task:task.clone(), list:list.clone(), parent:None, s:0 });
                }
            }
        }
    }
    for f in results {
        let t0 = f.parent.clone().unwrap_or(f.task.clone());
        let (l, id) = (text(&f.list["id"]), text(&t0["id"]));
        let due = super::due_text(&f.task, &app.lt(s(&f.task["id"]))["slot"]).0;
        let code = app.task_code(&id);
        let list_name = text(&f.list["title"]);
        let sub = if code.is_empty() { list_name } else { format!("{code} · {list_name}") };
        out.push((Found { kind: ss("задача"), title: ss(text(&f.task["title"])), sub: ss(sub), list_id: ss(l.clone()), id: ss(id.clone()), head: ss(""),
            mark: mark(&text(&f.task["title"]), q), hue: super::list_hue(app, &l), due: ss(due.to_lowercase()), smark: Default::default() },
            Box::new(move |_, u| u.task = Some((l.clone(), id.clone())))));
    }
    // заметки (G_NotesSearch): во «Знаниях» — первой группой и больше; кусок текста вокруг найденного, папка справа
    let gs = super::graph::groups(app);
    let mut notes: Vec<SearchHit> = vec![];
    let mut found_notes = app.notes.search(q);
    found_notes.retain(|n|app.space_note(&n.path));
    let qn = search::norm(q);
    found_notes.sort_by_key(|n| (!search::norm(&n.title).starts_with(&qn), !search::norm(&n.title).contains(&qn), n.title.to_lowercase()));
    for n0 in found_notes.into_iter().take(if notes_first { 8 } else { 4 }) {
        let p = n0.path.clone();
        let sub = around(&n0.body, q);
        let f = super::notes::folder(&n0.path);
        let top = f.split('/').next().unwrap_or("").to_string();
        let hue = gs.iter().find(|x| x.0 == top).map(|x| x.1).unwrap_or(color("#7C7E88"));
        notes.push((Found { kind: ss("заметка"), title: ss(n0.title.clone()), sub: ss(top), list_id: ss(""), id: ss(""), head: ss(""), mark: mark(&n0.title, q), hue, due: ss(""), smark: mark(&sub, q) },
            Box::new(move |app, u| { u.tab = 4; open_note_tab(app, u, &p); })));
    }
    if notes_first {
        out.splice(0..0, notes);
    } else {
        out.extend(notes);
    }
    for (i, name) in [t!("Сегодня"), t!("Календарь"), t!("Сферы"), t!("Привычки"), t!("Знания"), t!("Настройки")].iter().enumerate() {
        if search::norm(name).starts_with(&nq) {
            out.push((Found { kind: ss("раздел"), title: ss(*name), sub: ss(""), list_id: ss(""), id: ss(""), head: ss(""), mark: mark(name, q), hue: color("accent"), due: ss(""), smark: Default::default() }, Box::new(move |_, u| if i == 5 { u.set_open = true } else { u.tab = i as i32 })));
        }
    }
    for l in app.space_boards() {
        if search::norm(s(&l["title"])).contains(&nq) {
            let id = text(&l["id"]);
            out.push((Found { kind: ss("раздел"), title: ss(t!("Доска · {}", text(&l["title"]))), sub: ss(""), list_id: ss(id.clone()), id: ss(""), head: ss(""), mark: mark(&t!("Доска · {}", text(&l["title"])), q), hue: super::list_hue(app, &id), due: ss(""), smark: Default::default() },
                Box::new(move |_, u| { u.tab = 2; u.board = id.clone(); })));
        }
    }
    let actions = commands(q);
    out.truncate(14 - actions.len());
    out.extend(actions);
    let names = [("задача", t!("Задачи")), ("заметка", t!("Заметки")), ("раздел", t!("Разделы и списки"))];
    for (kind, label) in names {
        let n = out.iter().filter(|(f, _)| f.kind.as_str() == kind).count();
        if let Some((f, _)) = out.iter_mut().find(|(f, _)| f.kind.as_str() == kind) {
            f.head = ss(format!("{label} · {n}"));
        }
    }
    out
}

/// Кусок текста заметки вокруг первого найденного слова («…кейдж чуть больше модели…»), без разметки.
fn around(body: &str, q: &str) -> String {
    let body = crate::notes::body_without_front(body);
    let words: Vec<String> = q.to_lowercase().replace('ё', "е").split_whitespace().map(String::from).collect();
    let line = body.lines().filter(|l| !l.trim_start().starts_with('#')).find(|l| { let ll = l.to_lowercase().replace('ё', "е"); words.iter().any(|w| ll.contains(w.as_str())) })
        .or_else(|| body.lines().find(|l| !l.trim().is_empty() && !l.starts_with('#'))).unwrap_or("");
    let plain = sputnik_core::mdline::plain(line.trim().trim_start_matches(['-', '*', '#', ' '])).text;
    let chars: Vec<char> = plain.chars().collect();
    let low = plain.to_lowercase().replace('ё', "е");
    let at = words.first().and_then(|w| low.find(w.as_str())).map(|b| low[..b].chars().count()).unwrap_or(0);
    let from = at.saturating_sub(18);
    let mut out: String = chars[from..].iter().take(60).collect();
    if from > 0 { out = format!("…{}", out.trim_start()); }
    if chars.len() > from + 60 { out.push('…'); }
    out
}

/// Задача (список угадывается по названию) или событие в основном календаре на день, со временем или без.
pub fn add_on_day(app: &mut App, u:&mut Ui, day: &str, slot: Option<(String, String)>, title: &str, ev: bool) {
    let sphere = u.cal_sphere.as_str();
    if let Some((st,en)) = &slot {
        if sputnik_core::planning::session(day,st,en).is_none() {
            app.say(t!("Проверьте время в календаре"));
            return;
        }
    }
    if ev {
        let dur = slot.as_ref().map(|(a,b)| cr::to_min(b)-cr::to_min(a)).unwrap_or(-1);
        let mut c = Create {kind:1,text:title.into(),dur,event_sphere:sphere.into(),..Default::default()};
        c.m.when = Some(sputnik_core::compose::Picked {day:Some(day.into()),slot});
        u.create = Some(c);
    } else {
        let r = route::route(title, &app.space_boards(), &app.layer, &app.tasks, None, crate::state::now_ms());
        let accepts=|id:&str| sphere.is_empty() || app.sphere_of(id).as_deref().unwrap_or(":none")==sphere;
        let Some(dest)=r.iter().map(|x|text(&x["listId"])).find(|id|accepts(id)).or_else(||app.space_boards().iter().map(|l|text(&l["id"])).find(|id|accepts(id))) else {app.say(t!("Сначала создай список в этой сфере"));return};
        let mut patch = json!({});
        if let Some((st, en)) = slot {
            patch["sessions"] = json!([{"day":day,"s":st,"e":en}]);
        } else { patch["planDay"] = json!(day);
        }
        let rr = sputnik_core::reminders::default_rule(app.settings());
        if !rr.is_null() {
            patch["remind"] = rr;
        }
        app.add_task(&dest, title, None, patch, None, "");
        app.say(t!("Задача на {} → {}", sputnik_core::calendar::when_label(day), app.list_name(&dest)));
    }
}

/// Список, в котором сейчас находится человек: открытая доска (на других разделах — нет).
fn cur_list(u: &Ui) -> Option<String> {
    (u.tab == 2 && !u.board.is_empty()).then(|| u.board.clone())
}

thread_local! {
    /// Ссылка, по которой кликнули в заметке задачи (`md-hit` вернул -1).
    static MD_LINK: RefCell<String> = const { RefCell::new(String::new()) };
    /// Журнал правок заметок задач: ключ → (назад, вперёд).
    static MD_UNDO: RefCell<std::collections::HashMap<String, (Vec<String>, Vec<String>)>> = RefCell::new(Default::default());
}

#[test]
fn kanban_keyboard_roundtrip() {
    use slint::platform::{software_renderer::*, Key, Platform, WindowAdapter, WindowEvent};
    use slint::Model;
    use std::rc::Rc;
    // Slint's platform and the demo profile must stay local to this test.
    if std::env::var_os("SPUTNIK_TEST_KEYS").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("kanban_keyboard_roundtrip")
            .env("SPUTNIK_TEST_KEYS", "1")
            .env("SPUTNIK_DEMO", "1")
            .env("APPDATA", std::env::temp_dir().join(format!("sputnik-keys-{}", std::process::id())))
            .status().unwrap();
        assert!(status.success());
        return;
    }
    struct TestPlatform(Rc<MinimalSoftwareWindow>);
    impl Platform for TestPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(self.0.clone())
        }
    }
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(TestPlatform(win.clone()))).unwrap();
    let w = AppWindow::new().unwrap();
    WIN.with(|x| *x.borrow_mut() = Some(w.as_weak()));
    wire(&w);
    crate::state::bg::install(App::load(), super::render);
    act(|_, u| {
        u.tab = 2;
        u.board = "game".into();
    });
    w.show().unwrap();
    let g = w.global::<S>();
    let tick = slint::platform::update_timers_and_animations;
    tick();
    g.invoke_card_select("game".into(), "launch".into());
    tick();
    let selected = || g.get_columns().iter().position(|col| {
        col.cards.iter().any(|card| card.sel && card.id == "launch")
    });
    let press = |key: Key| {
        win.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        win.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
        tick();
    };
    assert_eq!(selected(), Some(1));
    press(Key::RightArrow);
    assert_eq!(selected(), Some(2));
    g.set_board_filters_open(true);
    tick();
    press(Key::LeftArrow);
    assert_eq!(selected(), Some(2));
    g.set_board_filters_open(false);
    tick();
    press(Key::LeftArrow);
    assert_eq!(selected(), Some(1));
}

fn set_person(app: &mut App, list: &str, id: &str, field: &str, email: &str) {
    if !list.starts_with("sh:") || (field != "who" && field != "watcher") { return; }
    let Some(cal) = sputnik_core::sharedcore::list_key(list).and_then(|key| app.shared.cal_of_list(Some(key))) else { return };
    if !email.is_empty() && !app.shared.people(&cal).iter().any(|p| p["email"] == email && p["joined"] == true) { return; }
    let value = if email.is_empty() { Value::Null } else { json!(email) };
    app.set_task(id, if field == "who" { json!({"who": value}) } else { json!({"watcher": value}) });
}
