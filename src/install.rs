use std::env;
use std::fs;
#[cfg(target_os = "windows")]
use std::path::PathBuf;

/// A console program started without flashing a console window: CraftDrop is a
/// GUI app, so Windows would otherwise open one for every `reg` / `powershell` call.
#[cfg(target_os = "windows")]
fn hidden_command(program: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(target_os = "macos")]
const MACOS_WORKFLOW_NAME: &str = "CraftDrop — MailCraft Klasörüne Aktar.workflow";

pub fn is_installed() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::mailcraft::home_dir()
            .map(|h| h.join("Library").join("Services").join(MACOS_WORKFLOW_NAME).exists())
            .unwrap_or(false)
    }
    #[cfg(target_os = "windows")]
    {
        env::var("APPDATA")
            .map(|a| {
                PathBuf::from(a)
                    .join("Microsoft")
                    .join("Windows")
                    .join("SendTo")
                    .join("CraftDrop (MailCraft).lnk")
                    .exists()
            })
            .unwrap_or(false)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

/// macOS: rewrites a Quick Action installed by an older CraftDrop, which
/// opened the big window instead of the folder menu.
#[cfg(target_os = "macos")]
pub fn upgrade_quick_action() {
    let Some(doc) = crate::mailcraft::home_dir().map(|h| {
        h.join("Library")
            .join("Services")
            .join(MACOS_WORKFLOW_NAME)
            .join("Contents")
            .join("document.wflow")
    }) else {
        return;
    };
    match fs::read_to_string(&doc) {
        Ok(text) if !text.contains("--menu") => match install_macos() {
            Ok(_) => crate::logger::info("Hızlı İşlem klasör menüsüne güncellendi."),
            Err(e) => crate::logger::error(&format!("Hızlı İşlem güncellenemedi: {}", e)),
        },
        _ => {}
    }
}

pub fn install() -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        install_macos()
    }
    #[cfg(target_os = "windows")]
    {
        install_windows()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Err("Sağ tık entegrasyonu şu an macOS ve Windows için destekleniyor; Linux'ta doğrudan CLI/GUI kullanabilirsiniz.".to_string())
    }
}

pub fn uninstall() -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        uninstall_macos()
    }
    #[cfg(target_os = "windows")]
    {
        uninstall_windows()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Err("Bu platformda kaldırılacak sağ tık entegrasyonu yok.".to_string())
    }
}

#[cfg(target_os = "macos")]
fn install_macos() -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    let home = crate::mailcraft::home_dir()
        .ok_or_else(|| "HOME dizini bulunamadı.".to_string())?;

    // 1. Copy current executable to ~/.local/bin/craftdrop
    let bin_dir = home.join(".local").join("bin");
    fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("~/.local/bin oluşturulamadı: {}", e))?;
    let target_bin = bin_dir.join("craftdrop");
    let current_exe = env::current_exe()
        .map_err(|e| format!("Mevcut çalıştırılabilir dosya bulunamadı: {}", e))?;

    let same_file = fs::canonicalize(&current_exe)
        .ok()
        .zip(fs::canonicalize(&target_bin).ok())
        .map(|(a, b)| a == b)
        .unwrap_or(false);

    if !same_file {
        fs::copy(&current_exe, &target_bin)
            .map_err(|e| format!("craftdrop kopyalanamadı: {}", e))?;
        let mut perms = fs::metadata(&target_bin)
            .map_err(|e| e.to_string())?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&target_bin, perms).map_err(|e| e.to_string())?;
    }

    // 2. Create ~/Library/Services/CraftDrop — MailCraft Klasörüne Aktar.workflow
    let services_dir = home.join("Library").join("Services");
    fs::create_dir_all(&services_dir)
        .map_err(|e| format!("~/Library/Services oluşturulamadı: {}", e))?;

    let wf_dir = services_dir.join(MACOS_WORKFLOW_NAME);
    let contents_dir = wf_dir.join("Contents");
    if wf_dir.exists() {
        let _ = fs::remove_dir_all(&wf_dir);
    }
    fs::create_dir_all(&contents_dir)
        .map_err(|e| format!("Workflow dizini oluşturulamadı: {}", e))?;

    let info_plist = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSBackgroundColorName</key>
			<string>background</string>
			<key>NSIconName</key>
			<string>NSActionTemplate</string>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>CraftDrop — MailCraft Klasörüne Aktar</string>
			</dict>
			<key>NSMessage</key>
			<string>runWorkflowAsService</string>
			<key>NSSendFileTypes</key>
			<array>
				<string>public.item</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
