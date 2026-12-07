use crate::eml::{build_eml_files, normalize_filename, BundleMode};
use crate::logger;
use crate::mailcraft::{
    build_folder_choices, find_mailcraft_cli, load_recent_choices, notify_success,
    save_last_choice, schedule_temp_cleanup, FolderChoice, McpClient, Protocol,
};
use eframe::egui;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon as TrayIconImage, TrayIcon, TrayIconBuilder};
use uuid::Uuid;

pub fn run_gui(files: Vec<PathBuf>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CraftDrop — MailCraft Klasörüne Aktar")
            .with_inner_size([560.0, 560.0])
            .with_min_inner_size([440.0, 420.0]),
        ..Default::default()
    };

    eframe::run_native(
        "CraftDrop",
        options,
        Box::new(move |_cc| Ok(Box::new(CraftDropApp::new(files)))),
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

fn build_account_trees(choices: &[FolderChoice], allowed: Option<&HashSet<usize>>) -> Vec<AccountTree> {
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
        insert_tree_path(&mut nodes[pos].children, account_id, &node_id, rest, choice_idx, total);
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
                if self.choices.is_empty() {
                    self.error_message = Some(
                        "MailCraft içinde listelenecek klasör bulunamadı. MailCraft'ın açık olduğundan emin olun.".to_string(),
                    );
                    return;
                }

                // Resolve recent folder choices and pre-select the most recent one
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

fn format_total_size(files: &[PathBuf]) -> String {
    let total: u64 = files
        .iter()
        .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
        .sum();
    if total >= 1024 * 1024 {
        format!("{:.1} MB", total as f64 / (1024.0 * 1024.0))
    } else if total >= 1024 {
        format!("{:.1} KB", total as f64 / 1024.0)
    } else {
        format!("{} B", total)
    }
}

impl eframe::App for CraftDropApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Support dragging additional files directly into the CraftDrop window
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

        egui::TopBottomPanel::bottom("bottom_bar")
            .frame(egui::Frame::default().inner_margin(egui::Margin::symmetric(12.0, 10.0)))
            .show(ctx, |ui| {
                if let Some(idx) = self.selected_idx {
                    if let Some(target) = self.choices.get(idx) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "[{}] {}",
                                    target.protocol.badge(),
                                    target.protocol.behavior_note()
                                ))
                                .small()
                                .color(egui::Color32::GRAY),
                            );
                        });
                        ui.add_space(4.0);
                    }
                }

                ui.horizontal(|ui| {
                    if ui.button("İptal (Esc)").clicked() {
                        if self.embedded_in_tray {
                            self.finished = true;
                        } else {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_send = !self.files.is_empty() && self.selected_idx.is_some();
                        let btn = egui::Button::new(
                            egui::RichText::new("Klasöre Aktar (Enter)").strong(),
                        );
                        if ui.add_enabled(can_send, btn).clicked()
                            || (enter_pressed && can_send)
                        {
                            self.transfer_selected(ctx);
                        }
                    });
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            // Selected files summary
            ui.horizontal(|ui| {
                ui.heading(format!(
                    "Seçilen Dosyalar ({} • {})",
                    self.files.len(),
                    format_total_size(&self.files)
                ));
            });

            egui::ScrollArea::vertical()
                .id_salt("files_scroll")
                .max_height(88.0)
                .show(ui, |ui| {
                    let mut remove_idx = None;
                    for (i, path) in self.files.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("• {}", normalize_filename(path)));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("×").on_hover_text("Listeden çıkar").clicked() {
                                        remove_idx = Some(i);
                                    }
                                },
                            );
                        });
                    }
                    if let Some(i) = remove_idx {
                        self.files.remove(i);
                    }
                });

            // Multi-file mode options
            if self.files.len() > 1 {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Aktarım şekli:");
                    ui.radio_value(
                        &mut self.mode,
                        BundleMode::Separate,
                        format!("Ayrı kayıtlar ({} öğe)", self.files.len()),
                    );
                    ui.radio_value(
                        &mut self.mode,
                        BundleMode::Combined,
                        "Tek kayıt (hepsi ekli)",
                    );
                });
                if self.mode == BundleMode::Combined {
                    ui.horizontal(|ui| {
                        ui.label("Kayıt başlığı:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.combined_subject)
                                .desired_width(f32::INFINITY),
                        );
                    });
                }
            }

            ui.separator();

            if let Some(err) = self.error_message.clone() {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgba_unmultiplied(220, 38, 38, 28))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(239, 68, 68)));
                        ui.add_space(6.0);
                        if ui.button("Tekrar Dene").clicked() {
                            self.load_folders();
                        }
                    });
                ui.add_space(6.0);
            }

            // Folder search bar
            ui.horizontal(|ui| {
                ui.label("Hedef Klasör:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Klasör, hesap veya POP/IMAP ara...")
                        .desired_width(f32::INFINITY),
                );
                if self.focus_search_once {
                    resp.request_focus();
                    self.focus_search_once = false;
                }
            });

            ui.add_space(6.0);

            // Account & Folder Tree View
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

            egui::ScrollArea::vertical()
                .id_salt("folders_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Recently used paths (quick access)
                    if !searching && !self.recent_indices.is_empty() {
                        ui.label(
                            egui::RichText::new("Son Kullanılan Klasörler")
                                .small()
                                .strong()
                                .color(egui::Color32::GRAY),
                        );
                        let recents = self.recent_indices.clone();
                        for idx in recents {
                            if let Some(c) = self.choices.get(idx) {
                                let is_selected = self.selected_idx == Some(idx);
                                let resp = ui.horizontal(|ui| {
                                    let badge = egui::RichText::new(format!(" {} ", c.protocol.badge()))
                                        .small()
                                        .strong()
                                        .color(egui::Color32::WHITE)
                                        .background_color(protocol_color(c.protocol));
                                    ui.label(badge);
                                    ui.selectable_label(
                                        is_selected,
                                        format!("{}  ›  {}", c.account_label, c.display_path()),
                                    )
                                });
                                if resp.inner.clicked() {
                                    self.selected_idx = Some(idx);
                                    self.expand_ancestors_for(idx);
                                }
                                if resp.inner.double_clicked() {
                                    double_clicked_idx = Some(idx);
                                }
                            }
                        }
                        ui.separator();
                    }

                    for acc in &trees {
                        let acc_key = format!("acc::{}", acc.account_id);
                        let is_open = searching || self.expanded_nodes.contains(&acc_key);

                        ui.horizontal(|ui| {
                            let arrow = if is_open { "▾" } else { "▸" };
                            if ui.small_button(arrow).clicked() {
                                if is_open {
                                    self.expanded_nodes.remove(&acc_key);
                                } else {
                                    self.expanded_nodes.insert(acc_key.clone());
                                }
                            }
                            let badge = egui::RichText::new(format!(" {} ", acc.protocol.badge()))
                                .small()
                                .strong()
                                .color(egui::Color32::WHITE)
                                .background_color(protocol_color(acc.protocol));
                            ui.label(badge);

                            let header_resp = ui.selectable_label(
                                false,
                                egui::RichText::new(format!(
                                    "{}  ({} klasör)",
                                    acc.account_label, acc.folder_count
                                ))
                                .strong(),
                            );
                            if header_resp.clicked() {
                                if is_open {
                                    self.expanded_nodes.remove(&acc_key);
                                } else {
                                    self.expanded_nodes.insert(acc_key.clone());
                                }
                            }
                        });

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

            if let Some(idx) = double_clicked_idx {
                self.selected_idx = Some(idx);
                self.transfer_selected(ctx);
            }
        });
    }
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

        ui.horizontal(|ui| {
            ui.add_space((depth as f32) * 16.0);
            if has_children {
                let arrow = if is_open { "▾" } else { "▸" };
                if ui.small_button(arrow).clicked() {
                    if is_open {
                        self.expanded_nodes.remove(&node.id);
                    } else {
                        self.expanded_nodes.insert(node.id.clone());
                    }
                }
            } else {
                ui.add_space(20.0);
            }

            let label = if node.choice_idx.is_some() {
                format!("{}  ({})", node.name, node.total)
            } else {
                node.name.clone()
            };

            let resp = ui.selectable_label(is_selected, label);
            if resp.clicked() {
                if let Some(idx) = node.choice_idx {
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
        });

        if has_children && is_open {
            for child in &node.children {
                self.render_folder_node(ui, child, depth + 1, searching, double_clicked_idx);
            }
        }
    }
}

