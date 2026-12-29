//! Модели «Календаря»: шапка, год, месяц и панель дня; сетка недели — calweek.rs.
use super::*;
use super::today::{event_chip, habit_color};
use crate::{Chip, Day, Opt};
use sputnik_core::holidays;
use sputnik_core::{calendar as cal, t};
use sputnik_core::habits as hb;

fn system_region() -> String {
    #[cfg(windows)]
    {
        // Windows display language and home region can differ.
        let mut buf = [0u16; 16];
        // SAFETY: the UTF-16 output buffer has exactly the supplied capacity.
        let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultGeoName(buf.as_mut_ptr(), buf.len() as i32) };
        if n == 3 { return String::from_utf16_lossy(&buf[..2]).to_ascii_uppercase(); }
    }
    sys_locale::get_locales().find_map(|locale| holidays::region(&locale)).unwrap_or_default()
}

static REGIONAL: std::sync::LazyLock<(String, holidays::Calendar)> = std::sync::LazyLock::new(|| {
    let country = system_region();
    let days = holidays::calendar(&country);
    (country, days)
});

fn regional_titles(u: &Ui, day: &str) -> Option<(&'static str, &'static str)> {
    if !on(u, "holidays") || !matches!(u.cal_sphere.as_str(), "" | NO_SPHERE) { return None; }
    REGIONAL.1.get(day).copied()
}

pub(super) fn regional_day(u: &Ui, day: &str) -> Option<&'static str> {
    regional_titles(u, day).map(|(en, ru)| if sputnik_core::i18n::is_en() { en } else { ru })
}

const NO_SPHERE: &str = ":none";

pub const FILTERS: [(&str, &str, &str); 4] = [("events", "События", "#A3A5AE"), ("tasks", "Задачи", "accent"), ("habits", "Привычки", "gold"), ("bdays", "Дни рождения", "#F08CC0")];

/// Всё, что есть у дня: (минуты начала/конца или None для «весь день», элемент-чип).
pub struct Item {
    pub holiday: holidays::Mark,
    pub session: i32,
    pub s: Option<(f64, f64)>,
    pub chip: Chip,
    pub sub: String,
    /// Для всплывашки недели: заметка и откуда дело («РАБОТА · ЗАКАЗ»).
    pub note: String,
    pub src: String,
}

/// Keep the same holiday in the week and month headers.
pub(super) fn header_holiday(items: &[Item]) -> Option<usize> {
    let mut mark = holidays::Mark::default();
    let mut selected = None;
    for (i, item) in items.iter().enumerate().filter(|(_, x)| !x.holiday.icon.is_empty()) {
        mark.add(&item.holiday);
        if mark.icon == item.holiday.icon { selected = Some(i); }
    }
    selected
}

pub(super) fn on(u: &Ui, f: &str) -> bool {
    !u.cal_off.iter().any(|x| x == f)
}

fn event_visible(app: &App, u: &Ui, e: &Value) -> bool {
    if e["status"] == "cancelled" || !super::relations::in_space(app, e) { return false; }
    if !on(u, if App::is_birthday(e) { "bdays" } else { "events" }) { return false; }
    let sphere = super::relations::sphere(app, e);
    u.cal_sphere.is_empty() || u.cal_sphere == if sphere.is_empty() { NO_SPHERE } else { sphere }
}

