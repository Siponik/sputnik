//! Модели окон: задача, «Создать», поиск.
use super::*;
use crate::{Opt, Sub};
use sputnik_core::{compose as cr2, create as cr, habits as hb, reminders as rem, route, when};

fn label_rich(labels: &[Opt]) -> slint::StyledText {
    let plain = labels.iter().map(|label| label.label.as_str()).collect::<Vec<_>>().join(", ");
    let markup = labels.iter().map(|label| {
        let mut name = String::new();
        for ch in label.label.chars() {
            if "\\`*_[]<>#!-+.()&{}|~".contains(ch) { name.push('\\'); }
            name.push(ch);
        }
        let hue = label.hue.to_argb_u8();
        format!("<font color=\"#{:02X}{:02X}{:02X}\">●</font> {}", hue.red, hue.green, hue.blue, name)
    }).collect::<Vec<_>>().join(", ");
    slint::StyledText::from_markdown(&markup).unwrap_or_else(|_| slint::StyledText::from_plain_text(&plain))
}

/// Состояние окна «Создать».
#[derive(Clone, Default)]
pub struct Create {
    pub kind: i32,
    pub text: String,
    pub dest: Option<String>,
    /// Список, на доске которого открыли окно: он «Куда» по умолчанию.
    pub cur: Option<String>,
    pub cal: Option<String>,
    pub dur: i64,
    pub remind: Option<Vec<i64>>,
    /// Выбранное кнопками: срок, приоритет, повтор, возвращённые в название куски.
    pub m: cr2::Manual,
    pub notes: String,
    /// Этап (колонка доски); None — первая.
    pub col: Option<String>,
    pub subs: Vec<String>,
    pub labels: Vec<String>,
    /// Shared tasks only. None keeps the default assignee (me); Some("") means nobody.
    pub who: Option<String>,
    pub watcher: Option<String>,
    /// Открытый выбор в «Свойствах».
    pub popen: String,
    /// Сдвиг месяца в выпадающем календаре даты.
    pub cal_step: i32,
    /// Событие: место.
    pub place: String,
    /// Привычка: частота кнопками (Null — из строки), часть дня ("" — из строки), своё окно, значок.
    pub hfreq: Value,
    pub hpart: String,
    pub hwin: Option<(String, String)>,
    pub hicon: String,
    /// День рождения: год (строкой, проверяется при создании) и «подарок заранее» в днях (None — за неделю).
    pub year: String,
    pub gift: Option<i64>,
}

/// Итог строки и выбранного руками (название без дат, срок, приоритет, повтор).
pub fn resolved(c: &Create) -> Value {
    cr2::resolve(&c.text, c.kind, &c.m, if c.dur == 0 { 60 } else { c.dur }, hb::now().date())
}

/// «За 15 минут» → «за 15 минут», «В момент начала» → «в начале» (в английском — просто с маленькой буквы).
pub fn lead_lab(l: &str) -> String {
    if sputnik_core::i18n::is_en() {
        let l = sputnik_core::i18n::tr(l);
        let mut ch = l.chars();
        return ch.next().map(|f| f.to_lowercase().collect::<String>() + ch.as_str()).unwrap_or_default();
    }
    l.replace("За ", "за ").replace("В момент начала", "в начале").replace("В день рождения", "в день")
}

/// «5 раз» с формой слова по числу (русские три формы → английские две через .po).
fn pl(n: i64, f: [&str; 3]) -> String {
    format!("{n} {}", sputnik_core::habits::plural(n, f))
}

pub fn opt(id: impl Into<String>, label: impl Into<String>, on: bool) -> Opt {
    Opt { id: ss(id), label: ss(label), hint: ss(""), hue: color("accent"), on }
}

pub fn list_opts(app: &App, cur: &str) -> Vec<Opt> {
    app.board_lists().iter().map(|l| {
        let id = s(&l["id"]);
        let sp = app.sphere_of(id).and_then(|x| app.spheres().into_iter().find(|y| y["id"] == x.as_str())).map(|x| text(&x["name"])).unwrap_or_default();
        Opt { id: ss(id), label: ss(text(&l["title"])), hint: ss(sp), hue: list_hue(app, id), on: id == cur }
    }).collect()
}

/// Минуты напоминаний из правил слоя (только «за N минут»).
/// Напоминания задачи для чипов: hint — порядковый номер среди включённых (видны первые два, остальные — «+N»).
pub fn reminds_of(r: &Value) -> (Vec<Opt>, i32) {
    let mins = lead_mins(r);
    let mut k = 0;
    let v = rem::LEADS.iter().filter(|x| x.0 != 5 && x.0 != 43200).map(|(m, lab)| {
        let on = mins.contains(m);
        let mut o = opt(m.to_string(), lead_lab(lab), on);
        if on { o.hint = ss(k.to_string()); k += 1; }
        o
    }).collect();
    (v, k)
}

/// Время задачи для поля: начало и подпись «12:30–13:30».
pub fn time_of(slot: &Value) -> (String, String) {
    let st = slot["s"].as_str().unwrap_or("");
    let en = slot["e"].as_str().unwrap_or(st);
    (st.to_string(), if st.is_empty() || en == st { st.to_string() } else { format!("{st}–{en}") })
}

pub fn lead_mins(r: &Value) -> Vec<i64> {
    rem::rules_of(r).iter().filter(|x| x["kind"] == "lead").filter_map(|x| x["min"].as_i64()).collect()
}

