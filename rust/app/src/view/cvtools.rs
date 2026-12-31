//! Действия с изображениями и повторно используемыми группами.
use super::*;
use crate::data::store;
use serde_json::json;
use std::collections::BTreeMap;

const TEMPLATES: &str = "canvas-templates.json";

fn templates() -> Result<BTreeMap<String, String>, String> {
    serde_json::from_value(store::read(TEMPLATES).unwrap_or_else(|| json!({})))
        .map_err(|e| e.to_string())
}

pub fn save_group(app: &mut App, u: &Ui) {
    let Some(c) = u.cv.as_ref() else { return };
    let Some(group) = c
        .sel
        .first()
        .and_then(|id| c.doc.node(id))
        .filter(|n| n.is_group())
    else {
        return;
    };
    let Ok(mut items) = templates() else {
        app.say(t!("Не удалось прочитать шаблоны"));
        return;
    };
    let title = if group.label().trim().is_empty() {
        t!("Группа")
    } else {
        group.label().trim()
    };
    let mut name = title.to_string();
    let mut i = 2;
    while items.contains_key(&name) {
        name = format!("{title} · {i}");
        i += 1;
    }
    items.insert(name, c.doc.copy_of(&c.doc.movable(&c.sel)));
    match store::write_json(TEMPLATES, &json!(items)) {
        Ok(()) => app.say(t!("Группа сохранена в шаблоны")),
        Err(e) => app.say(e.to_string()),
    }
}

pub fn wire(g: &S) {
    g.on_cv_templates(|| strings(templates().unwrap_or_default().into_keys().collect()));
    g.on_cv_template(|name, x, y, remove| {
        act(|app, u| {
            let Ok(mut items) = templates() else { return };
            let Some(data) = items.remove(name.as_str()) else {
                return;
            };
            if remove {
                if let Err(e) = store::write_json(TEMPLATES, &json!(items)) {
                    app.say(e.to_string())
                }
            } else {
                canvas::change(app, u, |c| {
                    if let Some(ids) = c.doc.paste(&data, x as f64, y as f64) {
                        let view = c.doc.visible();
                        c.sel = ids
                            .into_iter()
                            .filter(|id| view.node(id).is_some())
                            .collect();
                        c.edge.clear();
                    }
                });
            }
        })
    });
    g.on_cv_sample(|image, x, y| {
        let Some(buf) = image.to_rgba8() else { return };
        if buf.width() == 0 || buf.height() == 0 {
            return;
        }
        let at = |v: f32, n: u32| {
            ((v.clamp(0., 1.) * (n - 1) as f32).round() as usize).min(n as usize - 1)
        };
        let pixel = buf.as_slice()[at(y, buf.height()) * buf.width() as usize + at(x, buf.width())];
        let value = format!("#{:02X}{:02X}{:02X}", pixel.r, pixel.g, pixel.b);
        act(|app, _| palettes::copy(app, &value));
    });
}

pub fn export_frame(app: &mut App, u: &mut Ui) -> Result<(), String> {
    use image::AnimationDecoder;
    let Some(n) = u.cv.as_ref().and_then(|c| c.doc.node(c.sel.first()?)) else {
        return Ok(());
    };
    let Some(frame) =
        n.0.get("sputnikFrame")
            .and_then(Value::as_u64)
            .filter(|i| *i < 48)
    else {
        return Ok(());
    };
    let path = canvas::file_of(app, n.file()).ok_or_else(|| t!("Нет файла").to_string())?;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file))
        .map_err(|e| e.to_string())?;
    let rgba = decoder
        .into_frames()
        .nth(frame as usize)
        .ok_or_else(|| t!("Нет кадра").to_string())?
        .map_err(|e| e.to_string())?
        .into_buffer();
    let (x, y, w, h) = (n.x() + n.w() + 24., n.y(), n.w(), n.h());
    let path = attachments::save_rgba(app, rgba)?
        .ok_or_else(|| t!("Не удалось сохранить кадр").to_string())?;
    canvas::change(app, u, |c| {
        let id = c.doc.add("file", x, y, w, h, &path);
        c.sel = vec![id];
        c.edge.clear();
    });
    app.say(t!("Кадр сохранён в PNG"));
    Ok(())
}

pub fn gray(src: &slint::Image) -> slint::Image {
    let Some(mut buffer) = src.to_rgba8() else {
        return src.clone();
    };
    for p in buffer.make_mut_slice() {
        let v = ((54 * u32::from(p.r) + 183 * u32::from(p.g) + 19 * u32::from(p.b)) >> 8) as u8;
        p.r = v;
        p.g = v;
        p.b = v;
    }
    slint::Image::from_rgba8(buffer)
}
