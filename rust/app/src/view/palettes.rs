//! Общая для холстов библиотека. В сам холст кладём автономную копию цветов.
use super::*;
use crate::{data::store, PaletteRow};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

const FILE: &str = "palettes.json";
#[derive(Serialize, Deserialize, Clone, Default)]
struct Palette {
    name: String,
    colors: Vec<String>,
    #[serde(default)]
    pinned: bool,
}

fn library() -> Result<Vec<Palette>, String> {
    serde_json::from_value(store::read(FILE).unwrap_or_else(|| json!([])))
        .map_err(|e| e.to_string())
}

fn write(mut all: Vec<Palette>) -> Result<(), String> {
    all.sort_by_key(|p| !p.pinned);
    store::write_json(FILE, &json!(all)).map_err(|e| e.to_string())
}

fn parse(input: &str) -> Option<Vec<String>> {
    let colors: Vec<_> = input
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(|s| format!("#{}", s.trim_start_matches('#').to_ascii_uppercase()))
        .collect();
    ((1..=12).contains(&colors.len())
        && colors
            .iter()
            .all(|s| s.len() == 7 && s[1..].bytes().all(|b| b.is_ascii_hexdigit())))
    .then_some(colors)
}

pub fn swatches(colors: &[String]) -> ModelRc<Opt> {
    model(
        colors
            .iter()
            .filter_map(|s| {
                Some(Opt {
                    id: ss(s.clone()),
                    label: ss(s.clone()),
                    hue: canvas::hex_color(s)?,
                    ..Default::default()
                })
            })
            .collect(),
    )
}

pub fn render(g: &S) {
    if !g.get_palette_open() {
        return;
    }
    let Ok(all) = library() else { return };
    g.set_palettes(model(
        all.into_iter()
            .enumerate()
            .map(|(i, p)| PaletteRow {
                index: i as i32,
                name: ss(p.name),
                colors: swatches(&p.colors),
                codes: ss(p.colors.join(" ")),
                pinned: p.pinned,
            })
            .collect(),
    ));
}

fn dominant(img: &image::RgbaImage) -> Vec<String> {
    let mut bins = BTreeMap::new();
    for &image::Rgba([r, g, b, a]) in img.pixels() {
        if a < 96 {
            continue;
        }
        let entry = bins.entry((r >> 5, g >> 5, b >> 5)).or_insert([0u64; 4]);
        for (sum, v) in entry.iter_mut().zip([r, g, b, 1]) {
            *sum += u64::from(v);
        }
    }
    let mut bins: Vec<_> = bins.into_values().collect();
    bins.sort_by_key(|b| std::cmp::Reverse(b[3]));
    let mut colors: Vec<[i32; 3]> = vec![];
    for [r, g, b, n] in bins {
        let c = [(r / n) as i32, (g / n) as i32, (b / n) as i32];
        if colors
            .iter()
            .all(|p| (0..3).map(|i| (p[i] - c[i]).pow(2)).sum::<i32>() > 36 * 36)
        {
            colors.push(c);
            if colors.len() == 6 {
                break;
            }
        }
    }
    colors
        .into_iter()
        .map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
        .collect()
}

fn place(app: &mut App, u: &mut Ui, p: &Palette, x: f64, y: f64) {
    if !canvas::is_canvas(&u.note_path) {
        return;
    }
    canvas::change(app, u, |c| {
        let text = format!("{}\n{}", p.name, p.colors.join(" "));
        let id = c.doc.add(
            "text",
            x,
            y,
            (p.colors.len() as f64 * 70.).max(260.),
            122.,
            &text,
        );
        if let Some(n) = c.doc.node_mut(&id) {
            n.set_str("sputnikKind", "palette");
            n.0.insert("sputnikPalette".into(), json!(p.colors));
        }
        c.sel = vec![id];
        c.edge.clear();
    });
}

pub fn extract(app: &mut App, u: &mut Ui) -> Result<(), String> {
    let Some(n) = u.cv.as_ref().and_then(|c| c.doc.node(c.sel.first()?)) else {
        return Ok(());
    };
    let file = n.file();
    let path = canvas::file_of(app, file).ok_or_else(|| t!("Нет файла").to_string())?;
    let img = image::open(&path).map_err(|e| e.to_string())?;
    // Sample existing pixels. Interpolation can alter solid colors and invent intermediate shades.
    let sample = if img.width().max(img.height()) > 160 {
        img.resize(160, 160, image::imageops::FilterType::Nearest)
    } else {
        img
    };
    let colors = dominant(&sample.into_rgba8());
    if colors.is_empty() {
        return Err(t!("Изображение полностью прозрачное").into());
    }
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let p = Palette {
        name,
        colors,
        pinned: false,
    };
    let (x, y) = (n.x(), n.y() + n.h() + 24.);
    let mut all = library()?;
    if !all.iter().any(|a| a.colors == p.colors && a.name == p.name) {
        all.insert(0, p.clone());
        write(all)?;
    }
    place(app, u, &p, x, y);
    app.say(t!("Палитра добавлена на холст и в библиотеку"));
    Ok(())
}

