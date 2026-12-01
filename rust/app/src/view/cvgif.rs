//! Поиск GIF в каталоге GIPHY и сохранение выбранной анимации как вложения холста.
use super::*;
use crate::CvGif;
use slint::{Image, Model};
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};

static SEARCH_SEQ: AtomicU64 = AtomicU64::new(0);
type Hit = (String, String, String); // название, адрес GIF, адрес превью

fn agent(seconds: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().user_agent("Sputnik/0.1 (https://github.com/Siponik/sputnik; GIF search)")
        .timeout(std::time::Duration::from_secs(seconds)).build()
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
    url.scheme() == "https" && (media == "media" || media.strip_prefix("media").is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()))
        && url.path().starts_with("/media/") && url.path().ends_with(".gif")
}

fn parse_giphy_page(html: &str) -> Vec<Hit> {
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
        if found.len() == 8 { break }
    }
    found
}

fn search_giphy(query: &str) -> Result<Vec<Hit>, String> {
    let q = if query.trim().is_empty() { "reaction" } else { query.trim() };
    let encoded: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
    let url = format!("https://giphy.com/search/{encoded}");
    let html = agent(8).get(&url).call().map_err(|e| e.to_string())?.into_reader()
        .take(3_000_000).bytes().collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let html = String::from_utf8(html).map_err(|e| e.to_string())?;
    Ok(parse_giphy_page(&html))
}

fn search_klipy(query: &str) -> Result<Vec<Hit>, String> {
    let q = if query.trim().is_empty() { "happy" } else { query.trim() };
    let encoded: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
    let url = format!("https://klipy.com/search/{encoded}");
    let page = agent(8).get(&url).call().map_err(|e| e.to_string())?.into_reader()
        .take(3_000_000).bytes().collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let page = String::from_utf8(page).map_err(|e| e.to_string())?;
    let mut remaining = page.as_str();
    while let Some((_, tail)) = remaining.split_once("self.__next_f.push(") {
        remaining = tail;
        let Some(Ok(serde_json::Value::Array(chunk))) = serde_json::Deserializer::from_str(tail).into_iter::<serde_json::Value>().next() else { continue };
        let Some(payload) = chunk.get(1).and_then(serde_json::Value::as_str) else { continue };
        let Some((_, items)) = payload.split_once("\"initialItems\":") else { continue };
        let Some(Ok(serde_json::Value::Array(items))) = serde_json::Deserializer::from_str(items).into_iter::<serde_json::Value>().next() else { continue };
        let hits: Vec<Hit> = items.iter().filter_map(|item| {
            let file = &item["file"]["hd"];
            let gif = file["gif"]["url"].as_str()?;
            let preview = file["webp"]["url"].as_str().unwrap_or(gif);
            if !klipy_image_url(gif) { return None }
            Some((item["title"].as_str().unwrap_or("GIF").to_string(), gif.to_string(), preview.to_string()))
        }).take(8).collect();
        if !hits.is_empty() { return Ok(hits) }
    }
    Ok(vec![])
}

fn klipy_image_url(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https" && u.host_str() == Some("static.klipy.com")
            && u.path().starts_with("/ii/") && u.path().ends_with(".gif")
    })
}

fn preview_available(url: &str) -> bool {
    agent(4).get(url).call().ok().and_then(|r| r.into_reader().take(2_000_000)
        .bytes().collect::<Result<Vec<_>, _>>().ok()).is_some_and(|bytes| image::load_from_memory(&bytes).is_ok())
}

fn search_commons(query: &str) -> Result<Vec<Hit>, String> {
    let q = if query.trim().is_empty() { "funny" } else { query.trim() };
    let encoded: String = url::form_urlencoded::byte_serialize(format!("{q} intitle:gif").as_bytes()).collect();
    let url = format!("https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch={encoded}&gsrnamespace=6&gsrlimit=8&prop=imageinfo&iiprop=url%7Cmime&iiurlwidth=180&format=json");
    let data: serde_json::Value = agent(8).get(&url).call().map_err(|e| e.to_string())?
        .into_json().map_err(|e| e.to_string())?;
    let mut hits: Vec<_> = data["query"]["pages"].as_object().into_iter().flat_map(|m| m.values()).filter_map(|p| {
        let info = p["imageinfo"].as_array()?.first()?;
        if info["mime"].as_str()? != "image/gif" { return None }
        Some((p["index"].as_i64().unwrap_or(99),
            p["title"].as_str()?.trim_start_matches("File:").trim_end_matches(".gif").to_string(),
            info["url"].as_str()?.to_string(),
            info["thumburl"].as_str().unwrap_or_default().to_string()))
    }).collect();
    hits.sort_by_key(|h| h.0);
    Ok(hits.into_iter().map(|(_, title, url, preview)| (title, url, preview)).collect())
}

