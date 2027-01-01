//! Короткий код нужен для поиска. Для переходов и карточек используем полный ключ.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use sha2::{Digest, Sha256};

const PREFIX: &str = "sputnik-beta://task/";

#[derive(Debug, PartialEq)]
pub struct Reference {
    project: String,
    id: String,
}

impl Reference {
    fn new(app: &App, id: &str) -> Self {
        Self {
            project: if app.native {
                app.team.current.clone()
            } else {
                String::new()
            },
            id: id.into(),
        }
    }
    fn url(&self) -> String {
        format!(
            "{PREFIX}{}",
            B64.encode(format!("{}\0{}", self.project, self.id))
        )
    }
    pub fn parse(value: &str) -> Option<Self> {
        let token = value.strip_prefix(PREFIX)?;
        if token.len() > 2048 {
            return None;
        }
        let decoded = String::from_utf8(B64.decode(token).ok()?).ok()?;
        let (project, id) = decoded.split_once('\0')?;
        if id.is_empty()
            || id.starts_with("tmp-")
            || project.chars().chain(id.chars()).any(char::is_control)
        {
            return None;
        }
        Some(Self {
            project: project.into(),
            id: id.into(),
        })
    }
}

pub fn code(id: &str) -> String {
    if id.is_empty() || id.starts_with("tmp-") {
        return String::new();
    }
    let hash = Sha256::digest(id.as_bytes());
    let letter = |i: usize| char::from(b'A' + hash[i] % 26);
    format!(
        "{}{}{}-{:03}",
        letter(0),
        letter(1),
        letter(2),
        u16::from_be_bytes([hash[3], hash[4]]) % 1000
    )
}

fn lookup<'a>(app: &'a App, r: &Reference) -> Option<(String, &'a Value)> {
    if app.flags.need_login {
        return None;
    }
    let list = app.list_of_task(&r.id)?;
    if !app.space_lists().any(|l| l["id"] == list) {
        return None;
    }
    let task = app.task(&list, &r.id).filter(|t| App::top(t))?;
    Some((list, task))
}

fn project_task(app: &App, r: &Reference) -> Option<(String, Value)> {
    if r.project.is_empty() {
        return lookup(app, r).map(|(l, t)| (l, t.clone()));
    }
    let doc = &app.team.data()["docs"][&r.project];
    if !doc["people"][&app.team.email].is_string() {
        return None;
    }
    let surface = sputnik_core::workspace::surface(doc);
    o(&surface["tasks"]).iter().find_map(|(list, tasks)| {
        if surface["layer"]["lists"][list]["gone"] == true {
            return None;
        }
        a(tasks)
            .iter()
            .find(|t| t["id"] == r.id && App::top(t))
            .map(|t| (list.clone(), t.clone()))
    })
}

#[derive(Default)]
pub(super) struct Details {
    pub title: String,
    pub status: String,
    pub done: bool,
    pub writable: bool,
    pub subs: Vec<Opt>,
    pub stages: Vec<Opt>,
    pub chips: Vec<Opt>,
    pub priority: i32,
}

fn writable(app: &App, r: &Reference) -> bool {
    if app.flags.need_login || app.native {
        return false;
    }
    r.project.is_empty()
        || (r.project == app.team.current
            && sputnik_core::workspace::can_edit(s(&app.current_doc()["people"][&app.team.email])))
}

