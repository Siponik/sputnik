//! Изображения из системного буфера — файлы в папке знаний, как обычные вложения Obsidian.
use crate::state::App;
use arboard::{Clipboard, ImageData};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::fs::{self, OpenOptions};
use std::path::Path;

thread_local! {
    // X11 хранит данные, пока жив владелец буфера.
    static IMAGE_CLIPBOARD: RefCell<Option<(Clipboard, [u8; 32])>> = const { RefCell::new(None) };
}

fn image_digest(data: &ImageData<'_>) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(data.width.to_le_bytes());
    digest.update(data.height.to_le_bytes());
    digest.update(&data.bytes);
    digest.finalize().into()
}

pub fn copy_image(path: &Path) -> Result<(), String> {
    let rgba = image::open(path).map_err(|e| e.to_string())?.into_rgba8();
    let data = ImageData {
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        bytes: rgba.into_raw().into(),
    };
    let digest = image_digest(&data);
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.set_image(data).map_err(|e| e.to_string())?;
    IMAGE_CLIPBOARD.with(|owner| *owner.borrow_mut() = Some((clipboard, digest)));
    Ok(())
}

pub const DIR: &str = "Вложения";

/// На холсте своя картинка вставляется как исходная нода, с её размерами и ссылкой на файл.
pub fn paste_image(app: &App, prefer_canvas_node: bool) -> Result<Option<String>, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let Ok(data) = clipboard.get_image() else { return Ok(None) };
    if prefer_canvas_node && IMAGE_CLIPBOARD.with(|owner| {
        owner.borrow().as_ref().is_some_and(|(_, digest)| *digest == image_digest(&data))
    }) {
        return Ok(None);
    }
    let width = u32::try_from(data.width).map_err(|e| e.to_string())?;
    let height = u32::try_from(data.height).map_err(|e| e.to_string())?;
    let rgba = image::RgbaImage::from_raw(width, height, data.bytes.into_owned())
        .ok_or_else(|| "Неверный размер изображения в буфере".to_string())?;
    save_rgba(app,rgba)
}

pub fn save_rgba(app:&App,rgba:image::RgbaImage)->Result<Option<String>,String>{
    let Some(root) = app.notes.root.as_ref() else { return Err("Папка знаний не выбрана".into()) };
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

