//! Канвас «Знаний»: файл `.canvas` (JSON Canvas, тот же открывает Obsidian) — ноды-заметки, карточки, картинки,
//! группы и провода. Логика файла — `sputnik_core::canvas`; здесь — открыть, показать, править, сохранить.
//! Камера (сдвиг и масштаб) живёт в окне (`canvas.slint`), сюда приходят только итоги действий в единицах холста.
use sputnik_core::t;
use super::*;
use crate::{CvEdge, CvNode, MdRow, NoteRow};
use sputnik_core::canvas::{self as cv, Doc, History, Side};

/// Открытый канвас.
#[derive(Default)]
pub struct Cv {
    pub path: String,
    pub doc: Doc,
    /// Выбранные ноды.
    pub sel: Vec<String>,
    /// Выбранный провод.
    pub edge: String,
    /// Нода или провод, который правится на месте.
    pub edit: String,
    // Снимок ввода до того, как смена выделения уничтожит редактор Slint.
    draft: Option<(SharedString, SharedString, SharedString)>,
    pub hist: History,
    /// Файл не прочитался — не перезаписываем, пока не исправят снаружи.
    pub err: String,
    /// Что мы сами записали последним — чтобы отличить свою запись от правки снаружи.
    pub last: String,
    /// Растёт при каждом открытии — окно по нему вписывает холст в экран.
    pub ver: i32,
}

pub fn is_canvas(path: &str) -> bool {
    path.ends_with(".canvas")
}

pub fn is_image(path: &str) -> bool {
    let p = path.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp"].iter().any(|e| p.ends_with(e))
}

pub fn file_of(app: &App, path: &str) -> Option<std::path::PathBuf> {
    let root = app.notes.root.as_ref()?;
    let relative = std::path::Path::new(path);
    if relative.components().any(|c| !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
        return None;
    }
    Some(root.join(relative))
}

/// Размер файловой картинки в единицах холста: рамка совпадает с изображением.
pub fn image_node_size(app: &App, path: &str) -> (f64, f64) {
    let Some((w, h)) = file_of(app, path).and_then(|p| image::image_dimensions(p).ok()) else { return (320.0, 240.0) };
    if w == 0 || h == 0 { return (320.0, 240.0) }
    let scale = (320.0 / w as f64).min(240.0 / h as f64).min(1.0)
        .max((40.0 / w as f64).max(30.0 / h as f64));
    (w as f64 * scale, h as f64 * scale)
}

fn square_stickers(doc: &mut Doc) {
    for node in &mut doc.nodes {
        if matches!(node.visual_kind(), "sticker" | "note-sticker") && !node.0.contains_key("sputnikWide") && (node.w() - node.h()).abs() > 0.5 {
            node.set_rect(node.x(), node.y(), node.w(), node.w());
        }
    }
}

/// Старые картинки имели рамку с полями 8 px по бокам и 38 px сверху.
/// Совпадающую с исходным размером рамку сдвигаем к видимой картинке один раз.
fn upgrade_image_frames(app: &App, doc: &mut Doc) {
    for node in &mut doc.nodes {
        if node.kind() != "file" || !is_image(node.file()) || node.0.contains_key("sputnikImageFrame") { continue; }
        let Some((w, h)) = file_of(app, node.file()).and_then(|p| image::image_dimensions(p).ok()) else { continue; };
        if w == 0 || h == 0 { continue; }
        let scale = (304.0 / w as f64).min(194.0 / h as f64).min(1.0);
        let old_w = (w as f64 * scale + 16.0).max(80.0).round();
        let old_h = (h as f64 * scale + 46.0).max(64.0).round();
        if (node.w() - old_w).abs() <= 1.0 && (node.h() - old_h).abs() <= 1.0 {
            node.set_rect(node.x() + 8.0, node.y() + 38.0, node.w() - 16.0, node.h() - 46.0);
        }
        node.set_str("sputnikImageFrame", "full");
    }
}

fn smooth_stroke(points: &[(f64, f64)]) -> String {
    let Some(&(x0, y0)) = points.first() else { return String::new() };
    let mut path = format!("M {x0:.1} {y0:.1}");
    for pair in points.windows(2) {
        let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
        path.push_str(&format!(" Q {ax:.1} {ay:.1} {:.1} {:.1}", (ax + bx) / 2.0, (ay + by) / 2.0));
    }
    if let Some(&(x, y)) = points.last() { path.push_str(&format!(" L {x:.1} {y:.1}")); }
    path
}

/// Открыть канвас `path` (если ещё не открыт).
pub fn ensure(app: &App, u: &mut Ui) {
    if !is_canvas(&u.note_path) {
        return;
    }
    if u.cv.as_ref().is_some_and(|c| c.path == u.note_path) {
        return;
    }
    let ver = u.cv.as_ref().map_or(0, |c| c.ver) + 1;
    let text = file_of(app, &u.note_path).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let (mut doc, err) = match Doc::parse(&text) {
        Ok(d) => (d, String::new()),
        Err(e) => (Doc::default(), e),
    };
    square_stickers(&mut doc);
    upgrade_image_frames(app, &mut doc);
    u.cv = Some(Cv { path: u.note_path.clone(), doc, err, last: text, ver, ..Default::default() });
}

/// Файл изменили снаружи (Obsidian, другой компьютер) — перечитать, если это не наша запись.
pub fn reload_if_changed(app: &App, u: &mut Ui) {
    let Some(c) = &u.cv else { return };
    let text = file_of(app, &c.path).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    if text == c.last || text.trim().is_empty() {
        return;
    }
    if let Ok(mut doc) = Doc::parse(&text) {
        square_stickers(&mut doc);
        upgrade_image_frames(app, &mut doc);
        let c = u.cv.as_mut().unwrap();
        c.hist.push(c.doc.encode());
        c.doc = doc;
        c.err.clear();
        c.last = text;
        c.sel.retain(|id| c.doc.node(id).is_some());
    }
}

