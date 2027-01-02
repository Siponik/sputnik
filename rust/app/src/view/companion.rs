//! Документ рядом с редактором и независимые окна чтения.
use super::*;
use crate::{DocumentView, NoteWindow};
use std::path::PathBuf;

struct Detached {
    root: Option<PathBuf>,
    window: NoteWindow,
}

thread_local! {
    static WINDOWS: RefCell<Vec<Detached>> = const { RefCell::new(Vec::new()) };
}

fn document(app: &App, u: &Ui, path: &str) -> Option<DocumentView> {
    if path.is_empty() || app.flags.need_login || !app.space_note(path) {
        return None;
    }
    if canvas::is_canvas(path) {
        if !app.notes.canvases.iter().any(|p| p == path) {
            return None;
        }
        let loaded;
        let doc = if let Some(cv) = u.cv.as_ref().filter(|cv| cv.path == path) {
            &cv.doc
        } else {
            let raw = std::fs::read_to_string(canvas::file_of(app, path)?).ok()?;
            loaded = sputnik_core::canvas::Doc::parse(&raw).ok()?;
            &loaded
        };
        let visible = doc.visible();
        let mut nodes: Vec<_> = visible.nodes.iter().collect();
        nodes.sort_by_key(|n| (n.y() as i64, n.x() as i64));
        let mut rows = Vec::new();
        for n in nodes {
            let text = match n.kind() {
                "text" if n.visual_kind() == "task" => {
                    let url =
                        n.0.get("sputnikTask")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                    taskref::describe(app, url)
                        .map(|task| {
                            format!("**{}**  ·  {}\n{}", task.code, task.status, task.title)
                        })
                        .unwrap_or_else(|| t!("Задача недоступна").into())
                }
                "file" if canvas::is_image(n.file()) => {
                    let mut r = crate::MdRow {
                        top: -1,
                        kind: ss("img"),
                        ..Default::default()
                    };
                    r.image = canvas::image(app, n.file());
                    rows.push(r);
                    continue;
                }
                "file" => app
                    .notes
                    .notes
                    .iter()
                    .find(|note| note.path == n.file() && app.space_note(n.file()))
                    .map(|note| crate::notes::body_without_front(&note.body).to_string())
                    .unwrap_or_else(|| n.title()),
                "link" => n.url().to_string(),
                "group" => format!("## {}", n.label()),
                "text" if n.0.contains_key("sputnikHeading") && n.0.contains_key("sputnikTitle") => {
                    format!("## {}\n{}", text(&n.0["sputnikTitle"]), n.text())
                }
                _ => n.text().to_string(),
            };
            if !text.is_empty() {
                rows.extend(notes::live_rows(&format!("{text}\n\n---")));
            }
        }
        return Some(DocumentView {
            path: ss(path),
            title: ss(path.rsplit('/').next()?.trim_end_matches(".canvas")),
            rows: model(rows),
            canvas: true,
            ..Default::default()
        });
    }
    let note = app.notes.notes.iter().find(|n| n.path == path)?;
    let body = if u.note_path == path {
        wire::note_text(app, u)
    } else {
        note.body.clone()
    };
    let mut rows = notes::live_rows(&body);
    for row in &mut rows {
        if row.kind == "img" {
            let (img, rev) = notes::note_image(app, path, row.raw.as_str());
            row.image = img;
            row.image_rev = ss(rev);
        }
    }
    Some(DocumentView {
        path: ss(path),
        title: ss(note.title.clone()),
        rows: model(rows),
        body: ss(body),
        canvas: false,
    })
}

fn save(path: SharedString, base: SharedString, body: SharedString) -> SharedString {
    let mut result = ss(t!("Документ недоступен"));
    act(|app, u| {
        let p = path.as_str();
        let Some(note) = app.notes.notes.iter().find(|n| n.path == p) else {
            return;
        };
        let Some(file) = canvas::file_of(app, p) else {
            return;
        };
        if app.flags.need_login || !app.space_note(p) {
            return;
        }
        let current = if u.note_path == p {
            wire::note_text(app, u)
        } else {
            note.body.clone()
        };
        if current != base.as_str()
            || std::fs::read_to_string(file).ok().as_ref() != Some(&note.body)
        {
            result = ss(t!(
                "Заметка изменилась. Скопируй правки и открой свежую версию."
            ));
            return;
        }
        match app.notes.save(p, body.as_str()) {
            Ok(()) => {
                u.note_undo.push((p.to_string(), current));
                u.note_redo.clear();
                if u.note_path == p {
                    u.note_dirty = false;
                }
                result = ss("");
            }
            Err(e) => result = ss(e.to_string()),
        }
    });
    result
}