fn build_tray_icon_image() -> Result<TrayIconImage, String> {
    // Crisp 22x22 monochrome envelope + drop-arrow icon (template-friendly on macOS & Windows)
    const SIZE: usize = 22;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let mut set_px = |x: usize, y: usize| {
        if x < SIZE && y < SIZE {
            let idx = (y * SIZE + x) * 4;
            rgba[idx] = 255;
            rgba[idx + 1] = 255;
            rgba[idx + 2] = 255;
            rgba[idx + 3] = 255;
        }
    };

    // Envelope outline (x: 2..=19, y: 8..=19)
    for x in 2..=19 {
        set_px(x, 8);
        set_px(x, 9);
        set_px(x, 18);
        set_px(x, 19);
    }
    for y in 8..=19 {
        set_px(2, y);
        set_px(3, y);
        set_px(18, y);
        set_px(19, y);
    }
    // Envelope V-flap
    for step in 0..=7 {
        set_px(3 + step, 9 + step / 2 + 1);
        set_px(18 - step, 9 + step / 2 + 1);
    }
    // Downward drop arrow entering envelope (top center)
    for y in 1..=10 {
        set_px(10, y);
        set_px(11, y);
    }
    for d in 1..=3 {
        set_px(10 - d, 10 - d);
        set_px(11 + d, 10 - d);
    }

    TrayIconImage::from_rgba(rgba, SIZE as u32, SIZE as u32)
        .map_err(|e| format!("Tepsi ikonu oluşturulamadı: {}", e))
}