"#;

    let document_wflow = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AMApplicationBuild</key>
	<string>523</string>
	<key>AMApplicationVersion</key>
	<string>2.10</string>
	<key>AMDocumentVersion</key>
	<string>2</string>
	<key>actions</key>
	<array>
		<dict>
			<key>action</key>
			<dict>
				<key>AMAccepts</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Optional</key>
					<true/>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>AMActionVersion</key>
				<string>2.0.3</string>
				<key>AMApplication</key>
				<array>
					<string>Automator</string>
				</array>
				<key>AMParameterProperties</key>
				<dict>
					<key>COMMAND_STRING</key>
					<dict/>
					<key>CheckedForUserDefaultShell</key>
					<dict/>
					<key>inputMethod</key>
					<dict/>
					<key>shell</key>
					<dict/>
					<key>source</key>
					<dict/>
				</dict>
				<key>AMProvides</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>ActionBundlePath</key>
				<string>/System/Library/Automator/Run Shell Script.action</string>
				<key>ActionName</key>
				<string>Run Shell Script</string>
				<key>ActionParameters</key>
				<dict>
					<key>COMMAND_STRING</key>
					<string>BIN="/Applications/CraftDrop.app/Contents/MacOS/craftdrop"
[ -x "$BIN" ] || BIN="$HOME/.local/bin/craftdrop"
nohup "$BIN" --menu "$@" &gt;/dev/null 2&gt;&amp;1 &amp;
exit 0</string>
					<key>CheckedForUserDefaultShell</key>
					<true/>
					<key>inputMethod</key>
					<integer>1</integer>
					<key>shell</key>
					<string>/bin/zsh</string>
					<key>source</key>
					<string></string>
				</dict>
				<key>BundleIdentifier</key>
				<string>com.apple.RunShellScript</string>
				<key>CFBundleVersion</key>
				<string>2.0.3</string>
				<key>CanShowSelectedItemsWhenRun</key>
				<false/>
				<key>CanShowWhenRun</key>
				<true/>
				<key>Category</key>
				<array>
					<string>AMCategoryUtilities</string>
				</array>
				<key>Class Name</key>
				<string>RunShellScriptAction</string>
				<key>InputUUID</key>
				<string>9E1C7C91-4E53-4E53-9A0A-1234567890AB</string>
				<key>Keywords</key>
				<array>
					<string>Shell</string>
					<string>Script</string>
				</array>
				<key>OutputUUID</key>
				<string>A1B2C3D4-5E6F-4A5B-8C9D-0E1F2A3B4C5D</string>
				<key>UUID</key>
				<string>F1E2D3C4-B5A6-4987-8123-456789ABCDEF</string>
				<key>UnlocalizedApplications</key>
				<array>
					<string>Automator</string>
				</array>
				<key>arguments</key>
				<dict>
					<key>0</key>
					<dict>
						<key>default value</key>
						<integer>0</integer>
						<key>name</key>
						<string>inputMethod</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>0</string>
					</dict>
					<key>1</key>
					<dict>
						<key>default value</key>
						<false/>
						<key>name</key>
						<string>CheckedForUserDefaultShell</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>1</string>
					</dict>
					<key>2</key>
					<dict>
						<key>default value</key>
						<string></string>
						<key>name</key>
						<string>source</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>2</string>
					</dict>
					<key>3</key>
					<dict>
						<key>default value</key>
						<string></string>
						<key>name</key>
						<string>COMMAND_STRING</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>3</string>
					</dict>
					<key>4</key>
					<dict>
						<key>default value</key>
						<string>/bin/sh</string>
						<key>name</key>
						<string>shell</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>4</string>
					</dict>
				</dict>
				<key>isViewVisible</key>
				<integer>1</integer>
				<key>location</key>
				<string>309.000000:305.000000</string>
				<key>nibPath</key>
				<string>/System/Library/Automator/Run Shell Script.action/Contents/Resources/Base.lproj/main.nib</string>
			</dict>
			<key>isViewVisible</key>
			<integer>1</integer>
		</dict>
	</array>
	<key>connectors</key>
	<dict/>
	<key>workflowMetaData</key>
	<dict>
		<key>inputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>outputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>presentationMode</key>
		<integer>15</integer>
		<key>processesInput</key>
		<false/>
		<key>serviceInputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>serviceOutputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>serviceProcessesInput</key>
		<false/>
		<key>systemImageName</key>
		<string>NSActionTemplate</string>
		<key>useAutomaticInputType</key>
		<false/>
		<key>workflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
	</dict>
