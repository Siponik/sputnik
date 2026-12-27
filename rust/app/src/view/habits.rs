//! Модели «Привычек»: карточки на сегодня и таблица месяца.
use sputnik_core::t;
use super::*;
use super::today::habit_color;
use crate::{HabitCard, MonthRow, Opt};
use chrono::Datelike;
use sputnik_core::habits as hb;

/// Состояние дня числом для окна: 0 нет · 1 сделано · 2 частично · 3 не по расписанию · 4 сегодня · 5 не считать.
pub fn st_num(st: &str, today: bool) -> i32 {
    match st {
        "d" => 1,
        "p" => 2,
        "o" => 3,
        "f" => 6,
        "k" => 5,
        _ if today => 4,
        "w" => 3,
        _ => 0,
    }
}

pub fn period_date(offset: i32) -> chrono::NaiveDate {
    let now = hb::now().date();
    let month = now.year() * 12 + now.month0() as i32 + offset;
    chrono::NaiveDate::from_ymd_opt(month.div_euclid(12), month.rem_euclid(12) as u32 + 1, 1)
        .expect("bounded habit period")
}

fn icon(h: &Value) -> slint::SharedString {
    ss(text(&h["icon"]))
}

pub fn render(app: &App, u: &Ui, g: &S) {
    let log = app.habit_log();
    let tdy = today_s();
    let mut hs = app.space_habits();
    hs.retain(|h| u.habit_part == "all" || hb::part_of(h) == u.habit_part);
    let total = hs.len();
    g.set_habit_filtered(u.habit_part != "all");
    g.set_habit_mode(ss(u.habit_mode.clone()));
    let mut parts = vec![Opt { id: ss("all"), label: ss(t!("Все")), hint: ss(""), hue: color("accent"), on: u.habit_part == "all" }];
    for p in a(&hb::parts()) {
        parts.push(Opt { id: ss(text(&p["id"])), label: ss(text(&p["name"])), hint: ss(""), hue: color("accent"), on: u.habit_part == s(&p["id"]) });
    }
    g.set_parts(model(parts));
    if matches!(u.habit_mode.as_str(), "month" | "year") {
        g.set_habit_meta(ss(t!("{} {}", total, hb::plural(total as i64, ["ПРИВЫЧКА", "ПРИВЫЧКИ", "ПРИВЫЧЕК"]))));
        render_period(&hs, log, u, g);
        return;
    }
    let plan = hs.iter().filter(|h| hb::in_day_plan(h, log, &tdy));
    let planned = plan.clone().count();
    let done = plan.filter(|h| hb::is_done(log, &h["id"], &tdy)).count();
    g.set_habit_meta(ss(t!("{} {} · СЕГОДНЯ {} / {}", total, hb::plural(total as i64, ["ПРИВЫЧКА", "ПРИВЫЧКИ", "ПРИВЫЧЕК"]), done, planned)));
    let cards: Vec<HabitCard> = hs.iter().map(|h| {
        let st = hb::stats(h, log);
        let k = st["streak"].as_i64().unwrap_or(0);
        let weekly = n(&h["perWeek"]).unwrap_or(0.0) > 0.0;
        let (caption, highlight) = foot(h, log, k, &tdy);
        HabitCard {
            id: ss(text(&h["id"])),
            name: ss(text(&h["name"])),
            icon: icon(h),
            excused: hb::is_off(log, &h["id"], &tdy),
            hue: habit_color(h),
            streak: k as i32,
            streak_label: ss(if weekly { hb::plural(k, ["неделя", "недели", "недель"]).to_string() } else { hb::plural(k, hb::unit_forms(h)).to_string() }),
            line: ss(hb::card_line(h, log)),
            sched: ss(hb::schedule_line(h)),
            done: hb::is_done(log, &h["id"], &tdy),
            count: hb::count_on(log, h, &tdy) as i32,
            goal: hb::goal_n(h) as i32,
            week: model(hb::week_row(h, log).iter().map(|x| st_num(s(&x["st"]), t(&x["today"]))).collect()),
            off: !hb::in_day_plan(h, log, &tdy),
            sched_up: ss(sched_up(h)),
            unit_up: ss(if k == 0 && hb::broken(h, log).is_object() { t!("СЕРИЯ НА ПАУЗЕ").to_string() } else if weekly { t!("НЕД ПОДРЯД").into() } else { t!("ДН ПОДРЯД").into() }),
            foot: ss(caption),
            foot_hi: highlight,
            now_i: hb::dow(hb::now().date()) as i32,
            letter: ss(text(&h["name"]).chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()),
        }
    }).collect();
    g.set_habits(model(cards));
    let tip = hb::habit_tip(&hs, log).map(|t0| t!("«{}» срывается {} раз — попробуй сразу после «{}», в {}", text(&t0.habit["name"]), t0.misses, text(&t0.anchor["name"]), t0.time));
    g.set_habit_tip(ss(tip.unwrap_or_default()));
    // панель выбранной привычки
    let sel = hs.iter().find(|h| text(&h["id"]) == u.habit_sel).or(hs.first());
    if let Some(h) = sel {
        let st = hb::stats(h, log);
        let k = st["streak"].as_i64().unwrap_or(0);
        let weekly = n(&h["perWeek"]).unwrap_or(0.0) > 0.0;
        let nd = hb::now().date();
        g.set_hp_id(ss(text(&h["id"])));
        g.set_hp_name(ss(text(&h["name"]).to_uppercase()));
        g.set_hp_hue(habit_color(h));
        g.set_hp_sched(ss(hb::schedule_label(&h["days"]).to_uppercase()));
        g.set_hp_streak(k as i32);
        let passed = [7, 21, 50, 100].iter().any(|m| k == *m) || (k > 7 && [7i64, 21, 50, 100].contains(&k));
        g.set_hp_label(ss(format!("{}{}", if weekly { t!("НЕД ПОДРЯД") } else { if k % 10 == 1 && k % 100 != 11 { t!("ДЕНЬ ПОДРЯД") } else { t!("ДН ПОДРЯД") } }, if passed || k >= 7 { t!(" · ВЕХА ПРОЙДЕНА") } else { "" })));
        g.set_hp_ms((hb::milestone_pos(k as f64) / 100.0) as f32);
        g.set_hp_month(ss(sputnik_core::i18n::month(nd.month0() as usize).to_uppercase()));
        let mg = hb::month_grid(h, log, nd.year(), nd.month0() as i32);
        let mut cells: Vec<Opt> = a(&mg["cells"]).iter().map(|c| {
            let stt = s(&c["state"]);
            let hint = if hb::is_off(log, &h["id"], s(&c["key"])) { "excused" } else if stt.contains("done") { "done" } else if stt.starts_with("today") { "today" } else { stt };
            Opt { id: ss(c["n"].as_i64().map(|x| x.to_string()).unwrap_or_default()), label: ss(""), hint: ss(hint), hue: habit_color(h), on: false }
        }).collect();
        while cells.last().map(|c| c.hint.as_str() == "blank").unwrap_or(false) { cells.pop(); }
        g.set_hp_cells(model(cells));
        let mr = hb::month_row(h, log, nd.year(), nd.month0() as i32);
        g.set_hp_stats(strings(vec![st["best"].as_i64().unwrap_or(0).to_string(), hb::total_done(h, log).to_string(), mr["pct"].as_i64().map(|x| format!("{x}%")).unwrap_or("—".into())]));
        let w = hb::habit_win(h);
        g.set_hp_win(ss(if w.is_object() { format!("{} — {}", text(&w["s"]), text(&w["e"])) } else { t!("в любое время").into() }));
        g.set_hp_part(ss(hb::part_name(h).to_uppercase()));
        g.set_hp_tg(h["remind"]["tg"] != false);
        g.set_hp_winrem(h["remind"]["win"] != false);
    } else {
        g.set_hp_id("".into());
    }
}

