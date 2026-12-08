use crate::drag_watch::{dispatch_to_external_client, DragWatcher, HoverTarget};
use crate::eml::{build_eml_files, normalize_filename, BundleMode};
use crate::logger;
use crate::settings::Settings;
use crate::updater::{self, PreparedUpdate, UpdateInfo};
use std::sync::mpsc;
use crate::mailcraft::{
    build_folder_choices, find_mailcraft_cli, load_recent_choices, notify_success,
    save_last_choice, schedule_temp_cleanup, FolderChoice, McpClient, Protocol,
};
use eframe::egui;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
#[cfg(target_os = "windows")]
use tray_icon::TrayIconEvent;
use tray_icon::{Icon as TrayIconImage, TrayIcon, TrayIconBuilder};
use uuid::Uuid;

// Curated dark slate palette (Raycast / Linear inspired)
const BG_CANVAS: egui::Color32 = egui::Color32::from_rgb(17, 19, 24);
const BG_CARD: egui::Color32 = egui::Color32::from_rgb(24, 27, 34);
const BG_ELEVATED: egui::Color32 = egui::Color32::from_rgb(31, 35, 44);
const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(44, 50, 62);
const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(238, 242, 248);
const TEXT_SECONDARY: egui::Color32 = egui::Color32::from_rgb(156, 166, 184);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(108, 118, 136);
const ACCENT_BLUE: egui::Color32 = egui::Color32::from_rgb(59, 130, 246);
const ACCENT_BLUE_DARK: egui::Color32 = egui::Color32::from_rgb(37, 99, 235);
const SUCCESS_GREEN: egui::Color32 = egui::Color32::from_rgb(34, 197, 94);
const WARN_AMBER: egui::Color32 = egui::Color32::from_rgb(245, 158, 11);
const ERROR_RED: egui::Color32 = egui::Color32::from_rgb(239, 68, 68);

fn apply_pro_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    for (_text_style, font_id) in style.text_styles.iter_mut() {
        font_id.family = egui::FontFamily::Monospace;
    }
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::monospace(16.0),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::monospace(12.5),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::monospace(12.0),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::monospace(11.0),
    );

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CANVAS;
    visuals.extreme_bg_color = egui::Color32::from_rgb(14, 16, 20);
    visuals.faint_bg_color = BG_CARD;
    visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(37, 99, 235, 110);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT_BLUE);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.rounding = egui::Rounding::same(6.0);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = egui::Rounding::same(6.0);

    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(42, 48, 60);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(75, 85, 105));
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    visuals.widgets.hovered.rounding = egui::Rounding::same(6.0);

    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(51, 58, 72);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT_BLUE);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    visuals.widgets.active.rounding = egui::Rounding::same(6.0);

    style.visuals = visuals;
    ctx.set_style(style);
}

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
}

/// macOS: keeps CraftDrop out of the Dock (winit would otherwise make it a
/// regular app, overriding LSUIElement); only the menu bar icon shows.
fn agent_app_hook() -> Option<eframe::EventLoopBuilderHook> {
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        Some(Box::new(|b| {
            b.with_activation_policy(ActivationPolicy::Accessory);
        }))
    }
    #[cfg(not(target_os = "macos"))]
    None
}

pub fn run_gui(files: Vec<PathBuf>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: with_app_icon(
            egui::ViewportBuilder::default()
                .with_title("CraftDrop — MailCraft Klasörüne Aktar")
                .with_inner_size([640.0, 620.0])
                .with_min_inner_size([500.0, 460.0]),
        ),
        event_loop_builder: agent_app_hook(),
        ..Default::default()
    };

    eframe::run_native(
        "CraftDrop",
        options,
        Box::new(move |cc| {
            apply_pro_theme(&cc.egui_ctx);
            Ok(Box::new(CraftDropApp::new(files)))
        }),
    )
    .map_err(|e| format!("Arayüz başlatılamadı: {}", e))
}

struct FolderTreeNode {
    id: String,
    name: String,
    choice_idx: Option<usize>,
    total: u64,
    children: Vec<FolderTreeNode>,
}

struct AccountTree {
    account_id: String,
    account_label: String,
    protocol: Protocol,
    folder_count: usize,
    roots: Vec<FolderTreeNode>,
}

fn build_account_trees(
    choices: &[FolderChoice],
    allowed: Option<&HashSet<usize>>,
) -> Vec<AccountTree> {
    let mut accounts: Vec<AccountTree> = Vec::new();

    for (idx, c) in choices.iter().enumerate() {
        if let Some(set) = allowed {
            if !set.contains(&idx) {
                continue;
            }
        }
        let acc_pos = if let Some(pos) = accounts.iter().position(|a| a.account_id == c.account_id) {
            pos
        } else {
            accounts.push(AccountTree {
                account_id: c.account_id.clone(),
                account_label: c.account_label.clone(),
                protocol: c.protocol,
                folder_count: 0,
                roots: Vec::new(),
            });
            accounts.len() - 1
        };

        let acc = &mut accounts[acc_pos];
        acc.folder_count += 1;

        let segments: Vec<&str> = c
            .display_path()
            .split('/')
            .filter(|s| !s.is_empty())
            .collect();
        let segments = if segments.is_empty() {
            vec![c.folder_name.as_str()]
        } else {
            segments
        };

        insert_tree_path(&mut acc.roots, &c.account_id, "", &segments, idx, c.total);
    }

    accounts
}

fn insert_tree_path(
    nodes: &mut Vec<FolderTreeNode>,
    account_id: &str,
    prefix: &str,
    segments: &[&str],
    choice_idx: usize,
    total: u64,
) {
    let Some((&first, rest)) = segments.split_first() else {
        return;
    };
    let node_id = if prefix.is_empty() {
        format!("{}::{}", account_id, first)
    } else {
        format!("{}/{}", prefix, first)
    };

    let pos = if let Some(p) = nodes.iter().position(|n| n.name.eq_ignore_ascii_case(first)) {
        p
    } else {
        nodes.push(FolderTreeNode {
            id: node_id.clone(),
            name: first.to_string(),
            choice_idx: None,
            total: 0,
            children: Vec::new(),
        });
        nodes.len() - 1
    };

    if rest.is_empty() {
        nodes[pos].choice_idx = Some(choice_idx);
        nodes[pos].total = total;
    } else {
        insert_tree_path(
            &mut nodes[pos].children,
            account_id,
            &node_id,
            rest,
            choice_idx,
            total,
        );
    }
}

struct CraftDropApp {
    files: Vec<PathBuf>,
    choices: Vec<FolderChoice>,
    recent_indices: Vec<usize>,
    selected_idx: Option<usize>,
    expanded_nodes: HashSet<String>,
    search: String,
    mode: BundleMode,
    combined_subject: String,
    error_message: Option<String>,
    status_message: Option<String>,
    focus_search_once: bool,
    embedded_in_tray: bool,
    finished: bool,
}

impl CraftDropApp {
    fn new(files: Vec<PathBuf>) -> Self {
        let default_subject = match files.len() {
            0 => String::new(),
            1 => normalize_filename(&files[0]),
            n => format!("{} (+{} dosya)", normalize_filename(&files[0]), n - 1),
        };

        let mut app = Self {
            files,
            choices: Vec::new(),
            recent_indices: Vec::new(),
            selected_idx: None,
            expanded_nodes: HashSet::new(),
            search: String::new(),
            mode: BundleMode::Separate,
            combined_subject: default_subject,
            error_message: None,
            status_message: None,
            focus_search_once: true,
            embedded_in_tray: false,
            finished: false,
        };
        app.load_folders();
        app
    }

    fn expand_ancestors_for(&mut self, idx: usize) {
        if let Some(c) = self.choices.get(idx) {
            self.expanded_nodes.insert(format!("acc::{}", c.account_id));
            let mut prefix = String::new();
            for seg in c.display_path().split('/').filter(|s| !s.is_empty()) {
                prefix = if prefix.is_empty() {
                    format!("{}::{}", c.account_id, seg)
                } else {
                    format!("{}/{}", prefix, seg)
                };
                self.expanded_nodes.insert(prefix.clone());
            }
        }
    }

    fn expand_all_accounts(&mut self) {
        for i in 0..self.choices.len() {
            self.expand_ancestors_for(i);
        }
    }

    fn load_folders(&mut self) {
        self.error_message = None;
        self.choices.clear();
        self.selected_idx = None;

        let Some(cli_path) = find_mailcraft_cli() else {
            self.error_message = Some(
                "mailcraft-cli bulunamadı.\nMailCraft CLI kurulu olduğundan emin olun veya MAILCRAFT_CLI ortam değişkenini ayarlayın.".to_string(),
            );
            return;
        };

        let mut client = match McpClient::connect(&cli_path) {
            Ok(c) => c,
            Err(e) => {
                self.error_message = Some(e);
                return;
            }
        };

        match client.list_accounts() {
            Ok(accounts) => {
                self.choices = build_folder_choices(&accounts);
                if !self.choices.is_empty() {
                    crate::quickmenu::write_cache(&self.choices);
                }
                if self.choices.is_empty() {
                    self.error_message = Some(
                        "MailCraft içinde listelenecek klasör bulunamadı. MailCraft'ın açık olduğundan emin olun.".to_string(),
                    );
                    return;
                }

                self.recent_indices.clear();
                for rec in load_recent_choices() {
                    if let Some(pos) = self.choices.iter().position(|c| {
                        c.account_id == rec.account_id && c.folder_path == rec.folder_path
                    }) {
                        self.recent_indices.push(pos);
                    }
                }
                if let Some(&first_recent) = self.recent_indices.first() {
                    self.selected_idx = Some(first_recent);
                    self.expand_ancestors_for(first_recent);
                    return;
                }
                self.selected_idx = Some(0);
                self.expand_ancestors_for(0);
            }
            Err(e) => {
                self.error_message = Some(e);
            }
        }
    }