</dict>
</plist>
"#;

    fs::write(contents_dir.join("Info.plist"), info_plist)
        .map_err(|e| format!("Info.plist yazılamadı: {}", e))?;
    fs::write(contents_dir.join("document.wflow"), document_wflow)
        .map_err(|e| format!("document.wflow yazılamadı: {}", e))?;

    // Best-effort refresh of macOS Services cache
    let _ = Command::new("/System/Library/CoreServices/pbs")
        .arg("-flush")
        .output();

    Ok(format!(
        "Kurulum tamamlandı!\n- Program: {}\n- Finder Hızlı İşlem: {}\n\nFinder'da bir veya birden fazla dosyaya sağ tıklayıp \"Hızlı İşlemler > CraftDrop — MailCraft Klasörüne Aktar\" seçeneğini kullanabilirsiniz.",
        target_bin.display(),
        wf_dir.display()
    ))
}

#[cfg(target_os = "macos")]
fn uninstall_macos() -> Result<String, String> {
    let home = crate::mailcraft::home_dir()
        .ok_or_else(|| "HOME dizini bulunamadı.".to_string())?;
    let wf_dir = home
        .join("Library")
        .join("Services")
        .join(MACOS_WORKFLOW_NAME);
    if wf_dir.exists() {
        fs::remove_dir_all(&wf_dir)
            .map_err(|e| format!("Workflow silinemedi: {}", e))?;
    }
    Ok(format!("Kaldırıldı: {}", wf_dir.display()))
}

#[cfg(target_os = "windows")]
fn install_windows() -> Result<String, String> {

    let local_app = env::var("LOCALAPPDATA")
        .map_err(|_| "LOCALAPPDATA ortam değişkeni bulunamadı.".to_string())?;
    let app_data = env::var("APPDATA")
        .map_err(|_| "APPDATA ortam değişkeni bulunamadı.".to_string())?;

    let install_dir = PathBuf::from(&local_app).join("CraftDrop");
    fs::create_dir_all(&install_dir)
        .map_err(|e| format!("Kurulum klasörü oluşturulamadı: {}", e))?;
    let target_bin = install_dir.join("craftdrop.exe");
    let current_exe = env::current_exe()
        .map_err(|e| format!("Mevcut çalıştırılabilir dosya bulunamadı: {}", e))?;

    if current_exe != target_bin {
        fs::copy(&current_exe, &target_bin)
            .map_err(|e| format!("craftdrop.exe kopyalanamadı: {}", e))?;
    }

    // 1. SendTo shortcut (supports selecting multiple files in Explorer -> Right-click -> Send to -> CraftDrop)
    let sendto_lnk = PathBuf::from(&app_data)
        .join("Microsoft")
        .join("Windows")
        .join("SendTo")
        .join("CraftDrop (MailCraft).lnk");

    let ps_script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.Description = 'MailCraft Klasörüne Aktar'; \
         $s.Save()",
        sendto_lnk.to_string_lossy().replace('\'', "''"),
        target_bin.to_string_lossy().replace('\'', "''")
    );
    let _ = hidden_command("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
        .status();

    // 2. Right-click menu CraftDrop → account → folder (HKCU, no admin needed),
    //    built from the cached folder list; without one, just "choose a folder".
    if crate::quickmenu::refresh_cache().map_or(true, |n| n == 0) {
        refresh_explorer_menu(&[], &[]);
    }

    Ok(format!(
        "Windows kurulumu tamamlandı!\n- Program: {}\n- Çoklu dosya için: Sağ Tık > Gönder (Send to) > CraftDrop (MailCraft)\n- Klasör menüsü: Sağ Tık > CraftDrop > hesap > klasör (Windows 11'de \"Diğer seçenekleri göster\" altında)",
        target_bin.display()
    ))
}

