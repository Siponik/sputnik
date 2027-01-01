//! «Знания»: действия с файлами заметок — переименовать (со ссылками в других заметках и на холстах),
//! удалить в корзину `.trash` (как Obsidian), новая заметка из шаблона папки «Шаблоны», «Связать» упоминание.
use sputnik_core::t;
use super::*;
use sputnik_core::notefile as nf;
use std::path::{Path, Component};

const TEMPLATES: &str = "Шаблоны/";

pub fn clean(name: &str) -> String {
    name.chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).collect::<String>().trim().to_string()
}

/// Имя без папки и расширения.
fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").or_else(|| name.strip_suffix(".canvas")).unwrap_or(name)
}

/// Шаблоны: заметки из папки «Шаблоны» (путь, название).
pub fn templates(app: &App) -> Vec<(String, String)> {
    app.notes.notes.iter().filter(|n| n.path.starts_with(TEMPLATES)).map(|n| (n.path.clone(), n.title.clone())).collect()
}

/// Окно «Переименовать»: поле с нынешним названием.
pub fn ask_rename(u: &mut Ui, path: String) {
    u.ask_field = Some(stem(&path).to_string());
    let q = if super::canvas::is_canvas(&path) { t!("Новое название холста") } else { t!("Новое название заметки — ссылки на неё в других заметках и на холстах обновятся") };
    super::wire::ask(u, q, t!("Переименовать"), move |app, u| {
        let name = clean(&u.answer);
        rename(app, u, &path, &name);
    });
}

pub fn rename(app: &mut App, u: &mut Ui, path: &str, name: &str) {
    let old = stem(path).to_string();
    if name.is_empty() || name == old {
        return;
    }
    let Some(root) = app.notes.root.clone() else { return };
    super::wire::save_draft(app, u);
    let ext = if super::canvas::is_canvas(path) { ".canvas" } else { ".md" };
    let dir = path.rfind('/').map_or("", |k| &path[..k + 1]);
    let new_path = format!("{dir}{name}{ext}");
    if root.join(&new_path).exists() && !new_path.eq_ignore_ascii_case(path) {
        app.say(t!("«{}» уже есть в этой папке", name));
        return;
    }
    if let Err(e) = std::fs::rename(root.join(path), root.join(&new_path)) {
        app.say(t!("Не переименовалось: {}", e));
        return;
    }
    // ссылки: в заметках [[old]] → [[name]], на холстах — путь файла
    let mut files = 0;
    if ext == ".md" {
        for n in &app.notes.notes {
            if n.path == path {
                continue;
            }
            let (body, k) = nf::rename_links(&n.body, &old, name);
            if k > 0 && std::fs::write(root.join(&n.path), body).is_ok() {
                files += 1;
            }
        }
    }
    for c in app.notes.canvases.clone() {
        let p = root.join(&c);
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let Ok(mut doc) = sputnik_core::canvas::Doc::parse(&text) else { continue };
        if doc.rename_file(path, &new_path) > 0 && std::fs::write(&p, doc.encode()).is_ok() {
            files += 1;
        }
    }
    for t in u.note_tabs.iter_mut().filter(|t| t.as_str() == path) {
        *t = new_path.clone();
    }
    if u.note_path == path {
        u.note_path = new_path.clone();
    }
    repath_open_state(u, path, &new_path);
    super::knowledge::moved(app,path,&new_path);
    super::notes::pin_move(path, &new_path);
    super::notes::order_move(path, &new_path);
    // открытый холст перечитать: в нём могли поменяться пути
    u.cv = None;
    app.notes.rescan();
    super::canvas::ensure(app, u);
    app.say(match files {
        0 => t!("Переименовано в «{}»", name),
        k => t!("Переименовано в «{}», ссылки обновлены в {} {}", name, k, plural(k)),
    });
}