    fn transfer_selected(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.selected_idx else {
            self.error_message = Some("Lütfen bir hedef klasör seçin.".to_string());
            return;
        };
        let Some(target) = self.choices.get(idx).cloned() else {
            return;
        };
        if self.files.is_empty() {
            self.error_message = Some("Aktarılacak dosya kalmadı.".to_string());
            return;
        }

        let Some(cli_path) = find_mailcraft_cli() else {
            self.error_message = Some("mailcraft-cli bulunamadı.".to_string());
            return;
        };

        let tmp_dir = std::env::temp_dir().join(format!("craftdrop_{}", Uuid::new_v4().simple()));
        if let Err(e) = fs::create_dir_all(&tmp_dir) {
            self.error_message = Some(format!("Geçici klasör oluşturulamadı: {}", e));
            return;
        }

        let combined_subj = if self.mode == BundleMode::Combined {
            Some(self.combined_subject.as_str())
        } else {
            None
        };

        let eml_paths = match build_eml_files(
            &self.files,
            self.mode,
            &target.email,
            combined_subj,
            &tmp_dir,
        ) {
            Ok(p) => p,
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp_dir);
                self.error_message = Some(e);
                return;
            }
        };

        let result = McpClient::connect(&cli_path).and_then(|mut client| {
            client.add_to_folder(
                &target.account_id,
                &target.folder_path,
                &eml_paths,
                target.protocol,
            )
        });

        schedule_temp_cleanup(&tmp_dir);

        match result {
            Ok(_) => {
                save_last_choice(&target.account_id, &target.folder_path);
                let summary = if self.files.len() > 1 && self.mode == BundleMode::Combined {
                    format!(
                        "{} dosya (tek kayıt) → {} [{}]",
                        self.files.len(),
                        target.display_path(),
                        target.protocol.badge()
                    )
                } else {
                    format!(
                        "{} dosya → {} [{}]",
                        self.files.len(),
                        target.display_path(),
                        target.protocol.badge()
                    )
                };
                notify_success("CraftDrop — MailCraft", &summary);
                logger::info(&format!("Aktarım tamamlandı: {}", summary));
                self.status_message = Some(summary);
                if self.embedded_in_tray {
                    self.finished = true;
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => {
                logger::error(&format!("Aktarım hatası: {}", e));
                self.error_message = Some(e);
            }
        }
    }
}

fn protocol_color(proto: Protocol) -> egui::Color32 {
    match proto {
        Protocol::Pop => egui::Color32::from_rgb(217, 119, 6),      // amber
        Protocol::Imap => egui::Color32::from_rgb(37, 99, 235),     // blue
        Protocol::Jmap => egui::Color32::from_rgb(124, 58, 237),    // violet
        Protocol::Exchange => egui::Color32::from_rgb(13, 148, 136), // teal
        Protocol::Local => egui::Color32::from_rgb(75, 85, 99),     // slate
    }
}

fn ext_badge_color(ext: &str) -> egui::Color32 {
    match ext {
        "PDF" => egui::Color32::from_rgb(220, 38, 38),
        "XLS" | "XLSX" | "CSV" | "AAB" => egui::Color32::from_rgb(22, 163, 74),
        "DOC" | "DOCX" | "RTF" => egui::Color32::from_rgb(37, 99, 235),
        "PNG" | "JPG" | "JPEG" | "WEBP" => egui::Color32::from_rgb(147, 51, 234),
        "ZIP" | "RAR" | "7Z" | "DMG" => egui::Color32::from_rgb(202, 138, 4),
        _ => egui::Color32::from_rgb(71, 85, 105),
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn format_total_size(files: &[PathBuf]) -> String {
    let total: u64 = files
        .iter()
        .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
        .sum();
    format_bytes(total)
}

fn file_ext_upper(path: &Path) -> String {
    path.extension()
        .map(|s| s.to_string_lossy().to_uppercase())
        .filter(|s| !s.is_empty() && s.len() <= 5)
        .unwrap_or_else(|| "FILE".to_string())
}

impl eframe::App for CraftDropApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .filter(|p| p.is_file())
                .collect()
        });
        for p in dropped {
            if !self.files.contains(&p) {
                self.files.push(p);
            }
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.embedded_in_tray {
                self.finished = true;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }

        let enter_pressed = ctx.input(|i| i.key_pressed(egui::Key::Enter));

        // Bottom Action Footer with Target Breadcrumb
        egui::TopBottomPanel::bottom("bottom_bar")
            .frame(
                egui::Frame::none()
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                if let Some(idx) = self.selected_idx {
                    if let Some(target) = self.choices.get(idx) {
                        ui.horizontal(|ui| {
                            let badge = egui::RichText::new(format!(" {} ", target.protocol.badge()))
                                .size(10.5)
                                .strong()
                                .color(egui::Color32::WHITE)
                                .background_color(protocol_color(target.protocol));
                            ui.label(badge);
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} › {}",
                                    target.account_label,
                                    target.display_path()
                                ))
                                .size(11.5)
                                .color(TEXT_PRIMARY),
                            );
                        });
                        ui.label(
                            egui::RichText::new(target.protocol.behavior_note())
                                .size(10.5)
                                .color(TEXT_MUTED),
                        );
                        ui.add_space(6.0);
                    }
                }

                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new("İptal (Esc)").min_size(egui::vec2(96.0, 30.0)))
                        .clicked()
                    {
                        if self.embedded_in_tray {
                            self.finished = true;
                        } else {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_send = !self.files.is_empty() && self.selected_idx.is_some();
                        let primary_btn = egui::Button::new(
                            egui::RichText::new("Klasöre Aktar  ↵")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(if can_send {
                            ACCENT_BLUE_DARK
                        } else {
                            BG_ELEVATED
                        })
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if can_send { ACCENT_BLUE } else { BORDER_SUBTLE },
                        ))
                        .min_size(egui::vec2(160.0, 30.0));

                        if ui.add_enabled(can_send, primary_btn).clicked()
                            || (enter_pressed && can_send)
                        {
                            self.transfer_selected(ctx);
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_CANVAS)
                    .inner_margin(egui::Margin::symmetric(14.0, 12.0)),
            )
            .show(ctx, |ui| {
                // 1. Selected Files Card
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("SEÇİLEN DOSYALAR")
                                .size(11.0)
                                .strong()
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                " {} dosya • {} ",
                                self.files.len(),
                                format_total_size(&self.files)
                            ))
                            .size(10.5)
                            .color(TEXT_PRIMARY)
                            .background_color(BG_ELEVATED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new("+ Ekle").small())
                                .on_hover_text("Başka dosyalar ekle")
                                .clicked()
                            {
                                if let Some(more) = rfd::FileDialog::new().pick_files() {
                                    for p in more {
                                        if p.is_file() && !self.files.contains(&p) {
                                            self.files.push(p);
                                        }
                                    }
                                }
                            }
                        });
                    });

                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("files_scroll")
                        .max_height(84.0)
                        .show(ui, |ui| {
                            let mut remove_idx = None;
                            for (i, path) in self.files.iter().enumerate() {
                                let ext = file_ext_upper(path);
                                let size_str = fs::metadata(path)
                                    .map(|m| format_bytes(m.len()))
                                    .unwrap_or_default();
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(" {} ", ext))
                                            .size(10.0)
                                            .strong()
                                            .color(egui::Color32::WHITE)
                                            .background_color(ext_badge_color(&ext)),
                                    );
                                    ui.label(
                                        egui::RichText::new(normalize_filename(path))
                                            .size(12.0)
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button("×")
                                                .on_hover_text("Listeden çıkar")
                                                .clicked()
                                            {
                                                remove_idx = Some(i);
                                            }
                                            ui.label(
                                                egui::RichText::new(size_str)
                                                    .size(10.5)
                                                    .color(TEXT_MUTED),
                                            );
                                        },
                                    );
                                });
                            }
                            if let Some(i) = remove_idx {
                                self.files.remove(i);
                            }
                        });

                    if self.files.len() > 1 {
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Mod:").size(11.5).color(TEXT_SECONDARY),
                            );
                            ui.selectable_value(
                                &mut self.mode,
                                BundleMode::Separate,
                                format!("Ayrı kayıtlar ({} öğe)", self.files.len()),
                            );
                            ui.selectable_value(
                                &mut self.mode,
                                BundleMode::Combined,
                                "Tek kayıt (hepsi ekli)",
                            );
                        });
                        if self.mode == BundleMode::Combined {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Başlık:")
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.combined_subject)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        }
                    }
                });

                ui.add_space(8.0);

                if let Some(err) = self.error_message.clone() {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgba_unmultiplied(220, 38, 38, 28))
                        .stroke(egui::Stroke::new(1.0_f32, ERROR_RED))
                        .rounding(egui::Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(egui::RichText::new(err).size(11.5).color(ERROR_RED));
                            ui.add_space(4.0);
                            if ui.small_button("Tekrar Dene").clicked() {
                                self.load_folders();
                            }
                        });
                    ui.add_space(8.0);
                }

                // 2. Spotlight-style Search Bar + Expand/Collapse controls
                ui.horizontal(|ui| {
                    let search_frame = egui::Frame::none()
                        .fill(BG_CARD)
                        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(egui::Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 5.0));

                    search_frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(
                                egui::vec2(16.0, 16.0),
                                egui::Sense::hover(),
                            );
                            draw_search_icon(ui.painter(), icon_rect.center(), TEXT_MUTED);

                            let edit = egui::TextEdit::singleline(&mut self.search)
                                .frame(false)
                                .hint_text("Klasör, hesap veya POP/IMAP ara...")
                                .desired_width((ui.available_width() - 155.0).max(160.0));
                            let resp = ui.add(edit);
                            if self.focus_search_once {
                                resp.request_focus();
                                self.focus_search_once = false;
                            }
                            if !self.search.is_empty() && ui.small_button("×").clicked() {
                                self.search.clear();
                            }
                        });
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button("Kapat")
                            .on_hover_text("Tüm dalları kapat")
                            .clicked()
                        {
                            self.expanded_nodes.clear();
                        }
                        if ui
                            .small_button("Aç")
                            .on_hover_text("Tüm dalları aç")
                            .clicked()
                        {
                            self.expand_all_accounts();
                        }
                    });
                });

                ui.add_space(8.0);

                // 3. Account & Folder Tree View Card
                let query = self.search.trim().to_lowercase();
                let searching = !query.is_empty();
                let filtered_indices: Vec<usize> = self
                    .choices
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| {
                        if !searching {
                            return true;
                        }
                        c.account_label.to_lowercase().contains(&query)
                            || c.display_path().to_lowercase().contains(&query)
                            || c.folder_name.to_lowercase().contains(&query)
                            || c.protocol.badge().to_lowercase().contains(&query)
                    })
                    .map(|(i, _)| i)
                    .collect();

                if let Some(sel) = self.selected_idx {
                    if !filtered_indices.contains(&sel) {
                        self.selected_idx = filtered_indices.first().copied();
                    }
                } else {
                    self.selected_idx = filtered_indices.first().copied();
                }

                let allowed_set: Option<HashSet<usize>> = if searching {
                    Some(filtered_indices.iter().copied().collect())
                } else {
                    None
                };
                let trees = build_account_trees(&self.choices, allowed_set.as_ref());

                let mut double_clicked_idx: Option<usize> = None;

                card_frame()
                    .inner_margin(egui::Margin::symmetric(8.0, 8.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("folders_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;

                                // Recently used paths
                                if !searching && !self.recent_indices.is_empty() {
                                    ui.horizontal(|ui| {
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new("SON KULLANILANLAR")
                                                .size(10.0)
                                                .strong()
                                                .color(TEXT_MUTED),
                                        );
                                    });
                                    ui.add_space(2.0);

                                    let recents = self.recent_indices.clone();
                                    for idx in recents {
                                        if let Some(c) = self.choices.get(idx) {
                                            let is_selected = self.selected_idx == Some(idx);
                                            let (rect, resp) = ui.allocate_exact_size(
                                                egui::vec2(ui.available_width(), 27.0),
                                                egui::Sense::click(),
                                            );
                                            let painter = ui.painter();
                                            draw_row_bg(painter, rect, is_selected, resp.hovered());

                                            let mut x = rect.min.x + 10.0;
                                            let cy = rect.center().y;
                                            x = draw_protocol_pill(painter, x, cy, c.protocol) + 8.0;
                                            let text = format!(
                                                "{} › {}",
                                                c.account_label,
                                                c.display_path()
                                            );
                                            painter.text(
                                                egui::pos2(x, cy),
                                                egui::Align2::LEFT_CENTER,
                                                text,
                                                egui::FontId::monospace(12.0),
                                                if is_selected {
                                                    egui::Color32::WHITE
                                                } else {
                                                    TEXT_PRIMARY
                                                },
                                            );

                                            if resp.clicked() {
                                                self.selected_idx = Some(idx);
                                                self.expand_ancestors_for(idx);
                                            }
                                            if resp.double_clicked() {
                                                double_clicked_idx = Some(idx);
                                            }
                                        }
                                    }
                                    ui.add_space(6.0);
                                    ui.separator();
                                    ui.add_space(6.0);
                                }

                                ui.horizontal(|ui| {
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new("HESAPLAR VE KLASÖRLER")
                                            .size(10.0)
                                            .strong()
                                            .color(TEXT_MUTED),
                                    );
                                });
                                ui.add_space(2.0);

                                for acc in &trees {
                                    let acc_key = format!("acc::{}", acc.account_id);
                                    let is_open =
                                        searching || self.expanded_nodes.contains(&acc_key);

                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), 29.0),
                                        egui::Sense::click(),
                                    );
                                    let painter = ui.painter();
                                    let bg = if resp.hovered() {
                                        egui::Color32::from_rgb(38, 43, 54)
                                    } else {
                                        BG_ELEVATED
                                    };
                                    painter.rect_filled(rect, 5.0, bg);

                                    let cy = rect.center().y;
                                    draw_chevron(
                                        painter,
                                        egui::pos2(rect.min.x + 12.0, cy),
                                        is_open,
                                        TEXT_SECONDARY,
                                    );
                                    let mut x = rect.min.x + 24.0;
                                    x = draw_protocol_pill(painter, x, cy, acc.protocol) + 8.0;

                                    painter.text(
                                        egui::pos2(x, cy),
                                        egui::Align2::LEFT_CENTER,
                                        &acc.account_label,
                                        egui::FontId::monospace(12.5),
                                        egui::Color32::WHITE,
                                    );

                                    painter.text(
                                        egui::pos2(rect.max.x - 10.0, cy),
                                        egui::Align2::RIGHT_CENTER,
                                        format!("{} klasör", acc.folder_count),
                                        egui::FontId::monospace(10.5),
                                        TEXT_MUTED,
                                    );

                                    if resp.clicked() {
                                        if is_open {
                                            self.expanded_nodes.remove(&acc_key);
                                        } else {
                                            self.expanded_nodes.insert(acc_key.clone());
                                        }
                                    }

                                    if is_open {
                                        for root in &acc.roots {
                                            self.render_folder_node(
                                                ui,
                                                root,
                                                1,
                                                searching,
                                                &mut double_clicked_idx,
                                            );
                                        }
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                    });

                if let Some(idx) = double_clicked_idx {
                    self.selected_idx = Some(idx);
                    self.transfer_selected(ctx);
                }
            });
    }
}

