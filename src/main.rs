#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod drag_watch;
mod eml;
mod gui;
mod install;
mod logger;
mod mailcraft;
mod quickmenu;
mod settings;
mod updater;

use clap::{Parser, Subcommand};
use eml::{build_eml_files, BundleMode};
use mailcraft::{
    build_folder_choices, find_mailcraft_cli, save_last_choice, schedule_temp_cleanup, McpClient,
};
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use uuid::Uuid;

#[derive(Parser, Debug)]
#[command(
    name = "craftdrop",
    version,
    about = "Drop PDFs and files directly into MailCraft folders (POP, IMAP, JMAP, Exchange, Local) without sending emails."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Files to drop into a MailCraft folder (opens folder picker GUI unless --account and --folder are provided)
    #[arg(value_name = "FILE")]
    files: Vec<PathBuf>,

    /// Target account ID or email (enables headless CLI mode when paired with --folder)
    #[arg(short, long)]
    account: Option<String>,

    /// Target folder path (e.g., "Faturalar" or "Inbox/Projects")
    #[arg(short, long)]
    folder: Option<String>,

    /// Combine all selected files into a single record with multiple attachments
    #[arg(short, long)]
    combined: bool,

    /// Custom subject when using --combined
    #[arg(short, long)]
    subject: Option<String>,

    /// Start minimized in the menu bar / system tray (used for Start at Login)
    #[arg(long)]
    tray: bool,

    /// With --account and --folder: show a small progress window instead of
    /// printing (used by the right-click menu)
    #[arg(long, hide = true)]
    quick: bool,

    /// Pop the account → folder menu up at the mouse for FILEs (used by the
    /// Quick Action and the Windows right-click entry)
    #[arg(long, hide = true)]
    menu: bool,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// List MailCraft accounts and folders with auto-detected protocols (POP, IMAP, etc.)
    Accounts,
    /// Install OS right-click integration (macOS Finder Quick Action / Windows SendTo & Context Menu)
    Install,
    /// Remove OS right-click integration
    Uninstall,
    /// Check GitHub for a newer release and install it
    Update {
        /// Only check, do not download
        #[arg(long)]
        check: bool,
        /// Download and verify the installer, but do not install it
        #[arg(long)]
        verify_only: bool,
    },
}

fn main() -> ExitCode {
    logger::init_panic_hook();

    // macOS LaunchServices may pass a `-psn_...` argument when double-clicking CraftDrop.app
    let filtered_args: Vec<String> = std::env::args()
        .filter(|a| !a.starts_with("-psn_"))
        .collect();
    logger::info(&format!("CraftDrop v{} başlatıldı. args={:?}", env!("CARGO_PKG_VERSION"), filtered_args));
    let cli = Cli::parse_from(filtered_args);

    match cli.command {
        Some(Commands::Install) => match install::install() {
            Ok(msg) => {
                println!("{}", msg);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Hata: {}", e);
                ExitCode::FAILURE
            }
        },
        Some(Commands::Uninstall) => match install::uninstall() {
            Ok(msg) => {
                println!("{}", msg);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Hata: {}", e);
                ExitCode::FAILURE
            }
        },
        Some(Commands::Accounts) => run_list_accounts(),
        Some(Commands::Update { check, verify_only }) => run_update_cli(check, verify_only),
        None => run_drop(cli),
    }
}

fn run_update_cli(check_only: bool, verify_only: bool) -> ExitCode {
    println!("Yüklü sürüm: v{}", updater::current_version());
    let info = match updater::check_latest() {
        Ok(Some(info)) => info,
        Ok(None) => {
            println!("En güncel sürümü kullanıyorsunuz.");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("Hata: {}", e);
            return ExitCode::FAILURE;
        }
    };
    println!(
        "Yeni sürüm bulundu: {} ({}, {} bayt)",
        info.tag, info.asset_name, info.asset_size
    );
    if check_only {
        return ExitCode::SUCCESS;
    }

    println!("İndiriliyor ve doğrulanıyor...");
    let prepared = match updater::download(&info).and_then(|p| updater::prepare_install(&p)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Hata: {}", e);
            return ExitCode::FAILURE;
        }
    };

    if verify_only {
        println!(
            "İndirme ve imza doğrulaması başarılı: {}",
            prepared.installer.display()
        );
        updater::discard(&prepared);
        return ExitCode::SUCCESS;
    }

    match updater::launch_installer(&prepared) {
        Ok(()) => {
            println!("Kurulum başlatıldı; CraftDrop birkaç saniye içinde yeniden açılacak.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Hata: {}", e);
            ExitCode::FAILURE
        }
    }
}

