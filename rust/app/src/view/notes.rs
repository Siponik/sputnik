//! Модели «Знаний».
use sputnik_core::t;
use super::*;
use crate::{MdRow, NoteRow, TreeRow};
use slint::{Model, VecModel};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

thread_local! {
    static NOTE_IMAGES: RefCell<std::collections::HashMap<String, (String, slint::Image)>> = RefCell::new(std::collections::HashMap::new());
    static IMAGE_LOOKUPS: RefCell<std::collections::HashMap<String, (std::time::Instant, Option<std::path::PathBuf>)>> = RefCell::new(std::collections::HashMap::new());
}

pub fn render(app: &App, u: &Ui, g: &S) {
    super::knowledge::render(app,u,g);
    super::palettes::render(g);
    let n0 = &app.notes;
    // список по папкам: строка папки — path пустой, title — папка, sub — число заметок
    let mut found: Vec<&crate::notes::Note> = if u.note_q.trim().is_empty() { n0.notes.iter().collect() } else { n0.search(&u.note_q) };
    let allowed=|p:&str|app.space_note(p) && (u.note_space.is_empty()||app.layer["noteLinks"][p]["sphere"]==u.note_space);
    found.retain(|x|allowed(&x.path));
    found.sort_by(|a, b| (folder(&a.path), a.title.to_lowercase()).cmp(&(folder(&b.path), b.title.to_lowercase())));
    // заметки и канвасы вместе, по папкам; у канваса sub = "canvas"
    let q = u.note_q.trim().to_lowercase().replace('ё', "е");
    // порядок внутри папки (G_Notes): «Изменено» — свежие сверху, «А–Я», «Связи» — больше связей сверху
    let deg = |p: &str| n0.graph.0.iter().find(|g| g.id == p).map(|g| g.degree).unwrap_or(0);
    let order = manual_order();
    let ranks: HashMap<&str, usize> = order.values().flat_map(|paths| paths.iter().enumerate().map(|(i, p)| (p.as_str(), i))).collect();
    let key = |x: &crate::notes::Note| match u.note_sort {
        1 => x.title.to_lowercase(),
        2 => format!("{:08}{}", 99_999_999 - deg(&x.path).min(99_999_999), x.title.to_lowercase()),
        _ => ranks.get(x.path.as_str()).copied()
            .map(|i| format!("0{i:08}"))
            .unwrap_or_else(|| format!("1{:020}{}", i64::MAX - x.mtime, x.title.to_lowercase())),
    };
    let pinned = pins();
    let pk = |p: &str, k: String| if pinned.iter().any(|x| x == p) { format!("!{k}") } else { format!("~{k}") };
    let mut items: Vec<(String, String, String, &str)> = found.iter().map(|x| (folder(&x.path), pk(&x.path, key(x)), x.path.clone(), "")).collect();
    for p in &n0.canvases {
        if !allowed(p){continue}
        let t = p.rsplit('/').next().unwrap_or(p).trim_end_matches(".canvas").to_string();
        if q.is_empty() || t.to_lowercase().replace('ё', "е").contains(&q) {
            items.push((folder(p), pk(p, if u.note_sort == 1 { t.to_lowercase() } else { format!("~{}", t.to_lowercase()) }), p.clone(), "canvas"));
        }
    }
    items.sort();
    let title_of = |p: &str| n0.notes.iter().find(|x| x.path == p).map(|x| x.title.clone())
        .unwrap_or_else(|| p.rsplit('/').next().unwrap_or(p).trim_end_matches(".canvas").to_string());
    let mut list: Vec<NoteRow> = vec![];
    let mut last: Option<String> = None;
    for (f, _, p, kind) in &items {
        if last.as_deref() != Some(f.as_str()) {
            let cnt = items.iter().filter(|y| &y.0 == f).count();
            list.push(NoteRow { path: ss(""), title: ss(if f.is_empty() { t!("КОРЕНЬ").to_string() } else { f.to_uppercase() }), sub: ss(cnt.to_string()), cur: false });
            last = Some(f.clone());
        }
        list.push(NoteRow { path: ss(p.clone()), title: ss(title_of(p)), sub: ss(*kind), cur: false });
    }
    g.set_notes(model(list));
    // дерево папок (G_Notes): папки — сначала, потом заметки; открыты папки текущей заметки и те, что открыли руками
    let searching = !q.is_empty() || !u.note_space.is_empty();
    let mut dirs: Vec<String> = if searching { vec![] } else { n0.dirs.clone() };
    for (f, ..) in &items {
        let mut cur = String::new();
        for part in f.split('/').filter(|x| !x.is_empty()) {
            cur = if cur.is_empty() { part.to_string() } else { format!("{cur}/{part}") };
            if !dirs.contains(&cur) {
                dirs.push(cur.clone());
            }
        }
    }
    dirs.sort_by_key(|d| d.to_lowercase());
    let hues = super::graph::groups(app);
    let open = |d: &str| searching || u.note_fold.iter().any(|x| x == d);
    let mut tree: Vec<TreeRow> = vec![];
    fn walk(dir: &str, depth: i32, dirs: &[String], items: &[(String, String, String, &str)], open: &dyn Fn(&str) -> bool,
            title_of: &dyn Fn(&str) -> String, hue: slint::Color, tree: &mut Vec<TreeRow>, pinned: &[String]) {
        for d in dirs.iter().filter(|d| folder(d) == dir && d.as_str() != dir) {
            let o = open(d);
            let n = items.iter().filter(|x| x.0 == *d || x.0.starts_with(&format!("{d}/"))).count();
            let own = super::notedir::color_of(d);
            let hue = own.unwrap_or(hue);
            tree.push(TreeRow { path: ss(d.clone()), title: ss(d.rsplit('/').next().unwrap_or(d)), kind: ss("dir"), depth, open: o, n: ss(n.to_string()), hue, own: own.is_some() });
            if o {
                walk(d, depth + 1, dirs, items, open, title_of, hue, tree, pinned);
            }
        }
        if depth == 0 && dir.is_empty() {
            return;
        }
        for (_, _, p, kind) in items.iter().filter(|x| x.0 == dir) {
            tree.push(TreeRow { path: ss(p.clone()), title: ss(title_of(p)), kind: ss(if kind.is_empty() { "note" } else { kind }), depth, open: pinned.iter().any(|x| x == p), n: ss(""), hue, own: false });
        }
    }
    for d in dirs.iter().filter(|d| !d.contains('/')) {
        let own = super::notedir::color_of(d);
        let hue = own.or_else(|| hues.iter().find(|h| h.0 == *d).map(|h| h.1)).unwrap_or(slint::Color::from_rgb_u8(0xA3, 0xA5, 0xAE));
        let o = open(d);
        let n = items.iter().filter(|x| x.0 == *d || x.0.starts_with(&format!("{d}/"))).count();
        tree.push(TreeRow { path: ss(d.clone()), title: ss(d.clone()), kind: ss("dir"), depth: 0, open: o, n: ss(n.to_string()), hue, own: own.is_some() });
        if o {
            walk(d, 1, &dirs, &items, &open, &title_of, hue, &mut tree, &pinned);
        }
    }
    let grey = slint::Color::from_rgb_u8(0xA3, 0xA5, 0xAE);
    let root_count = items.iter().filter(|x| x.0.is_empty()).count();
    tree.push(TreeRow { path: ss(""), title: ss(t!("КОРЕНЬ")), kind: ss("dir"), depth: 0, open: true, n: ss(root_count.to_string()), hue: grey, own: false });
    for (_, _, p, kind) in items.iter().filter(|x| x.0.is_empty()) {
        tree.push(TreeRow { path: ss(p.clone()), title: ss(title_of(p)), kind: ss(if kind.is_empty() { "note" } else { kind }), depth: 1, open: pinned.iter().any(|x| x == p), n: ss(""), hue: grey, own: false });
    }
    g.set_note_tree(model(tree));
    // «Недавние» — последние открытые вкладки, свежие сверху
    g.set_note_pinned(model(items.iter().filter(|(_, _, p, _)| pinned.contains(p)).map(|(_, _, p, kind)| TreeRow {
        path: ss(p.clone()), title: ss(title_of(p)), kind: ss(if kind.is_empty() { "note" } else { kind }), depth: 0, open: true, n: ss(""), hue: grey, own: false,
    }).collect()));
    g.set_note_recent(model(u.note_tabs.iter().rev().filter(|p| allowed(p) && !pinned.contains(p)).take(3).map(|p| TreeRow {
        path: ss(p.clone()), title: ss(title_of(p)), kind: ss(if super::canvas::is_canvas(p) { "canvas" } else { "note" }), depth: 0, open: false, n: ss(""), hue: grey, own: false,
    }).collect()));
    g.set_notes_count(n0.notes.len() as i32);
    g.set_note_sort(u.note_sort);
    g.set_note_sidebar_width(u.note_sidebar_width);
    g.set_note_path(ss(u.note_path.clone()));
    g.set_note_dirty(u.note_dirty);
    g.set_note_graph(u.note_graph);
    // вкладки открытых заметок и канвасов
    g.set_note_tabs(model(u.note_tabs.iter().filter(|p|allowed(p)).map(|p| {
        let title = n0.notes.iter().find(|x| &x.path == p).map(|x| x.title.clone())
            .unwrap_or_else(|| p.rsplit('/').next().unwrap_or(p).trim_end_matches(".canvas").trim_end_matches(".md").to_string());
        NoteRow { path: ss(p.clone()), title: ss(title), sub: ss(if super::canvas::is_canvas(p) { "canvas" } else { "" }), cur: *p == u.note_path }
    }).collect()));
    g.set_note_canvas(super::canvas::is_canvas(&u.note_path));
    super::canvas::render(app, u, g);
    if u.note_graph {
        super::graph::render(app, u, g);
    }
    match n0.notes.iter().find(|x| x.path == u.note_path) {
        Some(x) => {
            g.set_note_title(ss(x.title.clone()));
            g.set_note_file(ss(x.path.rsplit('/').next().unwrap_or(&x.path).to_string()));
            let f = folder(&x.path);
            g.set_note_crumb(ss(if f.is_empty() { x.title.clone() } else { format!("{} › {}", f.replace('/', " › "), x.title) }));
            let text = if u.note_dirty { u.note_draft.clone() } else { x.body.clone() };
            if !u.note_dirty {
                g.set_note_body(ss(x.body.clone()));
            }
            g.set_note_words(crate::notes::body_without_front(&text).split_whitespace().count() as i32);
            // плашки под заголовком: тип (первым), остальные свойства, затем #теги
            let mut pills: Vec<NoteRow> = vec![];
            let mut rest: Vec<&(String, String)> = x.props.iter().collect();
            if let Some(i) = rest.iter().position(|(k, _)| k == "type" || k == "тип") {
                let (k, v) = rest.remove(i);
                pills.push(NoteRow { path: ss("type"), title: ss(v.clone()), sub: ss(k.clone()), cur: true });
            }
            for (k, v) in rest {
                if k == "tags" { continue; }
                pills.push(NoteRow { path: ss("prop"), title: ss(format!("{k}: {v}")), sub: ss(""), cur: false });
            }
            for t in &x.tags {
                pills.push(NoteRow { path: ss("tag"), title: ss(format!("#{t}")), sub: ss(""), cur: false });
            }
            g.set_note_props(model(pills));
            // текст режима «Чтение»
            let mut rows = live_rows(&text);
            for row in &mut rows {
                if row.kind == "img" {
                    let (image, rev) = note_image(app, &u.note_path, row.raw.as_str());
                    row.image = image;
                    row.image_rev = ss(rev);
                }
            }
            g.set_note_line_links(model(line_links(&text)));
            sync_lines(g, &u.note_path, rows);
            // упомянуто без ссылки: название встречается в тексте другой заметки, но не как [[ссылка]]
            let low = x.title.to_lowercase();
            g.set_note_mentions(model(if low.chars().count() < 3 { vec![] } else {
                n0.notes.iter().filter(|o| o.path != x.path && !o.links.iter().any(|l| l.to_lowercase() == low)
                    && o.body.to_lowercase().contains(&low)).take(8)
                    .map(|o| NoteRow { path: ss(o.path.clone()), title: ss(o.title.clone()), sub: ss(around(&o.body, &x.title)), cur: false }).collect()
            }));
            g.set_note_links(model(x.links.iter().map(|l| {
                let f = n0.find(l);
                NoteRow { path: ss(f.map(|f| f.path.clone()).unwrap_or_default()), title: ss(l.clone()), sub: ss(""), cur: false }
            }).collect()));
            g.set_note_back(model(n0.backlinks(&x.title).iter().map(|b| NoteRow { path: ss(b.path.clone()), title: ss(b.title.clone()), sub: ss(snippet(&b.body, &x.title)), cur: false }).collect()));
        }
        None => {
            g.set_note_title("".into());
            g.set_note_links(model(vec![]));
            g.set_note_back(model(vec![]));
            g.set_note_props(model(vec![]));
            sync_lines(g, "", vec![]);
            g.set_note_mentions(model(vec![]));
        }
    }
}

