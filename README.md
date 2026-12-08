# CraftDrop

[![CI](https://github.com/hzkucuk/craftdrop/actions/workflows/ci.yml/badge.svg)](https://github.com/hzkucuk/craftdrop/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

> **🇹🇷 Türkçe dokümantasyon için:** [README.tr.md](README.tr.md)

**CraftDrop** is a lightweight, cross-platform (macOS & Windows) desktop and CLI tool written in Rust that lets you drop PDFs and any other files **directly into [MailCraft](https://mailcraft.dev/) folders without sending an email**.

It brings classic Microsoft Outlook's *"drag a file straight into a mail folder"* workflow to MailCraft — with full support for **POP, IMAP, JMAP, Exchange, and Local `.mailcraft` archives**.

---

## Features

- **Automatic Protocol Detection:** Inspects your MailCraft accounts and labels each folder with its protocol badge (`POP`, `IMAP`, `JMAP`, `Exchange`, `Local`):
  - **POP & Local:** Writes directly into your local MailCraft folder — completely offline, no email sent.
  - **IMAP, JMAP & Exchange:** Adds the file into the folder and lets MailCraft sync it with your mail server — no email sent.
- **Multi-File Support:** Select multiple PDFs or documents at once and choose:
  - **Separate items** (each file becomes its own entry named after the file), or
  - **Single combined item** (custom subject with all selected files attached).
- **Account & Folder Tree View + Recent Paths:** Collapsible account/folder hierarchy with instant search, decoded UTF-8 folder names, and a **Recent Folders** quick-pick list (remembers your last 8 used paths).
- **Menu Bar / System Tray & Start at Login:** Optional menu bar / system tray icon with native multi-file picker, window drag-and-drop, Start at Login toggle, and built-in diagnostic log viewer. On Windows, left-click the tray icon to open the window and right-click it for the menu.
- **Hover Drop Shelf (macOS):** While you drag a file over MailCraft, Thunderbird, or Outlook, a small floating drop area appears next to the cursor; drop the file there to file it into a MailCraft folder or hand it to that mail client. Can be turned off in Settings.
- **Automatic Updates:** CraftDrop checks GitHub Releases in the background and offers a one-click update from Settings or the menu bar. On macOS the download is accepted only if it is signed by the expected Developer ID. Command line: `craftdrop update` (`--check` to only check).
- **One-Command OS Right-Click Integration:**
  - **macOS:** Finder **Right-Click › CraftDrop › account › folder** (opens on hover) and **Right-Click › Quick Actions › CraftDrop** (the same menu at the mouse).
  - **Windows:** Explorer **Right-Click › CraftDrop › account › folder** (multiple files too, no admin rights required) and **Right-Click › Send to › CraftDrop (MailCraft)**.
- **Full UTF-8 / International Filename Support:** RFC 2047 / RFC 5987 MIME encoding and Unicode NFC normalization keep non-ASCII filenames intact across macOS and Windows.
- **Headless CLI Mode:** Scriptable flags for batch archiving and automation.

---

## How It Works

```mermaid
flowchart LR
    A["Finder / Explorer<br/>(Select 1 or more files)"] --> B["CraftDrop<br/>(Searchable Folder Picker)"]
    B --> C["Wrap file(s) in temp .eml<br/>(RFC 5322 / UTF-8 MIME)"]
    C --> D["MailCraft MCP<br/>(file.addToFolder)"]
    D --> E["POP / Local Folder<br/>(Stored locally, offline)"]
    D --> F["IMAP / JMAP / Exchange<br/>(Added & synced to server)"]
```

No SMTP connection is ever opened and no email is ever sent. Temporary `.eml` files are automatically cleaned up in the background after MailCraft ingests them.

---

## Quick Start

### 1. Prerequisite: Enable MailCraft AI Agents Access (One-Time)

CraftDrop communicates with your running MailCraft window through `mailcraft-cli`.

1. Make sure **[MailCraft](https://mailcraft.dev/)** and `mailcraft-cli` are installed.
2. Open MailCraft and enable:
   > **File › Options › AI agents › Let AI agents use MailCraft**

### 2. Download & Install (Recommended)

Download the latest installer from **[GitHub Releases](https://github.com/hzkucuk/craftdrop/releases/latest)**:

- **macOS (`CraftDrop-*-macos-arm64.dmg`):**
  1. Open the `.dmg` file and drag **CraftDrop.app** into **Applications**.
  2. Open **CraftDrop** from Applications and click **"Sağ Tık Menüsünü Kur"** (installs the Finder Quick Action in one click).
  *(Note: Since the app is not Apple-notarized yet, right-click `CraftDrop.app` → **Open** on first launch if macOS Gatekeeper asks.)*
- **Windows (`CraftDrop-Setup-*-x86_64.exe`):**
  1. Double-click the Setup `.exe` installer (no admin rights required; supports Turkish & English).
  2. It automatically installs CraftDrop and registers both **Right-Click › Send to › CraftDrop (MailCraft)** (multi-file) and **Right-Click › CraftDrop** (single file).

### Alternative: Build from Source

Requires [Rust (cargo)](https://rustup.rs/).

#### macOS
```bash
git clone https://github.com/hzkucuk/craftdrop.git
cd craftdrop
cargo build --release
./target/release/craftdrop install
```

#### Windows (PowerShell)
```powershell
git clone https://github.com/hzkucuk/craftdrop.git
cd craftdrop
cargo build --release
.\target\release\craftdrop.exe install
```

> 📖 For detailed installation steps, Finder/Explorer tips, custom `mailcraft-cli` paths, and troubleshooting, see **[docs/INSTALL.md](docs/INSTALL.md)**.

---

## Usage

### Right-Click Menu
The menu lists recently used folders first, then each account with its folder tree; clicking a folder sends the files and a small card shows the result, then closes itself. **Başka klasör seç…** opens the full window. The folder list refreshes every 10 minutes while CraftDrop runs and after every transfer.

- **macOS:** Select one or more files in Finder → **Right-Click › CraftDrop**. The Finder extension is turned on at first launch (it can be turned off in System Settings › General › Login Items & Extensions).
  - In **Desktop** and **Documents** synced with iCloud Drive, macOS does not allow this menu; there **Right-Click › Quick Actions › CraftDrop** opens the same menu at the mouse.
- **Windows:** Select files in Explorer → **Right-Click › CraftDrop** (on Windows 11 under **Show more options**). **Right-Click › Send to › CraftDrop (MailCraft)** opens the full window.

### Command Line (CLI)

```bash
# Open the searchable folder picker GUI for selected files
craftdrop invoice1.pdf invoice2.pdf

# List all MailCraft accounts & folders with detected protocols
craftdrop accounts

# Headless mode: drop directly into a specific folder without opening the GUI
craftdrop --account "user@example.com" --folder "Invoices" invoice1.pdf invoice2.pdf

# Headless mode: combine multiple files into a single entry with a custom subject
craftdrop --account "user@example.com" --folder "Invoices" --combined --subject "January Receipts" *.pdf
```

> 📖 See **[docs/USAGE.md](docs/USAGE.md)** for keyboard shortcuts, protocol details, and automation examples.

---

## Uninstall

```bash
craftdrop uninstall
```

This removes the macOS Finder Quick Action (`~/Library/Services/CraftDrop — MailCraft Klasörüne Aktar.workflow`) or the Windows `SendTo` shortcut and `HKCU` registry entry cleanly.

---

## Documentation

- [Installation & Troubleshooting Guide](docs/INSTALL.md)
- [Usage & CLI Reference](docs/USAGE.md)
- [Türkçe README](README.tr.md)

## License

[MIT](LICENSE)