fn draw_row_bg(painter: &egui::Painter, rect: egui::Rect, selected: bool, hovered: bool) {
    if selected {
        painter.rect_filled(
            rect,
            5.0,
            egui::Color32::from_rgba_unmultiplied(37, 99, 235, 80),
        );
        painter.rect_stroke(rect, 5.0, egui::Stroke::new(1.0_f32, ACCENT_BLUE));
        // Crisp left accent bar
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + 1.0, rect.min.y + 4.0),
            egui::vec2(3.0, rect.height() - 8.0),
        );
        painter.rect_filled(bar, 1.5, ACCENT_BLUE);
    } else if hovered {
        painter.rect_filled(
            rect,
            5.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 13),
        );
    }
}

fn draw_search_icon(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let c = egui::pos2(center.x - 1.5, center.y - 1.5);
    painter.circle_stroke(c, 4.5, egui::Stroke::new(1.5_f32, color));
    painter.line_segment(
        [
            egui::pos2(c.x + 3.2, c.y + 3.2),
            egui::pos2(center.x + 5.5, center.y + 5.5),
        ],
        egui::Stroke::new(1.6_f32, color),
    );
}

fn draw_chevron(
    painter: &egui::Painter,
    center: egui::Pos2,
    expanded: bool,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.7_f32, color);
    if expanded {
        let p1 = egui::pos2(center.x - 4.0, center.y - 2.0);
        let p2 = egui::pos2(center.x, center.y + 2.5);
        let p3 = egui::pos2(center.x + 4.0, center.y - 2.0);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p2, p3], stroke);
    } else {
        let p1 = egui::pos2(center.x - 2.0, center.y - 4.0);
        let p2 = egui::pos2(center.x + 2.5, center.y);
        let p3 = egui::pos2(center.x - 2.0, center.y + 4.0);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p2, p3], stroke);
    }
}

fn draw_folder_icon(
    painter: &egui::Painter,
    left_x: f32,
    center_y: f32,
    open: bool,
    selected: bool,
) {
    let color = if selected {
        egui::Color32::from_rgb(251, 191, 36)
    } else if open {
        WARN_AMBER
    } else {
        egui::Color32::from_rgb(138, 152, 174)
    };
    let top = center_y - 5.5;
    let tab = egui::Rect::from_min_size(egui::pos2(left_x, top), egui::vec2(6.0, 2.5));
    painter.rect_filled(tab, 1.0, color);
    let body = egui::Rect::from_min_size(egui::pos2(left_x, top + 2.0), egui::vec2(13.5, 9.0));
    if open {
        painter.rect_stroke(body, 1.8, egui::Stroke::new(1.4_f32, color));
    } else {
        painter.rect_filled(body, 1.8, color);
    }
}

fn draw_protocol_pill(
    painter: &egui::Painter,
    left_x: f32,
    center_y: f32,
    proto: Protocol,
) -> f32 {
    let text = proto.badge();
    let font = egui::FontId::monospace(10.0);
    let galley = painter.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE);
    let pad_x = 6.0;
    let w = galley.size().x + pad_x * 2.0;
    let h = 17.0;
    let pill =
        egui::Rect::from_min_size(egui::pos2(left_x, center_y - h * 0.5), egui::vec2(w, h));
    painter.rect_filled(pill, 4.0, protocol_color(proto));
    painter.galley(
        egui::pos2(left_x + pad_x, center_y - galley.size().y * 0.5),
        galley,
        egui::Color32::WHITE,
    );
    left_x + w
}