thread_local! {
    static PINS: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    static ORDER: RefCell<Option<BTreeMap<String, Vec<String>>>> = const { RefCell::new(None) };
}

fn manual_order() -> BTreeMap<String, Vec<String>> {
    ORDER.with(|o| o.borrow_mut().get_or_insert_with(|| {
        crate::data::store::read("note-order.json").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
    }).clone())
}

fn save_order(value: BTreeMap<String, Vec<String>>) -> std::io::Result<()> {
    crate::data::store::write_json("note-order.json", &serde_json::json!(value))?;
    ORDER.with(|o| *o.borrow_mut() = Some(value));
    Ok(())
}

pub fn pin_move(old: &str, new: &str) {
    let mut v = pins();
    if let Some(path) = v.iter_mut().find(|p| p.as_str() == old) {
        *path = new.to_string();
        let _ = crate::data::store::write_json("note-pins.json", &serde_json::json!(v));
        PINS.with(|p| *p.borrow_mut() = Some(v));
    }
}

pub fn order_move(old: &str, new: &str) {
    let mut orders = manual_order();
    let mut changed = false;
    for paths in orders.values_mut() {
        for path in paths.iter_mut().filter(|p| p.as_str() == old) {
            *path = new.to_string();
            changed = true;
        }
    }
    if changed { let _ = save_order(orders); }
}