thread_local! {
    static CLIP: RefCell<Option<arboard::Clipboard>> = const {RefCell::new(None)};
}

pub fn copy(app: &mut App, text: &str) {
    match arboard::Clipboard::new().and_then(|mut c| {
        c.set_text(text.to_string())?;
        Ok(c)
    }) {
        Ok(c) => {
            CLIP.with(|v| *v.borrow_mut() = Some(c));
            app.say(t!("Скопировано"))
        }
        Err(e) => app.say(e.to_string()),
    }
}

fn export_png(p: &Palette) -> Result<(), String> {
    let colors: Vec<_> = p
        .colors
        .iter()
        .filter_map(|s| canvas::hex_color(s))
        .collect();
    if colors.is_empty() || colors.len() > 12 {
        return Ok(());
    }
    let Some(path) = rfd::FileDialog::new()
        .add_filter("PNG", &["png"])
        .set_file_name("palette.png")
        .save_file()
    else {
        return Ok(());
    };
    let img = image::RgbImage::from_fn(colors.len() as u32 * 160, 240, |x, _| {
        let c = colors[x as usize / 160];
        image::Rgb([c.red(), c.green(), c.blue()])
    });
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| e.to_string())
}

pub fn wire(g: &S) {
    g.on_palette_action(|op, idx, name, codes, x, y| {
        let mut msg = String::new();
        act(|app, u| {
            if op == "copy" {
                u.cv_clip_url = None;
                copy(app, codes.as_str());
                return;
            }
            if op == "edit-card" {
                let Some(colors) = parse(&codes) else {
                    msg = t!("Укажи от 1 до 12 цветов в формате #RRGGBB").into();
                    return;
                };
                if name.trim().is_empty() {
                    msg = t!("Укажи название").into();
                    return;
                }
                canvas::change(app,u,|c| {
                    let Some(node) = c.sel.first().and_then(|id|c.doc.node_mut(id)).filter(|n|n.visual_kind()=="palette") else {return};
                    node.set_str("text",&format!("{}\n{}",name.trim(),colors.join(" ")));
                    node.0.insert("sputnikPalette".into(),json!(colors));
                });
                return;
            }
            let mut all = match library() {
                Ok(v) => v,
                Err(e) => {
                    msg = e;
                    return;
                }
            };
            let i = idx as usize;
            if op == "save" {
                let Some(colors) = parse(codes.as_str()) else {
                    msg = t!("Укажи от 1 до 12 цветов в формате #RRGGBB").into();
                    return;
                };
                if name.trim().is_empty() {
                    msg = t!("Укажи название").into();
                    return;
                }
                let p = Palette {
                    name: name.trim().to_string(),
                    colors,
                    pinned: all.get(i).is_some_and(|p| p.pinned),
                };
                if i < all.len() {
                    all[i] = p
                } else {
                    all.insert(0, p)
                }
            } else if let Some(p) = all.get_mut(i) {
                match op.as_str() {
                    "pin" => p.pinned = !p.pinned,
                    "delete" => {
                        all.remove(i);
                    }
                    "place" => {
                        place(app, u, p, x as f64, y as f64);
                        return;
                    }
                    "png" => {
                        if let Err(e) = export_png(p) {
                            msg = e;
                        }
                        return;
                    }
                    "json" => {
                        copy(app, &json!(p).to_string());
                        return;
                    }
                    "gpl" => {
                        let mut text = format!("GIMP Palette\nName: {}\n#\n", p.name);
                        for s in &p.colors {
                            if let Some(c) = canvas::hex_color(s) {
                                text.push_str(&format!(
                                    "{:3} {:3} {:3}  {}\n",
                                    c.red(),
                                    c.green(),
                                    c.blue(),
                                    s
                                ));
                            }
                        }
                        copy(app, &text);
                        return;
                    }
                    _ => return,
                }
            } else {
                return;
            }
            if let Err(e) = write(all) {
                msg = e;
            }
        });
        ss(msg)
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_validation() {
        assert_eq!(parse("ffAA88, #000000").unwrap(), ["#FFAA88", "#000000"]);
        for v in ["", "#abc", "123456 zzzzzz", "0xFF00", "🔥FF"] {
            assert!(parse(v).is_none())
        }
    }
    #[test]
    fn color_frequency_ignores_transparency() {
        let im = image::RgbaImage::from_fn(5, 1, |x, _| {
            image::Rgba(match x {
                0 => [0, 0, 0, 0],
                1 => [0, 0, 255, 255],
                _ => [250, 40, 30, 255],
            })
        });
        assert_eq!(dominant(&im), ["#FA281E", "#0000FF"]);
    }
}