fn run_list_accounts() -> ExitCode {
    let Some(cli_path) = find_mailcraft_cli() else {
        eprintln!("Hata: mailcraft-cli bulunamadı.");
        return ExitCode::FAILURE;
    };
    let mut client = match McpClient::connect(&cli_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Hata: {}", e);
            return ExitCode::FAILURE;
        }
    };
    match client.list_accounts() {
        Ok(accounts) => {
            for acc in &accounts {
                println!(
                    "[{}] {} (id: {})",
                    acc.protocol().badge(),
                    acc.display_name(),
                    acc.account
                );
                for f in &acc.folders {
                    println!("   └─ {}  (path: {}, {} öğe)", f.name, f.path, f.total);
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Hata: {}", e);
            ExitCode::FAILURE
        }
    }
}

fn run_drop(cli: Cli) -> ExitCode {
    let valid_files: Vec<PathBuf> = cli
        .files
        .into_iter()
        .filter(|p| p.is_file())
        .collect();

    if valid_files.is_empty() {
        // Started by the Finder extension: carry out what its menu asked for.
        if !cli.tray {
            let requests = quickmenu::take_pending_requests();
            if !requests.is_empty() {
                return run_menu_requests(requests);
            }
        }
        return match gui::run_setup_gui(cli.tray) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                logger::error(&format!("Setup GUI hatası: {}", e));
                eprintln!("Hata: {}", e);
                ExitCode::FAILURE
            }
        };
    }

    if cli.menu {
        return finish_gui(gui::run_menu_popup(valid_files));
    }

    // Headless CLI mode if --account and --folder are provided
    // From the Explorer menu: gather the files of one multi-selection first.
    if cli.quick {
        return match quickmenu::queue_and_collect(
            valid_files,
            cli.account.unwrap_or_default(),
            cli.folder.unwrap_or_default(),
        ) {
            Some(requests) if !requests.is_empty() => run_menu_requests(requests),
            _ => ExitCode::SUCCESS,
        };
    }

    if let (Some(acc_query), Some(folder_query)) = (cli.account, cli.folder) {
        return run_headless(valid_files, &acc_query, &folder_query, cli.combined, cli.subject);
    }

    // Native GUI mode
    match gui::run_gui(valid_files) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            logger::error(&format!("Drop GUI hatası: {}", e));
            eprintln!("Hata: {}", e);
            ExitCode::FAILURE
        }
    }
}

fn finish_gui(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            logger::error(&e);
            eprintln!("Hata: {}", e);
            ExitCode::FAILURE
        }
    }
}

/// Requests with a folder run in the small progress window; the files of
/// "choose another folder" requests open in the folder picker.
fn run_menu_requests(requests: Vec<quickmenu::DropRequest>) -> ExitCode {
    let (direct, pick): (Vec<_>, Vec<_>) = requests.into_iter().partition(|r| r.has_target());
    if !direct.is_empty() {
        // One job per folder, whatever the number of requests.
        let mut jobs: Vec<gui::QuickJob> = Vec::new();
        for r in direct {
            match jobs.iter_mut().find(|j| j.account == r.account && j.folder_path == r.path) {
                Some(j) => j.files.extend(r.files),
                None => jobs.push(gui::QuickJob { files: r.files, account: r.account, folder_path: r.path }),
            }
        }
        return finish_gui(gui::run_quick_drop(jobs));
    }
    let files: Vec<PathBuf> = pick.into_iter().flat_map(|r| r.files).collect();
    finish_gui(gui::run_gui(files))
}

fn run_headless(
    files: Vec<PathBuf>,
    account_query: &str,
    folder_query: &str,
    combined: bool,
    subject: Option<String>,
) -> ExitCode {
    let Some(cli_path) = find_mailcraft_cli() else {
        eprintln!("Hata: mailcraft-cli bulunamadı.");
        return ExitCode::FAILURE;
    };

    let mut client = match McpClient::connect(&cli_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Hata: {}", e);
            return ExitCode::FAILURE;
        }
    };

    let accounts = match client.list_accounts() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Hata: {}", e);
            return ExitCode::FAILURE;
        }
    };

    let choices = build_folder_choices(&accounts);
    let q_acc = account_query.to_lowercase();
    let q_folder = folder_query.to_lowercase();

    let Some(target) = choices.iter().find(|c| {
        (c.account_id.to_lowercase() == q_acc || c.email.to_lowercase() == q_acc)
            && (c.folder_path.to_lowercase() == q_folder
                || c.folder_name.to_lowercase() == q_folder)
    }) else {
        eprintln!(
            "Hata: Hesap '{}' içinde '{}' klasörü bulunamadı.",
            account_query, folder_query
        );
        return ExitCode::FAILURE;
    };

    let tmp_dir = std::env::temp_dir().join(format!("craftdrop_{}", Uuid::new_v4().simple()));
    if let Err(e) = fs::create_dir_all(&tmp_dir) {
        eprintln!("Hata: Geçici klasör oluşturulamadı: {}", e);
        return ExitCode::FAILURE;
    }

    let mode = if combined {
        BundleMode::Combined
    } else {
        BundleMode::Separate
    };

    let eml_paths = match build_eml_files(
        &files,
        mode,
        &target.email,
        subject.as_deref(),
        &tmp_dir,
    ) {
        Ok(p) => p,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp_dir);
            eprintln!("Hata: {}", e);
            return ExitCode::FAILURE;
        }
    };

    let res = client.add_to_folder(
        &target.account_id,
        &target.folder_path,
        &eml_paths,
        target.protocol,
    );
    schedule_temp_cleanup(&tmp_dir);

    match res {
        Ok(_) => {
            save_last_choice(&target.account_id, &target.folder_path);
            println!(
                "Başarılı: {} dosya → {} / {} [{}]",
                files.len(),
                target.account_label,
                target.display_path(),
                target.protocol.badge()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Hata: {}", e);
            ExitCode::FAILURE
        }
    }
}