/// Переместить заметку в существующую папку, сохранив имя, открытые вкладки и ссылки холстов.
/// Wiki-ссылки на название заметки остаются прежними.
pub fn move_to(app: &mut App, u: &mut Ui, path: &str, dir: &str) -> Option<String> {
    if !app.notes.notes.iter().any(|n| n.path == path) { return None; }
    let root = app.notes.root.clone()?;
    let base = root.canonicalize().ok()?;
    if !root.join(path).canonicalize().ok()?.starts_with(&base) { return None; }
    let target_dir = root.join(dir);
    if !target_dir.is_dir() || !target_dir.canonicalize().ok()?.starts_with(&base) {
        app.say(t!("Папка для заметки не найдена"));
        return None;
    }
    let name = path.rsplit('/').next()?;
    let new_path = if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
    if new_path == path { return Some(new_path); }
    if root.join(&new_path).exists() {
        app.say(t!("«{}» уже есть в этой папке", name));
        return None;
    }
    super::wire::save_draft(app, u);
    if u.note_path == path && u.note_dirty { return None; }
    let old_body = match std::fs::read_to_string(root.join(path)) {
        Ok(body) => body,
        Err(e) => { app.say(t!("Не прочиталась заметка: {}", e)); return None; }
    };
    let new_body = rebase_local_images(&old_body, &root, path, &new_path);
    if let Err(e) = std::fs::rename(root.join(path), root.join(&new_path)) {
        app.say(t!("Не переместилось: {}", e));
        return None;
    }
    if new_body != old_body {
        if let Err(e) = std::fs::write(root.join(&new_path), new_body) {
            let _ = std::fs::rename(root.join(&new_path), root.join(path));
            app.say(t!("Не обновились пути картинок: {}", e));
            return None;
        }
    }
    for note in &app.notes.notes {
        let file = root.join(if note.path == path { &new_path } else { &note.path });
        let Ok(body) = std::fs::read_to_string(&file) else { continue };
        let updated = repath_wiki_links(&body, path, &new_path);
        if updated != body {
            if let Err(e) = std::fs::write(&file, updated) {
                crate::data::store::log("move_note_link", &format!("{}: {}", note.path, e));
            }
        }
    }
    for canvas in app.notes.canvases.clone() {
        let file = root.join(&canvas);
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let Ok(mut doc) = sputnik_core::canvas::Doc::parse(&text) else { continue };
        if doc.rename_file(path, &new_path) > 0 {
            if let Err(e) = std::fs::write(&file, doc.encode()) {
                crate::data::store::log("move_note_canvas", &format!("{}: {}", canvas, e));
            }
        }
    }
    for tab in u.note_tabs.iter_mut().filter(|tab| tab.as_str() == path) { *tab = new_path.clone(); }
    if u.note_path == path { u.note_path = new_path.clone(); }
    repath_open_state(u, path, &new_path);
    let mut parent = String::new();
    for part in dir.split('/').filter(|part| !part.is_empty()) {
        if !parent.is_empty() { parent.push('/'); }
        parent.push_str(part);
        if !u.note_fold.contains(&parent) { u.note_fold.push(parent.clone()); }
    }
    super::knowledge::moved(app,path,&new_path);
    super::notes::pin_move(path, &new_path);
    u.cv = None;
    app.notes.rescan();
    super::canvas::ensure(app, u);
    app.say(t!("Заметка перемещена в «{}»", if dir.is_empty() { t!("КОРЕНЬ").to_string() } else { dir.to_string() }));
    Some(new_path)
}

/// Папочно-зависимые [[пути/к/заметке]] должны следовать за файлом; [[Название]] не меняем.
fn repath_wiki_links(body: &str, old: &str, new: &str) -> String {
    let old_stem = old.strip_suffix(".md").unwrap_or(old);
    let new_stem = new.strip_suffix(".md").unwrap_or(new);
    let mut result = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(open) = rest.find("[[") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("]]") else { break };
        let inner = &after[..close];
        let end = inner.find(['|', '#']).unwrap_or(inner.len());
        let target = &inner[..end];
        result.push_str(&rest[..open + 2]);
        if target.contains('/') && (target.eq_ignore_ascii_case(old_stem) || target.eq_ignore_ascii_case(old)) {
            result.push_str(if target.ends_with(".md") { new } else { new_stem });
        } else {
            result.push_str(target);
        }
        result.push_str(&inner[end..]);
        result.push_str("]]");
        rest = &after[close + 2..];
    }
    result.push_str(rest);
    result
}