fn search(query: &str) -> Result<(&'static str, Vec<Hit>), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    for (source, provider) in [("GIPHY", search_giphy as fn(&str) -> Result<Vec<Hit>, String>),
        ("KLIPY", search_klipy as fn(&str) -> Result<Vec<Hit>, String>)] {
        let tx = tx.clone();
        let query = query.to_string();
        std::thread::spawn(move || {
            let result = provider(&query).and_then(|rows| {
                if rows.is_empty() || !preview_available(&rows[0].2) { Err(format!("{source} недоступен")) }
                else { Ok(rows) }
            });
            let _ = tx.send((source, result));
        });
    }
    drop(tx);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(13);
    for _ in 0..2 {
        match rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
            Ok((source, Ok(rows))) => return Ok((source, rows)),
            Ok(_) => continue,
            Err(_) => break,
        }
    }
    search_commons(query).map(|rows| ("Wikimedia Commons · резерв", rows))
}

fn image_url(url: &str) -> bool {
    giphy_image_url(url) || klipy_image_url(url) || url::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https" && u.host_str() == Some("upload.wikimedia.org") && u.path().ends_with(".gif")
    })
}

pub fn wire(g: &S) {
    g.on_cv_gif_search(|query| {
        let query = query.to_string();
        let seq = SEARCH_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        WIN.with(|w| if let Some(win) = w.borrow().as_ref().and_then(|w| w.upgrade()) {
            let g = win.global::<S>();
            g.set_cv_gif_status(ss("Ищем GIF…"));
            g.set_cv_gif_results(model(vec![]));
        });
        std::thread::spawn(move || {
            let result = search(&query);
            let _ = slint::invoke_from_event_loop(move || {
                if SEARCH_SEQ.load(Ordering::Relaxed) != seq { return }
                WIN.with(|w| if let Some(win) = w.borrow().as_ref().and_then(|w| w.upgrade()) {
                    let g = win.global::<S>();
                    match result {
                        Ok((source, rows)) => {
                            g.set_cv_gif_status(ss(if rows.is_empty() { "GIF не найдены" } else { source }));
                            g.set_cv_gif_results(model(rows.iter().map(|(title, url, _)| CvGif { title: ss(title.clone()), url: ss(url.clone()), preview: Image::default() }).collect()));
                            for (index, (_, _, preview)) in rows.into_iter().enumerate() {
                                if preview.is_empty() { continue }
                                std::thread::spawn(move || {
                                    let bytes = agent(4).get(&preview).call().ok().and_then(|r| r.into_reader()
                                        .take(2_000_000).bytes().collect::<Result<Vec<_>, _>>().ok());
                                    let Some(bytes) = bytes else { return };
                                    let _ = slint::invoke_from_event_loop(move || {
                                        if SEARCH_SEQ.load(Ordering::Relaxed) != seq { return }
                                        WIN.with(|w| if let Some(win) = w.borrow().as_ref().and_then(|w| w.upgrade()) {
                                            let m = win.global::<S>().get_cv_gif_results();
                                            if let Some(mut item) = m.row_data(index) {
                                                item.preview = small_image(&bytes);
                                                m.set_row_data(index, item);
                                            }
                                        });
                                    });
                                });
                            }
                        }
                        Err(_) => g.set_cv_gif_status(ss("Каталог GIF недоступен. Проверьте соединение.")),
                    }
                });
            });
        });
    });
    g.on_cv_gif_insert(|url, x, y| {
        let url = url.to_string();
        if !image_url(&url) { return }
        let root = crate::state::with(|app| app.notes.root.clone()).flatten();
        let Some(root) = root else { return };
        std::thread::spawn(move || {
            let result = (|| -> Result<String, String> {
                let bytes: Vec<u8> = agent(15).get(&url).call().map_err(|e| e.to_string())?.into_reader().take(20_000_001).bytes().collect::<Result<_, _>>().map_err(|e| e.to_string())?;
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
