# Usage & CLI Reference

## 1. How CraftDrop Handles Different Account Types

CraftDrop automatically detects the protocol of each account configured in MailCraft:

| Badge | Protocol | Behavior |
|-------|----------|----------|
| `POP` | POP3 | Adds the file(s) directly to your local MailCraft folder. Completely offline; nothing is sent to any mail server. |
| `Yerel` | Local `.mailcraft` / `.pst` | Adds the file(s) directly to the local data file folder. |
| `IMAP` | IMAP4 | Adds the file(s) to the folder via MailCraft's engine, which syncs the item to your IMAP server so it appears on all devices. No email is sent. |
| `JMAP` | JMAP | Adds the file(s) to the folder and syncs via JMAP. No email is sent. |
| `Exchange` | EWS / Microsoft Graph | Adds the file(s) to the folder and syncs with Exchange. No email is sent. |

---

## 2. GUI Mode (Right-Click or `craftdrop <files...>`)

When you select one or more files and launch CraftDrop:

1. **Selected Files Panel:** Shows file count, total size, and each filename. Click `×` next to any file to remove it before transferring.
2. **Multi-File Mode** *(shown when 2+ files are selected)*:
   - **Ayrı kayıtlar (Separate items):** Creates one entry per file in the target folder, each titled with its filename (e.g., `Invoice_2026.pdf`).
   - **Tek kayıt (Combined item):** Creates a single entry with all selected files attached, with an editable **Kayıt başlığı (Subject)** field.
3. **Instant Folder Search:** Start typing immediately to filter by folder name, account email, or protocol (e.g., type `pop`, `imap`, or `faturalar`).
4. **Last Folder Memory:** Your most recently used folder is automatically pre-selected the next time you open CraftDrop.
5. **Keyboard Shortcuts:**
   - `Enter` (or double-click a folder): Transfer immediately and close.
   - `Esc`: Cancel and close.

---

## 3. CLI Reference

```text
Usage: craftdrop [OPTIONS] [FILE]... [COMMAND]

Commands:
  accounts   List MailCraft accounts and folders with auto-detected protocols
  install    Install OS right-click integration (macOS Quick Action / Windows SendTo & Context Menu)
  uninstall  Remove OS right-click integration
  help       Print this message or the help of the given subcommand(s)

Arguments:
  [FILE]...  Files to drop into a MailCraft folder

Options:
  -a, --account <ACCOUNT>  Target account ID or email (enables headless mode with --folder)
  -f, --folder <FOLDER>    Target folder path (e.g., "Faturalar" or "Inbox/Projects")
  -c, --combined           Combine all selected files into a single record with multiple attachments
  -s, --subject <SUBJECT>  Custom subject when using --combined
  -h, --help               Print help
  -V, --version            Print version
```

### Automation Examples

```bash
# 1. Inspect available accounts and exact folder paths
craftdrop accounts

# 2. Archive all PDFs in a directory as separate entries into a POP folder
craftdrop --account "pop@example.com" --folder "Faturalar/2026" ~/Downloads/*.pdf

# 3. Bundle a contract and its annexes into a single entry
craftdrop \
  --account "work@example.com" \
  --folder "Contracts" \
  --combined \
  --subject "Acme Corp — Signed Contract Package" \
  contract.pdf annex_a.pdf annex_b.xlsx
```
