// Exercise the same Windows Credential Manager code as the app using a
// disposable target and synthetic data. Never read or overwrite real accounts.
#[cfg(windows)]
#[path = "../src/data/session/windows.rs"]
mod vault;

#[cfg(windows)]
fn main() {
    use std::{env, process::Command};
    const SAMPLE: &[u8] = b"example account\0example session";
    let key = format!("Siponik.Sputnik/test/{:032x}", rand::random::<u128>());
    if let Some(id) = env::var_os("SPUTNIK_SESSION_TEST") {
        let target = id.to_str().unwrap();
        assert!(target.starts_with("Siponik.Sputnik/test/"));
        assert_eq!(vault::load(target).as_deref(), Some(SAMPLE));
        return;
    }
    assert!(vault::save(&key, SAMPLE.to_vec()));
    let status = Command::new(env::current_exe().unwrap())
        .env("SPUTNIK_SESSION_TEST", &key)
        .status();
    vault::delete(&key);
    assert!(status.unwrap().success());
    assert!(vault::load(&key).is_none());
}

#[cfg(not(windows))]
fn main() {}