/// Правка: запомнить «до» для Ctrl+Z, поменять, записать файл.
pub fn change(app: &mut App, u: &mut Ui, f: impl FnOnce(&mut Cv)) {
    ensure(app, u);
    let Some(c) = u.cv.as_mut() else { return };
    if !c.err.is_empty() {
        app.say(t!("Канвас не читается — сначала поправь файл"));
        return;
    }
    let before = c.doc.encode();
    f(c);
    if c.doc.nodes.iter().any(|n| n.folded()) {
        let view = c.doc.visible();
        c.sel.retain(|id| view.node(id).is_some());
    }
    square_stickers(&mut c.doc);
    upgrade_image_frames(app, &mut c.doc);
    let after = c.doc.encode();
    if after != before {
        c.hist.push(before);
        write_canvas(app, c, after);
    }
}

fn save(app: &mut App, c: &mut Cv) {
    write_canvas(app,c,c.doc.encode());
}

fn write_canvas(app: &mut App, c: &mut Cv, text:String) {
    let Some(p) = file_of(app, &c.path) else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    match std::fs::write(&p, &text) {
        Ok(()) => c.last = text,
        Err(e) => app.say(t!("Канвас не сохранился: {}", e)),
    }
}

/// Новый канвас в корне папки заметок (или в папке `dir`).
pub fn new_canvas(app: &mut App, u: &mut Ui, dir: &str) {
    if app.notes.root.is_none() {
        app.notes.root = Some(crate::data::store::own("notes"));
        app.notes.watch();
    }
    let root = app.notes.root.clone().unwrap_or_default();
    let base = if dir.is_empty() { "Новый холст".to_string() } else { format!("{dir}/Новый холст") };
    let path = (1..).map(|i| if i == 1 { format!("{base}.canvas") } else { format!("{base} {i}.canvas") })
        .find(|p| !root.join(p).exists()).unwrap();
    let _ = std::fs::create_dir_all(root.join(&path).parent().unwrap_or(&root));
    match std::fs::write(root.join(&path), "{\n\t\"nodes\":[],\n\t\"edges\":[]\n}") {
        Ok(()) => {
            app.notes.rescan();
            super::wire::open_note_tab(app, u, &path);
        }
        Err(e) => app.say(t!("Холст не создался: {}", e)),
    }
}

thread_local! {
    /// Модели нод и проводов живут, пока не сменится набор: строки меняются на месте — иначе окно
    /// пересоздаёт ноду под мышью и перетаскивание обрывается.
    static NODES: std::cell::RefCell<Option<std::rc::Rc<slint::VecModel<CvNode>>>> = const { std::cell::RefCell::new(None) };
    static EDGES: std::cell::RefCell<Option<std::rc::Rc<slint::VecModel<CvEdge>>>> = const { std::cell::RefCell::new(None) };
    static IMGS: std::cell::RefCell<std::collections::HashMap<String, (String, slint::Image)>> = Default::default();
    static GIFS: std::cell::RefCell<std::collections::HashMap<String, (String, slint::ModelRc<slint::Image>)>> = Default::default();
}

pub(super) fn image(app: &App, path: &str) -> slint::Image {
    styled_image(app, path, false)
}

fn styled_image(app: &App, path: &str, gray: bool) -> slint::Image {
    let Some(file) = file_of(app, path) else { return slint::Image::default() };
    let key = if gray {format!("gray:{path}")} else {path.to_owned()};
    let Ok(meta) = std::fs::metadata(&file) else { return slint::Image::default() };
    let revision = format!("{}:{:?}:{}", file.display(), meta.modified().ok(), meta.len());
    IMGS.with(|m| {
        if let Some((_, i)) = m.borrow().get(&key).filter(|(old, _)| old == &revision) {
            return i.clone();
        }
        let im = slint::Image::load_from_path(&file).unwrap_or_default();
        let im = if gray { cvtools::gray(&im) } else { im };
        if im.size().width > 0 { m.borrow_mut().insert(key, (revision, im.clone())); }
        im
    })
}

fn gif_frames(app: &App, path: &str) -> slint::ModelRc<slint::Image> {
    use image::AnimationDecoder;
    let Some(file) = file_of(app, path) else { return model(vec![]) };
    let Ok(meta) = std::fs::metadata(&file) else { return model(vec![]) };
    let revision = format!("{}:{:?}:{}", file.display(), meta.modified().ok(), meta.len());
    GIFS.with(|cache| {
        if let Some((_, frames)) = cache.borrow().get(path).filter(|(old, _)| old == &revision) { return frames.clone(); }
        let mut images = Vec::new();
        if let Ok(f) = std::fs::File::open(&file) {
            if let Ok(decoder) = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(f)) {
                for frame in decoder.into_frames().take(48).flatten() {
                    let rgba = frame.into_buffer();
                    let scale = (320.0 / rgba.width().max(rgba.height()) as f32).min(1.0);
                    let small = if scale < 1.0 {
                        image::imageops::resize(&rgba, (rgba.width() as f32 * scale).max(1.0) as u32, (rgba.height() as f32 * scale).max(1.0) as u32, image::imageops::FilterType::Triangle)
                    } else { rgba };
                    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(small.as_raw(), small.width(), small.height());
                    images.push(slint::Image::from_rgba8(buf));
                }
            }
        }
        let frames = model(images);
        cache.borrow_mut().insert(path.to_string(), (revision, frames.clone()));
        frames
    })
}

