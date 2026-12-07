use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Pop,
    Imap,
    Jmap,
    Exchange,
    Local,
}

impl Protocol {
    pub fn badge(self) -> &'static str {
        match self {
            Protocol::Pop => "POP",
            Protocol::Imap => "IMAP",
            Protocol::Jmap => "JMAP",
            Protocol::Exchange => "Exchange",
            Protocol::Local => "Yerel",
        }
    }

    pub fn behavior_note(self) -> &'static str {
        match self {
            Protocol::Pop | Protocol::Local => {
                "Doğrudan yerel MailCraft klasörüne eklenir (mail gönderilmez)."
            }
            Protocol::Imap | Protocol::Jmap | Protocol::Exchange => {
                "Klasöre eklenir ve sunucuyla eşitlenir (mail gönderilmez)."
            }
        }
    }

    pub fn sort_rank(self) -> u8 {
        match self {
            Protocol::Pop => 0,
            Protocol::Local => 1,
            Protocol::Imap => 2,
            Protocol::Jmap => 3,
            Protocol::Exchange => 4,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct FolderInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub total: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccountInfo {
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub pop: Option<Value>,
    #[serde(default)]
    pub imap: Option<Value>,
    #[serde(default)]
    pub jmap: Option<Value>,
    #[serde(default)]
    pub ews: Option<Value>,
    #[serde(default)]
    pub graph: Option<Value>,
    #[serde(default)]
    pub folders: Vec<FolderInfo>,
}

impl AccountInfo {
    /// Auto-detect account protocol from MailCraft's account descriptor.
    pub fn protocol(&self) -> Protocol {
        if is_active_endpoint(&self.pop) {
            Protocol::Pop
        } else if is_active_endpoint(&self.ews) || is_active_endpoint(&self.graph) {
            Protocol::Exchange
        } else if is_active_endpoint(&self.jmap) {
            Protocol::Jmap
        } else if is_active_endpoint(&self.imap) {
            Protocol::Imap
        } else {
            Protocol::Local
        }
    }

    pub fn display_name(&self) -> String {
        if !self.email.is_empty() {
            self.email.clone()
        } else if !self.name.is_empty() {
            self.name.clone()
        } else {
            self.account.clone()
        }
    }
}

fn is_active_endpoint(v: &Option<Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            !trimmed.is_empty() && !trimmed.starts_with(":0")
        }
        Some(_) => true,
    }
}

#[derive(Debug, Clone)]
pub struct FolderChoice {
    pub account_id: String,
    pub account_label: String,
    pub email: String,
    pub protocol: Protocol,
    pub folder_path: String,
    pub folder_name: String,
    pub total: u64,
}

impl FolderChoice {
    pub fn display_path(&self) -> &str {
        if self.folder_path.contains('/') {
            &self.folder_path
        } else if !self.folder_name.is_empty() {
            &self.folder_name
        } else {
            &self.folder_path
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastChoice {
    pub account_id: String,
    pub folder_path: String,
}

fn last_choice_file() -> Option<PathBuf> {
    ProjectDirs::from("dev", "hzkucuk", "craftdrop")
        .map(|d| d.cache_dir().join("last_choice.json"))
}

pub fn load_last_choice() -> Option<LastChoice> {
    let path = last_choice_file()?;
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_last_choice(account_id: &str, folder_path: &str) {
    if let Some(path) = last_choice_file() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let payload = LastChoice {
            account_id: account_id.to_string(),
            folder_path: folder_path.to_string(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&payload) {
            let _ = fs::write(path, text);
        }
    }
}

/// Locate `mailcraft-cli` across macOS, Windows, and Linux.
pub fn find_mailcraft_cli() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("MAILCRAFT_CLI") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    let bin_name = if cfg!(windows) {
        "mailcraft-cli.exe"
    } else {
        "mailcraft-cli"
    };

    // Check PATH
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // Platform-specific default install locations
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = home_dir() {
        candidates.push(home.join(".local").join("bin").join(bin_name));
    }

    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/opt/homebrew/bin/mailcraft-cli"));
        candidates.push(PathBuf::from("/usr/local/bin/mailcraft-cli"));
        candidates.push(PathBuf::from(
            "/Applications/MailCraft.app/Contents/MacOS/mailcraft-cli",
        ));
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app) = env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(&local_app).join("MailCraft").join(bin_name));
            candidates.push(
                PathBuf::from(&local_app)
                    .join("Programs")
                    .join("MailCraft")
                    .join(bin_name),
            );
        }
        if let Ok(prog_files) = env::var("ProgramFiles") {
            candidates.push(PathBuf::from(prog_files).join("MailCraft").join(bin_name));
        }
    }

    candidates.into_iter().find(|p| p.is_file())
}

pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        env::var_os("USERPROFILE").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME").map(PathBuf::from)
    }
}

pub struct McpClient {
    cli_path: PathBuf,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpClient {
    pub fn connect(cli_path: &Path) -> Result<Self, String> {
        let mut cmd = Command::new(cli_path);
        cmd.arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("mailcraft-cli başlatılamadı: {}", e))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "mailcraft-cli stdin alınamadı".to_string())?;
        let stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| "mailcraft-cli stdout alınamadı".to_string())?,
        );

        let mut client = Self {
            cli_path: cli_path.to_path_buf(),
            child,
            stdin,
            stdout,
            next_id: 0,
        };
        client.initialize()?;
        Ok(client)
    }

    fn send(&mut self, value: &Value) -> Result<(), String> {
        let line = serde_json::to_string(value).map_err(|e| e.to_string())?;
        writeln!(self.stdin, "{}", line).map_err(|e| format!("MCP yazma hatası: {}", e))?;
        self.stdin
            .flush()
            .map_err(|e| format!("MCP flush hatası: {}", e))
    }

    fn recv_id(&mut self, target_id: u64) -> Result<Value, String> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("MCP okuma hatası: {}", e))?;
            if n == 0 {
                return Err("MailCraft MCP bağlantısı beklenmedik şekilde kapandı.".to_string());
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                if val.get("id").and_then(Value::as_u64) == Some(target_id) {
                    return Ok(val);
                }
            }
        }
    }

    fn initialize(&mut self) -> Result<(), String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "craftdrop", "version": env!("CARGO_PKG_VERSION") }
            }
        }))?;
        let _ = self.recv_id(id)?;
        self.send(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
    }

    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<(bool, String), String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": {
                "name": name,
                "arguments": arguments
            }
        }))?;
        let resp = self.recv_id(id)?;
        if let Some(err) = resp.get("error") {
            let msg = err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Bilinmeyen MCP hatası");
            return Ok((true, msg.to_string()));
        }
        let result = resp.get("result").cloned().unwrap_or(Value::Null);
        let is_err = result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let text = result
            .get("content")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|c| c.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        Ok((is_err, text))
    }

    /// Fetch accounts & folders from the live MailCraft window via MCP (or fallback to CLI JSON).
    pub fn list_accounts(&mut self) -> Result<Vec<AccountInfo>, String> {
        let (is_err, text) = self.call_tool("list_accounts", json!({}))?;
        if is_err {
            if text.contains("AI agents") || text.contains("doesn't let AI agents in") {
                return Err(
                    "MailCraft izni gerekli:\nMailCraft içinde şu ayarı bir kez açın:\n\n\
                     File › Options › AI agents › Let AI agents use MailCraft\n\n\
                     Ardından tekrar deneyin."
                        .to_string(),
                );
            }
            return Err(text);
        }

        if let Ok(list) = serde_json::from_str::<Vec<AccountInfo>>(&text) {
            return Ok(list);
        }
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            if let Some(arr) = val.get("accounts") {
                if let Ok(list) = serde_json::from_value::<Vec<AccountInfo>>(arr.clone()) {
                    return Ok(list);
                }
            }
        }

        // Fallback: `mailcraft-cli accounts` outputs exact JSON
        let mut cmd = Command::new(&self.cli_path);
        cmd.arg("accounts");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let s = String::from_utf8_lossy(&output.stdout);
                if let Ok(list) = serde_json::from_str::<Vec<AccountInfo>>(&s) {
                    return Ok(list);
                }
            }
        }

        Err("MailCraft hesapları okunamadı. MailCraft'ın açık olduğundan emin olun.".to_string())
    }

    /// Add `.eml` files directly into any POP, IMAP, JMAP, Exchange, or Local MailCraft folder.
    pub fn add_to_folder(
        &mut self,
        account_id: &str,
        folder_path: &str,
        eml_paths: &[PathBuf],
        protocol: Protocol,
    ) -> Result<String, String> {
        let paths: Vec<String> = eml_paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();

        let (is_err, text) = self.call_tool(
            "execute_command",
            json!({
                "command": "file.addToFolder",
                "params": {
                    "paths": paths,
                    "account": account_id,
                    "folder": folder_path
                }
            }),
        )?;

        if is_err {
            return Err(if text.is_empty() {
                "MailCraft klasöre ekleme sırasında hata verdi.".to_string()
            } else {
                text
            });
        }

        // For remote-synced accounts (IMAP/JMAP/Exchange), MailCraft queues the server upload
        // automatically inside the running app; for POP/Local it is written directly locally.
        let _ = protocol;
        Ok(text)
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn build_folder_choices(accounts: &[AccountInfo]) -> Vec<FolderChoice> {
    let mut sorted_accounts: Vec<&AccountInfo> = accounts.iter().collect();
    sorted_accounts.sort_by(|a, b| {
        a.protocol()
            .sort_rank()
            .cmp(&b.protocol().sort_rank())
            .then_with(|| a.display_name().to_lowercase().cmp(&b.display_name().to_lowercase()))
    });

    fn role_rank(role: &str) -> u8 {
        match role.to_lowercase().as_str() {
            "inbox" => 0,
            "other" | "" => 1,
            "archive" => 2,
            "sent" => 3,
            "drafts" => 4,
            "junk" => 5,
            "trash" => 6,
            _ => 1,
        }
    }

    let mut choices = Vec::new();
    for acc in sorted_accounts {
        let protocol = acc.protocol();
        let mut folders = acc.folders.clone();
        folders.sort_by(|a, b| {
            role_rank(&a.role)
                .cmp(&role_rank(&b.role))
                .then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase()))
        });

        for f in folders {
            let folder_path = if !f.path.is_empty() {
                f.path.clone()
            } else {
                f.name.clone()
            };
            if folder_path.is_empty() {
                continue;
            }
            choices.push(FolderChoice {
                account_id: acc.account.clone(),
                account_label: acc.display_name(),
                email: acc.email.clone(),
                protocol,
                folder_path,
                folder_name: f.name,
                total: f.total,
            });
        }
    }
    choices
}