pub(super) fn describe(app: &App, url: &str) -> Option<Details> {
    use sputnik_core::templates as tpl;
    let r = Reference::parse(url)?;
    let (list, task) = project_task(app, &r)?;
    let done = App::is_done(&task);
    let doc;
    let (layer, subs) = if r.project.is_empty() {
        (&app.layer, app.subtasks(&list, &r.id))
    } else {
        doc = sputnik_core::workspace::surface(&app.team.data()["docs"][&r.project]);
        let subs = a(&doc["tasks"][&list])
            .iter()
            .filter(|v| v["parent"] == r.id && v["deleted"] != true)
            .cloned()
            .collect();
        (&doc["layer"], subs)
    };
    let meta = &layer["tasks"][&r.id];
    let board = tpl::board_of(&list, layer);
    let cols = a(&board["cols"]);
    let selected = if done {
        "done"
    } else if meta["status"] != "done" && cols.iter().any(|c| c["id"] == meta["status"]) {
        s(&meta["status"])
    } else {
        cols.first().map(|c| s(&c["id"])).unwrap_or("inbox")
    };
    let stages: Vec<Opt> = cols
        .iter()
        .map(|c| Opt {
            id: ss(text(&c["id"])),
            label: ss(text(&c["name"])),
            hue: color(&tpl::col_color(c)),
            on: c["id"] == selected,
            ..Default::default()
        })
        .collect();
    let status = stages
        .iter()
        .find(|c| c.on)
        .map(|c| c.label.to_string())
        .unwrap_or_else(|| {
            if done {
                t!("Готово").into()
            } else {
                t!("Открыта").into()
            }
        });
    let chips = a(&meta["labels"])
        .iter()
        .filter_map(|id| a(&board["labels"]).iter().find(|label| label["id"] == *id))
        .map(|c| Opt {
            label: ss(text(&c["name"])),
            hue: color(&tpl::col_color(c)),
            ..Default::default()
        })
        .collect();
    Some(Details {
        title: text(&task["title"]),
        status,
        done,
        stages,
        chips,
        priority: meta["priority"].as_i64().unwrap_or_default() as i32,
        writable: writable(app, &r),
        subs: subs
            .into_iter()
            .map(|t| Opt {
                id: ss(text(&t["id"])),
                label: ss(text(&t["title"])),
                on: App::is_done(&t),
                ..Default::default()
            })
            .collect(),
    })
}

// Проверяем ссылку, права и принадлежность подзадачи заново при каждом действии.
// Для другого проекта оставляем доступным только переход к исходной задаче.
fn update(app: &mut App, r: &Reference, op: &str, value: &str) {
    if !writable(app, r) {
        return;
    }
    let Some((list, task)) = project_task(app, r) else {
        return;
    };
    let apply = |app: &mut App| match op {
        "toggle" => {
            if let Some(sub) = app
                .subtasks(&list, &r.id)
                .into_iter()
                .find(|t| t["id"] == value)
            {
                app.toggle_done(&list, &sub);
            }
        }
        "add" if !value.trim().is_empty() => {
            app.add_subtask(&list, &r.id, value.trim());
        }
        "stage" => {
            let board = app.board(&list);
            if let Some(i) = a(&board["cols"]).iter().position(|c| c["id"] == value) {
                if board["view"] == "pipe" {
                    app.flow_move(&list, &r.id, i, 999);
                } else {
                    app.set_stage(&list, &task, value);
                }
            }
        }
        _ => {}
    };
    if r.project.is_empty() {
        apply(app)
    } else {
        app.with_board(true, apply)
    }
}

pub fn paste(app: &mut App, u: &mut Ui, url: &str, x: f64, y: f64) -> bool {
    let Some(r) = Reference::parse(url) else {
        return false;
    };
    if project_task(app, &r).is_none() {
        app.say(t!("Задача недоступна в этом пространстве"));
        return true;
    }
    canvas::change(app, u, |c| {
        let id = c
            .doc
            .add("text", x - 168., y - 126., 336., 252., &code(&r.id));
        if let Some(n) = c.doc.node_mut(&id) {
            n.set_str("sputnikKind", "task");
            n.set_str("sputnikTask", url);
        }
        c.sel = vec![id];
        c.edge.clear();
    });
    true
}

