//! GitHub Releases based auto-updater.
//!
//! Flow: query `releases/latest` → compare semver → download the platform asset
//! (macOS DMG / Windows Setup.exe) → verify (macOS: Developer ID Team ID) →
//! hand over to a detached installer script → quit → script replaces the app and relaunches it.

use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const GITHUB_REPO: &str = "hzkucuk/craftdrop";

#[cfg(target_os = "macos")]
const EXPECTED_TEAM_ID: &str = "MRFDL75UWH";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub tag: String,
    pub version: String,
    pub html_url: String,
    pub notes: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
}

#[derive(Debug, Clone)]
pub struct PreparedUpdate {
    pub installer: PathBuf,
    /// macOS: mounted, signature-verified DMG volume.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub mount_point: Option<PathBuf>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// Installed version (overridable with `CRAFTDROP_FAKE_VERSION` for testing).
pub fn current_version() -> String {
    std::env::var("CRAFTDROP_FAKE_VERSION")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_version(remote), parse_version(local)) {
        (Some(r), Some(l)) => r > l,
        _ => false,
    }
}

fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn platform_asset_matches(name: &str) -> bool {
    let n = name.to_lowercase();
    #[cfg(target_os = "macos")]
    {
        let arch_ok = if cfg!(target_arch = "aarch64") {
            n.contains("arm64") || n.contains("universal")
        } else {
            n.contains("x86_64") || n.contains("intel") || n.contains("universal")
        };
        n.ends_with(".dmg") && arch_ok
    }
    #[cfg(target_os = "windows")]
    {
        n.ends_with(".exe") && n.contains("setup")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = n;
        false
    }
}

/// Returns `Ok(Some(info))` when a newer release with a matching asset exists.
///
/// Asks the GitHub API first (it also gives the release notes). The API allows
/// 60 unauthenticated requests an hour per IP address, shared by every
/// computer behind the same connection; when it refuses, the plain release
/// pages, which have no such limit, give the same answer.
pub fn check_latest() -> Result<Option<UpdateInfo>, String> {
    match check_latest_api() {
        Ok(found) => Ok(found),
        Err(api_err) => {
            crate::logger::info(&format!("GitHub API kullanılamadı, sürüm sayfasına bakılıyor: {}", api_err));
            check_latest_web().map_err(|web_err| format!("{} ({})", api_err, web_err))
        }
    }
}

fn user_agent() -> String {
    format!("User-Agent: CraftDrop/{}", current_version())
}

fn curl_text(args: &[&str]) -> Result<String, String> {
    let out = hidden_command("curl")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl çalıştırılamadı: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("GitHub'a ulaşılamadı: {}", err));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn check_latest_api() -> Result<Option<UpdateInfo>, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", GITHUB_REPO);
    let ua = user_agent();
    let body = curl_text(&[
        "-fsSL",
        "--max-time",
        "20",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        &ua,
        &url,
    ])?;

    let rel: GhRelease =
        serde_json::from_str(&body).map_err(|e| format!("GitHub yanıtı okunamadı: {}", e))?;

    if rel.draft || rel.prerelease || !is_newer(&rel.tag_name, &current_version()) {
        return Ok(None);
    }

    let asset = rel
        .assets
        .iter()
        .find(|a| platform_asset_matches(&a.name))
        .ok_or_else(|| missing_asset(&rel.tag_name))?;

    Ok(Some(UpdateInfo {
        version: rel.tag_name.trim_start_matches(['v', 'V']).to_string(),
        tag: rel.tag_name.clone(),
        html_url: rel.html_url.clone(),
        notes: rel.body.clone().unwrap_or_default(),
        asset_name: asset.name.clone(),
        asset_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
    }))
}

fn missing_asset(tag: &str) -> String {
    format!(
        "{} yayınlanmış ancak bu platform için kurulum dosyası henüz yüklenmemiş.",
        tag
    )
}