fn render_period(habits: &[Value], log: &Value, u: &Ui, g: &S) {
    let now = hb::now().date();
    let year_view = u.habit_mode == "year";
    let date = period_date(u.habit_period);
    let year = date.year();
    let months: Vec<u32> = if year_view { (1..=12).collect() } else { vec![date.month()] };
    let first = chrono::NaiveDate::from_ymd_opt(year, months[0], 1).unwrap();
    let days = if year_view {
        chrono::NaiveDate::from_ymd_opt(year, 12, 31).unwrap().ordinal()
    } else {
        (28..=31).rev().find(|&day| date.with_day(day).is_some()).unwrap()
    };
    let today_index = (now - first).num_days() + 1;
    g.set_hm_today(if year_view {
        if year == now.year() { now.month() as i32 } else { 0 }
    } else if (1..=i64::from(days)).contains(&today_index) { today_index as i32 } else { 0 });
    g.set_hm_can_next(if year_view { year < now.year() } else { date < now.with_day(1).unwrap() });
    let month_starts: Vec<i32> = months.iter().map(|&m| {
        chrono::NaiveDate::from_ymd_opt(year, m, 1).unwrap().ordinal0() as i32
    }).collect();
    g.set_hm_month_starts(model(month_starts.clone()));
    g.set_hm_start(first.weekday().num_days_from_monday() as i32);
    g.set_hm_title(ss(if year_view { year.to_string() } else {
        format!("{} {}", sputnik_core::i18n::month(date.month0() as usize), year)
    }));
    g.set_month_days(strings(if year_view {
        months.iter().map(|&m| sputnik_core::i18n::month((m - 1) as usize).chars().take(3).collect::<String>().to_uppercase()).collect()
    } else { (1..=days).map(|d| d.to_string()).collect() }));
    g.set_hm_wd(strings(if year_view { Vec::new() } else {
        (1..=days).map(|d| sputnik_core::i18n::wd(date.with_day(d).unwrap().weekday().num_days_from_monday() as usize).to_uppercase()).collect()
    }));

    let mut daily = vec![(0, 0); days as usize];
    let mut daily_colors = vec![Vec::new(); days as usize];
    let (mut total_done, mut total_plan) = (0, 0);
    let rows = habits.iter().map(|h| {
        let mut cells = Vec::new();
        let mut excused = Vec::new();
        let (mut done, mut plan) = (0, 0);
        for (index, &month) in months.iter().enumerate() {
            let row = hb::month_row(h, log, year, month as i32 - 1);
            let mut month_plan = row["sched"].as_i64().unwrap_or_default();
            let month_done = row["done"].as_i64().unwrap_or_default();
            let mut has_excused_day = false;
            for (day, cell) in a(&row["cells"]).iter().enumerate() {
                let state = s(&cell["st"]);
                let today = t(&cell["today"]);
                let pending = today && state == "w" && hb::in_day_plan(h, log, s(&cell["day"]));
                if pending && n(&h["perWeek"]).unwrap_or(0.0) <= 0.0 {
                    month_plan += 1;
                }
                let daily_index = day + if year_view { month_starts[index] as usize } else { 0 };
                if matches!(state, "d" | "p" | "m") || pending {
                    daily[daily_index].1 += 1;
                }
                if state == "d" {
                    daily[daily_index].0 += 1;
                    if !year_view { daily_colors[daily_index].push(habit_color(h)); }
                }
                has_excused_day |= state == "k";
                if !year_view { cells.push(st_num(state, today)); }
            }
            if year_view {
                cells.push(if month_plan > 0 { ((month_done * 100 + month_plan / 2) / month_plan) as i32 } else { -1 });
                excused.push(has_excused_day);
            }
            done += month_done;
            plan += month_plan;
        }
        total_done += done;
        total_plan += plan;
        MonthRow { id: ss(text(&h["id"])), name: ss(text(&h["name"])), icon: icon(h), hue: habit_color(h),
            summary: ss(period_summary(done, plan)), cells: model(cells), excused: model(excused) }
    }).collect::<Vec<_>>();
    g.set_habit_month(model(rows));
    g.set_hm_total(ss(period_summary(total_done, total_plan)));
    g.set_hm_activity(model(daily.iter().map(|&(done, plan)| {
        if plan == 0 { -1.0 } else { done as f32 / plan as f32 }
    }).collect()));
    g.set_hm_colors(model(daily_colors.into_iter().map(model).collect()));
    g.set_hm_full(daily.iter().filter(|&&(done, plan)| plan > 0 && done == plan).count() as i32);
    g.set_hm_counts(strings(daily.iter().map(|&(done, plan)| {
        if plan == 0 { String::new() } else { format!("{done}/{plan}") }
    }).collect()));
}