pub fn render(app: &App, u: &mut Ui, g: &S) {
    // окно задачи
    match u.task.clone().and_then(|(l, id)| app.task(&l, &id).cloned().map(|t0| (l, t0))) {
        Some((l, t0)) => task(app, u, g, &l, &t0),
        None => {
            u.task = None;
            g.set_task_open(false);
        }
    }
    // «Создать»
    match u.create.clone() {
        Some(c) => create(app, &c, g),
        None => g.set_create_open(false),
    }
    // поиск
    g.set_search_open(u.search.is_some());
    g.set_search_q(ss(u.search.clone().unwrap_or_default()));
    g.set_found(model(u.found.iter().map(|x| x.0.clone()).collect()));
}

fn task(app: &App, u: &mut Ui, g: &S, list: &str, t0: &Value) {
    let id = s(&t0["id"]);
    let l = app.lt(id);
    g.set_task_open(true);
    g.set_t_tracks(model(app.task_tracks(list,id).into_iter().filter_map(|(board,key)|{
        let src=app.list_of_task(&key)?;
        let task=app.task(&src,&key)?;
        let shape=app.board(&board);
        let cols=a(&shape["cols"]);
        if cols.is_empty(){return None}
        let mut title=app.list_name(&board);
        if key!=id {title.push_str(" · ");title.push_str(s(&task["title"]));}
        Some(crate::TaskTrack{
            board:ss(&board),task:ss(&key),title:ss(title),
            steps:strings(cols.iter().map(|c|text(&c["name"])).collect()),
            current:app.stage_index(&board,&src,task,cols) as i32
        })
    }).collect()));
    g.set_t_connections(model(super::flow::connections(app,list,t0)));
    super::flow::render(app,u,g,list,&[]);
    g.set_t_list(ss(list));
    g.set_t_pipeline(super::board::view_of(app,list) == "pipe");
    g.set_t_id(ss(id));
    g.set_t_title(ss(text(&t0["title"])));
    g.set_t_notes(ss(text(&t0["notes"])));
    super::notes::sync_task_note(g, false, &format!("{list}|{id}"), &text(&t0["notes"]));
    // блок «Заметки»: заметки по ссылкам [[…]] и по названию задачи (G_NotesSearch, окно задачи)
    let titles: Vec<String> = app.notes.notes.iter().map(|n| n.title.clone()).collect();
    let gs = super::graph::groups(app);
    let mut linked=sputnik_core::wikilink::about(&text(&t0["title"]), &text(&t0["notes"]), &titles);
    let pair=json!([list,id]);
    for (i,note) in app.notes.notes.iter().enumerate(){
        let rec=&app.layer["noteLinks"][&note.path];
        if rec["sphere"].is_string() && app.sphere_of(list).as_deref()==rec["sphere"].as_str() && a(&rec["tasks"]).contains(&pair) && !linked.contains(&i){linked.push(i)}
    }
    g.set_t_note_links(model(linked.into_iter().map(|i| {
        let n = &app.notes.notes[i];
        let f = super::notes::folder(&n.path);
        let top = f.split('/').next().unwrap_or("").to_string();
        crate::Opt { id: ss(n.path.clone()), label: ss(n.title.clone()), hint: ss(f.to_uppercase()), hue: gs.iter().find(|x| x.0 == top).map(|x| x.1).unwrap_or(color("#7C7E88")), on: true }
    }).collect()));
    g.set_t_list_name(ss(app.list_name(list)));
    let day = day10(&t0["due"]);
    let slot = &l["slot"];
    let due_in = match (day.is_empty(), slot["s"].as_str()) {
        (true, _) => String::new(),
        (false, Some(st)) => format!("{} {st}", cr::day_month(&day)),
        (false, None) => cr::day_month(&day),
    };
    g.set_t_due(ss(due_in));
    let (a0, b0) = when::when_text(&day, slot["s"].as_str().map(|x| (x, slot["e"].as_str().unwrap_or(x))), hb::now().date());
    // дата — отдельно, время — в своём поле рядом (G_TaskFull)
    let _ = b0;
    g.set_t_due_label(ss(a0));
    let (st, lab) = time_of(slot);
    g.set_t_time(ss(st));
    g.set_t_time_label(ss(lab));
    g.set_t_prio(n(&l["priority"]).unwrap_or(0.0) as i32);
    let shared = list.starts_with("sh:");
    g.set_t_shared(shared || (app.flags.demo && list=="game"));
    let people = sputnik_core::sharedcore::list_key(list)
        .and_then(|key| app.shared.cal_of_list(Some(key)))
        .map(|cal| app.shared.people(&cal)).unwrap_or_default();
    let person_name = |key: &str, empty: &str| {
        if key.is_empty() { empty.to_string() }
        else if key == app.shared.me { t!("Я").to_string() }
        else { people.iter().find(|p| s(&p["email"]) == key)
            .map(|p| text(&p["name"])).unwrap_or_else(|| sputnik_core::sharedcore::name_of(&json!(key))) }
    };
    let who = s(&l["who"]);
    let watcher = s(&l["watcher"]);
    g.set_t_who(ss(person_name(who, t!("Без исполнителя"))));
    g.set_t_watcher(ss(person_name(watcher, t!("Не выбран"))));
    let options = |selected: &str, empty: &str| {
        let mut rows = vec![Opt { id: ss(""), label: ss(empty), hint: ss(""), hue: color(""), on: selected.is_empty() }];
        rows.extend(people.iter().filter(|p| p["joined"] == true || s(&p["email"]) == selected).map(|p| {
            let email = s(&p["email"]);
            Opt { id: ss(email), label: ss(person_name(email, empty)), hint: ss(""), hue: color(s(&p["color"])), on: email == selected }
        }));
        rows
    };
    g.set_t_assignees(model(options(who, t!("Без исполнителя"))));
    g.set_t_watchers(model(options(watcher, t!("Не выбран"))));
    let task_labels: Vec<crate::Opt> = a(&app.board(list)["labels"]).iter().map(|label| crate::Opt {
        id: ss(text(&label["id"])), label: ss(text(&label["name"])), hint: ss(""),
        hue: color(&sputnik_core::templates::col_color(label)),
        on: a(&l["labels"]).iter().any(|id| id == &label["id"]),
    }).collect();
    let task_selected: Vec<crate::Opt> = task_labels.iter().filter(|label| label.on).cloned().collect();
    g.set_t_label_rich(label_rich(&task_selected));
    g.set_t_label_count(task_selected.len() as i32);
    g.set_t_labels(model(task_labels));
    let cols = app.columns(list);
    let cur = app.col_of(t0, &cols.iter().map(|c| c.0.clone()).collect::<Vec<_>>());
    g.set_t_cols(model(if cols.len() <= 1 { vec![] } else {
        cols.iter().map(|(c, ts)| {
            let lim = n(&c["limit"]).unwrap_or(0.0) as usize;
            let days = sputnik_core::stagelog::days_in(&l["stageLog"], s(&c["id"]), crate::state::now_ms());
            let hint = if c["id"] == cur.as_str() { t!("{} ДН · ИДЁТ", days.max(1)) } else if days > 0 { t!("{} ДН", days) } else if lim > 0 { format!("{}/{lim}", ts.len()) } else { String::new() };
            Opt { id: ss(text(&c["id"])), label: ss(text(&c["name"])), hint: ss(hint),
                hue: color(&sputnik_core::templates::col_color(c)), on: c["id"] == cur.as_str() }
        }).collect()
    }));
    let subs: Vec<Sub> = app.subtasks(list, id).iter().map(|x| Sub { id: ss(text(&x["id"])), title: ss(text(&x["title"])), done: App::is_done(x) }).collect();
    g.set_t_subs_done(subs.iter().filter(|x| x.done).count() as i32);
    g.set_t_subs_open(model(subs.iter().filter(|x| !x.done).cloned().collect()));
    g.set_t_subs_donelist(model(subs.iter().filter(|x| x.done).cloned().collect()));
    g.set_t_subs(model(subs));
    task_extra(app, g, list, t0, &cols, &cur);
    g.set_t_links(model(sputnik_core::wikilink::links(s(&t0["notes"])).into_iter().map(|title| {
        let path = app.notes.notes.iter().find(|n| n.title.to_lowercase() == title.to_lowercase()).map(|n| n.path.clone()).unwrap_or_default();
        Opt { id: ss(path), label: ss(title), hint: ss(""), hue: color(""), on: false }
    }).collect()));
    let (rv, k) = reminds_of(&l["remind"]);
    g.set_t_reminds(model(rv));
    g.set_t_remind_n(k);
    let every = s(&l["repeat"]["every"]);
    let mut reps = vec![opt("", t!("Нет"), every.is_empty())];
    reps.extend([("day", t!("Каждый день")), ("weekdays", t!("По будням")), ("week", t!("Каждую неделю")), ("month", t!("Каждый месяц")), ("year", t!("Каждый год"))].iter().map(|(id2, lab)| opt(*id2, *lab, every == *id2)));
    g.set_t_repeats(model(reps));
    g.set_t_lists(model(list_opts(app, list)));
    let pending = app.outbox.pending_for(id);
    g.set_t_saved(ss(if pending { if app.flags.offline { t!("Нет связи — сохранится, когда появится").to_string() } else { t!("Сохраняю…").to_string() } } else if id.starts_with("tmp-") { t!("Сохраняю…").into() } else { u.saved.clone().max(t!("Сохранено в Google Tasks").into()) }));
}