/// The latest release from github.com itself: `releases/latest` redirects to
/// the newest release's tag, and `expanded_assets/<tag>` lists its files.
fn check_latest_web() -> Result<Option<UpdateInfo>, String> {
    let ua = user_agent();
    let latest = format!("https://github.com/{}/releases/latest", GITHUB_REPO);
    let headers = curl_text(&["-sSI", "--max-time", "20", "-H", &ua, &latest])?;
    let tag = tag_from_redirect(&headers)
        .ok_or_else(|| "En son sürüm sayfası okunamadı.".to_string())?;
    if !is_newer(&tag, &current_version()) {
        return Ok(None);
    }

    let list = format!("https://github.com/{}/releases/expanded_assets/{}", GITHUB_REPO, tag);
    let html = curl_text(&["-fsSL", "--max-time", "20", "-H", &ua, &list])?;
    let name = asset_names(&html, &tag)
        .into_iter()
        .find(|n| platform_asset_matches(n))
        .ok_or_else(|| missing_asset(&tag))?;

    Ok(Some(UpdateInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        html_url: format!("https://github.com/{}/releases/tag/{}", GITHUB_REPO, tag),
        notes: String::new(),
        asset_url: format!("https://github.com/{}/releases/download/{}/{}", GITHUB_REPO, tag, name),
        asset_name: name,
        // Unknown here; curl -f still fails on an incomplete download.
        asset_size: 0,
        tag,
    }))
}

/// The tag in `location: https://github.com/<repo>/releases/tag/<tag>`.
fn tag_from_redirect(headers: &str) -> Option<String> {
    headers.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if !key.trim().eq_ignore_ascii_case("location") {
            return None;
        }
        let tag = value.trim().rsplit_once("/releases/tag/")?.1.trim();
        (!tag.is_empty() && parse_version(tag).is_some()).then(|| tag.to_string())
    })
}

/// File names linked as `/<repo>/releases/download/<tag>/<name>` in the page.
fn asset_names(html: &str, tag: &str) -> Vec<String> {
    let prefix = format!("/{}/releases/download/{}/", GITHUB_REPO, tag);
    let mut names = Vec::new();
    for part in html.split(&prefix).skip(1) {
        let name: String = part.chars().take_while(|c| !matches!(c, '"' | '\'' | '<' | '>' | ' ')).collect();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Downloads the release asset into a temp folder.
pub fn download(info: &UpdateInfo) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("craftdrop_update");
    fs::create_dir_all(&dir).map_err(|e| format!("Geçici klasör oluşturulamadı: {}", e))?;
    let dest = dir.join(&info.asset_name);
    let _ = fs::remove_file(&dest);

    let out = hidden_command("curl")
        .args(["-fsSL", "--retry", "2", "--max-time", "900", "-o"])
        .arg(&dest)
        .arg(&info.asset_url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl çalıştırılamadı: {}", e))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Güncelleme indirilemedi: {}", err));
    }

    let len = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    if len == 0 || (info.asset_size > 0 && len != info.asset_size) {
        let _ = fs::remove_file(&dest);
        return Err(format!(
            "İndirilen dosya eksik ({} / {} bayt).",
            len, info.asset_size
        ));
    }
    Ok(dest)
}