#[cfg(target_os = "windows")]
fn uninstall_windows() -> Result<String, String> {

    if let Ok(app_data) = env::var("APPDATA") {
        let sendto_lnk = PathBuf::from(app_data)
            .join("Microsoft")
            .join("Windows")
            .join("SendTo")
            .join("CraftDrop (MailCraft).lnk");
        let _ = fs::remove_file(sendto_lnk);
    }
    explorer_menu::delete_tree(explorer_menu::ROOT);

    Ok("Windows sağ tık ve SendTo entegrasyonu kaldırıldı.".to_string())
}

#[cfg(target_os = "macos")]
const MACOS_LAUNCH_AGENT_LABEL: &str = "dev.hzkucuk.craftdrop";

pub fn is_autostart_enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::mailcraft::home_dir()
            .map(|h| {
                h.join("Library")
                    .join("LaunchAgents")
                    .join(format!("{}.plist", MACOS_LAUNCH_AGENT_LABEL))
                    .exists()
            })
            .unwrap_or(false)
    }
    #[cfg(target_os = "windows")]
    {
        hidden_command("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "CraftDrop",
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

pub fn set_autostart(enabled: bool) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let home = crate::mailcraft::home_dir()
            .ok_or_else(|| "HOME dizini bulunamadı.".to_string())?;
        let agents_dir = home.join("Library").join("LaunchAgents");
        let plist_path = agents_dir.join(format!("{}.plist", MACOS_LAUNCH_AGENT_LABEL));

        if !enabled {
            if plist_path.exists() {
                fs::remove_file(&plist_path)
                    .map_err(|e| format!("LaunchAgent silinemedi: {}", e))?;
            }
            return Ok("Açılışta otomatik başlatma kapatıldı.".to_string());
        }

        fs::create_dir_all(&agents_dir)
            .map_err(|e| format!("LaunchAgents klasörü oluşturulamadı: {}", e))?;

        let app_bin = std::path::PathBuf::from("/Applications/CraftDrop.app/Contents/MacOS/craftdrop");
        let exe_path = if app_bin.is_file() {
            app_bin
        } else {
            env::current_exe().unwrap_or_else(|_| home.join(".local/bin/craftdrop"))
        };

        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{label}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
		<string>--tray</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<false/>
</dict>
</plist>
"#,
            label = MACOS_LAUNCH_AGENT_LABEL,
            exe = exe_path.display()
        );
        fs::write(&plist_path, plist)
            .map_err(|e| format!("LaunchAgent yazılamadı: {}", e))?;
        Ok("Açılışta menü çubuğunda otomatik başlatma açıldı.".to_string())
    }

    #[cfg(target_os = "windows")]
    {
        if !enabled {
            let _ = hidden_command("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "CraftDrop",
                    "/f",
                ])
                .status();
            return Ok("Açılışta otomatik başlatma kapatıldı.".to_string());
        }
        let exe = env::current_exe()
            .map_err(|e| format!("Program yolu alınamadı: {}", e))?;
        let val = format!("\"{}\" --tray", exe.to_string_lossy());
        let status = hidden_command("reg")
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "CraftDrop",
                "/t",
                "REG_SZ",
                "/d",
                &val,
                "/f",
            ])
            .status()
            .map_err(|e| format!("Kayıt defteri güncellenemedi: {}", e))?;
        if !status.success() {
            return Err("Açılışta başlatma kaydı eklenemedi.".to_string());
        }
        Ok("Açılışta sistem tepsisinde otomatik başlatma açıldı.".to_string())
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = enabled;
        Err("Bu platformda otomatik başlatma desteklenmiyor.".to_string())
    }
}