fn detach(app: &mut App, u: &Ui, path: &str) {
    let Some(doc) = document(app, u, path) else {
        return;
    };
    let Ok(window) = NoteWindow::new() else {
        app.say(t!("Не удалось открыть окно"));
        return;
    };
    window.set_doc(doc);
    window
        .global::<S>()
        .on_table_model(|b| notetable::model_of(b.as_str()));
    window.on_save(save);
    let weak = window.as_weak();
    window.window().on_close_requested(move || {
        if weak.upgrade().is_none_or(|w| w.invoke_commit()) {
            slint::CloseRequestResponse::HideWindow
        } else {
            slint::CloseRequestResponse::KeepWindowShown
        }
    });
    if window.show().is_ok() {
        WINDOWS.with(|v| {
            v.borrow_mut().push(Detached {
                root: app.notes.root.clone(),
                window,
            })
        });
    }
}

pub fn has_edits(path: Option<&str>) -> bool {
    WINDOWS.with(|v| {
        v.borrow()
            .iter()
            .any(|d| d.window.get_dirty() && path.is_none_or(|p| d.window.get_doc().path == p))
    })
}

pub fn renamed(old: &str, new: &str) {
    WINDOWS.with(|v| {
        for d in v.borrow().iter() {
            let mut doc = d.window.get_doc();
            if doc.path == old {
                doc.path = ss(new);
                d.window.set_doc(doc);
            }
        }
    });
}

pub fn commit_all() -> bool {
    let windows = WINDOWS.with(|v| {
        v.borrow()
            .iter()
            .map(|d| d.window.clone_strong())
            .collect::<Vec<_>>()
    });
    windows
        .iter()
        .all(|w| !w.window().is_visible() || w.invoke_commit())
}

pub fn refresh(app: &App, u: &Ui, g: &S) {
    if u.tab == 4 && (!u.companion.is_empty() || !g.get_companion().path.is_empty()) {
        g.set_companion(document(app, u, &u.companion).unwrap_or_default());
    }
    WINDOWS.with(|v| {
        v.borrow_mut().retain(|d| {
            if !d.window.window().is_visible() {
                return false;
            }
            let path = d.window.get_doc().path;
            if d.root == app.notes.root {
                if let Some(doc) = document(app, u, path.as_str()) {
                    d.window.set_doc(doc);
                    return true;
                }
            }
            if d.window.get_dirty() && !app.flags.need_login && d.root == app.notes.root {
                // Удаление файла на диске не должно уничтожить открытый черновик.
                return true;
            }
            let _ = d.window.hide();
            false
        })
    });
}

pub fn wire(g: &S) {
    g.on_companion_open(|p, separate| {
        act(|app, u| {
            if separate {
                detach(app, u, p.as_str());
            } else {
                u.companion =
                    if p == u.note_path.as_str() && u.companion.is_empty() && !p.is_empty() {
                        u.note_tabs
                            .iter()
                            .rev()
                            .find(|other| {
                                **other != u.note_path
                                    && app.space_note(other)
                                    && (u.note_space.is_empty()
                                        || app.layer["noteLinks"][other.as_str()]["sphere"]
                                            == u.note_space)
                            })
                            .cloned()
                            .unwrap_or_else(|| p.to_string())
                    } else {
                        p.to_string()
                    };
            }
        })
    });
    g.on_companion_swap(|| {
        act(|app, u| {
            let next = u.companion.clone();
            let prev = u.note_path.clone();
            if !next.is_empty() && app.space_note(&next) {
                wire::open_note_tab(app, u, &next);
                if u.note_path == next {
                    u.companion = prev;
                }
            }
        })
    });
}