/// Видимый порядок заметок папки в режиме «Изменено»; новая заметка идёт по времени файла.
fn folder_order(app: &App, dir: &str, orders: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut notes: Vec<_> = app.notes.notes.iter().filter(|n| folder(&n.path) == dir).collect();
    let ranks: HashMap<&str, usize> = orders.get(dir).into_iter().flat_map(|paths| paths.iter().enumerate().map(|(i, p)| (p.as_str(), i))).collect();
    let pinned: HashSet<_> = pins().into_iter().collect();
    notes.sort_by(|a, b| {
        let by_pin = pinned.contains(&b.path).cmp(&pinned.contains(&a.path));
        if by_pin != std::cmp::Ordering::Equal { return by_pin }
        match (ranks.get(a.path.as_str()), ranks.get(b.path.as_str())) {
            (Some(i), Some(j)) => i.cmp(&j),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => b.mtime.cmp(&a.mtime).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
        }
    });
    notes.into_iter().map(|n| n.path.clone()).collect()
}

/// Перенос в папку либо перестановка рядом с заметкой. Порядок живёт отдельно от mtime файлов.
pub fn drop_note(app: &mut App, u: &mut Ui, source: &str, target: &str, kind: &str, after: bool) {
    if !app.notes.notes.iter().any(|n| n.path == source) { return; }
    let dir = match kind {
        "dir" => target.to_string(),
        "note" if app.notes.notes.iter().any(|n| n.path == target) => folder(target),
        _ => return,
    };
    let old_dir = folder(source);
    if source == target { return; }
    let mut orders = manual_order();
    let moved = if old_dir == dir { source.to_string() } else {
        let Some(path) = super::notefile::move_to(app, u, source, &dir) else { return };
        if let Some(v) = orders.get_mut(&old_dir) { v.retain(|p| p != source); }
        path
    };
    let mut current = folder_order(app, &dir, &orders);
    current.retain(|p| p != &moved);
    let at = if kind == "note" {
        current.iter().position(|p| p == target).map(|i| i + usize::from(after)).unwrap_or(0)
    } else { 0 };
    current.insert(at, moved);
    orders.insert(dir, current);
    if let Err(e) = save_order(orders) { app.say(t!("Порядок заметок не сохранился: {}", e)); }
    u.note_sort = 0;
}