/// Verifies the downloaded installer. On macOS mounts the DMG and checks the
/// Developer ID signature + Team ID before anything gets replaced.
pub fn prepare_install(installer: &Path) -> Result<PreparedUpdate, String> {
    #[cfg(target_os = "macos")]
    {
        let mnt = std::env::temp_dir().join(format!("craftdrop_update_mnt_{}", std::process::id()));
        detach(&mnt);
        let out = Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-noautoopen", "-readonly", "-mountpoint"])
            .arg(&mnt)
            .arg(installer)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("hdiutil çalıştırılamadı: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "DMG açılamadı: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }

        let app = mnt.join("CraftDrop.app");
        if let Err(e) = verify_macos_signature(&app) {
            detach(&mnt);
            return Err(e);
        }

        Ok(PreparedUpdate {
            installer: installer.to_path_buf(),
            mount_point: Some(mnt),
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(PreparedUpdate {
            installer: installer.to_path_buf(),
            mount_point: None,
        })
    }
}

#[cfg(target_os = "macos")]
fn detach(mnt: &Path) {
    if mnt.exists() {
        let _ = Command::new("hdiutil")
            .arg("detach")
            .arg(mnt)
            .args(["-force", "-quiet"])
            .output();
    }
}

#[cfg(target_os = "macos")]
fn verify_macos_signature(app: &Path) -> Result<(), String> {
    if !app.is_dir() {
        return Err("DMG içinde CraftDrop.app bulunamadı.".to_string());
    }
    let verify = Command::new("codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(app)
        .output()
        .map_err(|e| format!("codesign çalıştırılamadı: {}", e))?;
    if !verify.status.success() {
        return Err(format!(
            "Güncellemenin imzası geçersiz, kurulum iptal edildi: {}",
            String::from_utf8_lossy(&verify.stderr).trim()
        ));
    }
    let details = Command::new("codesign")
        .args(["-dv", "--verbose=2"])
        .arg(app)
        .output()
        .map_err(|e| format!("codesign çalıştırılamadı: {}", e))?;
    let text = String::from_utf8_lossy(&details.stderr);
    if !text.contains(&format!("TeamIdentifier={}", EXPECTED_TEAM_ID)) {
        return Err(format!(
            "Güncelleme beklenen geliştirici ({}) tarafından imzalanmamış, kurulum iptal edildi.",
            EXPECTED_TEAM_ID
        ));
    }
    Ok(())
}

/// Unmounts / removes a prepared update without installing it.
pub fn discard(prepared: &PreparedUpdate) {
    #[cfg(target_os = "macos")]
    if let Some(mnt) = &prepared.mount_point {
        detach(mnt);
    }
    let _ = fs::remove_file(&prepared.installer);
}

#[cfg(target_os = "macos")]
fn current_app_bundle() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        let exe = fs::canonicalize(&exe).unwrap_or(exe);
        for anc in exe.ancestors() {
            if anc.extension().map(|e| e == "app").unwrap_or(false) {
                return anc.to_path_buf();
            }
        }
    }
    PathBuf::from("/Applications/CraftDrop.app")
}

/// Spawns a detached installer that waits for this process to exit, replaces the
/// app and relaunches it. The caller must quit right after this returns `Ok`.
pub fn launch_installer(prepared: &PreparedUpdate) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::process::CommandExt;

        let mnt = prepared
            .mount_point
            .as_ref()
            .ok_or_else(|| "Güncelleme diski bağlı değil.".to_string())?;
        let app = current_app_bundle();
        let script_path = std::env::temp_dir()
            .join("craftdrop_update")
            .join("install_update.sh");
        let script = r#"#!/bin/sh
PID="$1"; MNT="$2"; APP="$3"; LOG="$4"; DMG="$5"
log() { echo "[$(date '+%Y-%m-%d %H:%M:%S')] [UPDATER] $*" >> "$LOG"; }
# Remove the downloaded DMG and this script however the install ends.
cleanup() { rm -f "$DMG" "$0"; }
trap cleanup EXIT
i=0
while kill -0 "$PID" 2>/dev/null; do i=$((i+1)); [ $i -gt 150 ] && break; sleep 0.2; done
log "Güncelleme kuruluyor: $APP"
SRC="$MNT/CraftDrop.app"
BACKUP="${APP}.old-update"
if [ ! -d "$SRC" ]; then
  log "HATA: $SRC bulunamadı"
  hdiutil detach "$MNT" -force -quiet
  open "$APP"; exit 1
fi
rm -rf "$BACKUP"
if [ -d "$APP" ] && ! mv "$APP" "$BACKUP"; then
  log "HATA: mevcut uygulama yedeklenemedi"
  hdiutil detach "$MNT" -force -quiet
  open "$APP"; exit 1
fi
if ditto "$SRC" "$APP"; then
  rm -rf "$BACKUP"
  log "Güncelleme tamamlandı."
else
  log "HATA: kopyalama başarısız, eski sürüm geri yükleniyor"
  rm -rf "$APP"; mv "$BACKUP" "$APP"
fi
hdiutil detach "$MNT" -quiet || hdiutil detach "$MNT" -force -quiet
unset CRAFTDROP_FAKE_VERSION
"$APP/Contents/MacOS/craftdrop" install >/dev/null 2>&1
open "$APP"
"#;
        if let Some(parent) = script_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&script_path, script)
            .map_err(|e| format!("Kurulum betiği yazılamadı: {}", e))?;

        Command::new("/bin/sh")
            .arg(&script_path)
            .arg(std::process::id().to_string())
            .arg(mnt)
            .arg(&app)
            .arg(crate::logger::log_file_path())
            .arg(&prepared.installer)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| format!("Kurulum başlatılamadı: {}", e))?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

        let local = std::env::var("LOCALAPPDATA")
            .map_err(|_| "LOCALAPPDATA bulunamadı.".to_string())?;
        let app_exe = PathBuf::from(local).join("CraftDrop").join("craftdrop.exe");
        let bat = prepared.installer.with_file_name("craftdrop_update.cmd");
        // - Wait with ping: `timeout` exits at once without console input, so the
        //   installer used to start before this process had quit.
        // - Stop every CraftDrop first: a tray instance hides on WM_CLOSE instead of
        //   quitting, so /CLOSEAPPLICATIONS cannot close it, the locked exe is not
        //   replaced and the silent install "succeeds" with the old version.
        let content = format!(
            "@echo off\r\nping -n 3 127.0.0.1\r\ntaskkill /f /im craftdrop.exe\r\nping -n 2 127.0.0.1\r\n\"{0}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /FORCECLOSEAPPLICATIONS\r\ndel /f /q \"{0}\" >NUL 2>&1\r\nstart \"\" \"{1}\"\r\n(goto) 2>NUL & del /f /q \"%~f0\"\r\n",
            prepared.installer.display(),
            app_exe.display()
        );
        fs::write(&bat, content).map_err(|e| format!("Kurulum betiği yazılamadı: {}", e))?;
        Command::new("cmd")
            .arg("/C")
            .arg(&bat)
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Kurulum başlatılamadı: {}", e))?;
        Ok(())
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = prepared;
        Err("Otomatik güncelleme bu platformda desteklenmiyor.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tag_from_latest_redirect() {
        let headers = "HTTP/2 302\r\nserver: github.com\r\nLocation: https://github.com/hzkucuk/craftdrop/releases/tag/v0.2.8\r\n\r\n";
        assert_eq!(tag_from_redirect(headers).as_deref(), Some("v0.2.8"));
        assert_eq!(tag_from_redirect("HTTP/2 404\r\n"), None);
    }

    #[test]
    fn lists_release_asset_names() {
        let html = r#"<a href="/hzkucuk/craftdrop/releases/download/v0.2.8/CraftDrop-0.2.8-macos-arm64.dmg" rel="nofollow">
<a href="/hzkucuk/craftdrop/releases/download/v0.2.8/CraftDrop-Setup-0.2.8-x86_64.exe" rel="nofollow">
<a href="/hzkucuk/craftdrop/archive/refs/tags/v0.2.8.zip">"#;
        assert_eq!(
            asset_names(html, "v0.2.8"),
            vec!["CraftDrop-0.2.8-macos-arm64.dmg", "CraftDrop-Setup-0.2.8-x86_64.exe"]
        );
    }

    #[test]
    fn parses_and_compares_versions() {
        assert_eq!(parse_version("v0.3.0"), Some((0, 3, 0)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("v2.0.1-beta"), Some((2, 0, 1)));
        assert!(is_newer("v0.3.0", "0.2.1"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("v0.2.1", "0.2.1"));
        assert!(!is_newer("v0.2.0", "0.2.1"));
        assert!(!is_newer("garbage", "0.2.1"));
    }

    #[test]
    fn matches_platform_assets() {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            assert!(platform_asset_matches("CraftDrop-0.3.0-macos-arm64.dmg"));
            assert!(!platform_asset_matches("CraftDrop-Setup-0.3.0-x86_64.exe"));
        }
        #[cfg(target_os = "windows")]
        {
            assert!(platform_asset_matches("CraftDrop-Setup-0.3.0-x86_64.exe"));
            assert!(!platform_asset_matches("CraftDrop-0.3.0-macos-arm64.dmg"));
        }
    }
}