pub fn day_items(app: &App, u: &Ui, day: &str) -> Vec<Item> {
    let tdy = today_s();
    let mut out = vec![];
    let mut regional = regional_day(u, day);
    for e in app.events_on(day) {
        if !event_visible(app, u, &e) { continue; }
        let bd = App::is_birthday(&e);
        let holiday = if bd { Default::default() } else { holiday_mark(&e) };
        if !holiday.icon.is_empty() { regional = None; }
        let chip = event_chip(app,&e);
        let st = cal::local_dt(s(&e["start"]["dateTime"]));
        let en = cal::local_dt(s(&e["end"]["dateTime"]));
        let span = if bd { None } else {
            sputnik_core::dashboard::timed_span(s(&e["start"]["dateTime"]), s(&e["end"]["dateTime"]), day)
                .map(|(start,end)| (start as f64, end as f64))
        };
        let sub = match (st, en) { (Some(a0), Some(b0)) => format!("{}–{}", a0.format("%H:%M"), b0.format("%H:%M")), _ => String::new() };
        let src = app.calendars.iter().find(|c| c["id"] == e["calId"]).map(|c| text(&c["summary"])).unwrap_or_default().to_uppercase();
        out.push(Item { session: -1, holiday, s: span, chip, sub, note: text(&e["description"]), src });
    }
    if let Some(title) = regional {
        out.push(Item { session: -1,
            holiday: holidays::Mark::regional(&REGIONAL.0, day, REGIONAL.1[day].0),
            s: None, sub: String::new(), note: String::new(), src: REGIONAL.0.clone(),
            chip: Chip { title: ss(title), hue: color("gold"), id: ss(format!("holiday:{day}")), ..Default::default() },
        });
    }
    if on(u, "tasks") {
        for (l, t) in app.tasks_on(day) {
            if l.starts_with("sh:") && !app.mine(&t) {
                continue;
            }
            let sphere = app.sphere_of(&l);
            if !u.cal_sphere.is_empty() && sphere.as_deref().unwrap_or(NO_SPHERE) != u.cal_sphere {
                continue;
            }
            let lt = app.lt(s(&t["id"]));
            let sph = sphere.map(|x| text(&app.layer["spheres"][x.as_str()]["name"])).unwrap_or_default();
            let ln = app.list_name(&l);
            let src = if sph.is_empty() || sph == ln { ln } else { format!("{sph} · {ln}") }.to_uppercase();
            let mut add = |session, span, time: String, prefix: &str| {
                out.push(Item { holiday: Default::default(), session, note: text(&t["notes"]), src: src.clone(), s: span, sub: if session >= 0 { format!("{}–{}",time,s(&lt["sessions"][session as usize]["e"])) } else { String::new() },
                    chip: Chip { title: ss(format!("{prefix}{}", text(&t["title"]))), hue: list_hue(app, &l),
                        done: App::is_done(&t), kind: 1, list_id: ss(l.clone()), id: ss(text(&t["id"])), time: ss(time) } });
            };
            let due = day10(&t["due"]) == day;
            if due {
                let label = lt["slot"]["s"].as_str().map(|v| t!("До {}",v)).unwrap_or_else(|| t!("Срок").into());
                add(-1, None, String::new(), &format!("{label} · "));
            }
            if lt["planDay"] == day && (!s(&lt["planTime"]).is_empty() || (!due && !sputnik_core::planning::sessions(lt).iter().any(|b| b["day"] == day))) {
                let time = s(&lt["planTime"]);
                if time.is_empty() {
                    add(-2, None, String::new(), t!("План · "));
                } else {
                    add(-2, None, String::new(), &format!("{} · ", t!("Начать в {}", time)));
                }
            }
            for (i,b) in sputnik_core::planning::sessions(lt).iter().enumerate().filter(|(_,b)| b["day"] == day) {
                let (st,en) = (s(&b["s"]),s(&b["e"]));
                add(i as i32, Some((cal::to_min(st) as f64,cal::to_min(en) as f64)), st.into(), t!("Работа · "));
            }
        }
    }
    if u.cal_sphere.is_empty() && on(u, "habits") {
        let hs = app.space_habits();
        for b in cal::habit_blocks(&hs, app.habit_log(), day, &tdy) {
            let h = &b["h"];
            out.push(Item {
                session: -1,
                holiday: Default::default(),
                s: Some((n(&b["s"]).unwrap_or(0.0), n(&b["e"]).unwrap_or(30.0))),
                sub: hb::span_label(h),
                note: String::new(),
                src: t!("ПРИВЫЧКА").into(),
                chip: Chip { title: ss(text(&h["name"])), hue: habit_color(h), done: t(&b["done"]), kind: 2, list_id: ss(""), id: ss(text(&h["id"])), time: ss(s(&b["s"]).to_string()) },
            });
        }
    }
    out
}

