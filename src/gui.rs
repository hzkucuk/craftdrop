use crate::eml::{build_eml_files, normalize_filename, BundleMode};
use crate::mailcraft::{
    build_folder_choices, find_mailcraft_cli, load_last_choice, notify_success, save_last_choice,
    schedule_temp_cleanup, FolderChoice, McpClient, Protocol,
};
use eframe::egui;
use std::fs;
use std::path::PathBuf;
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

struct CraftDropApp {
    files: Vec<PathBuf>,
    choices: Vec<FolderChoice>,
    selected_idx: Option<usize>,
    search: String,
    mode: BundleMode,
    combined_subject: String,
    error_message: Option<String>,
    status_message: Option<String>,
    focus_search_once: bool,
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
            selected_idx: None,
            search: String::new(),
            mode: BundleMode::Separate,
            combined_subject: default_subject,
            error_message: None,
            status_message: None,
            focus_search_once: true,
        };
        app.load_folders();
        app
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

                // Pre-select last used folder if available
                if let Some(last) = load_last_choice() {
                    if let Some(pos) = self.choices.iter().position(|c| {
                        c.account_id == last.account_id && c.folder_path == last.folder_path
                    }) {
                        self.selected_idx = Some(pos);
                        return;
                    }
                }
                self.selected_idx = Some(0);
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
                self.status_message = Some(summary);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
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
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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

            // Folder list
            let query = self.search.trim().to_lowercase();
            let filtered_indices: Vec<usize> = self
                .choices
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    if query.is_empty() {
                        return true;
                    }
                    c.account_label.to_lowercase().contains(&query)
                        || c.folder_path.to_lowercase().contains(&query)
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

            egui::ScrollArea::vertical()
                .id_salt("folders_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for idx in filtered_indices {
                        let choice = &self.choices[idx];
                        let is_selected = self.selected_idx == Some(idx);

                        let row_resp = ui.horizontal(|ui| {
                            // Protocol badge
                            let badge = egui::RichText::new(format!(" {} ", choice.protocol.badge()))
                                .small()
                                .strong()
                                .color(egui::Color32::WHITE)
                                .background_color(protocol_color(choice.protocol));
                            ui.label(badge);

                            let label_text = format!(
                                "{}  ›  {}  ({})",
                                choice.account_label,
                                choice.display_path(),
                                choice.total
                            );
                            ui.selectable_label(is_selected, label_text)
                        });

                        if row_resp.inner.clicked() {
                            self.selected_idx = Some(idx);
                        }
                        if row_resp.inner.double_clicked() {
                            self.selected_idx = Some(idx);
                            self.transfer_selected(ctx);
                            return;
                        }
                    }
                });
        });
    }
}
