//! Один неизменяемый код на постоянный ID. Записи остаются после удаления задачи:
//! максимальный выданный номер хранится вместе с историей, а не в длине списка.
use crate::j::*;
use std::collections::{BTreeMap, BTreeSet};

pub const BOOK: &str = "taskCodes";

pub fn get<'a>(book: &'a Value, id: &str) -> &'a str {
    s(&book[id]["code"])
}

/// Для русских названий берём первые три буквы после транслитерации.
fn prefix(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_uppercase) {
        match c {
            'A'..='Z' => out.push(c),
            _ => out.push_str(match c {
                'А' => "A",
                'Б' => "B",
                'В' => "V",
                'Г' => "G",
                'Д' => "D",
                'Е' | 'Ё' | 'Э' => "E",
                'Ж' => "ZH",
                'З' => "Z",
                'И' => "I",
                'Й' => "Y",
                'К' => "K",
                'Л' => "L",
                'М' => "M",
                'Н' => "N",
                'О' => "O",
                'П' => "P",
                'Р' => "R",
                'С' => "S",
                'Т' => "T",
                'У' => "U",
                'Ф' => "F",
                'Х' => "KH",
                'Ц' => "TS",
                'Ч' => "CH",
                'Ш' => "SH",
                'Щ' => "SCH",
                'Ы' => "Y",
                'Ю' => "YU",
                'Я' => "YA",
                _ => "",
            }),
        }
        if out.len() >= 3 {
            break;
        }
    }
    if out.is_empty() {
        return "TSK".into();
    }
    out.push_str("XX");
    out.truncate(3);
    out
}

fn reserve(preferred: &str, taken: &mut BTreeSet<String>) -> String {
    if taken.insert(preferred.to_owned()) {
        return preferred.to_owned();
    }
    // Сохраняем максимально длинное начало, например ROB → ROA → ROC.
    for keep in (0..3).rev() {
        for mut i in 0..26usize.pow(3 - keep) {
            let mut letters = *b"AAA";
            for j in (keep as usize..3).rev() {
                letters[j] += (i % 26) as u8;
                i /= 26;
            }
            let candidate = format!(
                "{}{}",
                &preferred[..keep as usize],
                std::str::from_utf8(&letters[keep as usize..]).unwrap()
            );
            if taken.insert(candidate.clone()) {
                return candidate;
            }
        }
    }
    let mut extra = preferred.to_owned();
    loop {
        extra.push('X');
        if taken.insert(extra.clone()) {
            return extra;
        }
    }
}

fn parts(code: &str) -> Option<(&str, u64)> {
    let (p, v) = code.split_once('-')?;
    if p.len() < 3
        || !p.bytes().all(|c| c.is_ascii_uppercase())
        || v.len() > 18
        || !v.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let number = v.parse().ok()?;
    (number > 0).then_some((p, number))
}

pub fn normalize(query: &str) -> Option<String> {
    let query = query.trim().to_ascii_uppercase();
    let (letters, number) = parts(&query)?;
    Some(format!("{letters}-{number:05}"))
}

#[derive(Default)]
pub struct Pending(Vec<(String, String, String, String)>);