/// Привычки дня: «2/3» и точки (1 — сделано, 2 — сегодня, ещё нет, 0 — не сделано, 3 — впереди/не по расписанию).
pub(super) fn habits_line(app: &App, day: &str) -> (String, Vec<i32>) {
    let hs = app.space_habits();
    let log = app.habit_log();
    let tdy = today_s();
    let mut dots = vec![];
    let mut done = 0;
    for h in &hs {
        let x = cal::habit_day(h, log, day, &tdy);
        let d = x["done"] == true;
        if d { done += 1; }
        dots.push(if d { 1 } else if x["sched"] != true || day > tdy.as_str() { 3 } else if day == tdy { 2 } else { 0 });
    }
    if hs.is_empty() {
        return (String::new(), dots);
    }
    (format!("{}/{}", done, hs.len()), dots)
}

const MONTHS_SHORT_UP: [&str; 12] = ["ЯНВ", "ФЕВ", "МАР", "АПР", "МАЙ", "ИЮН", "ИЮЛ", "АВГ", "СЕН", "ОКТ", "НОЯ", "ДЕК"];
fn month_up(m0: usize) -> String { sputnik_core::i18n::month(m0).to_uppercase() }
fn month_gen_up(m0: usize) -> String { sputnik_core::i18n::month_gen(m0).to_uppercase() }
fn month3_up(m0: usize) -> String { sputnik_core::i18n::month_abbr(m0, &MONTHS_SHORT_UP).to_uppercase() }

fn pd(d: &str) -> chrono::NaiveDate {
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap_or_default()
}

/// «ЧТ 05».
pub(super) fn short_up(d: &str) -> String {
    let dl = cal::day_label(d);
    format!("{} {:02}", text(&dl["short"]).to_uppercase(), dl["n"].as_u64().unwrap_or(0))
}

fn render_sphere_filter(app: &App, u: &mut Ui, g: &S) {
    let spheres = app.space_spheres();
    if !u.cal_sphere.is_empty() && u.cal_sphere != NO_SPHERE
        && !spheres.iter().any(|sp| sp["id"] == u.cal_sphere.as_str())
    {
        u.cal_sphere.clear();
    }
    let option = |id: &str, label: &str, hue| Opt {
        id: ss(id), label: ss(label), hint: ss(""), hue, on: id == u.cal_sphere,
    };
    let mut options = vec![option("", t!("Все сферы"), color(""))];
    options.extend(spheres.iter().map(|sp| {
        option(s(&sp["id"]), s(&sp["name"]), color(&sputnik_core::spheres::sphere_color(sp)))
    }));
    options.push(option(NO_SPHERE, t!("Без сферы"), color("")));
    let active = options.iter().find(|o| o.on && !o.id.is_empty());
    g.set_cal_sphere_label(active.map(|o| o.label.clone()).unwrap_or_default());
    g.set_cal_spheres(model(options));
}

pub(super) fn mode(u: &Ui) -> &'static str {
    match u.cal_mode.as_str() {
        "year" => "year",
        "month" => "month",
        _ => "week",
    }
}

// Берём дату из календаря пользователя, в том числе для разных дат Пасхи.
fn holiday_mark(e: &Value) -> holidays::Mark {
    let public = s(&e["calId"]).contains("#holiday@") || e["eventType"] == "holiday";
    if !public && !e["start"]["date"].is_string() { return Default::default(); }
    holidays::Mark::from_title(s(&e["summary"]), public)
}