/// Цвет шапки ноды-заметки по папке (стабильный для имени папки).
fn folder_hue(folder: &str) -> Color {
    const PAL: [u32; 5] = [0x5E3F92, 0x2F4F86, 0x2E6B3E, 0x7A6620, 0x8A3A2E];
    if folder.is_empty() {
        return Color::from_rgb_u8(0x3D, 0x3E, 0x45);
    }
    let h = folder.chars().fold(0u32, |a, c| a.wrapping_mul(31).wrapping_add(c as u32));
    let c = PAL[(h % PAL.len() as u32) as usize];
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn hex_color(h: &str) -> Option<Color> {
    let v = u32::from_str_radix(h.strip_prefix('#')?, 16).ok()?;
    Some(Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn md_rows(text: &str, max: usize) -> Vec<MdRow> {
    crate::notes::line_rows(text).into_iter().filter(|r| r.kind != "fence").take(max).map(super::md_row).collect()
}

/// Шапка заметки остаётся на месте, пока тело правят прямо на холсте.
/// Возвращает неизменяемый префикс и текст, который виден в теле карточки.
fn note_edit_parts(body: &str) -> (String, &str) {
    let visible = body.trim_start();
    let start = body.len() - visible.len();
    if visible.starts_with("# ") {
        if let Some((heading, rest)) = visible.split_once('\n') {
            let body_start = start + heading.len() + 1 + rest.len() - rest.trim_start().len();
            return (body[..body_start].to_string(), &body[body_start..]);
        }
        return (format!("{body}\n"), "");
    }
    (body[..start].to_string(), visible)
}

pub fn render(app: &App, u: &Ui, g: &S) {
    let Some(c) = u.cv.as_ref().filter(|c| c.path == u.note_path) else {
        NODES.with(|c| *c.borrow_mut() = None);
        EDGES.with(|c| *c.borrow_mut() = None);
        g.set_cv_nodes(model(vec![]));
        g.set_cv_edges(model(vec![]));
        g.set_selected_wire(CvEdge::default());
        g.set_cv_has_gif(false);
        return;
    };
    let view = c.doc.visible();
    let d = view.as_ref();
    g.set_cv_has_gif(d.nodes.iter().any(|n| n.kind() == "file" && n.file().to_ascii_lowercase().ends_with(".gif")));
    let mv = c.doc.movable(&c.sel);
    let main = if c.sel.len() == 1 { c.sel[0].clone() } else { String::new() };
    // Compute the one-hop neighbourhood once, outside the per-node bindings.
    let mut neighbours = std::collections::HashSet::new();
    if !main.is_empty() {
        for edge in &d.edges {
            if edge.from() == main.as_str() { neighbours.insert(edge.to()); }
            if edge.to() == main.as_str() { neighbours.insert(edge.from()); }
        }
    }
    let nodes: Vec<CvNode> = d.nodes.iter().filter(|n| n.is_group()).chain(d.nodes.iter().filter(|n| !n.is_group())).map(|n| {
        let (mut kind, mut title, mut tag, mut rows, mut img, mut missing) = (n.kind().to_string(), n.title(), String::new(), vec![], slint::Image::default(), false);
        let mut page = false;
        let mut text = if n.is_group() { n.label() } else { n.text() }.to_string();
        let mut sticker_body = String::new();
        let mut head = Color::from_rgb_u8(0x3D, 0x3E, 0x45);
        match n.kind() {
            "file" if is_image(n.file()) => {
                kind = "image".into();
                tag = t!("КАРТИНКА").into();
                img = styled_image(app, n.file(), n.0.contains_key("sputnikGray"));
                title = n.file().rsplit('/').next().unwrap_or("").to_string();
            }
            "file" => {
                let f = n.file();
                let folder = f.rsplit_once('/').map(|p| p.0).unwrap_or("");
                tag = folder.rsplit('/').next().unwrap_or("").to_uppercase();
                head = folder_hue(folder);
                match app.notes.notes.iter().find(|x| x.path == f) {
                    Some(note) => {
                        // правка на холсте — весь текст заметки (без шапки YAML)
                        text = note_edit_parts(crate::notes::body_without_front(&note.body)).1.to_string();
                        let body = crate::notes::body_without_front(&note.body).trim_start();
                        // первая строка «# Заголовок» идёт в шапку ноды
                        let (h1, rest) = match body.split_once('\n') {
                            Some((first, rest)) if first.starts_with("# ") => (Some(first), rest),
                            None if body.starts_with("# ") => (Some(body), ""),
                            _ => (None, body),
                        };
                        if let Some(h) = h1 {
                            title = h.trim_start_matches('#').trim().to_string();
                        }
                        if n.visual_kind() == "note-sticker" { sticker_body = rest.trim_start().to_string(); }
                        rows = md_rows(rest.trim_start(), usize::MAX);
                        for row in &mut rows {
                            if row.kind == "img" {
                                let (image, rev) = super::notes::note_image(app, f, row.raw.as_str());
                                row.image = image;
                                row.image_rev = ss(rev);
                            }
                        }
                    }
                    None => missing = true,
                }
            }
            "text" => {
                rows = md_rows(n.text(), 60);
            }
            "link" => {
                let p = super::linkpeek::get(n.url());
                tag = if p.meta.site.is_empty() { sputnik_core::linkpeek::host(n.url()).trim_start_matches("www.").to_string() } else { p.meta.site.clone() };
                if !p.meta.title.is_empty() {
                    title = p.meta.title.clone();
                }
                if !p.meta.desc.is_empty() {
                    rows = md_rows(&p.meta.desc, 6);
                }
                // снимок страницы главнее картинки из её описания
                if let Some(f) = p.shot.as_ref().or(p.img.as_ref()) {
                    img = slint::Image::load_from_path(f).unwrap_or_default();
                    page = p.shot.is_some();
                }
                missing = !p.ready; // ещё качается
                if p.ready && p.meta.title.is_empty() && p.img.is_none() && p.shot.is_none() {
                    rows = md_rows(t!("_Сайт не отдал предпросмотр. Попробую снова при следующем запуске._"), 3);
                }
            }
            _ => {}
        }
        let col = hex_color(&cv::color_hex(n.color()));
        // заливка плашки издалека (п. 46): тёмный цвет шапки; у заметки без своего цвета — цвет папки
        let fill = match n.color() {
            "1" => Color::from_rgb_u8(0x8A, 0x3A, 0x2E),
            "2" => Color::from_rgb_u8(0x8A, 0x53, 0x20),
            "3" => Color::from_rgb_u8(0x7A, 0x66, 0x20),
            "4" => Color::from_rgb_u8(0x2E, 0x6B, 0x3E),
            "5" => Color::from_rgb_u8(0x2F, 0x4F, 0x86),
            "6" => Color::from_rgb_u8(0x5E, 0x3F, 0x92),
            _ => match col {
                Some(c) => c.darker(0.45),
                None if n.kind() == "file" && kind != "image" => head,
                None => Color::from_rgb_u8(0x3D, 0x3E, 0x45),
            },
        };
        if let Some(c) = col {
            head = c;
        }
        if matches!(n.visual_kind(), "sticker" | "note-sticker" | "shape" | "stroke" | "palette") {
            kind = n.visual_kind().to_string();
        }
        let draw_path = n.points().map(|points| smooth_stroke(&points.iter().filter_map(|p| {
            let a = p.as_array()?;
            Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
        }).collect::<Vec<_>>())).unwrap_or_default();
        let task_url = n.0.get("sputnikTask").and_then(Value::as_str).unwrap_or_default();
        let mut done = false;
        let mut task = taskref::Details::default();
        if n.visual_kind() == "task" {
            kind = "task".into();
            if let Some(data) = super::taskref::describe(app,task_url) {
                task = data;
                text = std::mem::take(&mut task.code);
                title = std::mem::take(&mut task.title);
                tag = std::mem::take(&mut task.status);
                done = task.done;
            } else {
                title = t!("Задача недоступна").into();
                missing = true;
            }
        }
        if n.is_group() {
            let ids = c.doc.inside(n);
            let mut keys = std::collections::HashSet::new();
            let mut complete = 0;
            let mut tasks = 0;
            for url in ids.iter().filter_map(|id| c.doc.node(id)?.0.get("sputnikTask")?.as_str()) {
                if keys.insert(url) {
                    if let Some(data) = taskref::describe(app,url) {
                        tasks += 1;
                        complete += i32::from(data.done);
                    }
                }
            }
            if tasks>0 { tag=format!("{complete} / {tasks}"); done=complete==tasks; }
        }
        let colors = n.0.get("sputnikPalette").and_then(Value::as_array).into_iter().flatten()
            .filter_map(Value::as_str).take(12).map(str::to_string).collect::<Vec<_>>();
        let compare = n.0.get("sputnikCompare").and_then(Value::as_str)
            .filter(|f| is_image(f) && d.nodes.iter().any(|other| other.file() == *f))
            .map(|f| image(app, f)).unwrap_or_default();
        CvNode {
            wide: n.0.contains_key("sputnikWide"), heading: n.0.contains_key("sputnikHeading"), caption: ss(n.0.get("sputnikTitle").and_then(Value::as_str).unwrap_or("")),
            plain: n.0.contains_key("sputnikPlain"), no_border: n.0.contains_key("sputnikNoBorder"),
            size: n.0.get("sputnikSize").and_then(Value::as_i64).unwrap_or(14).clamp(10,48) as i32,
            align: n.0.get("sputnikAlign").and_then(Value::as_i64).unwrap_or(if n.visual_kind()=="sticker" {1} else {0}).clamp(0,2) as i32,
            favorite: main==n.id() && n.visual_kind()=="text" && cardstyle::favorite(n),
            ink_custom: n.0.contains_key("sputnikInk"),
            task_url: ss(task_url), done, sub_done: task.subs.iter().filter(|s|s.on).count() as i32,
            subs: model(task.subs), writable: task.writable, stages:model(task.stages),
            chips:model(task.chips), priority:task.priority,
            mirror: n.0.contains_key("sputnikMirror"), gray: n.0.contains_key("sputnikGray"),
            codes:ss(colors.join(" ")), colors: super::palettes::swatches(&colors),
            folded: n.folded(), members: if n.is_group() { c.doc.inside(n).len() as i32 } else { 0 },
            alpha: n.0.get("sputnikOpacity").and_then(Value::as_f64).unwrap_or(100.).clamp(0.,100.) as f32 / 100.,
            crop: n.0.get("sputnikCrop").and_then(Value::as_f64).unwrap_or(0.).clamp(0.,45.) as f32 / 100.,
            ink: n.0.get("sputnikInk").and_then(Value::as_str).and_then(hex_color).unwrap_or(hex(0xE2E3E8)),
            tape: !n.0.contains_key("sputnikNoTape"),
            frame: n.0.get("sputnikFrame").and_then(Value::as_i64).unwrap_or(-1) as i32,
            compare,
            muted: !neighbours.is_empty() && n.id() != main.as_str() && !neighbours.contains(n.id()) && !n.is_group(),
            id: ss(n.id()), kind: ss(kind), x: n.x() as f32, y: n.y() as f32, w: n.w() as f32, h: n.h() as f32,
            title: ss(title), tag: ss(tag), rows: model(rows), img, missing,
            head, colored: col.is_some(), text: ss(text),
            sel: c.sel.iter().any(|s| s == n.id()), mv: mv.iter().any(|s| s == n.id()), main: main == n.id(),
            path: ss(if n.kind() == "link" { n.url() } else { n.file() }),
            page,
            fill,
            shape: ss(n.shape()), draw_path: ss(draw_path),
            draw_w: n.0.get("sputnikInkWidth").and_then(|v| v.as_f64()).unwrap_or(n.w()) as f32,
            draw_h: n.0.get("sputnikInkHeight").and_then(|v| v.as_f64()).unwrap_or(n.h()) as f32,
            stroke_width: n.0.get("sputnikStrokeWidth").and_then(|v| v.as_f64()).unwrap_or(3.0) as f32,
            gif_frames: if n.kind() == "file" && n.file().to_ascii_lowercase().ends_with(".gif") { gif_frames(app, n.file()) } else { model(vec![]) },
            sticker_body: ss(sticker_body),
        }
    }).collect();
    g.set_cv_style_copied(cardstyle::copied());
    g.set_cv_current(nodes.iter().find(|n| n.main).cloned().unwrap_or_default());
    keep(&NODES, nodes, |m| g.set_cv_nodes(m));
    let edges: Vec<CvEdge> = d.edges.iter().filter_map(|e| {
        let (a, b) = (d.node(e.from())?, d.node(e.to())?);
        let k = cv::edge_curve(e, a, b);
        let (aside, bside) = cv::edge_sides(e, a, b);
        // провод — цветом источника (как в макете), свой цвет — главнее
        let col = hex_color(&cv::color_hex(e.color())).or_else(|| {
            let own = hex_color(&cv::color_hex(a.color()));
            let f = a.file();
            own.or_else(|| (a.kind() == "file" && !is_image(f)).then(|| folder_hue(f.rsplit_once('/').map(|p| p.0).unwrap_or(""))).map(|c| c.brighter(0.9)))
                .or_else(|| (a.kind() == "text").then(|| Color::from_rgb_u8(0xE8, 0xC6, 0x5A)))
        });
        Some(CvEdge {
            active: c.edge == e.id() || (!main.is_empty() && (main == e.from() || main == e.to())),
            reverse: main == e.to(),
            id: ss(e.id()), ax: k.a.0 as f32, ay: k.a.1 as f32, c1x: k.c1.0 as f32, c1y: k.c1.1 as f32,
            c2x: k.c2.0 as f32, c2y: k.c2.1 as f32, bx: k.b.0 as f32, by: k.b.1 as f32,
            aid: ss(e.from()), bid: ss(e.to()), aside: aside as i32, bside: bside as i32,
            amv: mv.iter().any(|s| s == e.from()), bmv: mv.iter().any(|s| s == e.to()),
            label: ss(e.label()), sel: c.edge == e.id(), arrow: e.arrow_to(),
            color: col.unwrap_or_default(), colored: col.is_some(),
        })
    }).collect();
    g.set_selected_wire(edges.iter().find(|e| e.sel).cloned().unwrap_or_default());
    keep(&EDGES, edges, |m| g.set_cv_edges(m));
    let b = d.bounds_of(None).unwrap_or((-400.0, -300.0, 400.0, 300.0));
    g.set_cv_bounds(model(vec![b.0 as f32, b.1 as f32, b.2 as f32, b.3 as f32]));
    g.set_cv_ver(c.ver);
    g.set_cv_err(ss(c.err.clone()));
    g.set_cv_edit(ss(c.edit.clone()));
    g.set_cv_sel(c.sel.len() as i32 + if c.edge.is_empty() { 0 } else { 1 });
    // рамка выделенного — для меню над ним и «приблизить к выделенному»
    let (sel_box, sel_kind) = match d.edges.iter().find(|e| !c.edge.is_empty() && e.id() == c.edge) {
        Some(e) => match (d.node(e.from()), d.node(e.to())) {
            (Some(a), Some(b)) => {
                let k = cv::edge_curve(e, a, b);
                let xs = [k.a.0, k.c1.0, k.c2.0, k.b.0];
                let ys = [k.a.1, k.c1.1, k.c2.1, k.b.1];
                let f = |v: &[f64], m: fn(f64, f64) -> f64| v.iter().copied().fold(v[0], m);
                (Some((f(&xs, f64::min), f(&ys, f64::min), f(&xs, f64::max), f(&ys, f64::max))), "edge".to_string())
            }
            _ => (None, String::new()),
        },
        None if !c.sel.is_empty() => {
            let kind = match c.sel.as_slice() {
                [one] => d.node(one).map(|n| if n.kind() == "file" && is_image(n.file()) { "image".to_string() } else { n.visual_kind().to_string() }).unwrap_or_default(),
                [a,b] if [a,b].iter().all(|id| d.node(id).is_some_and(|n| n.kind() == "file" && is_image(n.file()))) => "images".to_string(),
                _ => "many".to_string(),
            };
            (d.bounds_of(Some(&c.sel)), kind)
        }
        None => (None, String::new()),
    };
    g.set_cv_sel_box(model(sel_box.map(|b| vec![b.0 as f32, b.1 as f32, b.2 as f32, b.3 as f32]).unwrap_or_default()));
    g.set_cv_sel_kind(ss(sel_kind));
    g.set_cv_pick(u.cv_pick);
    g.set_cv_title(ss(c.path.rsplit('/').next().unwrap_or(&c.path).trim_end_matches(".canvas").to_string()));
    g.set_cv_crumb(ss(c.path.replace('/', " / ").to_uppercase()));
}

fn keep<T: Clone + PartialEq + 'static>(cell: &'static std::thread::LocalKey<std::cell::RefCell<Option<std::rc::Rc<slint::VecModel<T>>>>>, rows: Vec<T>, set: impl FnOnce(slint::ModelRc<T>)) {
    use slint::Model;
    cell.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(m) = c.as_ref() {
            if m.row_count() == rows.len() {
                for (i, r) in rows.into_iter().enumerate() {
                    if m.row_data(i).as_ref() != Some(&r) {
                        m.set_row_data(i, r);
                    }
                }
                return;
            }
            // другое число строк: меняем по месту, лишние убираем, новые добавляем
            let n = m.row_count().min(rows.len());
            let mut it = rows.into_iter();
            for i in 0..n {
                let r = it.next().unwrap();
                if m.row_data(i).as_ref() != Some(&r) {
                    m.set_row_data(i, r);
                }
            }
            while m.row_count() > n {
                m.remove(m.row_count() - 1);
            }
            for r in it {
                m.push(r);
            }
            return;
        }
        let m = std::rc::Rc::new(slint::VecModel::from(rows));
        set(m.clone().into());
        *c = Some(m);
    });
}