/// Закреплённые заметки и холсты (пути) — встают наверх своей папки. Хранятся в папке настроек.
pub fn pins() -> Vec<String> {
    PINS.with(|p| p.borrow_mut().get_or_insert_with(|| {
        crate::data::store::read("note-pins.json").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
    }).clone())
}

pub fn pin_toggle(path: &str) {
    let mut v = pins();
    if let Some(i) = v.iter().position(|x| x == path) { v.remove(i); } else { v.push(path.to_string()); }
    let _ = crate::data::store::write_json("note-pins.json", &serde_json::json!(v));
    PINS.with(|p| *p.borrow_mut() = Some(v));
}

pub fn folder(path: &str) -> String {
    path.rsplit_once('/').map(|p| p.0.to_string()).unwrap_or_default()
}

/// Кусок текста вокруг ссылки на заметку — для карточки «Ссылаются сюда».
pub fn snippet(body: &str, title: &str) -> String {
    let low = body.to_lowercase();
    let key = format!("[[{}", title.to_lowercase());
    let line = match low.find(&key) {
        Some(i) => body[..].lines().find(|l| l.to_lowercase().contains(&key)).unwrap_or(&body[i..]).to_string(),
        None => body.lines().find(|l| !l.trim().is_empty() && !l.starts_with('#')).unwrap_or("").to_string(),
    };
    // как видно в заметке: [[Имя|подпись]] → подпись, без звёздочек
    let line = line.trim().trim_start_matches(['-', '*', ' ']);
    let t: String = sputnik_core::mdline::plain(line).text.chars().take(140).collect();
    t
}