/// Detached delayed cleanup so MailCraft's background worker has plenty of time to read large EMLs.
pub fn schedule_temp_cleanup(tmp_dir: &Path) {
    #[cfg(not(windows))]
    {
        let _ = Command::new("/bin/sh")
            .args(["-c", "sleep 30 && rm -rf \"$1\"", "_", &tmp_dir.to_string_lossy()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let cmd_str = format!(
            "timeout /t 30 /nobreak >NUL && rmdir /s /q \"{}\"",
            tmp_dir.to_string_lossy()
        );
        let _ = Command::new("cmd")
            .args(["/C", &cmd_str])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Show a lightweight native desktop notification when transfer succeeds.
pub fn notify_success(title: &str, body: &str) {
    #[cfg(target_os = "macos")]
    {
        let script = r#"
on run argv
    display notification (item 2 of argv) with title (item 1 of argv)
end run
"#;
        let _ = Command::new("osascript")
            .args(["-e", script, title, body])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (title, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pop_even_when_imap_has_port_zero_placeholder() {
        let acc: AccountInfo = serde_json::from_value(json!({
            "account": "a2",
            "email": "pop@example.com",
            "imap": ":0 (tls)",
            "pop": "pop.example.com:995 (tls)",
            "folders": []
        }))
        .unwrap();
        assert_eq!(acc.protocol(), Protocol::Pop);
    }

    #[test]
    fn detects_imap_and_local() {
        let imap_acc: AccountInfo = serde_json::from_value(json!({
            "account": "a1",
            "email": "imap@example.com",
            "imap": "imap.example.com:993 (tls)",
            "pop": null,
            "folders": []
        }))
        .unwrap();
        assert_eq!(imap_acc.protocol(), Protocol::Imap);

        let local_acc: AccountInfo = serde_json::from_value(json!({
            "account": "a3",
            "email": "",
            "name": "Arşiv",
            "imap": ":0 (tls)",
            "pop": null,
            "folders": []
        }))
        .unwrap();
        assert_eq!(local_acc.protocol(), Protocol::Local);
    }
}
