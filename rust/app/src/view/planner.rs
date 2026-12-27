use super::*;
use sputnik_core::{calendar::local_dt, planning::*};

#[derive(Default)]
pub struct Planner {
    task: Option<(String, String)>,
    event: Value,
    title: String,
    date: String,
    due: String,
    time: String,
    blocks: Vec<Value>,
    error: String,
}

fn display(day: &str) -> String {
    sputnik_core::dates::parse_ymd(day)
        .map(|d| d.format("%d.%m.%Y").to_string())
        .unwrap_or_default()
}

fn label(l: &Value) -> String {
    let count = sessions(l).len();
    let date = display(s(&l["planDay"]));
    match (date.is_empty(), count) {
        (true, 0) => t!("＋ Запланировать работу").into(),
        (false, 0) => t!("План · {}", date),
        (_, _) => t!("План {} · сессий {}", date, count),
    }
}

pub fn render(app: &App, u: &Ui, g: &S) {
    if let Some(c) = &u.create {
        g.set_c_plan(ss(label(&c.plan)));
    }
    if let Some((_, id)) = &u.task {
        g.set_t_plan(ss(label(app.lt(id))));
    }
    g.set_plan_visible(u.planner.is_some());
    let Some(p) = &u.planner else { return };
    g.set_plan_event(p.event.is_object());
    g.set_plan_title(ss(p.title.clone()));
    g.set_plan_today(ss(display(&today_s())));
    g.set_plan_tomorrow(ss((sputnik_core::habits::now().date()
        + chrono::Duration::days(1))
    .format("%d.%m.%Y")
    .to_string()));
    g.set_plan_date(ss(display(&p.date)));
    g.set_plan_due(ss(if p.due.is_empty() {
        t!("Без срока").into()
    } else {
        t!("Срок сдачи · {} {}", display(&p.due), &p.time)
    }));
    g.set_plan_error(ss(p.error.clone()));
    g.set_plan_rows(model(
        p.blocks
            .iter()
            .map(|b| {
                let mut row = dialogs::opt(
                    display(s(&b["day"])),
                    text(&b["s"]),
                    after_due(b, &p.due, &p.time),
                );
                row.hint = ss(text(&b["e"]));
                row
            })
            .collect(),
    ));
}

pub fn open_event(app: &App, u: &mut Ui, id: &str) {
    let (cal, eid) = id.split_once('|').unwrap_or(("", id));
    let Some(e) = app
        .events
        .iter()
        .find(|e| e["id"] == eid && (cal.is_empty() || e["calId"] == cal))
    else {
        return;
    };
    if let (Some(a), Some(b)) = (
        local_dt(s(&e["start"]["dateTime"])),
        local_dt(s(&e["end"]["dateTime"])),
    ) {
        if a.date() == b.date() && !App::is_birthday(e) && a < b {
            let date = a.date().to_string();
            let block = json!({"day":date,"s":a.format("%H:%M").to_string(),"e":b.format("%H:%M").to_string()});
            u.planner = Some(Planner {
                event: e.clone(),
                title: App::event_title(e),
                date,
                blocks: vec![block],
                ..Default::default()
            });
            return;
        }
    }
    if let Some(link) = e["htmlLink"].as_str() {
        let _ = open::that(link);
    }
}

pub fn wire(g: &S) {
    g.on_plan_open(|draft| {
        act(|app, u| {
            let (task, title, due, time, l) = if draft {
                let Some(c) = &u.create else { return };
                let x = dialogs::resolved(c);
                (
                    None,
                    text(&x["title"]),
                    text(&x["day"]),
                    text(&x["slot"]["s"]),
                    &c.plan,
                )
            } else {
                let Some((list, id)) = &u.task else { return };
                let Some(t) = app.task(list, id) else { return };
                let l = app.lt(id);
                (
                    u.task.clone(),
                    text(&t["title"]),
                    day10(&t["due"]),
                    text(&l["slot"]["s"]),
                    l,
                )
            };
            u.planner = Some(Planner {
                task,
                title,
                due,
                time,
                date: text(&l["planDay"]),
                blocks: sessions(l).to_vec(),
                ..Default::default()
            });
        })
    });
    g.on_plan_action(|action,index,date,start,end| act(|app,u| {
        let Some(p) = u.planner.as_mut() else { return };
        p.error.clear();
        match action.as_str() {
            "cancel" => u.planner = None,
            "remove" => if index >= 0 && (index as usize) < p.blocks.len() { p.blocks.remove(index as usize); },
            "add" | "save" => {
                if action == "add" || p.event.is_object() {
                    let Some(b) = session(&date,&start,&end) else {
                        p.error = t!("Укажите дату и время в пределах дня. Конец должен быть позже начала.").into();
                        return;
                    };
                    if p.event.is_object() {
                        app.move_event(&p.event,&b);
                        u.planner = None;
                        return;
                    }
                    if let Some(old) = p.blocks.get_mut(index as usize) { *old = b; }
                    else { p.blocks.push(b); }
                    p.blocks.sort_by_key(|v| (text(&v["day"]),text(&v["s"])));
                    return;
                }
                let plan = day(&date);
                if !date.trim().is_empty() && plan.is_none() { p.error = t!("Проверьте дату плана").into(); return; }
                let patch = json!({"planDay":plan,"sessions":p.blocks});
                if let Some((list,id)) = &p.task {
                    if app.task(list,id).is_none() { p.error = t!("Задача недоступна").into(); return; }
                    app.set_task(id,patch);
                } else if let Some(c) = &mut u.create { c.plan = patch; }
                u.planner = None;
            }
            _ => {}
        }
    }));
}
