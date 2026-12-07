use chrono::Local;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn log_file_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = crate::mailcraft::home_dir() {
            return home.join("Library").join("Logs").join("CraftDrop").join("craftdrop.log");
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local_app)
                .join("CraftDrop")
                .join("logs")
                .join("craftdrop.log");
        }
    }
    std::env::temp_dir().join("craftdrop.log")
}

pub fn init_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        error(&format!("PANIC: {}", info));
        prev(info);
    }));
}

fn write_line(level: &str, msg: &str) {
    let _guard = LOG_LOCK.lock();
    let path = log_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // Rotate if log exceeds 2 MB
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 2 * 1024 * 1024 {
            let backup = path.with_extension("log.old");
            let _ = fs::rename(&path, backup);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let _ = writeln!(f, "[{}] [{}] {}", ts, level, msg);
    }
}

pub fn info(msg: &str) {
    write_line("INFO", msg);
}

pub fn error(msg: &str) {
    write_line("ERROR", msg);
}

pub fn open_log_file() {
    let path = log_file_path();
    if !path.exists() {
        info("Log dosyası oluşturuldu.");
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn();
    }
}
