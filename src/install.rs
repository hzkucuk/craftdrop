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
nohup "$BIN" "$@" &gt;/dev/null 2&gt;&amp;1 &amp;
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

    // 2. Direct right-click context menu entry (HKCU — no admin privileges required)
    let cmd_val = format!("\"{}\" \"%1\"", target_bin.to_string_lossy());
    let _ = hidden_command("reg")
        .args([
            "add",
            r"HKCU\Software\Classes\*\shell\CraftDrop",
            "/ve",
            "/d",
            "CraftDrop — MailCraft Klasörüne Aktar",
            "/f",
        ])
        .status();
    let _ = hidden_command("reg")
        .args([
            "add",
            r"HKCU\Software\Classes\*\shell\CraftDrop\command",
            "/ve",
            "/d",
            &cmd_val,
            "/f",
        ])
        .status();

    Ok(format!(
        "Windows kurulumu tamamlandı!\n- Program: {}\n- Çoklu dosya için: Sağ Tık > Gönder (Send to) > CraftDrop (MailCraft)\n- Tek dosya için: Sağ Tık > CraftDrop — MailCraft Klasörüne Aktar",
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
    let _ = hidden_command("reg")
        .args(["delete", r"HKCU\Software\Classes\*\shell\CraftDrop", "/f"])
        .status();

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
