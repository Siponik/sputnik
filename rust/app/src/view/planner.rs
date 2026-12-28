//! Planned task starts are separate from deadlines and calendar sessions.
use super::*;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use sputnik_core::planning::day;

pub(super) fn month(
    today: NaiveDate,
    selected: Option<NaiveDate>,
    offset: i32,
) -> (String, Vec<crate::DpCell>) {
    let base = selected.unwrap_or(today);
    let month = base.year() * 12 + base.month0() as i32 + offset;
    let first_of = |m: i32| {
        NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1)
            .unwrap_or(today)
    };
    let first = first_of(month);
    let start = first - Duration::days(first.weekday().num_days_from_monday() as i64);
    let weeks = ((first_of(month + 1) - start).num_days() + 6) / 7;
    let cells = (0..weeks * 7)
        .map(|i| start + Duration::days(i))
        .map(|date| crate::DpCell {
            n: date.day() as i32,
            day: ss(date.to_string()),
            other: date.month() != first.month(),
            today: date == today,
            sel: Some(date) == selected,
        })
        .collect();
    (sputnik_core::i18n::month_year(first.month0() as usize, first.year()), cells)
}

pub fn render(app: &App, u: &Ui, g: &S) {
    let (plan, key) = if let Some(c) = &u.create {
        if c.kind != 0 {
            return;
        }
        (&c.plan, "draft")
    } else if let Some((_, id)) = &u.task {
        (app.lt(id), id.as_str())
    } else {
        g.set_plan_key(ss(""));
        return;
    };
    if g.get_plan_key().as_str() != key {
        g.set_plan_month_offset(0);
        g.set_plan_key(ss(key));
    }
    let today = sputnik_core::habits::now().date();
    let selected = sputnik_core::dates::parse_ymd(s(&plan["planDay"]));
    g.set_plan_today(ss(today.to_string()));
    g.set_plan_tomorrow(ss((today + Duration::days(1)).to_string()));
    g.set_plan_date(ss(selected.map(|d| d.format("%d.%m.%Y").to_string()).unwrap_or_default()));
    g.set_plan_time(ss(if selected.is_some() { s(&plan["planTime"]) } else { "" }));
    let (label, cells) = month(today, selected, g.get_plan_month_offset());
    g.set_plan_month(ss(label));
    g.set_plan_cells(model(cells));
}

pub fn wire(window: &AppWindow) {
    let g = window.global::<S>();
    let weak = window.as_weak();
    g.on_plan_month_step(move |step| {
        if let Some(window) = weak.upgrade() {
            let g = window.global::<S>();
            g.set_plan_month_offset((g.get_plan_month_offset() + step.signum()).clamp(-1200, 1200));
            let today = sputnik_core::habits::now().date();
            let selected = day(g.get_plan_date().as_str())
                .as_deref()
                .and_then(sputnik_core::dates::parse_ymd);
            let (label, cells) = month(today, selected, g.get_plan_month_offset());
            g.set_plan_month(ss(label));
            g.set_plan_cells(model(cells));
        }
    });
    let weak = window.as_weak();
    g.on_plan_set(move |date, time| {
        let start_day = day(date.as_str());
        if !date.is_empty() && start_day.is_none() {
            return;
        }
        let start_time = if start_day.is_some() && !time.is_empty() {
            let Ok(t) = NaiveTime::parse_from_str(time.as_str(), "%H:%M") else { return };
            Some(t.format("%H:%M").to_string())
        } else {
            None
        };
        if let Some(window) = weak.upgrade() {
            let g = window.global::<S>();
            g.set_plan_month_offset(0);
        }
        let patch = json!({"planDay": start_day, "planTime": start_time});
        act(|app, u| {
            if let Some(c) = u.create.as_mut() {
                if c.kind == 0 {
                    c.plan["planDay"] = patch["planDay"].clone();
                    c.plan["planTime"] = patch["planTime"].clone();
                }
            } else if let Some((_, id)) = &u.task {
                app.set_task(id, patch);
            }
        });
    });
}