impl CraftDropApp {
    fn render_folder_node(
        &mut self,
        ui: &mut egui::Ui,
        node: &FolderTreeNode,
        depth: usize,
        searching: bool,
        double_clicked_idx: &mut Option<usize>,
    ) {
        let has_children = !node.children.is_empty();
        let is_open = searching || self.expanded_nodes.contains(&node.id);
        let is_selected = node.choice_idx.is_some() && self.selected_idx == node.choice_idx;

        let indent_step = 18.0;
        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 26.0),
            egui::Sense::click(),
        );
        let painter = ui.painter();

        draw_row_bg(painter, rect, is_selected, resp.hovered());

        // Vertical tree indent guide lines
        let guide_stroke = egui::Stroke::new(
            1.0_f32,
            egui::Color32::from_rgba_unmultiplied(148, 163, 184, 38),
        );
        for d in 1..=depth {
            let gx = rect.min.x + (d as f32 - 0.5) * indent_step + 4.0;
            painter.line_segment(
                [egui::pos2(gx, rect.min.y), egui::pos2(gx, rect.max.y)],
                guide_stroke,
            );
        }

        let cy = rect.center().y;
        let base_x = rect.min.x + (depth as f32) * indent_step + 6.0;
        let chevron_rect = egui::Rect::from_center_size(
            egui::pos2(base_x + 6.0, cy),
            egui::vec2(18.0, 24.0),
        );

        if has_children {
            draw_chevron(
                painter,
                chevron_rect.center(),
                is_open,
                if is_selected {
                    egui::Color32::WHITE
                } else {
                    TEXT_SECONDARY
                },
            );
        }

        let icon_x = base_x + 18.0;
        draw_folder_icon(painter, icon_x, cy, has_children && is_open, is_selected);

        let text_x = icon_x + 19.0;
        painter.text(
            egui::pos2(text_x, cy),
            egui::Align2::LEFT_CENTER,
            &node.name,
            egui::FontId::monospace(12.2),
            if is_selected {
                egui::Color32::WHITE
            } else {
                TEXT_PRIMARY
            },
        );

        if node.choice_idx.is_some() {
            painter.text(
                egui::pos2(rect.max.x - 10.0, cy),
                egui::Align2::RIGHT_CENTER,
                format!("{}", node.total),
                egui::FontId::monospace(10.8),
                if is_selected {
                    egui::Color32::from_rgb(219, 234, 254)
                } else {
                    TEXT_MUTED
                },
            );
        }

        if resp.clicked() {
            let clicked_chevron = has_children
                && resp
                    .interact_pointer_pos()
                    .map(|p| chevron_rect.contains(p))
                    .unwrap_or(false);

            if clicked_chevron {
                if is_open {
                    self.expanded_nodes.remove(&node.id);
                } else {
                    self.expanded_nodes.insert(node.id.clone());
                }
            } else if let Some(idx) = node.choice_idx {
                self.selected_idx = Some(idx);
            } else if has_children {
                if is_open {
                    self.expanded_nodes.remove(&node.id);
                } else {
                    self.expanded_nodes.insert(node.id.clone());
                }
            }
        }
        if resp.double_clicked() {
            if let Some(idx) = node.choice_idx {
                *double_clicked_idx = Some(idx);
            }
        }

        if has_children && is_open {
            for child in &node.children {
                self.render_folder_node(ui, child, depth + 1, searching, double_clicked_idx);
            }
        }
    }
}

/// Colour icons rendered by packaging/icon/make_icons.sh (raw RGBA8).
#[cfg(target_os = "macos")]
const TRAY_ICON: (&[u8], u32) = (include_bytes!("../assets/tray-36.rgba"), 36);
#[cfg(not(target_os = "macos"))]
const TRAY_ICON: (&[u8], u32) = (include_bytes!("../assets/tray-32.rgba"), 32);

fn build_tray_icon_image() -> Result<TrayIconImage, String> {
    let (rgba, size) = TRAY_ICON;
    TrayIconImage::from_rgba(rgba.to_vec(), size, size)
        .map_err(|e| format!("Tepsi ikonu oluşturulamadı: {}", e))
}

/// Gives Windows windows the CraftDrop icon instead of eframe's default "e".
/// macOS keeps the app bundle's icon.
fn with_app_icon(builder: egui::ViewportBuilder) -> egui::ViewportBuilder {
    #[cfg(target_os = "windows")]
    {
        builder.with_icon(std::sync::Arc::new(egui::IconData {
            rgba: include_bytes!("../assets/window-128.rgba").to_vec(),
            width: 128,
            height: 128,
        }))
    }
    #[cfg(not(target_os = "windows"))]
    builder
}

struct TrayState {
    _tray: TrayIcon,
    item_update: MenuItem,
    events: mpsc::Receiver<TrayAction>,
    id_pick: MenuId,
    id_settings: MenuId,
    id_update: MenuId,
    id_quit: MenuId,
}

/// Tray interactions, forwarded from the tray/menu event handlers to the UI.
enum TrayAction {
    Menu(MenuId),
    /// Left click on the tray icon (Windows).
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    OpenSettings,
}

/// Brings the hidden settings window back so egui runs a frame.
/// On Windows a hidden window never gets a redraw, so `request_repaint` alone
/// would leave tray clicks unprocessed until the window is shown some other way.
#[cfg(target_os = "windows")]
fn show_native_window(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_SHOW};
    unsafe {
        ShowWindow(hwnd as _, SW_SHOW);
        SetForegroundWindow(hwnd as _);
    }
}

#[cfg(target_os = "windows")]
fn native_window_handle(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

#[cfg(not(target_os = "windows"))]
fn native_window_handle(_cc: &eframe::CreationContext<'_>) -> Option<isize> {
    None
}

#[cfg(target_os = "macos")]
const AUTOSTART_LABEL: &str = "Bilgisayar açılışında menü çubuğunda başlat";
#[cfg(not(target_os = "macos"))]
const AUTOSTART_LABEL: &str = "Bilgisayar açılışında sistem tepsisinde başlat";
const APP_SUMMARY: &str = "Dosyaları MailCraft klasörlerine aktarır";
const PROJECT_URL: &str = "https://github.com/hzkucuk/craftdrop";
const UPDATE_LABEL_IDLE: &str = "Güncellemeleri Kontrol Et";

/// Newest release found by the background checker, readable from any thread.
static AVAILABLE_UPDATE_TAG: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

thread_local! {
    /// The tray's update menu item. Menu items are not `Send`, so it lives on
    /// the UI thread, where the tray event handlers also run.
    static TRAY_UPDATE_ITEM: std::cell::RefCell<Option<MenuItem>> =
        const { std::cell::RefCell::new(None) };
}

/// Shows a found update in the tray menu even while the window is hidden
/// (Windows runs no egui frames then). Leaves other states, such as
/// "downloading", untouched.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn refresh_tray_update_label() {
    let tag = AVAILABLE_UPDATE_TAG.lock().ok().and_then(|g| g.clone());
    if let Some(tag) = tag {
        TRAY_UPDATE_ITEM.with(|slot| {
            if let Some(item) = slot.borrow().as_ref() {
                if item.text() == UPDATE_LABEL_IDLE {
                    item.set_text(format!("Güncellemeyi Kur ({})", tag));
                }
            }
        });
    }
}

fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = url;
}

fn install_tray_handlers(
    tx: mpsc::Sender<TrayAction>,
    ctx: egui::Context,
    hwnd: Option<isize>,
    id_logs: MenuId,
    id_about: MenuId,
) {
    let wake = std::sync::Arc::new(move || {
        #[cfg(target_os = "windows")]
        if let Some(h) = hwnd {
            show_native_window(h);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = hwnd;
        ctx.request_repaint();
    });

    let menu_tx = tx.clone();
    let menu_wake = wake.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        // Opening the log needs no window, so do it right here.
        if event.id == id_logs {
            logger::open_log_file();
            return;
        }
        if event.id == id_about {
            open_url(PROJECT_URL);
            return;
        }
        let _ = menu_tx.send(TrayAction::Menu(event.id));
        menu_wake();
    }));

    #[cfg(target_os = "windows")]
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        // Runs on the UI thread before the menu opens (hover / click).
        refresh_tray_update_label();
        if let TrayIconEvent::Click {
            button: tray_icon::MouseButton::Left,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        } = event
        {
            let _ = tx.send(TrayAction::OpenSettings);
            wake();
        }
    }));
    #[cfg(not(target_os = "windows"))]
    let _ = (tx, wake);
}

