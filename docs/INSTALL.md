# Installation & Troubleshooting Guide

This guide walks you through installing **CraftDrop** on **macOS** and **Windows**, enabling the required MailCraft permission, and fixing common setup issues.

---

## 1. Prerequisites

1. **MailCraft Desktop App** (installed and running when you drop files).
2. **`mailcraft-cli`** (MailCraft's companion CLI binary).
   - CraftDrop automatically searches for `mailcraft-cli` in:
     - `MAILCRAFT_CLI` environment variable (if set)
     - System `PATH`
     - **macOS:** `~/.local/bin/mailcraft-cli`, `/opt/homebrew/bin/mailcraft-cli`, `/usr/local/bin/mailcraft-cli`, `/Applications/MailCraft.app/Contents/MacOS/mailcraft-cli`
     - **Windows:** `%USERPROFILE%\.local\bin\mailcraft-cli.exe`, `%LOCALAPPDATA%\MailCraft\mailcraft-cli.exe`, `%LOCALAPPDATA%\Programs\MailCraft\mailcraft-cli.exe`, `%ProgramFiles%\MailCraft\mailcraft-cli.exe`
3. **Enable MailCraft AI Agents Access (one-time):**
   - Open **MailCraft**
   - Go to **File › Options › AI agents**
   - Turn on **Let AI agents use MailCraft**
   - *(Why? CraftDrop talks to the live MailCraft window over its local MCP bridge so that POP, IMAP, JMAP, Exchange, and local folders are updated immediately without database lock conflicts.)*

---

## 2. Installing on macOS

### Option A: DMG Installer (Recommended)
1. Download `CraftDrop-*-macos-arm64.dmg` from **[GitHub Releases](https://github.com/hzkucuk/craftdrop/releases/latest)**.
2. Open the `.dmg` and drag **CraftDrop.app** to **Applications**.
3. Open **CraftDrop** from Applications *(right-click → Open on first launch if macOS Gatekeeper prompts)* and click **"Sağ Tık Menüsünü Kur"**.

### Option B: Build from Source
Make sure Rust is installed (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`), then run:

```bash
git clone https://github.com/hzkucuk/craftdrop.git
cd craftdrop
cargo build --release
./target/release/craftdrop install
```

### What `craftdrop install` does on macOS
1. Copies the binary to `~/.local/bin/craftdrop`.
2. Creates a native Finder Quick Action bundle at:
   `~/Library/Services/CraftDrop — MailCraft Klasörüne Aktar.workflow`
3. Refreshes macOS Services cache (`pbs -flush`).

### If the Quick Action doesn't appear in Finder right away
1. Open **System Settings › General › Login Items & Extensions › Extensions › Finder** (or on older macOS: **System Settings › Privacy & Security › Extensions › Finder**).
2. Make sure **CraftDrop — MailCraft Klasörüne Aktar** is checked.
3. Select one or more **files** (not folders) in Finder, right-click, and open **Quick Actions (Hızlı İşlemler)**.

### Uninstalling on macOS
```bash
~/.local/bin/craftdrop uninstall
rm -f ~/.local/bin/craftdrop
```

---

## 3. Installing on Windows

### Option A: Windows Setup Installer (Recommended)
1. Download `CraftDrop-Setup-*-x86_64.exe` from **[GitHub Releases](https://github.com/hzkucuk/craftdrop/releases/latest)**.
2. Run the installer (no administrator privileges required; supports Turkish & English).
3. It automatically installs CraftDrop, registers **Send to › CraftDrop (MailCraft)** (multi-file) and the right-click context menu, and registers a standard entry in Windows **Installed Apps** for easy uninstallation.

### Option B: Build from Source
Install [Rust for Windows](https://rustup.rs/) (with Visual Studio C++ Build Tools), then in PowerShell:

```powershell
git clone https://github.com/hzkucuk/craftdrop.git
cd craftdrop
cargo build --release
.\target\release\craftdrop.exe install
```

### What `craftdrop.exe install` does on Windows
*(No administrator privileges required — everything is installed per-user.)*

1. Copies `craftdrop.exe` to `%LOCALAPPDATA%\CraftDrop\craftdrop.exe`.
2. Creates a **SendTo** shortcut at:
   `%APPDATA%\Microsoft\Windows\SendTo\CraftDrop (MailCraft).lnk`
   - **Use this for multiple files:** Select any number of PDFs/files → Right-click → **Send to › CraftDrop (MailCraft)**. Windows passes all selected files into a single CraftDrop window.
3. Adds a direct context menu item under `HKCU\Software\Classes\*\shell\CraftDrop`:
   - **Use this for a single file:** Right-click a file → **CraftDrop — MailCraft Klasörüne Aktar** (on Windows 11, click *Show more options* or press `Shift + F10`).

### Uninstalling on Windows
```powershell
& "$env:LOCALAPPDATA\CraftDrop\craftdrop.exe" uninstall
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\CraftDrop"
```

---

## 4. Troubleshooting

### "MailCraft izni gerekli / MailCraft doesn't let AI agents in"
- Open MailCraft → **File › Options › AI agents** → enable **Let AI agents use MailCraft**.
- Click **Tekrar Dene (Retry)** inside the CraftDrop window.

### "mailcraft-cli bulunamadı / mailcraft-cli not found"
- Ensure `mailcraft-cli` is in your `PATH` or `~/.local/bin/`, or set the `MAILCRAFT_CLI` environment variable to its full path.

### "Klasör bulunamadı / No folders found"
- Make sure the MailCraft desktop app is currently open and at least one account (POP, IMAP, JMAP, Exchange, or local `.mailcraft` data file) is configured.

### Testing your setup from the terminal
Run:
```bash
craftdrop accounts
```
You should see a list of your MailCraft accounts with their detected protocol badges (`[POP]`, `[IMAP]`, `[JMAP]`, `[Exchange]`, `[Yerel]`) and folders.