impl Pending {
    pub fn board(&mut self, book: &Value, tasks: &Value, scope: &str, name: &str) {
        for task in a(tasks) {
            let id = s(&task["id"]);
            if id.is_empty()
                || id.starts_with("tmp-")
                || !task["parent"].is_null()
                || task["deleted"] == true
                || s(&task["title"]).trim().is_empty()
                || !get(book, id).is_empty()
            {
                continue;
            }
            let created = task["created"].as_str().unwrap_or(s(&task["updated"]));
            self.0.push((
                created.to_owned(),
                id.to_owned(),
                scope.to_owned(),
                name.to_owned(),
            ));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn assign(mut self, book: &mut Value, now: i64) {
        if self.is_empty() {
            return;
        }
        self.0.sort();
        if !book.is_object() {
            *book = json!({});
        }
        let mut registry = Registry::read(book);
        for (_, id, scope, name) in self.0 {
            if !get(book, &id).is_empty() {
                continue;
            }
            let code = registry.next(&scope, &prefix(&name));
            book[id] = json!({"scope":scope,"code":code,"t":now});
        }
    }
}

#[derive(Default)]
struct Registry {
    series: BTreeMap<String, (String, u64)>,
    taken: BTreeSet<String>,
    conflicts: Vec<(String, String, Option<u64>)>,
    newest: i64,
}

impl Registry {
    fn read(book: &Value) -> Self {
        let mut registry = Self::default();
        let mut rows: Vec<_> = o(book)
            .iter()
            .filter_map(|(id, row)| {
                let (letters, number) = parts(s(&row["code"]))?;
                Some((
                    row["t"].as_i64().unwrap_or(0),
                    id,
                    s(&row["scope"]),
                    letters,
                    number,
                ))
            })
            .collect();
        rows.sort_unstable();
        let mut seen = BTreeSet::new();
        for (time, id, scope, letters, number) in rows {
            registry.newest = registry.newest.max(time);
            let (p, last) = registry
                .series
                .entry(scope.to_owned())
                .or_insert_with(|| (reserve(letters, &mut registry.taken), 0));
            *last = (*last).max(number);
            if !seen.insert((scope, number)) {
                registry
                    .conflicts
                    .push((id.clone(), scope.to_owned(), None));
            } else if p != letters {
                registry
                    .conflicts
                    .push((id.clone(), scope.to_owned(), Some(number)));
            }
        }
        registry
    }

    fn next(&mut self, scope: &str, preferred: &str) -> String {
        let (p, last) = self
            .series
            .entry(scope.to_owned())
            .or_insert_with(|| (reserve(preferred, &mut self.taken), 0));
        *last += 1;
        format!("{p}-{last:05}")
    }
}

// Повторная миграция старого профиля не должна подменять код, уже выданный
// на другом устройстве. После устранения коллизии сохраняем время первой выдачи.
pub(crate) fn issued(row: &Value) -> i64 {
    row["issued"]
        .as_i64()
        .or_else(|| row["t"].as_i64())
        .unwrap_or(i64::MAX)
}

/// Два устройства могли назначить один номер в автономном режиме.
/// Старшая запись сохраняется. Порядок ремонта не зависит от стороны слияния.
pub fn reconcile(book: &mut Value) -> bool {
    let mut registry = Registry::read(book);
    let conflicts = std::mem::take(&mut registry.conflicts);
    for (id, scope, keep) in &conflicts {
        let code = match keep {
            Some(number) => format!("{}-{number:05}", registry.series[scope].0),
            None => registry.next(scope, "TSK"),
        };
        let original = issued(&book[id]);
        book[id]["issued"] = json!(original);
        book[id]["code"] = json!(code);
        book[id]["t"] = json!(registry.newest.saturating_add(1));
    }
    !conflicts.is_empty()
}

/// Командный документ синхронизируется целиком по ревизии. Коды хранятся
/// у календаря пространства, внутри разрешённого сервером раздела cals.
pub fn team(surface: &mut Value, project: &str, title: &str) {
    let layer = &surface["layer"];
    for row in [layer, &layer["cals"], &layer["cals"][project]] {
        if !row.is_null() && !row.is_object() {
            return;
        }
    }
    let book = &layer["cals"][project][BOOK];
    let mut pending = Pending::default();
    for list in a(&surface["lists"]) {
        let id = s(&list["id"]);
        if layer["lists"][id]["gone"] == true || crate::templates::is_habit_list(list, layer) {
            continue;
        }
        let (scope, name) = match crate::spheres::sphere_of(id, layer) {
            Some(sphere) => (format!("s:{sphere}"), s(&layer["spheres"][&sphere]["name"])),
            None => (format!("p:{project}"), title),
        };
        pending.board(book, &surface["tasks"][id], &scope, name);
    }
    if !pending.is_empty() {
        pending.assign(&mut surface["layer"]["cals"][project][BOOK], 0);
    }
}