fn create_tray(ctx: &egui::Context, hwnd: Option<isize>) -> Option<TrayState> {
    let icon = match build_tray_icon_image() {
        Ok(i) => i,
        Err(e) => {
            logger::error(&e);
            return None;
        }
    };

    // Disabled header rows: what the program is and which version is running.
    let item_title = MenuItem::new(format!("CraftDrop v{}", env!("CARGO_PKG_VERSION")), false, None);
    let item_desc = MenuItem::new(APP_SUMMARY, false, None);
    let item_pick = MenuItem::new("Dosya Seç ve Aktar...", true, None);
    let item_settings = MenuItem::new("Ayarlar ve Durum", true, None);
    let item_update = MenuItem::new(UPDATE_LABEL_IDLE, true, None);
    let item_logs = MenuItem::new("Log Dosyasını Aç", true, None);
    let item_about = MenuItem::new("Hakkında (GitHub sayfası)", true, None);
    let item_quit = MenuItem::new("Çıkış", true, None);

    let id_pick = item_pick.id().clone();
    let id_settings = item_settings.id().clone();
    let id_logs = item_logs.id().clone();
    let id_about = item_about.id().clone();
    let id_update = item_update.id().clone();
    let id_quit = item_quit.id().clone();

    let menu = Menu::new();
    let _ = menu.append(&item_title);
    let _ = menu.append(&item_desc);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&item_pick);
    let _ = menu.append(&item_settings);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&item_update);
    let _ = menu.append(&item_logs);
    let _ = menu.append(&item_about);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&item_quit);

    TRAY_UPDATE_ITEM.with(|slot| *slot.borrow_mut() = Some(item_update.clone()));

    let builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(format!(
            "CraftDrop v{} — {}",
            env!("CARGO_PKG_VERSION"),
            APP_SUMMARY.to_lowercase()
        ))
        .with_icon(icon);

    // Windows convention: left click opens the window, right click shows the menu.
    #[cfg(target_os = "windows")]
    let builder = builder.with_menu_on_left_click(false);

    match builder.build() {
        Ok(tray) => {
            logger::info("Menü çubuğu / sistem tepsisi ikonu oluşturuldu.");
            let (tx, events) = mpsc::channel();
            install_tray_handlers(tx, ctx.clone(), hwnd, id_logs, id_about);
            Some(TrayState {
                _tray: tray,
                item_update,
                events,
                id_pick,
                id_settings,
                id_update,
                id_quit,
            })
        }
        Err(e) => {
            logger::error(&format!("Tepsi ikonu başlatılamadı: {}", e));
            None
        }
    }
}

pub fn run_setup_gui(start_hidden: bool) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: with_app_icon(
            egui::ViewportBuilder::default()
                .with_title("CraftDrop — Ayarlar ve Durum")
                .with_inner_size([620.0, 700.0])
                .with_min_inner_size([480.0, 440.0])
                .with_visible(!start_hidden),
        ),
        event_loop_builder: agent_app_hook(),
        ..Default::default()
    };

    eframe::run_native(
        "CraftDrop",
        options,
        Box::new(move |cc| {
            apply_pro_theme(&cc.egui_ctx);
            let tray = create_tray(&cc.egui_ctx, native_window_handle(cc));
            Ok(Box::new(SetupApp::new(tray, &cc.egui_ctx)))
        }),
    )
    .map_err(|e| format!("Kurulum penceresi açılamadı: {}", e))
}

/// Keeps the right-click menu's folder list fresh while CraftDrop runs.
fn spawn_menu_refresher() {
    std::thread::spawn(|| {
        #[cfg(target_os = "macos")]
        {
            crate::quickmenu::ensure_finder_extension_enabled();
            crate::install::upgrade_quick_action();
        }
        loop {
            std::thread::sleep(crate::quickmenu::REFRESH_INTERVAL);
            if let Err(e) = crate::quickmenu::refresh_cache() {
                logger::info(&format!("Menü klasör listesi yenilenemedi: {}", e));
            }
        }
    });
}

/// Background update check timing.
const AUTO_UPDATE_FIRST_DELAY: Duration = Duration::from_secs(5);
const AUTO_UPDATE_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const AUTO_UPDATE_RETRY: Duration = Duration::from_secs(10 * 60);
const AUTO_UPDATE_DISABLED_POLL: Duration = Duration::from_secs(60);

type CheckResult = Result<Option<UpdateInfo>, String>;

/// Checks for updates on its own thread, independent of the UI: on Windows a
/// hidden window runs no frames, so a UI-driven timer would never fire there.
/// The first check waits a few seconds for the network; failures retry sooner.
fn spawn_auto_updater(
    ctx: egui::Context,
    enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> mpsc::Receiver<CheckResult> {
    use std::sync::atomic::Ordering;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        std::thread::sleep(AUTO_UPDATE_FIRST_DELAY);
        loop {
            if !enabled.load(Ordering::Relaxed) {
                std::thread::sleep(AUTO_UPDATE_DISABLED_POLL);
                continue;
            }
            let result = updater::check_latest();
            let wait = match &result {
                Ok(Some(info)) => {
                    logger::info(&format!(
                        "Yeni sürüm bulundu: {} ({})",
                        info.tag, info.asset_name
                    ));
                    if let Ok(mut tag) = AVAILABLE_UPDATE_TAG.lock() {
                        *tag = Some(info.tag.clone());
                    }
                    AUTO_UPDATE_INTERVAL
                }
                Ok(None) => {
                    logger::info("Güncelleme kontrolü: en güncel sürüm kullanılıyor.");
                    AUTO_UPDATE_INTERVAL
                }
                Err(e) => {
                    logger::error(&format!(
                        "Güncelleme kontrolü başarısız, 10 dakika sonra tekrar denenecek: {}",
                        e
                    ));
                    AUTO_UPDATE_RETRY
                }
            };
            if tx.send(result).is_err() {
                break;
            }
            ctx.request_repaint();
            std::thread::sleep(wait);
        }
    });
    rx
}

#[derive(Debug, Clone)]
enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Installing(UpdateInfo),
    Failed(String),
}

enum UpdateMsg {
    Checked {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
    Prepared(Result<PreparedUpdate, String>),
}

struct SetupApp {
    tray: Option<TrayState>,
    drag_watcher: DragWatcher,
    hover_shelf_enabled: bool,
    shelf_target: Option<HoverTarget>,
    shelf_mouse_up_at: Option<Instant>,
    installed: bool,
    autostart: bool,
    install_status: Option<Result<String, String>>,
    autostart_status: Option<Result<String, String>>,
    connection_status: Option<Result<String, String>>,
    active_drop: Option<CraftDropApp>,
    quitting: bool,
    settings: Settings,
    update_state: UpdateState,
    update_rx: Option<mpsc::Receiver<UpdateMsg>>,
    auto_update_rx: mpsc::Receiver<CheckResult>,
    auto_update_enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl SetupApp {
    fn new(tray: Option<TrayState>, ctx: &egui::Context) -> Self {
        let settings = crate::settings::load();
        let auto_update_enabled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
            settings.auto_check_updates,
        ));
        let auto_update_rx = spawn_auto_updater(ctx.clone(), auto_update_enabled.clone());
        let mut app = Self {
            tray,
            drag_watcher: DragWatcher::new(),
            // Only macOS has the hover drop shelf; elsewhere skip the drag polling.
            hover_shelf_enabled: cfg!(target_os = "macos") && settings.hover_shelf_enabled,
            settings,
            update_state: UpdateState::Idle,
            update_rx: None,
            auto_update_rx,
            auto_update_enabled,
            shelf_target: None,
            shelf_mouse_up_at: None,
            installed: crate::install::is_installed(),
            autostart: crate::install::is_autostart_enabled(),
            install_status: None,
            autostart_status: None,
            connection_status: None,
            active_drop: None,
            quitting: false,
        };
        app.test_connection();
        spawn_menu_refresher();
        app
    }