/// Куда ляжет задача из строки: выбранный руками список или угаданный.
pub fn dest_of(app: &App, c: &Create) -> (String, String) {
    if let Some(d) = &c.dest {
        return (d.clone(), t!("выбрано").into());
    }
    let lists = app.board_lists();
    let cur = c.cur.as_deref().filter(|k| lists.iter().any(|l| l["id"] == *k));
    // пустая строка — сразу текущий список (на других разделах — последняя открытая доска)
    if c.text.trim().is_empty() {
        let last = app.layer["settings"]["lastBoard"]["v"].as_str().filter(|k| lists.iter().any(|l| l["id"] == *k));
        if let Some(k) = cur.or(last) {
            return (k.to_string(), if cur.is_some() { t!("текущая доска") } else { t!("по умолчанию") }.into());
        }
    }
    let r = route::route(&c.text, &lists, &app.layer, &app.tasks, cur, crate::state::now_ms());
    match r.first() {
        Some(x) => (text(&x["listId"]), text(&x["why"])),
        None => (lists.first().map(|l| text(&l["id"])).unwrap_or_default(), String::new()),
    }
}

pub fn cal_of(app: &App, c: &Create) -> String {
    c.cal.clone().unwrap_or_else(|| app.calendars.iter().find(|x| t(&x["primary"])).map(|x| text(&x["id"])).unwrap_or_else(|| "primary".into()))
}

