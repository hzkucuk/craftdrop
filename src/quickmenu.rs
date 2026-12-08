//! Data shared with the right-click menu (the Finder extension on macOS, the
//! Explorer menu on Windows): a cached folder list the menu is built from
//! instantly, and transfer requests the Finder extension leaves for CraftDrop.

use crate::eml::{build_eml_files, BundleMode};
use crate::logger;
use crate::mailcraft::{
    build_folder_choices, find_mailcraft_cli, load_recent_choices, save_last_choice,
    schedule_temp_cleanup, FolderChoice, McpClient,
};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

/// How often the tray app refreshes the cached folder list.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// Requests older than this are dropped instead of carried out.
const REQUEST_MAX_AGE_SECS: f64 = 120.0;

/// `~/Library/Application Support/dev.hzkucuk.craftdrop/menu` on macOS (the
/// Finder extension's sandbox grants it access to exactly this folder).
pub fn menu_dir() -> Option<PathBuf> {
    ProjectDirs::from("dev", "hzkucuk", "craftdrop").map(|d| d.data_dir().join("menu"))
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CacheChoice<'a> {
    account: &'a str,
    account_label: &'a str,
    kind: &'a str,
    path: &'a str,
    display: &'a str,
}

#[derive(Serialize)]
struct Cache<'a> {
    version: u32,
    updated: f64,
    choices: Vec<CacheChoice<'a>>,
    /// Indices into `choices`, most recent first.
    recent: Vec<usize>,
}

/// A folder as the menu cache stores it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedChoice {
    pub account: String,
    pub account_label: String,
    pub kind: String,
    pub path: String,
    pub display: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CachedMenu {
    pub choices: Vec<CachedChoice>,
    #[serde(default)]
    pub recent: Vec<usize>,
}

pub fn read_cache() -> Option<CachedMenu> {
    let text = fs::read_to_string(menu_dir()?.join("folders.json")).ok()?;
    serde_json::from_str::<CachedMenu>(&text)
        .ok()
        .filter(|c| !c.choices.is_empty())
}

/// Writes the folder list the right-click menu is built from.
pub fn write_cache(choices: &[FolderChoice]) {
    let Some(dir) = menu_dir() else { return };
    let recent: Vec<usize> = load_recent_choices()
        .iter()
        .filter_map(|r| {
            choices
                .iter()
                .position(|c| c.account_id == r.account_id && c.folder_path == r.folder_path)
        })
        .collect();
    #[cfg(target_os = "windows")]
    let recent_for_menu = recent.clone();
    let cache = Cache {
        version: 1,
        updated: now_secs(),
        choices: choices
            .iter()
            .map(|c| CacheChoice {
                account: &c.account_id,
                account_label: &c.account_label,
                kind: c.protocol.badge(),
                path: &c.folder_path,
                display: c.display_path(),
            })
            .collect(),
        recent,
    };
    let Ok(text) = serde_json::to_string(&cache) else { return };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    // Write then rename, so the menu never reads a half-written file.
    let tmp = dir.join("folders.json.tmp");
    if fs::write(&tmp, text).is_ok() && fs::rename(&tmp, dir.join("folders.json")).is_ok() {
        #[cfg(target_os = "windows")]
        crate::install::refresh_explorer_menu(choices, &recent_for_menu);
    }
}

/// Asks MailCraft for the folders and rewrites the menu's cache.
pub fn refresh_cache() -> Result<usize, String> {
    let cli = find_mailcraft_cli().ok_or_else(|| "mailcraft-cli bulunamadı.".to_string())?;
    let accounts = McpClient::connect(&cli)?.list_accounts()?;
    let choices = build_folder_choices(&accounts);
    if !choices.is_empty() {
        write_cache(&choices);
    }
    Ok(choices.len())
}

/// A transfer asked for from the right-click menu. Without `account` the files
/// go to the folder picker window instead.
#[derive(Debug, Clone, Deserialize)]
pub struct DropRequest {
    pub files: Vec<PathBuf>,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub created: f64,
}

impl DropRequest {
    pub fn has_target(&self) -> bool {
        !self.account.is_empty() && !self.path.is_empty()
    }
}

/// Claims the requests the Finder extension left (each one only once, even
/// with several CraftDrop processes starting at the same time).
pub fn take_pending_requests() -> Vec<DropRequest> {
    let Some(dir) = menu_dir().map(|d| d.join("requests")) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();

    let mut out = Vec::new();
    for path in paths {
        let claimed = path.with_extension("taken");
        if fs::rename(&path, &claimed).is_err() {
            continue; // another process took it
        }
        let parsed = fs::read_to_string(&claimed)
            .ok()
            .and_then(|t| serde_json::from_str::<DropRequest>(&t).ok());
        let _ = fs::remove_file(&claimed);
        match parsed {
            Some(req) if now_secs() - req.created <= REQUEST_MAX_AGE_SECS => {
                let files: Vec<PathBuf> = req.files.iter().filter(|p| p.is_file()).cloned().collect();
                if !files.is_empty() {
                    out.push(DropRequest { files, ..req });
                }
            }
            Some(_) => logger::info("Eski bir menü isteği atlandı."),
            None => logger::error(&format!("Menü isteği okunamadı: {}", path.display())),
        }
    }
    out
}