/// Относительные пути картинок должны остаться рабочими после смены папки заметки.
fn rebase_local_images(body: &str, root: &Path, old: &str, new: &str) -> String {
    let Some(base) = root.canonicalize().ok() else { return body.to_string() };
    let old_dir = Path::new(old).parent().unwrap_or_else(|| Path::new(""));
    let new_dir = Path::new(new).parent().unwrap_or_else(|| Path::new(""));
    let new_parts: Vec<_> = new_dir.components().filter_map(|c| match c { Component::Normal(s) => Some(s.to_string_lossy().to_string()), _ => None }).collect();
    body.split_inclusive('\n').map(|line| {
        let trimmed = line.trim_start();
        let lead = line.len() - trimmed.len();
        let range = if let Some(inner) = trimmed.strip_prefix("![[") {
            inner.find("]]")
                .map(|end| (lead + 3, lead + 3 + inner[..end].find('|').unwrap_or(end)))
        } else if trimmed.starts_with("![") {
            trimmed.find("](").and_then(|start| trimmed[start + 2..].find(')').map(|end| (lead + start + 2, lead + start + 2 + end)))
        } else { None };
        let Some((start, end)) = range else { return line.to_string() };
        let raw_target = &line[start..end];
        let bracketed = raw_target.starts_with('<') && raw_target.ends_with('>');
        let target = raw_target.trim_matches(['<', '>']).replace("%20", " ");
        if target.is_empty() || target.contains("://") || Path::new(&target).is_absolute() { return line.to_string() }
        let Ok(found) = root.join(old_dir).join(&target).canonicalize() else { return line.to_string() };
        if !found.starts_with(&base) || !found.is_file() { return line.to_string() }
        let Ok(relative) = found.strip_prefix(&base) else { return line.to_string() };
        let old_parts: Vec<_> = relative.components().filter_map(|c| match c { Component::Normal(s) => Some(s.to_string_lossy().to_string()), _ => None }).collect();
        let common = new_parts.iter().zip(&old_parts).take_while(|(a, b)| a == b).count();
        let mut parts = vec!["..".to_string(); new_parts.len() - common];
        parts.extend(old_parts.into_iter().skip(common));
        let mut rebased = parts.join("/");
        if line[start..end].contains("%20") { rebased = rebased.replace(' ', "%20"); }
        if bracketed { rebased = format!("<{rebased}>"); }
        format!("{}{}{}", &line[..start], rebased, &line[end..])
    }).collect()
}

fn repath_open_state(u: &mut Ui, old: &str, new: &str) {
    if u.companion == old { u.companion = new.to_string(); }
    super::companion::renamed(old, new);
    for (path, _) in u.note_undo.iter_mut().chain(u.note_redo.iter_mut()) {
        if path == old { *path = new.to_string(); }
    }
    if u.graph_sel == old { u.graph_sel = new.to_string(); }
    if u.graph_hover == old { u.graph_hover = new.to_string(); }
}

fn plural(k: usize) -> &'static str {
    sputnik_core::habits::plural(k as i64, ["файле", "файлах", "файлах"])
}

/// Удалить в корзину: файл уходит в `.trash` папки заметок, вернуть можно руками (Obsidian делает так же).
pub fn ask_trash(app: &App, u: &mut Ui, path: String) {
    let back = if path.ends_with(".md") { app.notes.backlinks(stem(&path)).len() } else { 0 };
    let tail = if back > 0 { t!(" Ссылок на неё: {} — они останутся, но станут «ещё не созданными».", back) } else { String::new() };
    super::wire::ask(u, t!("Удалить «{}» в корзину?{} Файл ляжет в папку .trash внутри папки заметок.", stem(&path), tail), t!("Удалить"), move |app, u| {
        trash(app, u, &path);
    });
}

pub fn trash(app: &mut App, u: &mut Ui, path: &str) {
    let Some(root) = app.notes.root.clone() else { return };
    if u.note_path == path {
        super::wire::save_draft(app, u);
        u.note_dirty = false;
    }
    let to = sputnik_core::notefile::trash_path(path, |p| root.join(p).exists());
    if let Some(d) = root.join(&to).parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Err(e) = std::fs::rename(root.join(path), root.join(&to)) {
        app.say(t!("Не удалилось: {}", e));
        return;
    }
    super::knowledge::moved(app,path,"");
    if u.companion == path { u.companion.clear(); }
    u.note_tabs.retain(|t| t != path);
    if u.note_path == path {
        u.note_path = u.note_tabs.last().cloned().unwrap_or_default();
    }
    if u.cv.as_ref().is_some_and(|c| c.path == path) {
        u.cv = None;
    }
    app.notes.rescan();
    super::canvas::ensure(app, u);
    app.say(t!("«{}» — в корзине (.trash)", stem(path)));
}

/// Новая заметка `title`; `tpl` — путь шаблона или пусто.
pub fn create(app: &mut App, u: &mut Ui, title: &str, tpl: &str) {
    let body = match app.notes.notes.iter().find(|n| n.path == tpl) {
        Some(t) => {
            let now = chrono::Local::now();
            let b = nf::fill_template(&t.body, title.trim(), &now.format("%Y-%m-%d").to_string(), &now.format("%H:%M").to_string());
            // в шаблоне нет своего заголовка — добавить
            if crate::notes::body_without_front(&b).trim_start().starts_with("# ") { b } else { add_title(&b, title.trim()) }
        }
        None => format!("# {}\n\n", title.trim()),
    };
    super::wire::new_note_with(app, u, title, &body);
}