/// The Explorer right-click menu: CraftDrop → account → folder tree, written
/// as cascading verbs under HKCU\Software\Classes\*\shell\CraftDrop.
#[cfg(target_os = "windows")]
mod explorer_menu {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegGetValueW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD,
        REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    };

    pub const ROOT: &str = r"Software\Classes\*\shell\CraftDrop";
    pub const SEPARATOR_BEFORE: u32 = 0x20;
    pub const SEPARATOR_AFTER: u32 = 0x40;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    pub fn create(path: &str) -> Option<Key> {
        let mut hk: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                std::ptr::null(),
                &mut hk,
                std::ptr::null_mut(),
            )
        };
        (rc == ERROR_SUCCESS).then_some(Key(hk))
    }

    impl Key {
        pub fn set_str(&self, name: &str, value: &str) {
            let v = wide(value);
            unsafe {
                RegSetValueExW(
                    self.0,
                    wide(name).as_ptr(),
                    0,
                    REG_SZ,
                    v.as_ptr() as *const u8,
                    (v.len() * 2) as u32,
                )
            };
        }

        pub fn set_dword(&self, name: &str, value: u32) {
            unsafe {
                RegSetValueExW(
                    self.0,
                    wide(name).as_ptr(),
                    0,
                    REG_DWORD,
                    &value as *const u32 as *const u8,
                    4,
                )
            };
        }

        pub fn get_str(&self, name: &str) -> Option<String> {
            let mut buf = vec![0u16; 256];
            let mut size = (buf.len() * 2) as u32;
            let rc = unsafe {
                RegGetValueW(
                    self.0,
                    std::ptr::null(),
                    wide(name).as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buf.as_mut_ptr() as *mut std::ffi::c_void,
                    &mut size,
                )
            };
            if rc != ERROR_SUCCESS {
                return None;
            }
            let len = (size as usize / 2).saturating_sub(1);
            Some(String::from_utf16_lossy(&buf[..len]))
        }

        pub fn delete_value(&self, name: &str) {
            unsafe { RegDeleteValueW(self.0, wide(name).as_ptr()) };
        }
    }

    pub fn delete_tree(path: &str) {
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(path).as_ptr()) };
    }
}

#[cfg(target_os = "windows")]
struct MenuNode {
    name: String,
    choice: Option<usize>,
    children: Vec<MenuNode>,
}

