//! Single-purpose activation for the beta URL scheme. Never pass a URI to the shell.
use crate::{data::store, view::taskref};
use slint::ComponentHandle;
use std::fs::{File, OpenOptions};

pub struct Activation {
    owner: Option<File>,
    initial: Option<String>,
}

const INBOX: &str = "open-task.json";

pub fn receive() -> Option<Activation> {
    let mut args = std::env::args_os().skip(1);
    let initial = if args.next().is_some_and(|s| s == "--open-task") {
        let v = args.next()?.into_string().ok()?;
        if args.next().is_some() {
            return None;
        }
        taskref::Reference::parse(&v)?;
        Some(v)
    } else {
        None
    };
    if option_env!("SPUTNIK_CHANNEL") != Some("beta") {
        return Some(Activation {
            owner: None,
            initial,
        });
    }
    let path = store::own("activation.lock");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut owner = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(path)
        .ok();
    if let Some(file) = &owner {
        match file.try_lock() {
            Ok(()) => {
                let _ = std::fs::remove_file(store::own(INBOX));
            }
            Err(std::fs::TryLockError::WouldBlock) if initial.is_some() => {
                if store::write_json(INBOX, &serde_json::json!(initial)).is_ok() {
                    return None;
                }
                owner = None;
            }
            Err(_) => owner = None,
        }
    }
    Some(Activation { owner, initial })
}

pub fn listen(activation: Activation, w: &crate::AppWindow) -> slint::Timer {
    let timer = slint::Timer::default();
    let mut pending = activation.initial;
    if pending.is_none() && activation.owner.is_none() {
        return timer;
    }
    let weak = w.as_weak();
    let mut tries = 0;
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(650),
        move || {
            if activation.owner.is_some() && store::own(INBOX).is_file() {
                let item = store::read(INBOX);
                let _ = std::fs::remove_file(store::own(INBOX));
                pending = item.and_then(|v| v.as_str().map(String::from));
                tries = 0;
            }
            let Some(url) = pending.as_deref() else {
                return;
            };
            if crate::state::peek(|app| app.flags.need_login).unwrap_or(true) {
                return;
            }
            if taskref::Reference::parse(url).is_none() {
                pending = None;
                return;
            }
            tries += 1;
            if taskref::activate(url, tries >= 15) || tries >= 15 {
                pending = None;
                if let Some(w) = weak.upgrade() {
                    w.window().set_minimized(false);
                    let _ = w.show();
                }
            }
        },
    );
    timer
}

#[cfg(windows)]
pub fn register() {
    use std::os::windows::process::CommandExt;
    if option_env!("SPUTNIK_CHANNEL") != Some("beta") {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(exe) = exe.to_str() else { return };
    let base = r"HKCU\Software\Classes\sputnik-beta";
    let cmd = format!(r#""{exe}" --open-task "%1""#);
    for (suffix, name, data) in [
        ("", None, "URL:Sputnik Beta"),
        ("", Some("URL Protocol"), ""),
        (r"\shell\open\command", None, cmd.as_str()),
    ] {
        let mut reg = std::process::Command::new("reg.exe");
        reg.arg("add").arg(format!("{base}{suffix}"));
        if let Some(value) = name {
            reg.args(["/v", value]);
        } else {
            reg.arg("/ve");
        }
        if !reg
            .args(["/t", "REG_SZ", "/d", data, "/f"])
            .creation_flags(0x0800_0000)
            .status()
            .is_ok_and(|s| s.success())
        {
            break;
        }
    }
}