pub fn default_mins(app: &App, kind: i32) -> Vec<i64> {
    let k = match kind { 1 => "event", 3 => "birthday", _ => "task" };
    a(&rem::default_mins(&app.layer["settings"], k)).iter().filter_map(|x| x.as_i64()).collect()
}

fn create(app: &App, c: &Create, g: &S) {
    g.set_create_open(true);
    g.set_c_kind(c.kind);
    g.set_c_text(ss(c.text.clone()));
    g.set_c_notes(ss(c.notes.clone()));
    let tdy = hb::now().date();
    let x = resolved(c);
    let p = &x["parsed"];
    let empty = c.text.trim().is_empty();
    let habit = (c.kind == 2).then(|| cr::parse_habit(&c.text, &c.m.off_json()));
    let marks = match &habit { Some(h) => h["marks"].clone(), None => p["marks"].clone() };
    g.set_c_line_md(line_md(&c.text, &marks));
    g.set_c_title(ss(match &habit { Some(h) => text(&h["name"]), None => text(&x["title"]) }));
    g.set_c_prio(x["priority"].as_i64().unwrap_or(0) as i32);
    // понятое из строки — чипы с «×»
    g.set_c_toks(model(if c.kind == 2 { vec![] } else {
        a(&x["toks"]).iter().filter(|k| c.kind == 0 || k["k"] != "prio").map(|k| Opt { id: ss(text(&k["k"])), label: ss(text(&k["l"])), hint: ss(""), hue: color("accent"), on: t(&k["over"]) }).collect()
    }));
    g.set_c_understood(strings(match &habit { Some(h) if !empty => a(&h["toks"]).iter().map(|x| text(&x["l"])).collect(), _ => vec![] }));
    // срок
    g.set_c_when(ss(cr2::when_label(&x["day"], &x["slot"], tdy)));
    let q = cr2::quick_of(&x["day"], tdy);
    g.set_c_quick(model(cr2::quick_days(tdy).iter().filter(|d| c.kind == 0 || d.0 != "none").map(|(id, l, _)| opt(*id, *l, *id == q)).collect()));
    let every = s(&x["repeat"]["every"]);
    g.set_c_reps(model([("", t!("нет")), ("day", t!("каждый день")), ("weekdays", t!("по будням")), ("week", t!("каждую неделю")), ("month", t!("каждый месяц"))].iter().map(|(id, l)| opt(*id, *l, every == *id)).collect()));
    let meta: Vec<String> = {
        let mut v = vec![if c.kind == 3 { x["day"].as_str().map(cr::day_month).unwrap_or_else(|| t!("дата?").into()) } else { cr2::when_label(&x["day"], &x["slot"], tdy) }];
        if let Some(pr) = x["priority"].as_i64().filter(|p| *p > 0 && c.kind == 0) { v.push(["", t!("!!! высокий"), t!("!! средний"), t!("! низкий")][pr as usize].into()); }
        if !every.is_empty() { v.push(format!("↻ {}", sputnik_core::repeat::repeat_label(&x["repeat"]))); }
        v
    };
    g.set_c_meta(ss(match &habit { Some(h) => a(&h["toks"]).iter().map(|x| text(&x["l"])).collect::<Vec<_>>().join(" · "), None => meta.join(" · ") }));
    let hint = match c.kind {
        2 => t!("Привычка: цель («8 стаканов»), частота («по будням», «3 раза в неделю») и часть дня («утром»).").to_string(),
        3 => t!("Имя и дата: «Мама 12 марта». Каждый год, задача «Подарок» заведётся сама.").into(),
        1 => t!("Событие в Google Календаре: день и время словами — «в пт 14:00» — или кнопкой «Выбрать…» (Alt+D).").into(),
        _ => {
            let sk = cr::suggest_kind(&c.text, p);
            if s(&sk["kind"]) == "event" { t!("Похоже на встречу — можно сделать событием: Alt+2").to_string() } else { t!("Дата, время, @список, #тип, !!! — прямо в строке, в название они не попадут. Срок можно выбрать и кнопкой.").to_string() }
        }
    };
    g.set_c_hint(ss(hint));
    let (dest, why) = dest_of(app, c);
    g.set_c_dest(ss(app.list_name(&dest)));
    g.set_c_dest_hue(list_hue(app, &dest));
    g.set_c_dest_why(ss(why));
    g.set_c_lists(model(list_opts(app, &dest).into_iter().enumerate().map(|(i, mut o)| { if i < 9 { o.hint = ss(format!("{}   {}", o.hint, i + 1).trim().to_string()); } o }).collect()));
    let create_labels: Vec<crate::Opt> = a(&app.board(&dest)["labels"]).iter().map(|label| {
        let id = text(&label["id"]);
        Opt { id: ss(id.clone()), label: ss(text(&label["name"])), hint: ss(""),
            hue: color(&sputnik_core::templates::col_color(label)), on: c.labels.contains(&id) }
    }).collect();
    let create_selected: Vec<crate::Opt> = create_labels.iter().filter(|label| label.on).cloned().collect();
    g.set_c_label_rich(label_rich(&create_selected));
    g.set_c_label_count(create_selected.len() as i32);
    g.set_c_labels(model(create_labels));
    let cal = cal_of(app, c);
    g.set_c_cals(model(app.writable_cals().iter().map(|x| Opt { id: ss(text(&x["id"])), label: ss(text(&x["summaryOverride"]).max(text(&x["summary"]))), hint: ss(""),
        hue: color(s(&x["backgroundColor"])), on: x["id"] == cal.as_str() }).collect()));
    let dur = if c.dur == 0 { 60 } else { c.dur };
    g.set_c_durs(model([(15, t!("15 мин")), (30, t!("30 мин")), (60, t!("1 час")), (120, t!("2 часа")), (-1, t!("весь день"))].iter().map(|(m, l)| opt(m.to_string(), *l, *m == dur)).collect()));
    let leads = if c.kind == 3 { &rem::BDAY_LEADS[..] } else { &rem::LEADS[..] };
    let mins = c.remind.clone().unwrap_or_else(|| default_mins(app, c.kind));
    // у дня рождения — все варианты (их пять), у остальных — первые и выбранные
    g.set_c_reminds(model(leads.iter().filter(|x| x.0 != 5).enumerate().filter(|(i, x)| c.kind == 3 || mins.contains(&x.0) || *i < 3).map(|(_, (m, l))| opt(m.to_string(), lead_lab(l), mins.contains(m))).take(if c.kind == 3 { 5 } else { 4 }).collect()));
    // событие: свободно ли
    let free = match (c.kind, x["day"].as_str(), x["slot"]["s"].as_str(), x["slot"]["e"].as_str()) {
        (1, Some(day), Some(st), Some(en)) => {
            let f = cr::free_check(&app.events_on(day), day, &json!({"s": st, "e": en}));
            if f["clash"].is_string() { t!("⚠ пересекается с «{}»", text(&f["clash"])) } else if f["until"].is_string() { t!("свободно до {}", text(&f["until"])) } else { t!("весь вечер свободен").into() }
        }
        _ => String::new(),
    };
    g.set_c_free_warn(free.starts_with('⚠'));
    g.set_c_free(ss(free));
    // событие: место; день рождения: год и «подарок заранее»; привычка: значок, частота, окно и часть дня
    g.set_c_place(ss(c.place.clone()));
    g.set_c_year(ss(c.year.clone()));
    g.set_c_gift(model([(0i64, t!("Не надо")), (3, t!("За 3 дня")), (7, t!("За неделю")), (14, t!("За 2 недели")), (30, t!("За месяц"))].iter().map(|(n2, l)| opt(n2.to_string(), *l, c.gift.unwrap_or(7) == *n2)).collect()));
    g.set_c_gift_hint(ss(gift_hint(app, c)));
    let h0 = habit.clone().unwrap_or_else(|| json!({}));
    let fr = cr::habit_freq_of(&h0, &c.hfreq);
    g.set_c_hfreq(model([("daily", t!("Каждый день")), ("weekdays", t!("По будням")), ("days", t!("Свои дни")), ("week", t!("N раз в неделю"))].iter().map(|(k, l)| opt(*k, *l, s(&fr["kind"]) == *k)).collect()));
    let dsel: Vec<i64> = a(&fr["days"]).iter().filter_map(|x| x.as_i64()).collect();
    g.set_c_hdays(model((0..7usize).map(|i| opt(i.to_string(), sputnik_core::i18n::wd(i), dsel.contains(&(i as i64)))).collect()));
    let per = n(&fr["perWeek"]).unwrap_or(0.0) as i64;
    g.set_c_hper(model((2..=6).map(|nn| opt(nn.to_string(), pl(nn as i64, ["раз", "раза", "раз"]), per == nn)).collect()));
    g.set_c_hicons(model(cr::HABIT_ICONS.iter().map(|i| opt(*i, *i, c.hicon == *i)).collect()));
    let part_eff = if !c.hpart.is_empty() { c.hpart.clone() } else { let p = s(&h0["part"]); if p.is_empty() { "any".into() } else { p.into() } };
    let win_eff = c.hwin.clone().map(|(a0, b0)| json!({"s": a0, "e": b0})).unwrap_or_else(|| hb::part_win(&json!(part_eff)));
    let custom_win = !win_eff.is_null() && !hb::whole_part(&win_eff);
    g.set_c_hpart(model([("morning", t!("Утро")), ("day", t!("День")), ("evening", t!("Вечер")), ("any", t!("Любое"))].iter().map(|(k, l)| opt(*k, *l, part_eff == *k && !custom_win)).collect()));
    g.set_c_hwin_s(ss(s(&win_eff["s"])));
    g.set_c_hwin_e(ss(s(&win_eff["e"])));
    // превью по макетам
    {
        use chrono::Datelike;
        let tdy = hb::now().date();
        let (pa, pb, psub, hours): (String, String, String, Vec<String>) = match c.kind {
            2 => ("0".into(), [("morning", t!("УТРО")), ("day", t!("ДЕНЬ")), ("evening", t!("ВЕЧЕР"))].iter().find(|x| x.0 == part_eff).map(|x| x.1).unwrap_or("").into(), String::new(), vec![]),
            3 => match x["day"].as_str().and_then(sputnik_core::dates::parse_ymd) {
                Some(d) => {
                    let mut next = chrono::NaiveDate::from_ymd_opt(tdy.year(), d.month(), d.day()).unwrap_or(d);
                    if next < tdy { next = chrono::NaiveDate::from_ymd_opt(tdy.year() + 1, d.month(), d.day()).unwrap_or(next); }
                    let left = (next - tdy).num_days();
                    let when = match left { 0 => t!("сегодня").to_string(), 1 => t!("завтра").into(), n2 => t!("через {}", pl(n2 as i64, ["день", "дня", "дней"])) };
                    let age = cr::bday_year(&c.year).map(|y| t!("Исполнится {} · ", next.year() as i64 - y)).unwrap_or_default();
                    (d.day().to_string(), sputnik_core::i18n::month_short(d.month0() as usize).to_uppercase(), format!("{age}{when}"), vec![])
                }
                None => ("?".into(), String::new(), t!("дата?").into(), vec![]),
            },
            1 => {
                let st = x["slot"]["s"].as_str().unwrap_or("");
                let en = x["slot"]["e"].as_str().unwrap_or("");
                let h0 = if st.is_empty() { 9 } else { (cr::to_min(st) / 60 - 1).clamp(0, 20) };
                (String::new(), String::new(), if st.is_empty() { t!("весь день").into() } else { format!("{st} – {en}") }, (h0..h0 + 4).map(|h| format!("{h:02}:00")).collect())
            }
            _ => (String::new(), String::new(), String::new(), vec![]),
        };
        g.set_c_pv_a(ss(pa));
        g.set_c_pv_b(ss(pb));
        g.set_c_pv_sub(ss(psub));
        g.set_c_pv_hours(strings(hours));
    }
    props(app, c, g, &x, &dest, &mins, &every);
}

