//! Поиск GIF в Wikimedia Commons и сохранение выбранной анимации как вложения холста.
use super::*;
use crate::CvGif;
use slint::Image;
use std::io::Read;

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().user_agent("Sputnik/0.1 (https://github.com/Siponik/sputnik; GIF search)").timeout(std::time::Duration::from_secs(12)).build()
}

fn small_image(bytes: &[u8]) -> Image {
    let Ok(decoded) = image::load_from_memory(bytes) else { return Image::default() };
    let rgba = decoded.thumbnail(180, 125).to_rgba8();
    let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height());
    Image::from_rgba8(pixels)
}

fn search(query: &str) -> Result<Vec<(String, String, Vec<u8>)>, String> {
    let q = if query.trim().is_empty() { "animation" } else { query.trim() };
    let encoded: String = url::form_urlencoded::byte_serialize(format!("{q} intitle:gif").as_bytes()).collect();
    let url = format!("https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch={encoded}&gsrnamespace=6&gsrlimit=8&prop=imageinfo&iiprop=url%7Cmime&iiurlwidth=180&format=json");
    let response: serde_json::Value = agent().get(&url).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
    let mut entries: Vec<_> = response["query"]["pages"].as_object().into_iter().flat_map(|m| m.values()).filter_map(|p| {
        let info = p["imageinfo"].as_array()?.first()?;
        if info["mime"].as_str()? != "image/gif" { return None }
        Some((p["index"].as_i64().unwrap_or(99), p["title"].as_str()?.trim_start_matches("File:").trim_end_matches(".gif").to_string(), info["url"].as_str()?.to_string(), info["thumburl"].as_str().unwrap_or_default().to_string()))
    }).collect();
    entries.sort_by_key(|e| e.0);
    let client = ureq::AgentBuilder::new().user_agent("Sputnik/0.1 (https://github.com/Siponik/sputnik; GIF search)").timeout(std::time::Duration::from_secs(5)).build();
    Ok(entries.into_iter().map(|(_, title, url, thumb)| {
        let preview = client.get(&thumb).call().ok().and_then(|r| r.into_reader().take(2_000_000).bytes().collect::<Result<Vec<_>, _>>().ok()).unwrap_or_default();
        (title, url, preview)
    }).collect())
}

pub fn wire(g: &S) {
    g.on_cv_gif_search(|query| {
        let query = query.to_string();
        WIN.with(|w| if let Some(win) = w.borrow().as_ref().and_then(|w| w.upgrade()) {
            let g = win.global::<S>();
            g.set_cv_gif_status(ss("Ищем GIF…"));
            g.set_cv_gif_results(model(vec![]));
        });
        std::thread::spawn(move || {
            let result = search(&query);
            let _ = slint::invoke_from_event_loop(move || {
                WIN.with(|w| if let Some(win) = w.borrow().as_ref().and_then(|w| w.upgrade()) {
                    let g = win.global::<S>();
                    match result {
                        Ok(rows) => {
                            g.set_cv_gif_status(ss(if rows.is_empty() { "GIF не найдены" } else { "Wikimedia Commons" }));
                            g.set_cv_gif_results(model(rows.into_iter().map(|(title, url, bytes)| CvGif { title: ss(title), url: ss(url), preview: small_image(&bytes) }).collect()));
                        }
                        Err(_) => g.set_cv_gif_status(ss("Не удалось загрузить GIF. Проверьте соединение.")),
                    }
                });
            });
        });
    });
    g.on_cv_gif_insert(|url, x, y| {
        let url = url.to_string();
        if !url.starts_with("https://upload.wikimedia.org/") { return }
        let root = crate::state::with(|app| app.notes.root.clone()).flatten();
        let Some(root) = root else { return };
        std::thread::spawn(move || {
            let result = (|| -> Result<String, String> {
                let bytes: Vec<u8> = agent().get(&url).call().map_err(|e| e.to_string())?.into_reader().take(20_000_001).bytes().collect::<Result<_, _>>().map_err(|e| e.to_string())?;
                if bytes.len() > 20_000_000 { return Err("GIF больше 20 МБ".into()) }
                if !bytes.starts_with(b"GIF87a") && !bytes.starts_with(b"GIF89a") { return Err("Файл не является GIF".into()) }
                let dir = root.join(super::attachments::DIR);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let name = format!("GIF-{}.gif", chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default());
                std::fs::write(dir.join(&name), bytes).map_err(|e| e.to_string())?;
                Ok(format!("{}/{name}", super::attachments::DIR))
            })();
            let _ = slint::invoke_from_event_loop(move || {
                match result {
                    Ok(path) => act(|app, u| {
                        let (w, h) = super::canvas::image_node_size(app, &path);
                        super::canvas::change(app, u, |c| {
                            let id = c.doc.add("file", x as f64 - w / 2.0, y as f64 - h / 2.0, w, h, &path);
                            c.sel = vec![id];
                        });
                    }),
                    Err(e) => act(|app, _| app.say(format!("GIF не загрузилась: {e}"))),
                }
            });
        });
    });
}
