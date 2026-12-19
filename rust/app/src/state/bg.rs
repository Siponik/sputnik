//! Фоновая работа без блокировки окна. Состояние приложения живёт только в потоке окна; сеть и диск — в фоне,
//! результат возвращается в поток окна через slint::invoke_from_event_loop и применяется к App там.
use super::App;
use std::cell::RefCell;
use std::sync::mpsc;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static RENDER: RefCell<Option<Box<dyn Fn(&mut App)>>> = const { RefCell::new(None) };
}

/// Поставить состояние (один раз при запуске, в потоке окна).
pub fn install(app: App, render: impl Fn(&mut App) + 'static) {
    APP.with(|a| *a.borrow_mut() = Some(app));
    RENDER.with(|r| *r.borrow_mut() = Some(Box::new(render)));
}

/// Изменить состояние и перерисовать окно (только из потока окна).
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let r = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)));
    render();
    r
}

/// Поменять состояние без общей перерисовки (кадры анимации — перерисовывают своё сами).
pub fn with_quiet<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// Прочитать состояние без перерисовки.
pub fn peek<R>(f: impl FnOnce(&App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow().ok().and_then(|g| g.as_ref().map(f)))
}

pub fn render() {
    APP.with(|a| {
        if let Ok(mut g) = a.try_borrow_mut() {
            if let Some(app) = g.as_mut() {
                RENDER.with(|r| {
                    if let Some(f) = r.borrow().as_ref() {
                        f(app);
                    }
                });
            }
        }
    });
}

/// Сделать job в фоне, потом then — в потоке окна с доступом к App.
pub fn run<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
    std::thread::spawn(move || {
        let r = job();
        let _ = slint::invoke_from_event_loop(move || {
            with(move |app| then(app, r));
        });
    });
}

/// Запись файлов одним фоновым потоком: из очереди берётся последняя версия каждого файла.
pub struct Writer {
    tx: mpsc::Sender<WriteJob>,
}

enum WriteJob {
    Save(String, serde_json::Value),
    Flush(mpsc::Sender<bool>),
}

impl Writer {
    pub fn new() -> Self {
        Self::start(|name, data| {
            if name == "layer.json" {
                crate::data::store::write_layer(data)
            } else if name == "outbox.json" {
                crate::data::store::write_queue(data)
            } else {
                crate::data::store::write_json(name, data)
            }
        }, |name, e| {
            crate::data::store::log("запись", &format!("{name}: {e}"));
            let _ = slint::invoke_from_event_loop(move || {
                with(|app| app.say(sputnik_core::t!("Ошибка записи {}. Не закрывайте приложение, повторим сохранение.", name)));
            });
        })
    }

    fn start(
        mut save: impl FnMut(&str, &serde_json::Value) -> std::io::Result<()> + Send + 'static,
        report: impl Fn(String, std::io::Error) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<WriteJob>();
        std::thread::spawn(move || {
            let mut last = Vec::new();
            let mut failed = std::collections::HashSet::new();
            loop {
                // Keep the latest unsaved snapshot per file until the disk recovers.
                let first = if last.is_empty() {
                    let Ok(job) = rx.recv() else { break };
                    Some(job)
                } else {
                    match rx.recv_timeout(std::time::Duration::from_secs(10)) {
                        Ok(job) => Some(job),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                };
                let mut flushes = Vec::new();
                for job in first.into_iter().chain(rx.try_iter()) {
                    match job {
                        WriteJob::Save(name, data) => {
                            last.retain(|(n, _)| *n != name);
                            last.push((name, data));
                        }
                        WriteJob::Flush(done) => flushes.push(done),
                    }
                }
                // Persist rejected operations before replacing the old outbox.
                last.sort_by_key(|(name, _)| name == "outbox.json");
                let mut archive_failed = false;
                last.retain(|(n, v)| {
                    if n == "outbox.json" && archive_failed { return true; }
                    if let Err(e) = save(n, v) {
                        archive_failed |= n.starts_with("rejected-");
                        if failed.insert(n.clone()) {
                            report(n.clone(), e);
                        }
                        true
                    } else {
                        failed.remove(n);
                        false
                    }
                });
                for done in flushes {
                    let _ = done.send(last.is_empty());
                }
            }
        });
        Writer { tx }
    }

    pub fn write(&self, name: &str, v: serde_json::Value) {
        let _ = self.tx.send(WriteJob::Save(name.to_string(), v));
    }

    pub fn flush(&self) -> bool {
        let (done, wait) = mpsc::channel();
        self.tx.send(WriteJob::Flush(done)).is_ok() && wait.recv().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn failed_write_retries_latest_snapshot_and_reports_once() {
        let (tx, attempts) = mpsc::channel();
        let (notify, errors) = mpsc::channel();
        let writer = Writer::start(move |_, v| {
            tx.send(v.clone()).unwrap();
            if v == &json!(1) { Err(std::io::Error::other("disk full")) } else { Ok(()) }
        }, move |name, _| notify.send(name).unwrap());
        writer.write("layer.json", json!(1));
        writer.flush();
        writer.flush();
        writer.write("layer.json", json!(2));
        writer.flush();
        let values: Vec<_> = attempts.try_iter().collect();
        assert!(values.len() >= 3);
        assert_eq!(values.last(), Some(&json!(2)));
        assert_eq!(errors.try_iter().collect::<Vec<_>>(), vec!["layer.json"]);
    }
}