pub fn open(app: &mut App, u: &mut Ui, url: &str) -> bool {
    let Some(r) = Reference::parse(url) else {
        return false;
    };
    if app.flags.need_login || app.native {
        return false;
    }
    let Some((list, _)) = project_task(app, &r) else {
        return false;
    };
    if r.project != app.team.current {
        wire::save_draft(app, u);
        if u.note_dirty || u.create.is_some() || u.confirm.is_some() {
            return false;
        }
        if r.project.is_empty() {
            let switch = format!("switch:{}", app.active_space);
            spaces::pick(app, u, menu::Menu::default(), &switch);
        } else {
            app.team.focus = Some(r.project.clone());
            spaces::prepare(app, u);
        }
    }
    if !r.project.is_empty() {
        u.tab = 2;
        u.board = list.clone();
    }
    u.task = Some((list, r.id));
    u.saved.clear();
    true
}

pub fn search(app: &App, query: &str) -> Vec<Opt> {
    let q = query.trim().to_lowercase();
    let mut tasks = vec![];
    for list in app.space_lists() {
        for t in app.tasks_of(s(&list["id"])).iter().filter(|t| App::top(t)) {
            let id = s(&t["id"]);
            let code = code(id);
            if code.is_empty() {
                continue;
            }
            let title = s(&t["title"]);
            if !q.is_empty()
                && !title.to_lowercase().contains(&q)
                && !code.to_lowercase().contains(&q)
            {
                continue;
            }
            tasks.push(Opt {
                id: ss(Reference::new(app, id).url()),
                label: ss(format!("{code}   {title}")),
                hint: ss(text(&list["title"])),
                on: App::is_done(t),
                ..Default::default()
            });
            if tasks.len() == 32 {
                return tasks;
            }
        }
    }
    tasks
}

pub fn wire(g: &S) {
    g.on_cv_task_action(|id, op, value| {
        act(|app, u| {
            let Some(node) =
                u.cv.as_ref()
                    .and_then(|cv| cv.doc.node(&id))
                    .filter(|n| n.visual_kind() == "task")
            else {
                return;
            };
            if let Some(r) = node
                .0
                .get("sputnikTask")
                .and_then(Value::as_str)
                .and_then(Reference::parse)
            {
                update(app, &r, &op, &value);
            }
        })
    });
    g.on_task_ref_copy(|id, link| {
        act(|app, u| {
            u.cv_clip_url = None;
            let code = code(&id);
            if code.is_empty() {
                app.say(t!("Подожди синхронизации задачи"));
                return;
            }
            let value = if link {
                Reference::new(app, &id).url()
            } else {
                code
            };
            palettes::copy(app, &value);
        })
    });
    g.on_task_lookup(|q| model(crate::state::peek(|app| search(app, &q)).unwrap_or_default()));
    g.on_task_place(|url, x, y| {
        act(|app, u| {
            paste(app, u, &url, x as f64, y as f64);
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_codes_and_exact_destinations() {
        let r = Reference {
            project: "team:Дизайн".into(),
            id: "a/b:42".into(),
        };
        let link = r.url();
        assert_eq!(Reference::parse(&link), Some(r));
        for v in [
            "sputnik-beta://task/",
            "sputnik-beta://task/AA",
            "https://example.com",
            &(link + "?a=1"),
        ] {
            assert!(Reference::parse(v).is_none());
        }
        let tmp = Reference {
            project: String::new(),
            id: "tmp-42".into(),
        };
        assert!(Reference::parse(&tmp.url()).is_none());
        assert_eq!(code(&tmp.id), "");
        let s = code("a/b:42");
        assert_eq!(s.len(), 7);
        assert!(s[..3].chars().all(|c| c.is_ascii_uppercase()));
        assert!(s[4..].chars().all(|c| c.is_ascii_digit()));
    }
}

pub fn activate(url: &str, last: bool) -> bool {
    crate::state::with(|app| {
        UI.with(|u| {
            let mut u = u.borrow_mut();
            if u.task.is_some() || u.create.is_some() || u.confirm.is_some() || u.set_open {
                if last {
                    app.say(t!("Сначала закрой открытое окно и повтори переход"));
                }
                return false;
            }
            let opened = open(app, &mut u, url);
            if last && !opened {
                app.say(t!(
                    "Задача недоступна. Проверь пространство и права доступа"
                ));
            }
            opened
        })
    })
    .unwrap_or(false)
}