fn render_year(app: &App, u: &Ui, g: &S, days: &[String], today: &str) {
    use chrono::Datelike;
    use crate::{YearDay, YearMonth};

    // Один обход данных за год. Конец события на весь день не включается.
    let mut busy = vec![false; days.len()];
    let mut birthdays = vec![false; days.len()];
    let mut titles = vec![String::new(); days.len()];
    let mut marks = vec![holidays::Mark::default(); days.len()];
    let index = |date: &str| days.partition_point(|d| d.as_str() < date);
    for e in app.calendar_events() {
        if !event_visible(app, u, e) { continue; }
        if e["sputnikRepeat"]["every"].is_string() {
            for (i,d) in days.iter().enumerate() {
                if sputnik_core::planning::occurrence(e,d).is_some() {
                    if App::is_birthday(e) { birthdays[i] = true; } else { busy[i] = true; }
                }
            }
            continue;
        }
        let (from, to) = if let Some(start) = e["start"]["date"].as_str() {
            (index(start), index(s(&e["end"]["date"])))
        } else if let Some(start) = cal::local_dt(s(&e["start"]["dateTime"])) {
            let end = cal::local_dt(s(&e["end"]["dateTime"])).unwrap_or(start + chrono::Duration::minutes(15));
            if end <= start { continue; }
            let last = (end - chrono::Duration::seconds(1)).date();
            let last = sputnik_core::dates::ymd(last);
            (index(&sputnik_core::dates::ymd(start.date())), days.partition_point(|d| d <= &last))
        } else { continue; };
        if from >= to { continue; }
        if App::is_birthday(e) {
            birthdays[from..to].fill(true);
        } else {
            let holiday = holiday_mark(e);
            if holiday.icon.is_empty() {
                busy[from..to].fill(true);
            } else {
                for i in from..to {
                    marks[i].add(&holiday);
                    if marks[i].icon == holiday.icon { titles[i] = text(&e["summary"]); }
                }
            }
        }
    }
    for (i, (mark, day)) in marks.iter_mut().zip(days).enumerate() {
        if let Some((en, _)) = regional_titles(u, day) {
            let local = holidays::Mark::regional(&REGIONAL.0, day, en);
            mark.add(&local);
            if mark.icon == local.icon { titles[i] = regional_day(u, day).unwrap_or_default().into(); }
        }
    }
    if on(u, "tasks") {
        for list in app.space_boards() {
            let id = s(&list["id"]);
            if !u.cal_sphere.is_empty() && app.sphere_of(id).as_deref().unwrap_or(NO_SPHERE) != u.cal_sphere { continue; }
            for task in app.tasks_of(id) {
                if !App::top(task) || (id.starts_with("sh:") && !app.mine(task)) { continue; }
                let layer = app.lt(s(&task["id"]));
                for b in sputnik_core::planning::sessions(layer) {
                    if let Ok(i) = days.binary_search(&text(&b["day"])) { busy[i] = true; }
                }
            }
        }
    }
    let habits = if u.cal_sphere.is_empty() && on(u, "habits") { app.space_habits() } else { vec![] };
    let log = app.habit_log();
    let mut months = Vec::with_capacity(12);
    let mut start = 0;
    for month in days.chunk_by(|a, b| a[..7] == b[..7]) {
        let first = pd(&month[0]);
        let cells = month.iter().enumerate().map(|(i, d)| {
            let col = (first.weekday().num_days_from_monday() as usize + i) % 7;
            let span = holidays::row_span(&marks[start..start + month.len()], i, col);
            let end = start + i + span;
            YearDay {
                holiday_title: ss(titles[start + i].clone()),
                span: span as i32,
                ymd: ss(d.clone()), num: i as i32 + 1,
                birthday: birthdays[start + i], holiday: ss(marks[start + i].icon),
                join_left: start + i > 0 && marks[start + i].joins(&marks[start + i - 1]),
                join_right: span > 0 && end < marks.len() && marks[end - 1].joins(&marks[end]),
                today: d == today, sel: d == &u.cal_sel, busy: busy[start + i],
                habit: habits.iter().any(|h| hb::is_done(log, &h["id"], d)),
            }
        }).collect();
        months.push(YearMonth {
            label: ss(month_up(first.month0() as usize)),
            offset: first.weekday().num_days_from_monday() as i32,
            days: model(cells),
        });
        start += month.len();
    }
    g.set_cal_year(model(months));
    g.set_cal_head(ss(format!("{} · {}", t!("ГОД"), &u.cal_sel[..4])));
    g.set_cal_head_r(ss(t!("{} ДНЕЙ", days.len())));
    g.set_cal_foot(ss(t!("ТОЧКА — ЕСТЬ ДЕЛА")));
    g.set_cal_foot_hl(ss(t!("ЗОЛОТО — ПРИВЫЧКИ СДЕЛАНЫ")));
    g.set_cal_rule(ss(t!("НАЖМИТЕ НА МЕСЯЦ ДЛЯ ПЕРЕХОДА")));
    g.set_cal_stamp(model(vec![]));
    g.set_free_hint("".into());
    g.set_now_col(-1);
}

