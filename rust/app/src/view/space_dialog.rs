use super::*;
use sputnik_core::{
    i18n::tr,
    space_templates::{plan, Plan, NAMES},
};

pub struct Draft {
    team: bool,
    plan: Plan,
    pub(super) busy: bool,
    error: String,
}

pub fn render(u: &Ui, g: &S) {
    let Some(d) = &u.space_dialog else {
        g.set_space_open(false);
        return;
    };
    g.set_space_team(d.team);
    g.set_space_busy(d.busy);
    g.set_space_error(ss(&d.error));
    g.set_space_presets(model(
        NAMES
            .iter()
            .map(|name| Opt {
                label: ss(tr(name)),
                on: *name == d.plan.name,
                ..Default::default()
            })
            .collect(),
    ));
    g.set_space_count(d.plan.lists.iter().filter(|l| l.enabled).count() as i32);
    g.set_space_rows(model(
        d.plan
            .lists
            .iter()
            .map(|l| {
                let (kind, key) = match s(&l.settings["view"]) {
                    "pipe" => (t!("Конвейер"), "cols"),
                    "stickers" => (t!("Стикеры"), "labels"),
                    _ => (t!("Канбан"), "cols"),
                };
                Opt {
                    label: ss(&l.title),
                    id: ss(kind),
                    on: l.enabled,
                    hint: ss(a(&l.settings[key])
                        .iter()
                        .map(|c| s(&c["name"]))
                        .collect::<Vec<_>>()
                        .join(" · ")),
                    ..Default::default()
                }
            })
            .collect(),
    ));
    g.set_space_open(true);
}

pub fn wire(g: &S) {
    g.on_sph_new(|team| {
        act(|_, u| {
            if u.space_dialog.is_none() {
                u.space_dialog = Some(Draft {
                    team,
                    plan: plan(0).unwrap(),
                    busy: false,
                    error: String::new(),
                });
            }
        })
    });
    g.on_space_cancel(|| {
        act(|_, u| {
            if u.space_dialog.as_ref().is_some_and(|d| !d.busy) {
                u.space_dialog = None;
            }
        })
    });
    g.on_space_select(|i| {
        act(|_, u| {
            if let Some(d) = u.space_dialog.as_mut().filter(|d| !d.busy) {
                if let Some(p) = plan(i as usize) {
                    if p.name != d.plan.name {
                        d.plan = p;
                    }
                }
            }
        })
    });
    g.on_space_toggle(|i| {
        act(|_, u| {
            if let Some(l) = u
                .space_dialog
                .as_mut()
                .filter(|d| !d.busy)
                .and_then(|d| d.plan.lists.get_mut(i as usize))
            {
                l.enabled = !l.enabled;
            }
        })
    });
    g.on_space_create(|name| {
        act(|app, u| {
            let Some(d) = u.space_dialog.as_mut().filter(|d| !d.busy) else {
                return;
            };
            let name = name.trim();
            if name.is_empty() {
                d.error = t!("Нужно название сферы").into();
                return;
            }
            d.busy = true;
            d.error.clear();
            let lists = d.plan.selected();
            if app.native {
                let id = app.save_sphere(None,json!({"name":name,"color":"clay"}));
                for list in lists {
                    let mut fields = list.settings;
                    fields["sphere"] = json!(id);
                    app.native_list(&list.title,fields);
                }
                u.space_dialog = None;
                u.tab = 2;
                u.arch = false;
                u.sphere_page = 0;
                u.sph = Some(id);
                return;
            }
            app.create_space(name.into(), d.team, lists, |result| {
                super::wire::ui_now(|u| match result {
                    Ok(id) => {
                        u.space_dialog = None;
                        u.tab = 2;
                        u.arch = false;
                        u.sphere_page = 0;
                        u.sph = Some(id);
                    }
                    Err(error) => {
                        if let Some(d) = &mut u.space_dialog {
                            d.busy = false;
                            d.error = error;
                        }
                    }
                })
            });
        })
    });
}