fn period_summary(done: i64, plan: i64) -> String {
    if plan == 0 { return "—".into(); }
    format!("{done}/{plan}  ·  {}%", (done * 100 + plan / 2) / plan)
}

fn sched_up(h: &Value) -> String {
    let pw = n(&h["perWeek"]).unwrap_or(0.0);
    let first = if pw > 0.0 { t!("{} В НЕД", pw as i64) } else if hb::goal_n(h) > 1 {
        format!("{} {}", hb::goal_n(h), text(&h["goal"]["unit"]).to_uppercase())
    } else { hb::schedule_label(&h["days"]).to_uppercase() };
    let p = hb::part_of(h);
    if hb::goal_n(h) > 1 || p == "any" || p.is_empty() { first } else { format!("{} · {}", first, hb::part_name(h).to_uppercase()) }
}

/// Нижняя строка карточки: веха, счётчик или окно; true — золотом.
fn foot(h: &Value, log: &Value, k: i64, tdy: &str) -> (String, bool) {
    let pw = n(&h["perWeek"]).unwrap_or(0.0);
    if pw > 0.0 {
        let c = hb::week_row(h, log).iter().filter(|x| s(&x["st"]) == "d").count();
        return (t!("{} / {} НА НЕДЕЛЕ", c, pw as i64), false);
    }
    if hb::goal_n(h) > 1 {
        return (t!("{} / {} СЕГОДНЯ", hb::count_on(log, h, tdy), hb::goal_n(h)), false);
    }
    if hb::broken(h, log).is_object() {
        return (t!("ВЧЕРА ПРОПУСК").into(), false);
    }
    if k > 0 {
        let m = hb::next_milestone(k as f64);
        return (t!("→ {} · ЧЕРЕЗ {} ДН", m, m - k), true);
    }
    let w = hb::habit_win(h);
    if w.is_object() { (t!("ОКНО {}–{}", text(&w["s"]), text(&w["e"])), false) } else { (String::new(), false) }
}