pub fn render(app: &App, u: &mut Ui, g: &S) {
    render_sphere_filter(app, u, g);
    if u.cal_sel.is_empty() {
        u.cal_sel = today_s();
    }
    let mode = mode(u);
    let days = cal::period_days(&u.cal_sel, mode);
    // render читает App. Запускаем догрузку после освобождения заимствования.
    if !app.native && !app.flags.demo && !app.flags.need_login && !app.calendars.is_empty() {
        if let (Some(first), Some(last)) = (days.first(), days.last()) {
            if first < &app.ev_from || last >= &app.ev_to {
                let from = first.clone();
                let to = sputnik_core::dates::ymd(pd(last).succ_opt().unwrap());
                let _ = slint::invoke_from_event_loop(move || {
                    crate::state::bg::with_quiet(|app| app.ensure_events(&from, &to));
                });
            }
        }
    }
    g.set_cal_mode(ss(mode));
    let sd = pd(&u.cal_sel);
    use chrono::Datelike;
    // постоянной ширины кнопка: в неделе «16–22 НОЯ 2026», в месяце «МАРТ 2027»
    g.set_cal_title(ss(if mode == "year" { sd.year().to_string() } else if mode == "week" {
        let a = cal::start_of_week(sd);
        let b = a + chrono::Duration::days(6);
        let m3 = |d: chrono::NaiveDate| month3_up(d.month0() as usize);
        if a.month() == b.month() { format!("{}–{} {} {}", a.day(), b.day(), m3(b), b.year()) }
        else { format!("{} {}–{} {} {}", a.day(), m3(a), b.day(), m3(b), b.year()) }
    } else { format!("{} {}", month_up(sd.month0() as usize), sd.year()) }));
    let mdays = { let (y, m) = (sd.year(), sd.month()); let nx = if m == 12 { chrono::NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { chrono::NaiveDate::from_ymd_opt(y, m + 1, 1) }; nx.map(|x| x.pred_opt().unwrap().day()).unwrap_or(30) };
    g.set_cal_sub(ss(if mode == "year" { t!("{} ИЗ {}", sd.ordinal(), days.len()) } else if mode == "week" { t!("НЕДЕЛЯ {}", sd.iso_week().week()) } else { t!("{} ИЗ {}", sd.day(), mdays) }));
    g.set_free_col(-1);
    g.set_free_free(-1);
    u.cal_free = None;
    {
        let tdy = pd(&today_s());
        g.set_cal_y(sd.year());
        g.set_cal_m(sd.month0() as i32);
        g.set_cal_now_y(tdy.year());
        g.set_cal_now_m(tdy.month0() as i32);
        g.set_cal_pos(cal::period_pos(&u.cal_sel, mode) as i32);
        let same = if mode == "year" { sd == tdy } else if mode == "week" { cal::start_of_week(sd) == cal::start_of_week(tdy) } else { (sd.year(), sd.month()) == (tdy.year(), tdy.month()) };
        g.set_cal_away(!same);
    }
    let mut filters: Vec<Opt> = FILTERS.iter().map(|(id, l, c)| Opt { id: ss(*id), label: ss(sputnik_core::i18n::tr(l)), hint: ss(""), hue: color(c), on: on(u, id) }).collect();
    if !REGIONAL.1.is_empty() {
        filters.push(Opt { id: ss("holidays"), label: ss(t!("Праздники · {}", REGIONAL.0)), hue: color("gold"), on: on(u, "holidays"), ..Default::default() });
    }
    g.set_cal_filters(model(filters));
    let tdy = today_s();
    let sel_month = &u.cal_sel[..7];
    let per_day_m = || -> Vec<(String, Vec<Item>)> { days.iter().map(|d| (d.clone(), day_items(app, u, d))).collect() };

    if mode == "week" {
        let per_day = super::calweek::render(app, u, g);
        super::calweek::render_draft(app, u, g);
        // свободное окно недели
        let mut m = Json::new();
        for (d, items) in &per_day {
            m.insert(d.clone(), Value::Array(items.iter().filter_map(|x| x.s.map(|(a0, b0)| json!({"s": a0, "e": b0}))).collect()));
        }
        let fut: Vec<String> = days.iter().filter(|d| d.as_str() >= tdy.as_str()).cloned().collect();
        let bw = cal::best_window(&Value::Object(m), &fut);
        let (a0, b0) = (days.first().map(|x| pd(x)).unwrap_or_default(), days.last().map(|x| pd(x)).unwrap_or_default());
        g.set_cal_head(ss(if a0.month() == b0.month() { t!("НЕДЕЛЯ · {}–{} {}", format!("{:02}", a0.day()), format!("{:02}", b0.day()), month_gen_up(b0.month0() as usize)) }
            else { t!("НЕДЕЛЯ · {} {} – {} {}", format!("{:02}", a0.day()), month3_up(a0.month0() as usize), format!("{:02}", b0.day()), month3_up(b0.month0() as usize)) }));
        let busy: f64 = per_day.iter().flat_map(|(_, it)| it.iter().filter(|x| x.chip.kind != 2).filter_map(|x| x.s.map(|(a0, b0)| b0 - a0))).sum();
        let hrs = (busy / 60.0).round() as i64;
        g.set_cal_head_r(ss(t!("ЗАНЯТО {} Ч", hrs)));
        let dues = per_day.iter().flat_map(|(_, it)| it.iter().filter(|x| x.chip.kind == 1 && x.session == -1)).count();
        g.set_cal_foot(ss(t!("ЗАГРУЗКА {} Ч · СРОКИ {}", hrs, dues)));
        let free_day = per_day.iter().position(|(d, it)| d.as_str() >= tdy.as_str() && it.iter().all(|x| x.chip.kind == 2 || (x.chip.kind == 1 && x.s.is_none())));
        g.set_free_free(free_day.map(|x| x as i32).unwrap_or(-1));
        if bw.is_object() {
            let (fs, fe) = (n(&bw["s"]).unwrap_or(0.0), n(&bw["e"]).unwrap_or(0.0));
            let dd = s(&bw["day"]).to_string();
            let (ts, te) = (cal::from_min(fs as i64), cal::from_min(fe as i64));
            g.set_free_hint(ss(t!("Свободно {}–{}", ts, te)));
            g.set_cal_foot_hl(ss(t!("СВОБОДНЕЕ ВСЕГО · {} {}–{}", text(&cal::day_label(&dd)["short"]).to_uppercase(), (fs / 60.0) as i64, (fe / 60.0).ceil() as i64)));
            if let Some(i) = days.iter().position(|x| *x == dd) {
                g.set_free_col(i as i32);
                let (fy, fh) = super::calweek::free_y(app, u, fs, fe);
                g.set_free_y(fy);
                g.set_free_h(fh);
            }
            u.cal_free = Some((dd, ts));
        } else {
            g.set_free_hint("".into());
            g.set_cal_foot_hl("".into());
        }
        g.set_cal_rule(ss(t!("ПН — ВС · 7 ДНЕЙ · ВИДНЫ ЧАСЫ С ДЕЛАМИ, ОСТАЛЬНОЕ — ЧИПАМИ")));
        let evs = per_day.iter().flat_map(|(_, it)| it.iter().filter(|x| x.chip.kind == 0)).count();
        let tks = per_day.iter().flat_map(|(_, it)| it.iter().filter(|x| x.chip.kind == 1).map(|x| x.chip.id.as_str())).collect::<std::collections::HashSet<_>>().len();
        g.set_cal_stamp(model(vec![ss(t!("ЛИСТ · КАЛЕНДАРЬ · НЕДЕЛЯ")), ss(sd_stamp()), ss(t!("СОБЫТИЙ {}", format!("{:02}", evs))), ss(t!("ЗАДАЧ {}", format!("{:02}", tks)))]));
    } else if mode == "year" {
        render_year(app, u, g, &days, &tdy);
    } else {
        let per_day = per_day_m();
        let out: Vec<Day> = per_day.iter().map(|(d, items)| {
            // месяц без времени (п. 47): ДР, весь день, по времени, сделанное в конце; «+N ещё» считает окно по высоте клетки
            let header = header_holiday(items);
            let chips: Vec<&Item> = items.iter().enumerate()
                .filter_map(|(i, x)| (x.chip.kind != 2 && Some(i) != header).then_some(x)).collect();
            let keys: Vec<(i32, Option<f64>, bool)> = chips.iter().map(|x| (x.chip.kind, x.s.map(|v| v.0), x.chip.done)).collect();
            let all: Vec<Chip> = sputnik_core::calweek::day_order(&keys).into_iter().map(|i| { let mut c = chips[i].chip.clone(); c.time = ss(""); c }).collect();
            let busy: f64 = items.iter().filter(|x| x.chip.kind != 2).filter_map(|x| x.s.map(|(a0, b0)| b0 - a0)).sum();
            let dl = cal::day_label(d);
            let (hl, hd) = if u.cal_sphere.is_empty(){habits_line(app, d)}else{Default::default()};
            Day {
                holiday: header.map(|i| ss(items[i].holiday.icon)).unwrap_or_default(),
                holiday_title: header.map(|i| items[i].chip.title.clone()).unwrap_or_default(),
                ymd: ss(d.clone()), label: ss(""), num: ss(format!("{:02}", dl["n"].as_u64().unwrap_or(0))), today: *d == tdy, sel: *d == u.cal_sel,
                more: 0, all: model(all), blocks: model(vec![]), habits: ss(hl),
                load: (busy / 480.0) as f32, in_month: &d[..7] == sel_month, hdots: model(hd), ..Default::default() }
        }).collect();
        let cnt = per_day.iter().filter(|(d, _)| &d[..7] == sel_month).flat_map(|(_, it)| it.iter().filter(|x| x.chip.kind != 2)).count();
        let bds = per_day.iter().filter(|(d, _)| &d[..7] == sel_month).flat_map(|(_, it)| it.iter().filter(|x| x.chip.kind == 3)).count();
        g.set_cal_head(ss(format!("{} {}", month_up(sd.month0() as usize), sd.year())));
        g.set_cal_head_r(ss(t!("{} ДНЕЙ · {} ДЕЛ", mdays, cnt)));
        g.set_days(model(out));
        g.set_free_hint("".into());
        g.set_now_col(-1);
        g.set_cal_foot(ss(t!("ПОЛОСКА ВНИЗУ КЛЕТКИ")));
        g.set_cal_foot_hl(ss(t!("ЗОЛОТО — ПРИВЫЧКИ СДЕЛАНЫ")));
        let (a0, b0) = (days.first().map(|x| pd(x)).unwrap_or_default(), days.last().map(|x| pd(x)).unwrap_or_default());
        g.set_cal_rule(ss(t!("{} — {} · {} НЕДЕЛЬ", a0.format("%d.%m"), b0.format("%d.%m"), days.len() / 7)));
        g.set_cal_stamp(model(vec![ss(t!("ЛИСТ · КАЛЕНДАРЬ · МЕСЯЦ")), ss(sd_stamp()), ss(t!("ДЕЛ {}", format!("{:02}", cnt))), ss(t!("ДР {}", format!("{:02}", bds)))]));
    }
    // панель дня
    let dl = cal::day_label(&u.cal_sel);
    g.set_day_title(ss(format!("{}, {}", text(&dl["weekday"]), text(&dl["title"]))));
    let rel = if u.cal_sel == tdy { t!(" · СЕГОДНЯ").to_string() } else if u.cal_sel == (pd(&tdy) + chrono::Duration::days(1)).format("%Y-%m-%d").to_string() { t!(" · ЗАВТРА").into() } else { String::new() };
    g.set_day_head(ss(format!("{} {}{}", short_up(&u.cal_sel), month3_up(sd.month0() as usize), rel)));
    let mut items = day_items(app, u, &u.cal_sel);
    // привычки дня — отдельным разделом
    let log = app.habit_log();
    let hs = if u.cal_sphere.is_empty(){app.space_habits()}else{vec![]};
    let hopts: Vec<Opt> = hs.iter().filter(|h| hb::scheduled_on(h, log, &u.cal_sel)).map(|h| {
        let goal = hb::goal_n(h);
        let hint = if goal > 1 { format!("{}/{}", hb::count_on(log, h, &u.cal_sel), goal) } else {
            let k = hb::stats(h, log)["streak"].as_i64().unwrap_or(0);
            let weekly = n(&h["perWeek"]).unwrap_or(0.0) > 0.0;
            if k == 0 { String::new() } else { format!("{} {}", k, if weekly { t!("НЕД") } else { t!("ДН") }) }
        };
        Opt { id: ss(text(&h["id"])), label: ss(text(&h["name"])), hint: ss(hint), hue: habit_color(h), on: hb::is_done(log, &h["id"], &u.cal_sel) }
    }).collect();
    g.set_day_habits_sum(ss(t!("ПРИВЫЧКИ · {} / {}", hopts.iter().filter(|o| o.on).count(), hopts.len())));
    g.set_day_habits(model(hopts));
    items.retain(|x| x.chip.kind != 2);
    items.sort_by(|a0, b0| a0.s.map(|x| x.0).unwrap_or(9999.0).partial_cmp(&b0.s.map(|x| x.0).unwrap_or(9999.0)).unwrap());
    g.set_day_count(ss(format!("{} {}", items.len(), hb::plural(items.len() as i64, ["ДЕЛО", "ДЕЛА", "ДЕЛ"]))));
    let nm = cal::now_min() as f64;
    let next = if u.cal_sel == tdy { items.iter().position(|x| !x.chip.done && x.s.map(|(_, e)| e > nm).unwrap_or(false)) } else { None };
    g.set_day_next(next.map(|x| x as i32).unwrap_or(-1));
    g.set_day_items(model(items.into_iter().map(|x| {
        let mut c = x.chip;
        c.time = match x.s {
            None => Default::default(),
            Some((start, end)) if c.kind == 0 && !x.sub.is_empty() =>
                ss(format!("{}–{}", cal::from_min(start as i64), cal::from_min(end as i64))),
            Some(_) if c.kind == 1 => match x.sub.split_once('–') {
                Some((start, end)) if !end.is_empty() && end != start => ss(x.sub),
                _ => c.time,
            },
            _ => c.time,
        };
        crate::DayEntry { chip: c, holiday: ss(x.holiday.icon) }
    }).collect()));
    g.set_add_time(ss(u.add_time.clone()));
}

fn sd_stamp() -> String {
    pd(&today_s()).format("%d.%m.%y").to_string()
}