/// Строки заметки одной моделью на всё время: меняются только изменённые строки —
/// иначе строка, которую сейчас правят, пересоздаётся и теряет курсор.
/// Одна на «Знания», окно задачи и строку Конвейера (ключ — какая заметка открыта).
#[derive(Default)]
pub struct LiveModel {
    key: String,
    m: Option<Rc<VecModel<MdRow>>>,
}

impl LiveModel {
    /// Обновить строки; новая модель (сменилась заметка) — вернуть её, чтобы отдать окну.
    pub fn sync(&mut self, key: &str, rows: Vec<MdRow>) -> Option<slint::ModelRc<MdRow>> {
        let same = |a: &MdRow, b: &MdRow| a.kind == b.kind && a.raw == b.raw && a.block == b.block && a.top == b.top && a.tn == b.tn && a.image_rev == b.image_rev;
        match &self.m {
            Some(m) if self.key == key => {
                let old: Vec<MdRow> = m.iter().collect();
                let pre = old.iter().zip(&rows).take_while(|(a, b)| same(a, b)).count();
                let max_suf = old.len().min(rows.len()) - pre;
                let suf = old.iter().rev().zip(rows.iter().rev()).take(max_suf).take_while(|(a, b)| same(a, b)).count();
                let (o_end, n_end) = (old.len() - suf, rows.len() - suf);
                let common = (o_end - pre).min(n_end - pre);
                for k in 0..common {
                    m.set_row_data(pre + k, rows[pre + k].clone());
                }
                for _ in pre + common..o_end {
                    m.remove(pre + common);
                }
                for k in pre + common..n_end {
                    m.insert(k, rows[k].clone());
                }
                None
            }
            _ => {
                let m = Rc::new(VecModel::from(rows));
                self.key = key.to_string();
                self.m = Some(m.clone());
                Some(m.into())
            }
        }
    }
}

/// Строки текста для показа и правки по строкам.
pub fn live_rows(text: &str) -> Vec<MdRow> {
    crate::notes::line_rows(text).into_iter().map(super::md_row).collect()
}