    fn restore_normal_window(&mut self, ctx: &egui::Context, size: [f32; 2]) {
        self.shelf_target = None;
        self.shelf_mouse_up_at = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(size[0], size[1])));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_shelf(&mut self, ctx: &egui::Context) {
        self.shelf_target = None;
        self.shelf_mouse_up_at = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(620.0, 700.0)));
    }

    fn pick_files_and_drop(&mut self, ctx: &egui::Context) {
        if let Some(files) = rfd::FileDialog::new()
            .set_title("MailCraft klasörüne aktarılacak dosyaları seçin")
            .pick_files()
        {
            let valid: Vec<PathBuf> = files.into_iter().filter(|p| p.is_file()).collect();
            if !valid.is_empty() {
                logger::info(&format!("Dosya seçiciden {} dosya seçildi.", valid.len()));
                let mut drop_app = CraftDropApp::new(valid);
                drop_app.embedded_in_tray = self.tray.is_some();
                self.active_drop = Some(drop_app);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
    }

    fn test_connection(&mut self) {
        let Some(cli_path) = find_mailcraft_cli() else {
            let msg = "mailcraft-cli bulunamadı. MailCraft ve CLI aracının kurulu olduğundan emin olun.".to_string();
            logger::error(&msg);
            self.connection_status = Some(Err(msg));
            return;
        };
        match McpClient::connect(&cli_path).and_then(|mut c| c.list_accounts()) {
            Ok(accounts) => {
                let choices = build_folder_choices(&accounts);
                if !choices.is_empty() {
                    crate::quickmenu::write_cache(&choices);
                }
                let summary = if accounts.is_empty() {
                    "Bağlantı başarılı ancak henüz hesap bulunamadı.".to_string()
                } else {
                    let list: Vec<String> = accounts
                        .iter()
                        .map(|a| {
                            format!(
                                "[{}] {} ({} klasör)",
                                a.protocol().badge(),
                                a.display_name(),
                                a.folders.len()
                            )
                        })
                        .collect();
                    format!("MailCraft bağlantısı hazır:\n{}", list.join("\n"))
                };
                logger::info(&format!(
                    "Bağlantı testi başarılı ({} hesap).",
                    accounts.len()
                ));
                self.connection_status = Some(Ok(summary));
            }
            Err(e) => {
                logger::error(&format!("Bağlantı testi hatası: {}", e));
                self.connection_status = Some(Err(e));
            }
        }
    }

    fn handle_tray_events(&mut self, ctx: &egui::Context) {
        let Some(tray) = &self.tray else {
            return;
        };
        let id_pick = tray.id_pick.clone();
        let id_settings = tray.id_settings.clone();
        let id_update = tray.id_update.clone();
        let id_quit = tray.id_quit.clone();
        let actions: Vec<TrayAction> = tray.events.try_iter().collect();

        for action in actions {
            let id = match action {
                TrayAction::Menu(id) => id,
                TrayAction::OpenSettings => id_settings.clone(),
            };
            if id == id_pick {
                self.restore_normal_window(ctx, [640.0, 620.0]);
                self.pick_files_and_drop(ctx);
            } else if id == id_settings {
                self.active_drop = None;
                self.installed = crate::install::is_installed();
                self.autostart = crate::install::is_autostart_enabled();
                self.restore_normal_window(ctx, [620.0, 700.0]);
            } else if id == id_update {
                self.active_drop = None;
                self.restore_normal_window(ctx, [620.0, 700.0]);
                if let UpdateState::Available(info) = self.update_state.clone() {
                    self.start_update_install(info, ctx);
                } else {
                    self.start_update_check(ctx, true);
                }
            } else if id == id_quit {
                logger::info("Menü çubuğundan çıkış yapıldı.");
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl SetupApp {
    fn update_busy(&self) -> bool {
        matches!(
            self.update_state,
            UpdateState::Checking | UpdateState::Installing(_)
        )
    }

    fn set_tray_update_label(&self, text: &str) {
        if let Some(tray) = &self.tray {
            tray.item_update.set_text(text);
        }
    }

    fn start_update_check(&mut self, ctx: &egui::Context, manual: bool) {
        if self.update_busy() {
            return;
        }
        self.update_state = UpdateState::Checking;
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = updater::check_latest();
            let _ = tx.send(UpdateMsg::Checked { manual, result });
            ctx.request_repaint();
        });
    }

    /// Applies results from the background checker (already logged there).
    fn poll_auto_updates(&mut self) {
        let results: Vec<CheckResult> = self.auto_update_rx.try_iter().collect();
        for result in results {
            if self.update_busy() {
                continue;
            }
            match result {
                Ok(Some(info)) => {
                    self.set_tray_update_label(&format!("Güncellemeyi Kur ({})", info.tag));
                    self.update_state = UpdateState::Available(info);
                }
                Ok(None) => {
                    if !matches!(self.update_state, UpdateState::Available(_)) {
                        self.update_state = UpdateState::UpToDate;
                    }
                }
                // Offline etc.: stay quiet, the checker retries on its own.
                Err(_) => {}
            }
        }
    }

    fn start_update_install(&mut self, info: UpdateInfo, ctx: &egui::Context) {
        if self.update_busy() {
            return;
        }
        logger::info(&format!("Güncelleme indiriliyor: {}", info.tag));
        self.update_state = UpdateState::Installing(info.clone());
        self.set_tray_update_label("Güncelleme indiriliyor...");
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = updater::download(&info).and_then(|p| updater::prepare_install(&p));
            let _ = tx.send(UpdateMsg::Prepared(result));
            ctx.request_repaint();
        });
    }

    fn poll_update_messages(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        let msg = match rx.try_recv() {
            Ok(m) => m,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.update_rx = None;
                self.update_state =
                    UpdateState::Failed("Güncelleme işlemi beklenmedik şekilde sonlandı.".into());
                self.set_tray_update_label(UPDATE_LABEL_IDLE);
                return;
            }
        };
        self.update_rx = None;

        match msg {
            UpdateMsg::Checked { manual, result } => match result {
                Ok(Some(info)) => {
                    logger::info(&format!(
                        "Yeni sürüm bulundu: {} ({})",
                        info.tag, info.asset_name
                    ));
                    if let Ok(mut tag) = AVAILABLE_UPDATE_TAG.lock() {
                        *tag = Some(info.tag.clone());
                    }
                    self.set_tray_update_label(&format!("Güncellemeyi Kur ({})", info.tag));
                    self.update_state = UpdateState::Available(info);
                }
                Ok(None) => {
                    logger::info("Güncelleme kontrolü: en güncel sürüm kullanılıyor.");
                    self.set_tray_update_label(UPDATE_LABEL_IDLE);
                    self.update_state = UpdateState::UpToDate;
                }
                Err(e) => {
                    logger::error(&format!("Güncelleme kontrolü başarısız: {}", e));
                    // Background checks fail silently (e.g. offline); manual ones show the error.
                    self.update_state = if manual {
                        UpdateState::Failed(e)
                    } else {
                        UpdateState::Idle
                    };
                }
            },
            UpdateMsg::Prepared(result) => {
                let launched = result.and_then(|prepared| {
                    updater::launch_installer(&prepared).map_err(|e| {
                        updater::discard(&prepared);
                        e
                    })
                });
                match launched {
                    Ok(()) => {
                        logger::info("Güncelleme kurulumu başlatıldı, uygulama kapanıyor.");
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => {
                        logger::error(&format!("Güncelleme kurulamadı: {}", e));
                        self.set_tray_update_label(UPDATE_LABEL_IDLE);
                        self.update_state = UpdateState::Failed(e);
                    }
                }
            }
        }
    }

    fn render_update_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("4. GÜNCELLEMELER")
                        .size(11.0)
                        .strong()
                        .color(TEXT_SECONDARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let badge = match &self.update_state {
                        UpdateState::Available(info) => {
                            Some((format!(" {} HAZIR ", info.tag), WARN_AMBER))
                        }
                        UpdateState::UpToDate => Some((" GÜNCEL ".to_string(), SUCCESS_GREEN)),
                        _ => None,
                    };
                    if let Some((txt, col)) = badge {
                        ui.label(
                            egui::RichText::new(txt)
                                .size(10.0)
                                .strong()
                                .color(BG_CANVAS)
                                .background_color(col),
                        );
                    }
                });
            });
            ui.add_space(6.0);

            if ui
                .checkbox(
                    &mut self.settings.auto_check_updates,
                    "Güncellemeleri otomatik kontrol et",
                )
                .changed()
            {
                self.auto_update_enabled.store(
                    self.settings.auto_check_updates,
                    std::sync::atomic::Ordering::Relaxed,
                );
                crate::settings::save(&self.settings);
            }
            ui.add_space(4.0);

            let mut action: Option<UpdateInfo> = None;
            let mut check_now = false;
            let state = self.update_state.clone();
            match &state {
                UpdateState::Idle => {
                    ui.label(
                        egui::RichText::new(format!(
                            "Yüklü sürüm: v{}",
                            updater::current_version()
                        ))
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                }
                UpdateState::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Güncellemeler kontrol ediliyor...")
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    });
                }
                UpdateState::UpToDate => {
                    ui.label(
                        egui::RichText::new(format!(
                            "En güncel sürümü kullanıyorsunuz (v{}).",
                            updater::current_version()
                        ))
                        .size(11.0)
                        .color(SUCCESS_GREEN),
                    );
                }
                UpdateState::Available(info) => {
                    ui.label(
                        egui::RichText::new(format!(
                            "Yeni sürüm mevcut: v{} (yüklü: v{})",
                            info.version,
                            updater::current_version()
                        ))
                        .size(11.0)
                        .color(WARN_AMBER),
                    );
                    if !info.notes.trim().is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt("update_notes_scroll")
                            .max_height(90.0)
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(info.notes.trim())
                                        .size(10.5)
                                        .color(TEXT_SECONDARY),
                                );
                            });
                    }
                }
                UpdateState::Installing(info) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new(format!(
                                "{} indiriliyor ve doğrulanıyor... Tamamlanınca CraftDrop yeniden başlayacak.",
                                info.tag
                            ))
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );
                    });
                }
                UpdateState::Failed(err) => {
                    ui.label(egui::RichText::new(err).size(11.0).color(ERROR_RED));
                }
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let busy = self.update_busy();
                if let UpdateState::Available(info) = &state {
                    let btn = egui::Button::new(
                        egui::RichText::new(format!("Şimdi Güncelle ({})", info.tag))
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(ACCENT_BLUE_DARK)
                    .stroke(egui::Stroke::new(1.0_f32, ACCENT_BLUE));
                    if ui.add_enabled(!busy, btn).clicked() {
                        action = Some(info.clone());
                    }
                    if !info.html_url.is_empty() && ui.button("Sürüm Notları").clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(&info.html_url));
                    }
                }
                if ui
                    .add_enabled(!busy, egui::Button::new("Şimdi Kontrol Et"))
                    .clicked()
                {
                    check_now = true;
                }
            });

            if let Some(info) = action {
                self.start_update_install(info, ctx);
            } else if check_now {
                self.start_update_check(ctx, true);
            }
        });
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.poll_auto_updates();
        self.poll_update_messages(ctx);

        if self.tray.is_some() {
            let poll_ms = if self.hover_shelf_enabled && self.active_drop.is_none() {
                80
            } else {
                250
            };
            ctx.request_repaint_after(Duration::from_millis(poll_ms));
            self.handle_tray_events(ctx);

            if !self.quitting && ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.active_drop = None;
                self.hide_shelf(ctx);
                return;
            }
        }

        if let Some(drop_app) = &mut self.active_drop {
            drop_app.update(ctx, frame);
            if drop_app.finished {
                self.active_drop = None;
                if self.tray.is_some() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            }
            return;
        }

        // Check for files dropped onto either the floating Drop Shelf or the Settings window
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .filter(|p| p.is_file())
                .collect()
        });
        if !dropped.is_empty() {
            let target = self.shelf_target.unwrap_or(HoverTarget::MailCraft);
            logger::info(&format!(
                "Pencereye/bırakma rafına {} dosya bırakıldı (hedef={:?}).",
                dropped.len(),
                target
            ));
            match target {
                HoverTarget::MailCraft => {
                    let mut drop_app = CraftDropApp::new(dropped);
                    drop_app.embedded_in_tray = self.tray.is_some();
                    self.active_drop = Some(drop_app);
                    self.restore_normal_window(ctx, [640.0, 620.0]);
                }
                HoverTarget::Thunderbird | HoverTarget::Outlook => {
                    if let Err(e) = dispatch_to_external_client(target, &dropped) {
                        logger::error(&e);
                    }
                    self.hide_shelf(ctx);
                }
            }
            return;
        }

        // Auto-show floating Drop Shelf when dragging a file over MailCraft, Thunderbird, or Outlook
        if self.hover_shelf_enabled && self.tray.is_some() {
            let drag = self.drag_watcher.poll();
            if let Some(target) = drag.target {
                self.shelf_mouse_up_at = None;
                if self.shelf_target != Some(target) {
                    logger::info(&format!(
                        "{:?} üzerinde dosya sürükleme algılandı — bırakma alanı açılıyor.",
                        target
                    ));
                    self.shelf_target = Some(target);
                    let w = 360.0;
                    let h = 110.0;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                        egui::WindowLevel::AlwaysOnTop,
                    ));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        (drag.cursor_x - w * 0.5).max(12.0),
                        (drag.cursor_y - h * 0.5).max(32.0),
                    )));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                }
            } else if self.shelf_target.is_some() {
                if drag.over_self && drag.mouse_down {
                    self.shelf_mouse_up_at = None;
                } else if !drag.mouse_down {
                    match self.shelf_mouse_up_at {
                        None => self.shelf_mouse_up_at = Some(Instant::now()),
                        Some(t) if t.elapsed() >= Duration::from_millis(350) => {
                            self.hide_shelf(ctx);
                            return;
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some(target) = self.shelf_target {
            let border_color = match target {
                HoverTarget::MailCraft => ACCENT_BLUE,
                HoverTarget::Thunderbird => egui::Color32::from_rgb(139, 92, 246),
                HoverTarget::Outlook => egui::Color32::from_rgb(20, 184, 166),
            };
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(18, 24, 38))
                        .stroke(egui::Stroke::new(2.0_f32, border_color))
                        .rounding(egui::Rounding::same(12.0))
                        .inner_margin(egui::Margin::symmetric(16.0, 14.0)),
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(target.title())
                                .size(15.0)
                                .strong()
                                .color(egui::Color32::WHITE),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(target.subtitle())
                                .size(11.0)
                                .color(egui::Color32::from_rgb(191, 219, 254)),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("CraftDrop • Hızlı Bırakma Alanı")
                                .size(10.0)
                                .color(TEXT_MUTED),
                        );
                    });
                });
            return;
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.tray.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_CANVAS)
                    .inner_margin(egui::Margin::symmetric(16.0, 14.0)),
            )
            .show(ctx, |ui| {
              egui::ScrollArea::vertical()
                .id_salt("setup_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                // Header + Primary CTA
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(format!("CraftDrop  v{}", env!("CARGO_PKG_VERSION")))
                                .size(17.0)
                                .strong()
                                .color(egui::Color32::WHITE),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Dosyaları mail göndermeden MailCraft klasörlerine aktarın",
                            )
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn = egui::Button::new(
                            egui::RichText::new("Dosya Seç ve Aktar...")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(ACCENT_BLUE_DARK)
                        .stroke(egui::Stroke::new(1.0_f32, ACCENT_BLUE))
                        .min_size(egui::vec2(175.0, 32.0));
                        if ui.add(btn).clicked() {
                            self.pick_files_and_drop(ctx);
                        }
                    });
                });

                ui.add_space(10.0);

                // Dropzone banner
                egui::Frame::none()
                    .fill(egui::Color32::from_rgba_unmultiplied(37, 99, 235, 22))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgba_unmultiplied(59, 130, 246, 110),
                    ))
                    .rounding(egui::Rounding::same(8.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(
                                    "PDF veya dosyaları doğrudan bu pencereye sürükleyip bırakabilirsiniz",
                                )
                                .size(11.5)
                                .color(egui::Color32::from_rgb(147, 197, 253)),
                            );
                        });
                    });

                ui.add_space(10.0);

                // 1. OS Right-click integration card
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("1. SAĞ TIK ENTEGRASYONU")
                                .size(11.0)
                                .strong()
                                .color(TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (txt, col) = if self.installed {
                                (" KURULU ", SUCCESS_GREEN)
                            } else {
                                (" KURULU DEĞİL ", WARN_AMBER)
                            };
                            ui.label(
                                egui::RichText::new(txt)
                                    .size(10.0)
                                    .strong()
                                    .color(BG_CANVAS)
                                    .background_color(col),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let install_label = if self.installed {
                            "Yeniden Kur / Güncelle"
                        } else {
                            "Sağ Tık Menüsünü Kur"
                        };
                        if ui.button(install_label).clicked() {
                            let res = crate::install::install();
                            self.installed = crate::install::is_installed();
                            self.install_status = Some(res);
                        }
                        if self.installed && ui.button("Kaldır").clicked() {
                            let res = crate::install::uninstall();
                            self.installed = crate::install::is_installed();
                            self.install_status = Some(res);
                        }
                    });
                    if let Some(res) = &self.install_status {
                        ui.add_space(4.0);
                        match res {
                            Ok(msg) => {
                                ui.label(egui::RichText::new(msg).size(11.0).color(SUCCESS_GREEN));
                            }
                            Err(err) => {
                                ui.label(egui::RichText::new(err).size(11.0).color(ERROR_RED));
                            }
                        }
                    }
                });

                ui.add_space(8.0);

                // 2. Startup & Logs card
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("2. PROGRAM AYARLARI & GÜNLÜKLER")
                            .size(11.0)
                            .strong()
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(6.0);
                    let mut autostart = self.autostart;
                    if ui
                        .checkbox(&mut autostart, AUTOSTART_LABEL)
                        .changed()
                    {
                        let res = crate::install::set_autostart(autostart);
                        self.autostart = crate::install::is_autostart_enabled();
                        self.autostart_status = Some(res);
                    }
                    // The hover drop shelf watches drags in other apps; it only works on macOS.
                    if cfg!(target_os = "macos")
                        && ui
                            .checkbox(
                                &mut self.hover_shelf_enabled,
                                "MailCraft / Thunderbird / Outlook üzerine sürüklenince bırakma alanını aç",
                            )
                            .changed()
                    {
                        self.settings.hover_shelf_enabled = self.hover_shelf_enabled;
                        crate::settings::save(&self.settings);
                    }
                    if let Some(res) = &self.autostart_status {
                        match res {
                            Ok(msg) => {
                                ui.label(egui::RichText::new(msg).size(11.0).color(SUCCESS_GREEN));
                            }
                            Err(err) => {
                                ui.label(egui::RichText::new(err).size(11.0).color(ERROR_RED));
                            }
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Log Dosyasını Aç").clicked() {
                            logger::open_log_file();
                        }
                        ui.label(
                            egui::RichText::new(logger::log_file_path().to_string_lossy().as_ref())
                                .size(10.5)
                                .color(TEXT_MUTED),
                        );
                    });
                });

                ui.add_space(8.0);

                // 3. MailCraft connection card
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("3. MAILCRAFT BAĞLANTISI")
                                .size(11.0)
                                .strong()
                                .color(TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Tekrar Test Et").clicked() {
                                self.test_connection();
                            }
                        });
                    });
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt("setup_conn_scroll")
                        .max_height(110.0)
                        .show(ui, |ui| match &self.connection_status {
                            Some(Ok(msg)) => {
                                ui.label(egui::RichText::new(msg).size(11.0).color(SUCCESS_GREEN));
                            }
                            Some(Err(err)) => {
                                ui.label(egui::RichText::new(err).size(11.0).color(ERROR_RED));
                            }
                            None => {
                                ui.label(
                                    egui::RichText::new("Kontrol ediliyor...")
                                        .size(11.0)
                                        .color(TEXT_MUTED),
                                );
                            }
                        });
                });

                ui.add_space(8.0);

                // 4. Auto-update card
                self.render_update_card(ui, ctx);
                });
            });
    }
}