struct TrayState {
    _tray: TrayIcon,
    id_pick: MenuId,
    id_settings: MenuId,
    id_logs: MenuId,
    id_quit: MenuId,
}

fn create_tray() -> Option<TrayState> {
    let icon = match build_tray_icon_image() {
        Ok(i) => i,
        Err(e) => {
            logger::error(&e);
            return None;
        }
    };

    let item_pick = MenuItem::new("Dosya Seç ve Aktar...", true, None);
    let item_settings = MenuItem::new("Ayarlar ve Durum", true, None);
    let item_logs = MenuItem::new("Log Dosyasını Aç", true, None);
    let item_quit = MenuItem::new("Çıkış", true, None);

    let id_pick = item_pick.id().clone();
    let id_settings = item_settings.id().clone();
    let id_logs = item_logs.id().clone();
    let id_quit = item_quit.id().clone();

    let menu = Menu::new();
    let _ = menu.append(&item_pick);
    let _ = menu.append(&item_settings);
    let _ = menu.append(&item_logs);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&item_quit);

    let mut builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("CraftDrop — MailCraft Klasörüne Aktar")
        .with_icon(icon);

    #[cfg(target_os = "macos")]
    {
        builder = builder.with_icon_as_template(true);
    }

    match builder.build() {
        Ok(tray) => {
            logger::info("Menü çubuğu / sistem tepsisi ikonu oluşturuldu.");
            Some(TrayState {
                _tray: tray,
                id_pick,
                id_settings,
                id_logs,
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
        viewport: egui::ViewportBuilder::default()
            .with_title("CraftDrop — Ayarlar ve Durum")
            .with_inner_size([540.0, 500.0])
            .with_min_inner_size([460.0, 420.0])
            .with_visible(!start_hidden),
        ..Default::default()
    };

    eframe::run_native(
        "CraftDrop",
        options,
        Box::new(move |_cc| {
            let tray = create_tray();
            Ok(Box::new(SetupApp::new(tray)))
        }),
    )
    .map_err(|e| format!("Kurulum penceresi açılamadı: {}", e))
}

struct SetupApp {
    tray: Option<TrayState>,
    installed: bool,
    autostart: bool,
    install_status: Option<Result<String, String>>,
    autostart_status: Option<Result<String, String>>,
    connection_status: Option<Result<String, String>>,
    active_drop: Option<CraftDropApp>,
    quitting: bool,
}

impl SetupApp {
    fn new(tray: Option<TrayState>) -> Self {
        let mut app = Self {
            tray,
            installed: crate::install::is_installed(),
            autostart: crate::install::is_autostart_enabled(),
            install_status: None,
            autostart_status: None,
            connection_status: None,
            active_drop: None,
            quitting: false,
        };
        app.test_connection();
        app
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
                    format!("MailCraft bağlantısı hazır:\n• {}", list.join("\n• "))
                };
                logger::info(&format!("Bağlantı testi başarılı ({} hesap).", accounts.len()));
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
        let id_logs = tray.id_logs.clone();
        let id_quit = tray.id_quit.clone();

        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == id_pick {
                self.pick_files_and_drop(ctx);
            } else if event.id == id_settings {
                self.active_drop = None;
                self.installed = crate::install::is_installed();
                self.autostart = crate::install::is_autostart_enabled();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            } else if event.id == id_logs {
                logger::open_log_file();
            } else if event.id == id_quit {
                logger::info("Menü çubuğundan çıkış yapıldı.");
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.tray.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
            self.handle_tray_events(ctx);

            // Hide to menu bar instead of quitting when user clicks window close button
            if !self.quitting && ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.active_drop = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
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

        // Dropping files directly onto the CraftDrop window switches straight to folder picker!
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .filter(|p| p.is_file())
                .collect()
        });
        if !dropped.is_empty() {
            let mut drop_app = CraftDropApp::new(dropped);
            drop_app.embedded_in_tray = self.tray.is_some();
            self.active_drop = Some(drop_app);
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

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(format!("CraftDrop v{}", env!("CARGO_PKG_VERSION")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Dosya Seç ve Aktar...").clicked() {
                        self.pick_files_and_drop(ctx);
                    }
                });
            });
            ui.label("PDF ve dosyaları e-posta göndermeden doğrudan MailCraft klasörlerine aktarın.");
            ui.add_space(8.0);

            // 1. OS Right-click integration
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.strong("1. Sağ Tık Menü Entegrasyonu:");
                    if self.installed {
                        ui.label(
                            egui::RichText::new("Kurulu ✓")
                                .strong()
                                .color(egui::Color32::from_rgb(22, 163, 74)),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Kurulu değil")
                                .color(egui::Color32::from_rgb(217, 119, 6)),
                        );
                    }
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
                            ui.label(
                                egui::RichText::new(msg)
                                    .small()
                                    .color(egui::Color32::from_rgb(22, 163, 74)),
                            );
                        }
                        Err(err) => {
                            ui.label(
                                egui::RichText::new(err)
                                    .small()
                                    .color(egui::Color32::from_rgb(239, 68, 68)),
                            );
                        }
                    }
                }
            });

            ui.add_space(8.0);

            // 2. Startup & Menu Bar settings + Logs
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong("2. Program Ayarları & Günlükler");
                ui.add_space(4.0);
                let mut autostart = self.autostart;
                if ui
                    .checkbox(&mut autostart, "Bilgisayar açılışında menü çubuğunda başlat")
                    .changed()
                {
                    let res = crate::install::set_autostart(autostart);
                    self.autostart = crate::install::is_autostart_enabled();
                    self.autostart_status = Some(res);
                }
                if let Some(res) = &self.autostart_status {
                    match res {
                        Ok(msg) => {
                            ui.label(
                                egui::RichText::new(msg)
                                    .small()
                                    .color(egui::Color32::from_rgb(22, 163, 74)),
                            );
                        }
                        Err(err) => {
                            ui.label(
                                egui::RichText::new(err)
                                    .small()
                                    .color(egui::Color32::from_rgb(239, 68, 68)),
                            );
                        }
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Log Dosyasını Aç").clicked() {
                        logger::open_log_file();
                    }
                    ui.label(
                        egui::RichText::new(logger::log_file_path().to_string_lossy().as_ref())
                            .small()
                            .color(egui::Color32::GRAY),
                    );
                });
            });

            ui.add_space(8.0);

            // 3. MailCraft connection check
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.strong("3. MailCraft Bağlantı Durumu");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Tekrar Test Et").clicked() {
                            self.test_connection();
                        }
                    });
                });
                ui.add_space(6.0);
                match &self.connection_status {
                    Some(Ok(msg)) => {
                        ui.label(
                            egui::RichText::new(msg)
                                .small()
                                .color(egui::Color32::from_rgb(22, 163, 74)),
                        );
                    }
                    Some(Err(err)) => {
                        ui.label(
                            egui::RichText::new(err)
                                .small()
                                .color(egui::Color32::from_rgb(239, 68, 68)),
                        );
                    }
                    None => {
                        ui.label("Kontrol ediliyor...");
                    }
                }
            });

            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "İpucu: Menü çubuğundaki simgeden, Finder sağ tık menüsünden veya dosyaları bu pencereye sürükleyip bırakarak aktarabilirsiniz.",
                )
                .small()
                .color(egui::Color32::GRAY),
            );
        });
    }
}
