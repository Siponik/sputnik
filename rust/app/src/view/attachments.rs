//! Изображения из системного буфера — файлы в папке знаний, как обычные вложения Obsidian.
use crate::state::App;
use std::fs::{self, OpenOptions};

pub const DIR: &str = "Вложения";

/// `None` означает, что в буфере нет изображения: обычная вставка текста продолжится.
pub fn paste_image(app: &App) -> Result<Option<String>, String> {
    let Some(root) = app.notes.root.as_ref() else { return Err("Папка знаний не выбрана".into()) };
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let Ok(data) = clipboard.get_image() else { return Ok(None) };
    let width = u32::try_from(data.width).map_err(|e| e.to_string())?;
    let height = u32::try_from(data.height).map_err(|e| e.to_string())?;
    let rgba = image::RgbaImage::from_raw(width, height, data.bytes.into_owned())
        .ok_or_else(|| "Неверный размер изображения в буфере".to_string())?;
    let dir = root.join(DIR);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    for index in 0..1000 {
        let name = if index == 0 { format!("Вставка {stamp}.png") } else { format!("Вставка {stamp} {index}.png") };
        let path = dir.join(&name);
        let file = OpenOptions::new().write(true).create_new(true).open(&path);
        let Ok(mut file) = file else {
            if path.exists() { continue }
            return Err("Не удалось создать файл картинки".into());
        };
        if let Err(error) = image::DynamicImage::ImageRgba8(rgba).write_to(&mut file, image::ImageFormat::Png) {
            let _ = fs::remove_file(&path);
            return Err(error.to_string());
        }
        return Ok(Some(format!("{DIR}/{name}")));
    }
    Err("Слишком много вложений с одинаковым именем".into())
}

