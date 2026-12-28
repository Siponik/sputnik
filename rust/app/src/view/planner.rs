//! Shared inline controls for the task draft and task details.
use super::*;
use sputnik_core::planning::*;

fn display(day: &str) -> String {
    sputnik_core::dates::parse_ymd(day)
        .map(|d| d.format("%d.%m.%Y").to_string())
        .unwrap_or_default()
}

pub fn render(app: &App, u: &Ui, g: &S) {
    let (l, due, time, key) = if let Some(c) = &u.create {
        if c.kind != 0 {
            return;
        }
        let x = dialogs::resolved(c);
        (
            &c.plan,
            text(&x["day"]),
            text(&x["slot"]["s"]),
            String::from("draft"),
        )
    } else if let Some((list, id)) = &u.task {
        let Some(t) = app.task(list, id) else { return };
        let l = app.lt(id);
        (l, day10(&t["due"]), text(&l["slot"]["s"]), id.clone())
    } else {
        g.set_plan_key(ss(""));
        return;
    };
    g.set_plan_key(ss(key));
    g.set_plan_today(ss(display(&today_s())));
    g.set_plan_tomorrow(ss((sputnik_core::habits::now().date()
        + chrono::Duration::days(1))
    .format("%d.%m.%Y")
    .to_string()));
    g.set_plan_date(ss(display(s(&l["planDay"]))));
    g.set_plan_rows(model(
        sessions(l)
            .iter()
            .map(|b| {
                let mut row = dialogs::opt(
                    display(s(&b["day"])),
                    text(&b["s"]),
                    after_due(b, &due, &time),
                );
                row.hint = ss(text(&b["e"]));
                row
            })
            .collect(),
    ));
}

pub fn wire(g: &S) {
    g.on_plan_action(|action, index, date, start, end| {
        let mut ok = false;
        act(|app, u| {
            let mut plan = if let Some(c) = &u.create {
                c.plan.clone()
            } else if let Some((_, id)) = &u.task {
                app.lt(id).clone()
            } else {
                return;
            };
            let patch = if action == "day" {
                let d = day(&date);
                if !date.is_empty() && d.is_none() {
                    return;
                }
                json!({"planDay":d})
            } else {
                let mut blocks = sessions(&plan).to_vec();
                if action == "remove" {
                    if index < 0 || index as usize >= blocks.len() {
                        return;
                    }
                    blocks.remove(index as usize);
                } else {
                    let Some(b) = session(&date, &start, &end) else {
                        return;
                    };
                    if index == -1 {
                        blocks.push(b);
                    } else if let Some(old) = blocks.get_mut(index as usize) {
                        *old = b;
                    } else {
                        return;
                    }
                    blocks.sort_by_key(|v| (text(&v["day"]), text(&v["s"])));
                }
                json!({"sessions":blocks})
            };
            if let Some(c) = &mut u.create {
                for (k, v) in o(&patch) {
                    plan[k] = v.clone();
                }
                c.plan = plan;
            } else if let Some((_, id)) = &u.task {
                app.set_task(id, patch);
            }
            ok = true;
        });
        ok
    });
}