/// §18–19: «Когда», полоса дней, «Попадёт», «Свойства» (состав панели — по виду окна).
fn props(app: &App, c: &Create, g: &S, x: &Value, dest: &str, mins: &[i64], every: &str) {
    let tdy = hb::now().date();
    let day = x["day"].as_str().unwrap_or("");
    g.set_c_time(ss(x["slot"]["s"].as_str().unwrap_or("")));
    g.set_c_day(ss(match sputnik_core::dates::parse_ymd(day) {
        Some(d) => { let l = cr::short_day(day); let _ = d; let mut ch = l.chars(); ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default() }
        None => t!("Без срока").into(),
    }));
    g.set_c_times(strings(cr2::times()));
    g.set_c_end(ss(if c.dur < 0 { "" } else { x["slot"]["e"].as_str().unwrap_or("") }));
    {
        use chrono::Datelike;
        let sel = sputnik_core::dates::parse_ymd(day);
        let base = sel.unwrap_or(tdy);
        let m0 = base.year() * 12 + base.month0() as i32 + c.cal_step;
        let first = chrono::NaiveDate::from_ymd_opt(m0.div_euclid(12), m0.rem_euclid(12) as u32 + 1, 1).unwrap_or(tdy);
        g.set_c_cal_month(ss(sputnik_core::i18n::month_year(first.month0() as usize, first.year())));
        let start = first - chrono::Duration::days(first.weekday().num_days_from_monday() as i64);
        let next = chrono::NaiveDate::from_ymd_opt((m0 + 1).div_euclid(12), (m0 + 1).rem_euclid(12) as u32 + 1, 1).unwrap_or(tdy);
        let weeks = ((next - start).num_days() + 6) / 7;
        let cells: Vec<crate::DpCell> = (0..weeks * 7).map(|i| start + chrono::Duration::days(i))
            .map(|x| crate::DpCell { n: x.day() as i32, day: ss(x.format("%Y-%m-%d").to_string()), other: x.month() != first.month(), today: x == tdy, sel: Some(x) == sel })
            .collect();
        g.set_c_cal(model(cells));
    }
    g.set_c_strip(model(cr2::strip(tdy).into_iter().map(|(id, wd, n)| Opt { on: id == day, id: ss(id), label: ss(wd), hint: ss(n), hue: color("accent") }).collect()));
    let cols = app.columns(dest);
    let col = c.col.clone().filter(|k| cols.iter().any(|x| x.0["id"] == k.as_str())).or_else(|| cols.first().map(|x| text(&x.0["id"])));
    let col_name = cols.iter().find(|x| Some(text(&x.0["id"])) == col).map(|x| text(&x.0["name"])).unwrap_or_else(|| t!("Входящие").into());
    let mut lands = cr2::lands(&x["day"], &x["slot"], &col_name, tdy);
    let rest = if lands.len() > 2 { lands.split_off(2) } else { vec![] };
    g.set_c_lands(strings(lands));
    g.set_c_lands2(strings(rest));
    let prio = x["priority"].as_i64().unwrap_or(0);
    let leads = if c.kind == 3 { &rem::BDAY_LEADS[..] } else { &rem::LEADS[..] };
    let lab = |l: &str| {
        let l = l.replace("За ", "за ").replace("В момент начала", "в начале");
        let l = sputnik_core::i18n::tr(&l).to_string();
        let mut ch = l.chars();
        ch.next().map(|f| f.to_lowercase().collect::<String>() + ch.as_str()).unwrap_or_default()
    };
    let lead = leads.iter().filter(|l| mins.contains(&l.0)).map(|l| lab(l.1)).collect::<Vec<_>>().join(", ");
    let row = |id: &str, l: &str, v: String| { let on = !v.is_empty(); Opt { id: ss(id), label: ss(l), hint: ss(if on { v } else { "—".into() }), hue: color("accent"), on } };
    let cal = cal_of(app, c);
    let cal_row = |app: &App| {
        let cals = app.writable_cals();
        let c0 = cals.iter().find(|x| text(&x["id"]) == cal);
        let mut r = row("cal", t!("Календарь"), c0.map(|x| text(&x["summaryOverride"]).max(text(&x["summary"]))).unwrap_or_else(|| t!("Основной").into()));
        r.hue = c0.map(|x| color(s(&x["backgroundColor"]))).unwrap_or_else(|| color("clay"));
        r
    };
    g.set_c_props(model(match c.kind {
        1 => vec![cal_row(app), row("remind", t!("Напомнить"), if day.is_empty() { String::new() } else { lead }), row("repeat", t!("Повтор"), if every.is_empty() { String::new() } else { sputnik_core::repeat::repeat_label(&x["repeat"]) })],
        2 => {
            let hid = app.habit_list().map(|l| text(&l["id"])).unwrap_or_default();
            let mut r = row("list", t!("Список"), app.habit_list().map(|l| text(&l["title"])).unwrap_or_else(|| t!("Привычки").into()));
            r.hue = list_hue(app, &hid);
            vec![r]
        }
        3 => vec![cal_row(app), row("remind", t!("Напомнить"), if day.is_empty() { String::new() } else { lead })],
        _ => {
            let mut rows = vec![
                { let mut r = row("list", t!("Список"), app.list_name(dest)); r.hue = list_hue(app, dest); r },
                row("col", t!("Этап"), if cols.len() > 1 { col_name.clone() } else { String::new() }),
                row("prio", t!("Приоритет"), ["", t!("!!! Высокий"), t!("!! Средний"), t!("! Низкий")][prio.clamp(0, 3) as usize].into()),
                row("repeat", t!("Повтор"), if every.is_empty() { String::new() } else { sputnik_core::repeat::repeat_label(&x["repeat"]) }),
            ];
            if dest.starts_with("sh:") {
                let people = sputnik_core::sharedcore::list_key(dest).and_then(|key| app.shared.cal_of_list(Some(key)))
                    .map(|cal| app.shared.people(&cal)).unwrap_or_default();
                let name = |email: &str, empty: &str| if email.is_empty() { empty.to_string() }
                    else if email == app.shared.me { t!("Я").to_string() }
                    else { people.iter().find(|p| s(&p["email"]) == email).map(|p| text(&p["name"]))
                        .unwrap_or_else(|| sputnik_core::sharedcore::name_of(&json!(email))) };
                rows.push(row("who", t!("Исполнитель"), name(c.who.as_deref().unwrap_or(&app.shared.me), t!("Без исполнителя"))));
                rows.push(row("watcher", t!("Смотритель"), name(c.watcher.as_deref().unwrap_or(""), t!("Не выбран"))));
            }
            rows
        },
    }));
    g.set_c_popen(ss(c.popen.clone()));
    g.set_c_popts(model(match c.popen.as_str() {
        "list" if c.kind == 2 => {
            let hid = app.habit_list().map(|l| text(&l["id"])).unwrap_or_default();
            app.lists.iter().filter(|l| sputnik_core::templates::is_habit_list(l, &app.layer)).map(|l| Opt { id: ss(text(&l["id"])), label: ss(text(&l["title"])), hint: ss(""), hue: list_hue(app, &text(&l["id"])), on: text(&l["id"]) == hid }).collect()
        }
        "list" => list_opts(app, dest),
        "cal" => app.writable_cals().iter().map(|x| Opt { id: ss(text(&x["id"])), label: ss(text(&x["summaryOverride"]).max(text(&x["summary"]))), hint: ss(""), hue: color(s(&x["backgroundColor"])), on: x["id"] == cal.as_str() }).collect(),
        "col" => cols.iter().map(|(k, _)| Opt { id: ss(text(&k["id"])), label: ss(text(&k["name"])), hint: ss(""), hue: color(&sputnik_core::templates::col_color(k)), on: Some(text(&k["id"])) == col }).collect(),
        "prio" => [(1, t!("!!! Высокий")), (2, t!("!! Средний")), (3, t!("! Низкий")), (0, t!("Нет"))].iter().map(|(n, l)| opt(n.to_string(), *l, prio == *n)).collect(),
        "remind" => leads.iter().filter(|x| c.kind == 3 || x.0 != 5).map(|x| opt(x.0.to_string(), lab(x.1), mins.contains(&x.0))).collect(),
        "repeat" => [("", t!("нет")), ("day", t!("каждый день")), ("weekdays", t!("по будням")), ("week", t!("каждую неделю")), ("month", t!("каждый месяц")), ("year", t!("каждый год"))].iter().map(|(id, l)| opt(*id, *l, every == *id)).collect(),
        "who" | "watcher" if dest.starts_with("sh:") => {
            let people = sputnik_core::sharedcore::list_key(dest).and_then(|key| app.shared.cal_of_list(Some(key)))
                .map(|cal| app.shared.people(&cal)).unwrap_or_default();
            let selected = if c.popen == "who" { c.who.as_deref().unwrap_or(&app.shared.me) } else { c.watcher.as_deref().unwrap_or("") };
            let mut rows = vec![opt("", if c.popen == "who" { t!("Без исполнителя") } else { t!("Не выбран") }, selected.is_empty())];
            rows.extend(people.iter().filter(|p| p["joined"] == true || s(&p["email"]) == selected).map(|p| {
                let email = s(&p["email"]);
                opt(email, if email == app.shared.me { t!("Я") } else { s(&p["name"]) }, email == selected)
            }));
            rows
        }
        _ => vec![],
    }));
    g.set_c_subs(strings(c.subs.clone()));
}