fn side(s: i32) -> Side {
    match s {
        0 => Side::Top,
        1 => Side::Right,
        2 => Side::Bottom,
        _ => Side::Left,
    }
}

pub(super) fn flush_draft(app: &mut App, u: &mut Ui) {
    let Some((id, title, body)) = u.cv.as_mut()
        .filter(|c| c.path == u.note_path)
        .and_then(|c| c.draft.take()) else { return };
    change(app, u, |c| {
        if let Some(node) = c.doc.node_mut(&id).filter(|n| n.visual_kind() == "text") {
            if title.is_empty() { node.0.remove("sputnikTitle"); }
            else { node.set_str("sputnikTitle", &title); }
            node.set_str("text", &body);
        }
    });
}

fn with_cv(f: impl FnOnce(&mut App, &mut Ui) + 'static) {
    act(|app, u| {
        flush_draft(app,u);
        ensure(app, u);
        f(app, u);
    });
}

// Для локальных действий оставляем дерево заметок, планировщик и вкладки
// в покое. Ошибки записи по-прежнему показываются через общий слой окна.
fn canvas_only(f: impl FnOnce(&mut App, &mut Ui)) {
    crate::state::bg::with_quiet(|app| {
        let toast = app.toast.as_ref().map(|t|t.id);
        UI.with(|ui| {
            let mut u = ui.borrow_mut();
            flush_draft(app,&mut u);
            ensure(app, &mut u);
            f(app, &mut u);
            if let Some(w) = WIN.with(|slot| slot.borrow().as_ref().and_then(|w| w.upgrade())) {
                render(app,&u,&w.global::<S>());
            }
        });
        if toast != app.toast.as_ref().map(|t|t.id) { super::render(app); }
    });
}

