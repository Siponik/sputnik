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

pub fn describe(app: &App, url: &str) -> Option<(String, String, Vec<Opt>, bool)> {
    let r = Reference::parse(url)?;
    let (list, t) = project_task(app, &r)?;
    let done = App::is_done(&t);
    let status = if done {
        t!("Готово").to_string()
    } else if r.project.is_empty() {
        let board = app.board(&list);
        let cols = a(&board["cols"]);
        let col = app.col_of(&t, cols);
        cols.iter()
            .find(|v| v["id"] == col)
            .map(|v| text(&v["name"]))
            .unwrap_or_else(|| t!("Открыта").into())
    } else {
        t!("Открыта").into()
    };
    let subs = if r.project.is_empty() {
        app.subtasks(&list, &r.id)
    } else {
        let doc = sputnik_core::workspace::surface(&app.team.data()["docs"][&r.project]);
        a(&doc["tasks"][&list])
            .iter()
            .filter(|v| v["parent"] == r.id && v["deleted"] != true)
            .cloned()
            .collect()
    };
    Some((
        text(&t["title"]),
        status,
        subs.into_iter()
            .map(|t| Opt {
                label: ss(text(&t["title"])),
                on: App::is_done(&t),
                ..Default::default()
            })
            .collect(),
        done,
    ))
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
            .add("text", x - 160., y - 86., 320., 172., &code(&r.id));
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
