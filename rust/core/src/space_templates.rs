//! Built-in space plans are snapshots. A list never depends on the plan after creation.
use crate::{j::*, templates};

pub struct Plan {
    pub name: &'static str,
    pub lists: Vec<List>,
}

#[derive(Clone)]
pub struct List {
    pub title: String,
    pub settings: Value,
    pub enabled: bool,
}

fn list(title: &str, template: &str) -> List {
    // Use factory defaults, independent of edits to individual list presets.
    let preset = templates::template_of(&json!(template), &json!({}));
    let mut settings = templates::own_patch(&preset);
    settings["template"] = json!(template);
    if settings["view"] == "pipe" {
        settings["fields"]
            .as_array_mut()
            .unwrap()
            .retain(|x| x != "subtasks");
    }
    List {
        title: crate::i18n::tr(title).into(),
        settings,
        enabled: true,
    }
}

fn animation() -> List {
    let mut row = list("Анимации", "flow-game");
    let stages = [
        ("rig", "Риг"),
        ("blocking", "Блокинг"),
        ("motion", "Анимация"),
        ("polish", "Полировка"),
        ("export", "Экспорт"),
        ("done", "Готово"),
    ];
    for (col, (id, name)) in row.settings["cols"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(stages)
    {
        col["id"] = json!(id);
        col["name"] = json!(crate::i18n::tr(name));
    }
    row
}

pub const NAMES: [&str; 6] = [
    "Пустая",
    "Разработка игры",
    "Разработка ПО",
    "Творческий проект",
    "Личное",
    "Обучение",
];

pub fn plan(index: usize) -> Option<Plan> {
    let main = || list("Основная доска", "development");
    let art = || list("3D-ассеты", "asset3d");
    let code = || list("Программирование", "flow-code");
    let ui = || list("Интерфейс", "flow-ui");
    let bugs = || list("Баги", "work");
    let ideas = || list("Идеи", "notes-ideas");
    let lists = match index {
        0 => vec![],
        1 => vec![main(), art(), code(), ui(), animation(), bugs(), ideas()],
        2 => vec![main(), code(), ui(), bugs(), ideas()],
        3 => vec![list("Проекты", "client"), art(), animation(), ideas()],
        4 => vec![
            list("Дела", "personal"),
            list("На неделю", "notes-week"),
            list("Цели", "work"),
        ],
        5 => {
            let mut courses = list("Курсы", "study");
            courses.settings["view"] = json!("kanban");
            vec![
                courses,
                list("Практика", "work"),
                list("Конспекты", "notes-ideas"),
            ]
        }
        _ => return None,
    };
    Some(Plan {
        name: NAMES[index],
        lists,
    })
}

impl Plan {
    pub fn selected(&self) -> Vec<List> {
        self.lists.iter().filter(|l| l.enabled).cloned().collect()
    }
}

pub type Rows = Vec<(Value, Value)>;

/// Commit only a complete batch. A failed POST without an ID is never retried or deleted by title.
pub fn create_personal_lists(
    lists: Vec<List>,
    mut create: impl FnMut(&str) -> Result<Value, String>,
    mut rollback: impl FnMut(&str) -> bool,
) -> Result<Rows, String> {
    let mut created: Rows = Vec::new();
    for list in lists {
        match create(&list.title) {
            Ok(row) if !s(&row["id"]).is_empty() => created.push((row, list.settings)),
            result => {
                let mut left = vec![list.title];
                for (row, _) in created.iter().rev() {
                    if !rollback(s(&row["id"])) {
                        left.push(text(&row["title"]));
                    }
                }
                // A failed POST may have reached Google even if we received no ID.
                return Err(crate::t!(
                    "Проверь списки в Google Tasks перед повтором: {}. {}",
                    left.join(", "),
                    result.err().unwrap_or_default()
                ));
            }
        }
    }
    Ok(created)
}