pub fn wire(g: &S) {
    cvtools::wire(g);
    g.on_cv_hex_valid(|v| v.len()==7 && v.starts_with('#') && v[1..].bytes().all(|b|b.is_ascii_hexdigit()));
    // выбор: id "" — снять; add — к выделению (Shift/Ctrl)
    g.on_cv_click(|id, add| canvas_only(move |_, u| {
        let Some(c) = u.cv.as_mut() else { return };
        let id = id.to_string();
        c.edge.clear();
        if id.is_empty() {
            if !add { c.sel.clear(); }
        } else if add {
            if let Some(i) = c.sel.iter().position(|x| *x == id) { c.sel.remove(i); } else { c.sel.push(id); }
        } else if !c.sel.contains(&id) {
            c.sel = vec![id];
        }
        c.edit.clear();
    }));
    g.on_cv_box(|x0, y0, x1, y1, add| canvas_only(move |_, u| {
        let Some(c) = u.cv.as_mut() else { return };
        let ids = c.doc.visible().in_rect(x0 as f64, y0 as f64, x1 as f64, y1 as f64);
        if !add { c.sel.clear(); }
        for i in ids { if !c.sel.contains(&i) { c.sel.push(i); } }
        c.edge.clear();
    }));
    g.on_cv_move(|dx, dy, copy| canvas_only(move |app, u| change(app, u, |c| {
        if copy {
            // Alt + тянуть — копия на новом месте, старое остаётся
            let ids = c.doc.movable(&c.sel);
            if let Some((x0, y0, x1, y1)) = c.doc.bounds_of(Some(&ids)) {
                let t = c.doc.copy_of(&ids);
                if let Some(made) = c.doc.paste(&t, (x0 + x1) / 2.0 + dx as f64, (y0 + y1) / 2.0 + dy as f64) { c.sel = made; }
            }
        } else {
            let mv = c.doc.movable(&c.sel);
            c.doc.shift(&mv, dx as f64, dy as f64);
        }
    })));
    g.on_cv_resize(|id, x, y, w, h| canvas_only(move |app, u| change(app, u, |c| {
        if let Some(n) = c.doc.node_mut(&id) {
            let size = cv::snap(w as f64);
            if matches!(n.visual_kind(), "sticker" | "note-sticker") && !n.0.contains_key("sputnikWide") {
                n.set_rect(cv::snap(x as f64), cv::snap(y as f64), size, size);
            } else {
                n.set_rect(cv::snap(x as f64), cv::snap(y as f64), cv::snap(w as f64), cv::snap(h as f64));
            }
        }
    })));
    g.on_cv_add(|kind, x, y| canvas_only(move |app, u| super::cvmenu::add(app, u, &kind, x as f64, y as f64)));
    g.on_cv_text(|id, t| with_cv(move |app, u| {
        let (id, t) = (id.to_string(), t.to_string());
        // нода-заметка: правка уходит в сам файл заметки
        let file = u.cv.as_ref().and_then(|c| c.doc.node(&id)).filter(|n| n.kind() == "file" && !is_image(n.file())).map(|n| n.file().to_string());
        if let Some(f) = file {
            if let Some(c) = u.cv.as_mut() { if c.edit == id { c.edit.clear(); } }
            let prefix = app.notes.notes.iter().find(|n| n.path == f)
                .map(|n| note_edit_parts(crate::notes::body_without_front(&n.body)).0)
                .unwrap_or_default();
            super::cvmenu::save_note(app, &f, &format!("{prefix}{t}"));
            return;
        }
        change(app, u, |c| {
            if let Some(n) = c.doc.node_mut(&id) {
                let k = if n.is_group() { "label" } else { "text" };
                n.set_str(k, &t);
            } else if let Some(e) = c.doc.edge_mut(&id) {
                e.set_label(&t);
            }
            if c.edit == id { c.edit.clear(); }
        });
    }));
    g.on_cv_card_draft(|id, title, body| UI.with(|ui| {
        if let Some(c) = ui.borrow_mut().cv.as_mut().filter(|c| c.edit == id.as_str()) {
            c.draft = Some((id, title, body));
        }
    }));
    g.on_cv_card_finish(|id| canvas_only(move |_,u| {
        if let Some(c) = u.cv.as_mut().filter(|c| c.edit == id.as_str()) { c.edit.clear(); }
    }));
    g.on_cv_edit_start(|id| canvas_only(move |_, u| {
        if let Some(c) = u.cv.as_mut() { c.edit = id.to_string(); }
    }));
    g.on_cv_open(|id| with_cv(move |app, u| super::cvmenu::open_node(app, u, &id)));    // провод от сокета `s` ноды `from`, отпущен в точке (x, y): над нодой — соединить, на пустом — новая карточка
    g.on_cv_wire(|from, s, x, y| canvas_only(move |app, u| {
        let from = from.to_string();
        change(app, u, |c| {
            let (x, y) = (x as f64, y as f64);
            let target = c.doc.visible().hit(x, y).filter(|n| n.id() != from).map(|n| (n.id().to_string(), cv::nearest_side(n, x, y)));
            match target {
                Some((to, ts)) => { if let Some(e) = c.doc.connect(&from, &to, Some(side(s)), Some(ts)) { c.edge = e; c.sel.clear(); } }
                None => {
                    let ts = match side(s) { Side::Top => Side::Bottom, Side::Bottom => Side::Top, Side::Left => Side::Right, Side::Right => Side::Left };
                    let (w, h) = (320.0, 160.0);
                    let (nx, ny) = match ts { Side::Left => (x, y - h / 2.0), Side::Right => (x - w, y - h / 2.0), Side::Top => (x - w / 2.0, y), Side::Bottom => (x - w / 2.0, y - h) };
                    let id = c.doc.add("text", nx, ny, w, h, "");
                    c.doc.connect(&from, &id, Some(side(s)), Some(ts));
                    c.sel = vec![id.clone()];
                    if let Some(n)=c.doc.node_mut(&id) { cardstyle::init(n); }
                    c.edit.clear();
                }
            }
        });
    }));
    g.on_cv_edge_pick(|x, y, tol| {
        let mut hit = false;
        with_cv(move |_, u| {
            let Some(c) = u.cv.as_mut() else { return };
            if let Some(e) = c.doc.visible().edge_at(x as f64, y as f64, tol as f64) {
                c.edge = e;
                c.sel.clear();
            }
        });
        UI.with(|u| hit = u.borrow().cv.as_ref().is_some_and(|c| !c.edge.is_empty()));
        hit
    });
    g.on_cv_note_find(|q| {
        let q = q.to_string();
        model(crate::state::peek(|app| {
            let found: Vec<&crate::notes::Note> = if q.trim().is_empty() { app.notes.notes.iter().collect() } else { app.notes.search(&q) };
            found.into_iter().take(8).map(|n| NoteRow { path: ss(n.path.clone()), title: ss(n.title.clone()), sub: ss(n.path.rsplit_once('/').map(|p| p.0).unwrap_or("").to_string()), cur: false }).collect()
        }).unwrap_or_default())
    });
    g.on_cv_add_file(|p, x, y| with_cv(move |app, u| {
        let p = p.to_string();
        change(app, u, |c| {
            let (w, h) = if is_image(&p) { (320.0, 240.0) } else { (300.0, 200.0) };
            let id = c.doc.add("file", x as f64 - w / 2.0, y as f64 - h / 2.0, w, h, &p);
            c.sel = vec![id];
        });
    }));
    g.on_cv_add_image(|x, y| with_cv(move |app, u| super::cvmenu::add_image(app, u, x as f64, y as f64)));
    super::cvgif::wire(g);
    g.on_cv_stroke(|points, color, width| with_cv(move |app, u| {
        let pts: Vec<(f64, f64)> = points.split(';').filter_map(|p| {
            let (x, y) = p.split_once(',')?;
            Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
        }).filter(|(x, y)| x.is_finite() && y.is_finite()).take(2000).collect();
        if pts.len() < 2 { return; }
        let (x0, x1) = pts.iter().map(|p| p.0).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
        let (y0, y1) = pts.iter().map(|p| p.1).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| (a.min(y), b.max(y)));
        change(app, u, |c| {
            let x = x0 - 8.0; let y = y0 - 8.0;
            let w = (x1 - x0 + 16.0).max(40.0); let h = (y1 - y0 + 16.0).max(30.0);
            let id = c.doc.add("text", x, y, w, h, "✎");
            if let Some(n) = c.doc.node_mut(&id) {
                n.set_str("sputnikKind", "stroke"); n.set_str("color", &color);
                n.0.insert("sputnikPoints".into(), serde_json::json!(pts.iter().map(|(px, py)| [px - x, py - y]).collect::<Vec<_>>()));
                n.0.insert("sputnikInkWidth".into(), serde_json::json!(w));
                n.0.insert("sputnikInkHeight".into(), serde_json::json!(h));
                n.0.insert("sputnikStrokeWidth".into(), serde_json::json!(width.clamp(1.0, 16.0)));
            }
            c.sel = vec![id]; c.edit.clear();
        });
    }));
    g.on_cv_new(|| act(|app, u| new_canvas(app, u, "")));
    g.on_cv_key(|k, x, y| {
        let local = k.starts_with("style:") || matches!(k.as_str(), "edit" | "copy-style" | "default-style");
        let run = move |app: &mut App, u: &mut Ui| key(app,u,&k,x as f64,y as f64);
        if local { canvas_only(run); } else { with_cv(run); }
    });
}