/// Explorer starts CraftDrop once per selected file. Each start leaves its
/// file as a request; the first one (holding the lock) waits a moment, then
/// collects them all, so one card shows the whole transfer. Returns None to
/// the others, which simply exit.
pub fn queue_and_collect(files: Vec<PathBuf>, account: String, path: String) -> Option<Vec<DropRequest>> {
    let dir = menu_dir()?;
    let requests = dir.join("requests");
    fs::create_dir_all(&requests).ok()?;
    let body = serde_json::json!({
        "files": files,
        "account": account,
        "path": path,
        "created": now_secs(),
    });
    let name = format!("{:.0}-{}.json", now_secs() * 1000.0, Uuid::new_v4().simple());
    let tmp = requests.join(format!("{}.tmp", name));
    fs::write(&tmp, body.to_string()).ok()?;
    fs::rename(&tmp, requests.join(&name)).ok()?;

    let lock = dir.join("collect.lock");
    let try_lock = || fs::OpenOptions::new().write(true).create_new(true).open(&lock).is_ok();
    if !try_lock() {
        let stale = fs::metadata(&lock)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(30));
        if !(stale && fs::remove_file(&lock).is_ok() && try_lock()) {
            return None;
        }
    }
    std::thread::sleep(Duration::from_millis(1200));
    let taken = take_pending_requests();
    let _ = fs::remove_file(&lock);
    Some(taken)
}

/// Sends `files` to one folder, each file as its own record. Returns the
/// summary shown to the user.
pub fn transfer(files: &[PathBuf], account: &str, folder_path: &str) -> Result<String, String> {
    let cli = find_mailcraft_cli().ok_or_else(|| "mailcraft-cli bulunamadı.".to_string())?;
    let mut client = McpClient::connect(&cli)?;
    let accounts = client.list_accounts()?;
    let choices = build_folder_choices(&accounts);
    let target = choices
        .iter()
        .find(|c| c.account_id == account && c.folder_path == folder_path)
        .cloned()
        .ok_or_else(|| "Hedef klasör MailCraft'ta bulunamadı; silinmiş ya da taşınmış olabilir.".to_string())?;

    let tmp_dir = std::env::temp_dir().join(format!("craftdrop_{}", Uuid::new_v4().simple()));
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("Geçici klasör oluşturulamadı: {}", e))?;
    let emls = match build_eml_files(files, BundleMode::Separate, &target.email, None, &tmp_dir) {
        Ok(p) => p,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(e);
        }
    };
    let result = client.add_to_folder(&target.account_id, &target.folder_path, &emls, target.protocol);
    schedule_temp_cleanup(&tmp_dir);
    result?;

    save_last_choice(&target.account_id, &target.folder_path);
    write_cache(&choices);
    let summary = format!(
        "{} dosya → {} ({})",
        files.len(),
        target.display_path(),
        target.account_label
    );
    logger::info(&format!("Menüden aktarım tamamlandı: {}", summary));
    Ok(summary)
}

/// macOS: turns the Finder extension on the first time CraftDrop finds it,
/// unless the user turned it off in System Settings.
#[cfg(target_os = "macos")]
pub fn ensure_finder_extension_enabled() {
    use std::process::Command;
    const ID: &str = "dev.hzkucuk.craftdrop.finder";
    let Some(appex) = std::env::current_exe().ok().and_then(|exe| {
        let p = exe.parent()?.parent()?.join("PlugIns").join("CraftDropFinder.appex");
        p.exists().then_some(p)
    }) else {
        return;
    };
    let state = || {
        Command::new("pluginkit")
            .args(["-m", "-i", ID])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default()
    };
    let mut current = state();
    if !current.contains(ID) {
        let _ = Command::new("pluginkit").arg("-a").arg(&appex).output();
        current = state();
    }
    // pluginkit marks the user's choice with "+" (on) or "-" (off).
    match current.trim_start().chars().next() {
        Some('+') | Some('-') => {}
        _ if current.contains(ID) => {
            let ok = Command::new("pluginkit")
                .args(["-e", "use", "-i", ID])
                .status()
                .is_ok_and(|s| s.success());
            logger::info(&format!("Finder menüsü etkinleştirildi: {}", ok));
        }
        _ => logger::error("Finder eklentisi kaydedilemedi."),
    }
}