/// Путь картинки из синтаксиса Obsidian или Markdown. Ссылки ищем рядом с заметкой,
/// в корне знаний и в папке вложений, не выходя за пределы корня.
pub(super) fn note_image(app: &App, note: &str, raw: &str) -> (slint::Image, String) {
    let raw = raw.trim();
    let target = if let Some(inner) = raw.strip_prefix("![[").and_then(|s| s.strip_suffix("]]")) {
        inner.split('|').next().unwrap_or("").trim()
    } else if raw.starts_with("![") {
        raw.split_once("](").and_then(|(_, tail)| tail.strip_suffix(')')).unwrap_or("").trim()
    } else { "" };
    let target = target.trim_matches(['<', '>']).replace("%20", " ");
    let rel = std::path::Path::new(&target);
    let Some(root) = app.notes.root.as_ref() else { return (slint::Image::default(), String::new()) };
    if target.is_empty() || rel.is_absolute() { return (slint::Image::default(), String::new()) }
    let Some(base) = root.canonicalize().ok() else { return (slint::Image::default(), String::new()) };
    let folder = std::path::Path::new(note).parent().unwrap_or_else(|| std::path::Path::new(""));
    let mut candidates = vec![root.join(folder).join(rel), root.join(rel), root.join("Вложения").join(rel), root.join("Attachments").join(rel)];
    // Obsidian разрешает ![[имя.png]] по имени файла из любой папки хранилища.
    if rel.components().count() == 1 && !candidates.iter().any(|path| path.is_file()) {
        if let Some(path) = find_by_name(root, &target) { candidates.push(path); }
    }
    for candidate in candidates {
        let Ok(path) = candidate.canonicalize() else { continue };
        if !path.starts_with(&base) || !path.is_file() { continue }
        let meta = std::fs::metadata(&path).ok();
        let rev = format!("{}:{:?}:{:?}", path.display(), meta.as_ref().map(|m| m.len()), meta.and_then(|m| m.modified().ok()));
        let key = path.to_string_lossy().to_string();
        let image = NOTE_IMAGES.with(|cache| {
            if let Some((_, image)) = cache.borrow().get(&key).filter(|(old, _)| old == &rev) {
                return image.clone();
            }
            let image = slint::Image::load_from_path(&path).unwrap_or_default();
            if image.size().width > 0 { cache.borrow_mut().insert(key, (rev.clone(), image.clone())); }
            image
        });
        if image.size().width > 0 { return (image, rev); }
    }
    (slint::Image::default(), target.to_string())
}

fn find_by_name(root: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    let key = format!("{}/{}", root.display(), name);
    IMAGE_LOOKUPS.with(|cache| {
        if let Some((at, found)) = cache.borrow().get(&key) {
            if at.elapsed() < std::time::Duration::from_secs(5) && found.as_ref().is_none_or(|path| path.exists()) {
                return found.clone();
            }
        }
        let mut dirs = vec![(root.to_path_buf(), 0usize)];
        let mut found = None;
        while let Some((dir, depth)) = dirs.pop() {
            if depth > 8 { continue }
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) { dirs.push((path, depth + 1)); }
                else if path.file_name().is_some_and(|file| file.to_string_lossy().eq_ignore_ascii_case(name)) { found = Some(path); break; }
            }
            if found.is_some() { break; }
        }
        cache.borrow_mut().insert(key, (std::time::Instant::now(), found.clone()));
        found
    })
}

/// В каких строках есть ссылки (там клик по тексту — переход, правка — Ctrl+клик).
pub fn line_links(text: &str) -> Vec<bool> {
    crate::notes::line_rows(text).iter().map(|r| r.raw.contains("[[") || r.raw.contains("](") || r.raw.contains("://")).collect()
}

thread_local! {
    static LINES: RefCell<LiveModel> = RefCell::new(LiveModel::default());
    static TASK_LINES: RefCell<LiveModel> = RefCell::new(LiveModel::default());
    static PIPE_LINES: RefCell<LiveModel> = RefCell::new(LiveModel::default());
}

/// Заметка задачи в окне задачи (`pipe` = false) или в раскрытой строке Конвейера: строки для правки.
pub fn sync_task_note(g: &S, pipe: bool, key: &str, text: &str) {
    let slot = if pipe { &PIPE_LINES } else { &TASK_LINES };
    slot.with(|c| {
        if let Some(m) = c.borrow_mut().sync(key, live_rows(text)) {
            if pipe { g.set_pipe_note_lines(m) } else { g.set_t_note_lines(m) }
        }
    });
    let links = model(line_links(text));
    if pipe { g.set_pipe_note_links(links) } else { g.set_t_note_links_at(links) }
}

fn sync_lines(g: &S, path: &str, rows: Vec<MdRow>) {
    LINES.with(|c| {
        if let Some(m) = c.borrow_mut().sync(path, rows) {
            g.set_note_lines(m);
        }
    });
}

fn around(body: &str, word: &str) -> String {
    let lw = word.to_lowercase();
    body.lines().find(|l| l.to_lowercase().contains(&lw)).unwrap_or("").replace("[[", "").replace("]]", "").trim().chars().take(120).collect()
}