/// One transfer asked for from the right-click menu.
pub struct QuickJob {
    pub files: Vec<PathBuf>,
    pub account: String,
    pub folder_path: String,
}

enum QuickState {
    /// Popup mode (Windows): the folder menu is shown on the first frame.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Menu(Vec<PathBuf>),
    Working,
    Done(String),
    Failed(String),
}

struct QuickDropApp {
    label: String,
    state: QuickState,
    rx: Option<mpsc::Receiver<Result<String, String>>>,
    done_at: Option<Instant>,
    view: Option<isize>,
}

const QUICK_CARD: [f32; 2] = [420.0, 132.0];

fn quick_label(files: &[PathBuf]) -> String {
    if files.len() == 1 {
        files[0]
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "1 dosya".into())
    } else {
        format!("{} dosya", files.len())
    }
}

fn spawn_quick_jobs(jobs: Vec<QuickJob>, ctx: egui::Context) -> mpsc::Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut summaries = Vec::new();
        let mut result = Ok(());
        for job in &jobs {
            match crate::quickmenu::transfer(&job.files, &job.account, &job.folder_path) {
                Ok(s) => summaries.push(s),
                Err(e) => {
                    logger::error(&format!("Menüden aktarım hatası: {}", e));
                    result = Err(e);
                    break;
                }
            }
        }
        let _ = tx.send(result.map(|_| summaries.join("\n")));
        ctx.request_repaint();
    });
    rx
}

/// The handle muda needs to pop a menu up: an HWND on Windows, an NSView on macOS.
fn popup_view_handle(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        RawWindowHandle::AppKit(a) => Some(a.ns_view.as_ptr() as isize),
        _ => None,
    }
}