fn add_title(b: &str, title: &str) -> String {
    let f = crate::notes::front_lines(b);
    let mut lines: Vec<&str> = b.split('\n').collect();
    let h = format!("# {title}");
    let at = f.min(lines.len());
    lines.insert(at, "");
    lines.insert(at, &h);
    lines.join("\n")
}

/// «Связать»: первое упоминание открытой заметки в заметке `path` делается ссылкой.
pub fn link_mention(app: &mut App, u: &mut Ui, path: &str) {
    let Some(title) = app.notes.notes.iter().find(|n| n.path == u.note_path).map(|n| n.title.clone()) else { return };
    let Some(body) = app.notes.notes.iter().find(|n| n.path == path).map(|n| n.body.clone()) else { return };
    match nf::link_mention(&body, &title) {
        Some(b) => match app.notes.save(path, &b) {
            Ok(()) => app.say(t!("Связано: в «{}» теперь ссылка", stem(path))),
            Err(e) => app.say(t!("Не сохранилось: {}", e)),
        },
        None => app.say(t!("Упоминание не нашлось — может, уже ссылка")),
    }
}

/// Предпросмотр ссылки: название, подпись (папка или «адрес»), первые строки заметки.
pub fn peek(app: &App, link: &str) -> (String, String, Vec<crate::MdRow>) {
    if link.contains("://") {
        return (link.to_string(), t!("адрес в интернете · откроется в браузере").into(), vec![]);
    }
    let Some(n) = app.notes.find(link) else {
        return (link.to_string(), t!("заметки ещё нет · Ctrl+клик создаст").into(), vec![]);
    };
    let dir = n.path.rsplit_once('/').map(|(d, _)| d.replace('/', " › ")).unwrap_or_default();
    let rows = crate::notes::line_rows(&n.body).into_iter()
        .filter(|r| r.kind != "empty" && !(r.kind == "h1" && r.plain.trim() == n.title.trim()))
        .take(7)
        .map(super::md_row).collect();
    (n.title.clone(), dir, rows)
}

/// Папка открытой заметки (для нового холста рядом), "" — корень.
pub fn cur_dir(u: &Ui) -> String {
    u.note_path.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{rebase_local_images, repath_wiki_links};

    #[test]
    fn moving_note_updates_folder_qualified_links_only() {
        let text = "[[old/note]] [[old/note.md#Part|read]] [[note]] [[other/note]]";
        assert_eq!(repath_wiki_links(text, "old/note.md", "new/note.md"),
            "[[new/note]] [[new/note.md#Part|read]] [[note]] [[other/note]]");
    }

    #[test]
    fn moving_note_keeps_local_image_paths() {
        let root = std::env::temp_dir().join(format!("sputnik-note-move-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(root.join("old")).unwrap();
        std::fs::create_dir_all(root.join("new")).unwrap();
        std::fs::write(root.join("old/photo.png"), b"image").unwrap();
        std::fs::write(root.join("old/photo one.png"), b"image").unwrap();
        let text = "![](photo.png)\n![[photo.png]]\n![space](<photo one.png>)\n![outside](Вложения/other.png)\n";
        assert_eq!(rebase_local_images(text, &root, "old/note.md", "new/note.md"),
            "![](../old/photo.png)\n![[../old/photo.png]]\n![space](<../old/photo one.png>)\n![outside](Вложения/other.png)\n");
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// «Папка…»: имя новой папки; в ней сразу заметка — пустые папки список не показывает.
pub fn ask_folder(u: &mut Ui) {
    u.ask_field = Some("Новая папка".into());
    super::wire::ask(u, t!("Название новой папки"), t!("Создать"), |app, u| {
        let name = clean(&u.answer);
        if name.is_empty() {
            return;
        }
        if app.notes.root.is_none() {
            app.notes.root = Some(crate::data::store::own("notes"));
            app.notes.watch();
        }
        let root = app.notes.root.clone().unwrap_or_default();
        if let Err(e) = std::fs::create_dir_all(root.join(&name)) {
            app.say(t!("Папка не создалась: {}", e));
            return;
        }
        let path = crate::notes::free_name(&format!("{name}/Новая заметка"), |p| root.join(p).exists());
        match app.notes.save(&path, "# Новая заметка\n\n") {
            Ok(()) => super::wire::open_note_tab(app, u, &path),
            Err(e) => app.say(t!("Заметка не создалась: {}", e)),
        }
    });
}