/// Строка «Создать» в разметке: распознанные куски цветом (дата и время — акцент, приоритет — красный, остальное — золото).
fn line_md(raw: &str, marks: &Value) -> slint::StyledText {
    let chars: Vec<char> = raw.chars().collect();
    let esc = |x: &str| -> String {
        let mut o = String::new();
        for ch in x.chars() {
            // пробелы — неразрывные: иначе разметка схлопывает их и подсветка уезжает от курсора
            if ch == ' ' { o.push('\u{a0}'); continue; }
            if "\\`*_[]<>#!-+.()&{}|~".contains(ch) { o.push('\\'); }
            o.push(ch);
        }
        o
    };
    let mut md = String::new();
    let mut at = 0;
    for m in a(marks) {
        let (f, t) = (m["from"].as_u64().unwrap_or(0) as usize, m["to"].as_u64().unwrap_or(0) as usize);
        if f < at || t > chars.len() || f >= t { continue; }
        md.push_str(&esc(&chars[at..f].iter().collect::<String>()));
        let col = match s(&m["kind"]) { "day" | "time" | "when" | "date" => format!("#{:06X}", super::accent_hex()), "priority" | "prio" => "#F0785F".into(), _ => "#E0A04A".into() };
        md.push_str(&format!("<font color=\"{col}\">{}</font>", esc(&chars[f..t].iter().collect::<String>())));
        at = t;
    }
    md.push_str(&esc(&chars[at..].iter().collect::<String>()));
    slint::StyledText::from_markdown(&md).unwrap_or_else(|_| slint::StyledText::from_plain_text(raw))
}