fn run_quick_window(label: String, start: impl FnOnce(&egui::Context) -> QuickState + 'static, popup: bool) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: with_app_icon(
            egui::ViewportBuilder::default()
                .with_title("CraftDrop")
                .with_inner_size(QUICK_CARD)
                .with_resizable(false)
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_taskbar(!popup),
        ),
        centered: true,
        event_loop_builder: agent_app_hook(),
        ..Default::default()
    };
    eframe::run_native(
        "CraftDrop",
        options,
        Box::new(move |cc| {
            apply_pro_theme(&cc.egui_ctx);
            let view = popup_view_handle(cc);
            let state = start(&cc.egui_ctx);
            let rx = None;
            Ok(Box::new(QuickDropApp { label, state, rx, done_at: None, view }))
        }),
    )
    .map_err(|e| format!("Aktarım penceresi açılamadı: {}", e))
}

/// Carries out transfers chosen in the Finder menu in a small card that
/// closes itself on success; on failure it stays with the reason.
pub fn run_quick_drop(jobs: Vec<QuickJob>) -> Result<(), String> {
    let files: Vec<PathBuf> = jobs.iter().flat_map(|j| j.files.clone()).collect();
    let label = quick_label(&files);
    let jobs = std::cell::RefCell::new(Some(jobs));
    run_quick_window(
        label,
        move |ctx| {
            QUICK_JOBS_RX.with(|r| *r.borrow_mut() = jobs.borrow_mut().take().map(|j| spawn_quick_jobs(j, ctx.clone())));
            QuickState::Working
        },
        false,
    )
}

/// Pops the account → folder menu up at the mouse (used by the Quick Action
/// and the Windows right-click entry), then carries out the choice.
pub fn run_menu_popup(files: Vec<PathBuf>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        // A native menu at the mouse, before any window: a menu opened from
        // inside a frame is not drawn on macOS.
        let Some(cache) = load_menu_cache() else {
            return run_gui(files);
        };
        return match show_folder_popup(None, &cache) {
            Some(Some(i)) => {
                let c = &cache.choices[i];
                run_quick_drop(vec![QuickJob { files, account: c.account.clone(), folder_path: c.path.clone() }])
            }
            Some(None) => run_gui(files),
            None => Ok(()),
        };
    }
    #[cfg(not(target_os = "macos"))]
    {
        let label = quick_label(&files);
        run_quick_window(label, move |_| QuickState::Menu(files), true)
    }
}

fn load_menu_cache() -> Option<crate::quickmenu::CachedMenu> {
    crate::quickmenu::read_cache().or_else(|| {
        let _ = crate::quickmenu::refresh_cache();
        crate::quickmenu::read_cache()
    })
}

thread_local! {
    static QUICK_JOBS_RX: std::cell::RefCell<Option<mpsc::Receiver<Result<String, String>>>> =
        const { std::cell::RefCell::new(None) };
}

struct PopupNode {
    name: String,
    choice: Option<usize>,
    children: Vec<PopupNode>,
}

fn popup_tree(choices: &[crate::quickmenu::CachedChoice], account: &str) -> Vec<PopupNode> {
    let mut roots: Vec<PopupNode> = Vec::new();
    for (i, c) in choices.iter().enumerate().filter(|(_, c)| c.account == account) {
        let mut level = &mut roots;
        let segs: Vec<&str> = c.display.split('/').filter(|s| !s.is_empty()).collect();
        for (n, seg) in segs.iter().enumerate() {
            let pos = match level.iter().position(|x| x.name == *seg) {
                Some(p) => p,
                None => {
                    level.push(PopupNode { name: seg.to_string(), choice: None, children: Vec::new() });
                    level.len() - 1
                }
            };
            if n + 1 == segs.len() {
                level[pos].choice = Some(i);
            }
            level = &mut level[pos].children;
        }
    }
    roots
}

/// Windows treats "&" in menu text as a shortcut marker.
fn menu_text(s: &str) -> String {
    if cfg!(target_os = "windows") {
        s.replace('&', "&&")
    } else {
        s.to_string()
    }
}

fn append_popup_nodes(sub: &tray_icon::menu::Submenu, nodes: &[PopupNode]) {
    use tray_icon::menu::Submenu;
    for n in nodes {
        if n.children.is_empty() {
            if let Some(c) = n.choice {
                let _ = sub.append(&MenuItem::with_id(format!("c{}", c), menu_text(&n.name), true, None));
            }
            continue;
        }
        let child = Submenu::new(menu_text(&n.name), true);
        if let Some(c) = n.choice {
            let _ = child.append(&MenuItem::with_id(
                format!("c{}", c),
                menu_text(&format!("“{}” klasörüne aktar", n.name)),
                true,
                None,
            ));
            let _ = child.append(&PredefinedMenuItem::separator());
        }
        append_popup_nodes(&child, &n.children);
        let _ = sub.append(&child);
    }
}

/// Shows the folder menu and returns what was picked: Some(Some(i)) a folder,
/// Some(None) "another folder", None nothing.
fn show_folder_popup(view: Option<isize>, cache: &crate::quickmenu::CachedMenu) -> Option<Option<usize>> {
    use tray_icon::menu::{ContextMenu, Submenu};
    let root = Submenu::new("CraftDrop", true);
    let recent: Vec<usize> = cache.recent.iter().copied().filter(|&i| i < cache.choices.len()).take(5).collect();
    if !recent.is_empty() {
        let _ = root.append(&MenuItem::new("Son kullanılanlar", false, None));
        for i in recent {
            let c = &cache.choices[i];
            let _ = root.append(&MenuItem::with_id(
                format!("c{}", i),
                menu_text(&format!("{}  —  {}", c.display, c.account_label)),
                true,
                None,
            ));
        }
        let _ = root.append(&PredefinedMenuItem::separator());
    }
    let mut seen: Vec<&str> = Vec::new();
    for c in &cache.choices {
        if seen.contains(&c.account.as_str()) {
            continue;
        }
        seen.push(&c.account);
        let acc = Submenu::new(menu_text(&format!("{}  ·  {}", c.account_label, c.kind)), true);
        append_popup_nodes(&acc, &popup_tree(&cache.choices, &c.account));
        let _ = root.append(&acc);
    }
    let _ = root.append(&PredefinedMenuItem::separator());
    let _ = root.append(&MenuItem::with_id("other", "Başka klasör seç…", true, None));

    while MenuEvent::receiver().try_recv().is_ok() {}
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEvent, NSMenu};
        let _ = view;
        let mtm = objc2_foundation::MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        let menu: &NSMenu = &*(root.ns_menu() as *const NSMenu);
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
    }
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = view {
        unsafe { root.show_context_menu_for_hwnd(hwnd, None) };
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = view;
    let ev = MenuEvent::receiver().try_recv().ok();
    logger::info(&format!("Klasör menüsü kapandı, seçim: {:?}", ev.as_ref().map(|e| e.id.0.clone())));
    let ev = ev?;
    let id = ev.id.0.as_str();
    if id == "other" {
        return Some(None);
    }
    id.strip_prefix('c').and_then(|n| n.parse().ok()).map(Some)
}

impl QuickDropApp {
    fn run_popup(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        let cache = load_menu_cache();
        logger::info(&format!(
            "Klasör menüsü: görünüm={}, önbellek={} klasör",
            self.view.is_some(),
            cache.as_ref().map(|c| c.choices.len()).unwrap_or(0)
        ));
        let picked = match (self.view, &cache) {
            (Some(view), Some(cache)) => show_folder_popup(Some(view), cache),
            _ => Some(None), // no menu possible: fall back to the picker window
        };
        match picked {
            Some(Some(i)) => {
                let c = &cache.as_ref().unwrap().choices[i];
                let job = QuickJob { files, account: c.account.clone(), folder_path: c.path.clone() };
                self.rx = Some(spawn_quick_jobs(vec![job], ctx.clone()));
                self.state = QuickState::Working;
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Some(None) => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).args(&files).spawn();
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }
}

impl eframe::App for QuickDropApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let QuickState::Menu(files) = &self.state {
            let files = files.clone();
            self.state = QuickState::Working;
            self.run_popup(ctx, files);
            if self.rx.is_none() {
                return;
            }
        }
        if self.rx.is_none() {
            self.rx = QUICK_JOBS_RX.with(|r| r.borrow_mut().take());
        }
        if let Some(Ok(res)) = self.rx.as_ref().map(|rx| rx.try_recv()) {
            self.state = match res {
                Ok(s) => {
                    self.done_at = Some(Instant::now());
                    QuickState::Done(s)
                }
                Err(e) => QuickState::Failed(e),
            };
        }
        if let Some(t) = self.done_at {
            let left = Duration::from_millis(1600).saturating_sub(t.elapsed());
            if left.is_zero() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(left);
            }
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_CANVAS)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .rounding(egui::Rounding::same(12.0))
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| match &self.state {
                QuickState::Menu(_) | QuickState::Working => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new("Aktarılıyor…").size(16.0).strong().color(TEXT_PRIMARY));
                    });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(&self.label).color(TEXT_SECONDARY));
                }
                QuickState::Done(summary) => {
                    ui.label(
                        egui::RichText::new("✔ Aktarıldı")
                            .size(16.0)
                            .strong()
                            .color(egui::Color32::from_rgb(34, 197, 94)),
                    );
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(summary).color(TEXT_SECONDARY));
                }
                QuickState::Failed(err) => {
                    ui.label(
                        egui::RichText::new("Aktarılamadı")
                            .size(16.0)
                            .strong()
                            .color(egui::Color32::from_rgb(239, 68, 68)),
                    );
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(err).color(TEXT_SECONDARY));
                    ui.add_space(8.0);
                    if ui.button("Kapat").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
    }
}