#[cfg(test)]
mod note_edit_tests {
    use super::note_edit_parts;

    #[test]
    fn keeps_heading_and_spacing_while_editing_body() {
        let body = "# Заголовок\n\nТекст заметки";
        let (prefix, editable) = note_edit_parts(body);
        assert_eq!(editable, "Текст заметки");
        assert_eq!(format!("{prefix}{editable}"), body);
        assert_eq!(note_edit_parts("# Заголовок"), ("# Заголовок\n".to_string(), ""));
    }
}

/// Клавиши и кнопки панели. (x, y) — точка холста под мышью (для вставки).
// Различаем новую ссылку из системы и старый адрес после копирования блока внутри холста.
fn clipboard_url() -> Option<String> {
    let text = arboard::Clipboard::new().ok()?.get_text().ok()?;
    let value = text.trim();
    if value.len() > 4096 || value.chars().any(char::is_whitespace) { return None; }
    if taskref::Reference::parse(value).is_some() { return Some(value.to_owned()); }
    let url = url::Url::parse(value).ok()?;
    (matches!(url.scheme(), "https" | "http") && url.host().is_some() &&
        url.username().is_empty() && url.password().is_none()).then(|| value.to_owned())
}

pub fn key(app: &mut App, u: &mut Ui, k: &str, x: f64, y: f64) {
    let Some(c) = u.cv.as_mut() else { return };
    match k {
        "undo" | "redo" => {
            let now = c.doc.encode();
            let prev = if k == "undo" { c.hist.undo(now) } else { c.hist.redo(now) };
            if let Some(t) = prev {
                if let Ok(mut d) = Doc::parse(&t) {
                    square_stickers(&mut d);
                    upgrade_image_frames(app, &mut d);
                    c.doc = d;
                    c.sel.retain(|id| c.doc.node(id).is_some());
                    c.edge.clear();
                    save(app, c);
                }
            }
        }
        "save-group" => cvtools::save_group(app,u),
        "export-frame" => { if let Err(e)=cvtools::export_frame(app,u) { app.say(e); } }
        "extract" => {
            if let Err(e) = super::palettes::extract(app,u) { app.say(e); }
        }
        "copy-url" => {
            if let Some(n) = c.sel.first().and_then(|id|c.doc.node(id)) { super::palettes::copy(app,n.url()); }
        }
        "compare" => change(app,u,|c| {
            if let [a,b] = c.sel.as_slice() {
                let Some(path) = c.doc.node(b).map(|n|n.file().to_string()) else {return};
                if let Some(n) = c.doc.node_mut(a) { n.set_str("sputnikCompare",&path); }
                c.sel.truncate(1);
            }
        }),
        _ if k.starts_with("fold:") => change(app,u,|c| {
            let id = &k[5..];
            c.doc.toggle_fold(id);
            c.sel = vec![id.to_string()];
            c.edge.clear();
        }),
        "copy-style" | "default-style" => {
            if let Some(n)=c.sel.first().and_then(|id|c.doc.node(id)).filter(|n| n.visual_kind()=="text") {
                if let Err(e)=cardstyle::save(n,k=="default-style") { app.say(e.to_string()); }
            }
        }
        _ if k.starts_with("style:") => change(app,u,|c| {
            let Some(n) = c.sel.first().and_then(|id| c.doc.node_mut(id)) else { return };
            match &k[6..] {
                "alpha" => n.set("sputnikOpacity", x.clamp(0.,100.)),
                "crop" => n.set("sputnikCrop", x.clamp(0.,45.)),
                "frame" => n.set("sputnikFrame", x.max(-1.)),
                "stop-compare" => { n.0.remove("sputnikCompare"); }
                action @ ("tape" | "mirror" | "gray") => {
                    let field = match action { "mirror" => "sputnikMirror", "gray" => "sputnikGray", _ => "sputnikNoTape" };
                    cardstyle::toggle(n,field);
                }
                ink if ink.starts_with('#') && ink.len()==7 && hex_color(ink).is_some() => n.set_str("sputnikInk",ink),
                action if matches!(n.visual_kind(),"text"|"file"|"sticker"|"note-sticker") => cardstyle::edit(n,action,x),
                _ => {}
            }
        }),
        "all" => { c.sel = c.doc.visible().nodes.iter().map(|n| n.id().to_string()).collect(); c.edge.clear(); }
        "open" if c.sel.len() == 1 => { let id = c.sel[0].clone(); super::cvmenu::open_node(app, u, &id); }
        // правка на месте: карточка, заметка, подпись группы или провода
        "edit" => {
            if !c.edge.is_empty() { c.edit = c.edge.clone(); } else if c.sel.len() == 1 { c.edit = c.sel[0].clone(); }
        }
        // стрелка провода: есть ↔ нет
        "arrow" => change(app, u, |c| {
            let id = c.edge.clone();
            if let Some(e) = c.doc.edge_mut(&id) {
                let v = if e.arrow_to() { "none" } else { "arrow" };
                e.0.insert("toEnd".into(), serde_json::json!(v));
            }
        }),
        "esc" => { c.sel.clear(); c.edge.clear(); c.edit.clear(); }
        "copy" | "cut" => {
            if !c.sel.is_empty() {
                u.cv_clip_url = clipboard_url();
                u.cv_clip = c.doc.copy_of(&c.doc.movable(&c.sel));
                if k == "cut" {
                    change(app, u, |c| { let ids = c.doc.movable(&c.sel); c.sel.clear(); c.doc.remove(&ids); });
                } else if let [id] = c.sel.as_slice() {
                    if let Some(node) = c.doc.node(id).filter(|n| n.kind() == "file" && is_image(n.file())) {
                        if let Some(path) = file_of(app, node.file()) {
                            match super::attachments::copy_image(&path) {
                                Ok(()) => app.say(t!("Картинка скопирована")),
                                Err(e) => app.say(t!("Картинка не скопировалась: {}", e)),
                            }
                        }
                    }
                }
            }
        }
        "paste" => {
            if let Some(url) = clipboard_url().filter(|url| u.cv_clip_url.as_ref() != Some(url)) {
                if !taskref::paste(app, u, &url, x, y) {
                    change(app, u, |c| {
                        c.sel = vec![c.doc.add("link", x - 165., y - 110., 330., 220., &url)];
                        c.edge.clear();
                    });
                }
                return;
            }
            match super::attachments::paste_image(app, !u.cv_clip.is_empty()) {
                Ok(Some(path)) => {
                    let (w, h) = image_node_size(app, &path);
                    change(app, u, |c| {
                        let id = c.doc.add("file", x - w / 2.0, y - h / 2.0, w, h, &path);
                        c.sel = vec![id];
                    });
                    return;
                }
                Ok(None) => {}
                Err(e) => { app.say(t!("Картинка не вставилась: {}", e)); return; }
            }
            let clip = u.cv_clip.clone();
            if !clip.is_empty() { change(app, u, |c| { if let Some(m) = c.doc.paste(&clip, x, y) { c.sel = m; } }); }
        }
        "dup" => change(app, u, |c| { let s = c.doc.movable(&c.sel); let m = c.doc.duplicate(&s); if !m.is_empty() { c.sel = m; } }),
        "layer-back" => change(app, u, |c| { c.doc.shift_layer(&c.sel, false); }),
        "layer-forward" => change(app, u, |c| { c.doc.shift_layer(&c.sel, true); }),
        "group" => change(app, u, |c| { let s = c.sel.clone(); if let Some(g) = c.doc.group_around(&s, "Группа") { c.sel = vec![g.clone()]; c.edit = g; } }),
        "delete" => change(app, u, |c| {
            let mut s = std::mem::take(&mut c.sel);
            if !c.edge.is_empty() { s.push(std::mem::take(&mut c.edge)); }
            c.doc.remove(&s);
        }),
        "layout" => change(app, u, |c| { c.doc.auto_layout(); c.ver += 1; }),
        _ if k.starts_with("color:") => {
            let col = k.trim_start_matches("color:").to_string();
            change(app, u, |c| {
                let s = c.sel.clone();
                for id in &s { if let Some(n) = c.doc.node_mut(id) { n.set_str("color", &col); } }
                let e = c.edge.clone();
                if let Some(ed) = c.doc.edge_mut(&e) {
                    if col.is_empty() { ed.0.remove("color"); } else { ed.0.insert("color".into(), serde_json::json!(col)); }
                }
            });
        }
        _ => {}
    }
}
