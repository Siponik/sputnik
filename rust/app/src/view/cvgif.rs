//! Поиск GIF в каталоге GIPHY и сохранение выбранной анимации как вложения холста.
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

fn attribute(tag: &str, name: &str) -> Option<String> {
    let marker = format!(" {name}=\"");
    let tail = tag.split_once(&marker)?.1;
    Some(tail.split_once('"')?.0.replace("&amp;", "&"))
}

fn giphy_image_url(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else { return false };
    let Some(host) = url.host_str() else { return false };
    let media = host.strip_suffix(".giphy.com").unwrap_or("");
    (media == "media" || media.strip_prefix("media").is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()))
        && url.path().starts_with("/media/") && url.path().ends_with(".gif")
}

fn parse_giphy_page(html: &str) -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut remaining = html;
    while let Some((_, tail)) = remaining.split_once("<img ") {
        let Some((tag, next)) = tail.split_once('>') else { break };
        remaining = next;
        let Some(url) = attribute(tag, "src") else { continue };
        if !giphy_image_url(&url) || !seen.insert(url.clone()) { continue }
        let title = attribute(tag, "alt").filter(|s| !s.is_empty()).unwrap_or_else(|| "GIF".into());
        let preview = url.rsplit_once('/').map(|(base, _)| format!("{base}/200.webp")).unwrap_or_default();
        found.push((title, url, preview));
        if found.len() == 12 { break }
    }
    found
}

fn search(query: &str) -> Result<Vec<(String, String, Vec<u8>)>, String> {
    let q = if query.trim().is_empty() { "reaction" } else { query.trim() };
    let encoded: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
    let url = format!("https://giphy.com/search/{encoded}");
    let html = agent().get(&url).call().map_err(|e| e.to_string())?.into_reader()
        .take(3_000_000).bytes().collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let html = String::from_utf8(html).map_err(|e| e.to_string())?;
    let entries = parse_giphy_page(&html);
    let client = ureq::AgentBuilder::new().user_agent("Sputnik/0.1 (https://github.com/Siponik/sputnik; GIF search)").timeout(std::time::Duration::from_secs(5)).build();
    Ok(entries.into_iter().map(|(title, url, thumb)| {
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
                            g.set_cv_gif_status(ss(if rows.is_empty() { "GIF не найдены" } else { "GIPHY" }));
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
        if !giphy_image_url(&url) { return }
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