/// Шапка, мета-строка, история и «Следующая колонка» окна задачи (п.34).
fn task_extra(app: &App, g: &S, list: &str, t0: &Value, cols: &[(Value, Vec<Value>)], cur: &str) {
    use sputnik_core::stagelog as sl;
    let id = s(&t0["id"]);
    let l = app.lt(id);
    let now = crate::state::now_ms();
    g.set_t_hue(super::list_hue(app, list));
    let sphere = app.sphere_of(list).and_then(|sp| app.spheres().iter().find(|x| x["id"] == sp.as_str()).map(|x| text(&x["name"]))).unwrap_or_default();
    let cname = cols.iter().find(|c| c.0["id"] == cur).map(|c| text(&c.0["name"])).unwrap_or_default();
    let mut path = vec![];
    if !sphere.is_empty() { path.push(sphere.to_uppercase()); }
    path.push(app.list_name(list).to_uppercase());
    g.set_t_path(ss(if cname.is_empty() || cols.len() <= 1 { path.join(" · ") } else { format!("{} › {}", path.join(" · "), cname.to_uppercase()) }));
    let log = &l["stageLog"];
    let dm = |d: &str| if d.len() >= 10 { format!("{}.{}", &d[8..10], &d[5..7]) } else { String::new() };
    let spans = sl::spans(log, now);
    let mut meta = vec![];
    if let Some(f) = spans.first() { meta.push(t!("создана {}", dm(s(&f["from"])))); }
    if let Some(c) = spans.last().filter(|x| s(&x["stage"]) == cur) { meta.push(t!("в этой колонке {} дн", c["days"])); }
    let tot = sl::total_days(log, now);
    if tot > 0 { meta.push(t!("всего {} дн", tot)); }
    if meta.is_empty() {
        let u = s(&t0["updated"]);
        if u.len() >= 10 { meta.push(t!("изменена {}", dm(u))); }
    }
    g.set_t_meta(ss(meta.join(" · ")));
    // история: переходы по колонкам, новые сверху
    let name_of = |sid: &str| cols.iter().find(|c| s(&c.0["id"]) == sid).map(|c| text(&c.0["name"])).unwrap_or_else(|| sid.to_string());
    let mut hist: Vec<crate::Opt> = a(log).iter().enumerate().map(|(i, e)| {
        let at = n(&e["at"]).unwrap_or(0.0) as i64;
        let when = <chrono::Local as chrono::TimeZone>::timestamp_millis_opt(&chrono::Local, at).single().map(|d| d.format("%d.%m %H:%M").to_string()).unwrap_or_default();
        crate::Opt { id: ss(""), label: ss(if i == 0 { t!("Создана в «{}»", name_of(s(&e["stage"]))) } else { format!("→ {}", name_of(s(&e["stage"]))) }), hint: ss(when), hue: if i == 0 { color("") } else { color("green") }, on: false }
    }).collect();
    hist.reverse();
    g.set_t_hist_recent(model(hist.iter().take(3).cloned().collect()));
    g.set_t_hist(model(hist));
    let idx = cols.iter().position(|c| c.0["id"] == cur);
    match idx.and_then(|i| cols.get(i + 1)) {
        Some(nx) if !App::is_done(t0) => { g.set_t_next_id(ss(text(&nx.0["id"]))); g.set_t_next_name(ss(text(&nx.0["name"]))); }
        _ => { g.set_t_next_id(ss("")); g.set_t_next_name(ss("")); }
    }
}

/// Подсказка под «Купить подарок»: когда и куда Спутник заведёт задачу.
fn gift_hint(app: &App, c: &Create) -> String {
    let days = c.gift.unwrap_or(7);
    if c.kind != 3 || days == 0 {
        return t!("Задачу заводить не буду").into();
    }
    let _ = app;
    let x = resolved(c);
    let Some(day) = x["day"].as_str() else { return t!("Задача «Подарок …» появится за {} дн. до дня рождения", days) };
    // ближайший день рождения: прошёл в этом году — берём следующий
    let mut day = day.to_string();
    let today = hb::now().date().format("%Y-%m-%d").to_string();
    while day < today && day.len() == 10 {
        let y: i32 = day[..4].parse().unwrap_or(0);
        day = format!("{}{}", y + 1, &day[4..]);
    }
    let from = cr::gift_date(&day, days);
    t!("Задача «Подарок …» появится {} — сама, в список со стикерами", cr::day_month(&from))
}