/// Rewrites the Explorer menu from the folder list (only when it changed).
#[cfg(target_os = "windows")]
pub fn refresh_explorer_menu(choices: &[crate::mailcraft::FolderChoice], recent: &[usize]) {
    use explorer_menu::*;
    use std::hash::{Hash, Hasher};

    let Ok(exe) = env::current_exe() else { return };
    let exe = exe.to_string_lossy().to_string();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (2u8, &exe, recent).hash(&mut h);
    for c in choices {
        (&c.account_id, &c.account_label, &c.folder_path, c.display_path()).hash(&mut h);
    }
    let hash = format!("{:016x}", h.finish());

    let Some(root) = create(ROOT) else { return };
    if root.get_str("MenuHash").as_deref() == Some(hash.as_str()) {
        return;
    }
    // Replace the old single-command entry and the previous tree.
    root.delete_value("");
    delete_tree(&format!(r"{}\command", ROOT));
    delete_tree(&format!(r"{}\shell", ROOT));
    root.set_str("MUIVerb", "CraftDrop");
    root.set_str("Icon", &format!("{},0", exe));
    root.set_str("SubCommands", "");

    // "&" marks a shortcut letter in menu text.
    let text = |s: &str| s.replace('&', "&&");
    let quote = |s: &str| s.replace('"', "");
    let send = |c: &crate::mailcraft::FolderChoice| {
        format!(
            "\"{}\" --quick --account \"{}\" --folder \"{}\" \"%1\"",
            exe,
            quote(&c.account_id),
            quote(&c.folder_path)
        )
    };
    let mut n = 0usize;
    let mut next = || {
        n += 1;
        format!("i{:04}", n)
    };
    let add = |parent: &str, key: &str, label: &str, flags: u32, command: Option<String>| -> String {
        let path = format!(r"{}\{}", parent, key);
        if let Some(k) = create(&path) {
            k.set_str("MUIVerb", &text(label));
            if flags != 0 {
                k.set_dword("CommandFlags", flags);
            }
            match command {
                Some(cmd) => {
                    if let Some(c) = create(&format!(r"{}\command", path)) {
                        c.set_str("", &cmd);
                    }
                }
                None => k.set_str("SubCommands", ""),
            }
        }
        format!(r"{}\shell", path)
    };

    let top = format!(r"{}\shell", ROOT);
    let recent: Vec<usize> = recent.iter().copied().filter(|&i| i < choices.len()).take(5).collect();
    for (pos, &i) in recent.iter().enumerate() {
        let c = &choices[i];
        let flags = if pos + 1 == recent.len() { SEPARATOR_AFTER } else { 0 };
        add(&top, &next(), &format!("{}  —  {}", c.display_path(), c.account_label), flags, Some(send(c)));
    }

    fn insert(nodes: &mut Vec<MenuNode>, segs: &[&str], idx: usize) {
        let Some((first, rest)) = segs.split_first() else { return };
        let pos = match nodes.iter().position(|x| x.name == *first) {
            Some(p) => p,
            None => {
                nodes.push(MenuNode { name: first.to_string(), choice: None, children: Vec::new() });
                nodes.len() - 1
            }
        };
        if rest.is_empty() {
            nodes[pos].choice = Some(idx);
        } else {
            insert(&mut nodes[pos].children, rest, idx);
        }
    }

    // (account id, label, folder tree) in the order of `choices`.
    let mut accounts: Vec<(String, String, Vec<MenuNode>)> = Vec::new();
    for (i, c) in choices.iter().enumerate() {
        let pos = match accounts.iter().position(|(id, _, _)| *id == c.account_id) {
            Some(p) => p,
            None => {
                let label = format!("{}  ·  {}", c.account_label, c.protocol.badge());
                accounts.push((c.account_id.clone(), label, Vec::new()));
                accounts.len() - 1
            }
        };
        let segs: Vec<&str> = c.display_path().split('/').filter(|s| !s.is_empty()).collect();
        insert(&mut accounts[pos].2, &segs, i);
    }

    fn write_nodes(
        parent: &str,
        nodes: &[MenuNode],
        choices: &[crate::mailcraft::FolderChoice],
        next: &mut dyn FnMut() -> String,
        add: &dyn Fn(&str, &str, &str, u32, Option<String>) -> String,
        send: &dyn Fn(&crate::mailcraft::FolderChoice) -> String,
    ) {
        for node in nodes {
            match (node.children.is_empty(), node.choice) {
                (true, Some(c)) => {
                    add(parent, &next(), &node.name, 0, Some(send(&choices[c])));
                }
                (true, None) => {}
                (false, choice) => {
                    let sub = add(parent, &next(), &node.name, 0, None);
                    if let Some(c) = choice {
                        add(
                            &sub,
                            &next(),
                            &format!("“{}” klasörüne aktar", node.name),
                            SEPARATOR_AFTER,
                            Some(send(&choices[c])),
                        );
                    }
                    write_nodes(&sub, &node.children, choices, next, add, send);
                }
            }
        }
    }

    for (_, label, nodes) in &accounts {
        let sub = add(&top, &next(), label, 0, None);
        write_nodes(&sub, nodes, choices, &mut next, &add, &send);
    }
    add(
        &top,
        &next(),
        "Başka klasör seç…",
        if choices.is_empty() { 0 } else { SEPARATOR_BEFORE },
        Some(format!("\"{}\" --quick \"%1\"", exe)),
    );
    root.set_str("MenuHash", &hash);
    crate::logger::info(&format!("Sağ tık menüsü yazıldı ({} klasör).", choices.len()));
}
