//! Fereastra „Refacere index spațial” (Instrumente), preluată din proiectul
//! RefacereIndexSpatial cu aceleași funcții: lista de .gdb / .zip (butoane sau tragere),
//! alegerea motorului GIS, rularea pe un fir separat, jurnalul, raportul final,
//! tema albastru închis / light și fereastra Despre.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use cadastru::i18n::tr;
use eframe::egui::{self, RichText};

use super::engine::{self, Engine};
use super::scan::{self, Source, SourceKind, Status};
use super::worker::{self, EngineChoice, Msg};
use super::{about, theme, util};

pub struct RisApp {
    sources: Vec<Source>,
    engines: Vec<Engine>,
    choice: EngineChoice,
    log: Vec<String>,
    rx: Option<Receiver<Msg>>,
    running: bool,
    done_count: usize,
    total_count: usize,
    report: Option<(String, Option<PathBuf>)>,
    logo: Option<egui::TextureHandle>,
    theme: theme::ThemeKind,
    about: about::About,
    /// Stilul ferestrei (stilul aplicației cu tema modulului), refăcut la schimbarea temei.
    style: Option<(theme::ThemeKind, Arc<egui::Style>)>,
}

impl RisApp {
    pub fn new() -> Self {
        let engines = engine::detect_engines();
        let mut log = vec![tr!("Motoare GIS detectate:").to_string()];
        if engines.is_empty() {
            log.push(tr!("  niciunul - la Start se va descarca GDAL de pe internet").into());
        }
        for e in &engines {
            log.push(format!("  - {}", e.label));
        }
        RisApp {
            sources: vec![],
            engines,
            choice: EngineChoice::Auto,
            log,
            rx: None,
            running: false,
            done_count: 0,
            total_count: 0,
            report: None,
            logo: None,
            theme: theme::ThemeKind::load(),
            about: about::About::default(),
            style: None,
        }
    }

    pub fn add_paths(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            let mut msgs = Vec::new();
            let found = scan::scan_path(&p, &mut msgs);
            self.log.extend(msgs);
            if found.is_empty() {
                self.log.push(tr!("Niciun .gdb gasit in: {}", p.display()));
            }
            for s in found {
                if !self.sources.iter().any(|x| x.path == s.path) {
                    self.log.push(tr!(
                        "Adaugat: {} ({} .gdb)",
                        s.path.display(),
                        s.gdbs.len()
                    ));
                    self.sources.push(s);
                }
            }
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let todo: Vec<(usize, Source)> = self
            .sources
            .iter()
            .enumerate()
            .filter(|(_, s)| s.selected)
            .map(|(i, s)| (i, s.clone()))
            .collect();
        if todo.is_empty() {
            self.log.push(tr!("Nimic selectat.").into());
            return;
        }
        for (i, _) in &todo {
            let s = &mut self.sources[*i];
            s.status = Status::Pending;
            s.engine_used.clear();
            s.message.clear();
        }
        self.total_count = todo.len();
        self.done_count = 0;
        self.report = None;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.running = true;
        let engines = self.engines.clone();
        let choice = self.choice.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            // trezim interfata periodic cat timp lucram
            let (stop_tx, stop_rx) = channel::<()>();
            let c3 = ctx2.clone();
            let vp = super::viewport_id();
            std::thread::spawn(move || {
                while stop_rx.recv_timeout(std::time::Duration::from_millis(250)).is_err() {
                    c3.request_repaint_of(vp);
                }
            });
            worker::run(todo, engines, choice, tx);
            let _ = stop_tx.send(());
            ctx2.request_repaint_of(vp);
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut finished = false;
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Log(s) => self.log.push(s),
                Msg::Item { idx, status, engine, message } => {
                    if let Some(s) = self.sources.get_mut(idx) {
                        if matches!(status, Status::Ok | Status::Failed) {
                            self.done_count += 1;
                        }
                        s.status = status;
                        s.engine_used = engine;
                        s.message = message;
                    }
                }
                Msg::Done { report, report_path } => {
                    self.report = Some((report, report_path));
                    finished = true;
                }
            }
        }
        if finished {
            self.running = false;
            self.rx = None;
        }
    }

    fn engine_choice_label(&self) -> String {
        match &self.choice {
            EngineChoice::Auto => tr!("Automat (Pro > Desktop > QGIS > GDAL > descarcare)").into(),
            EngineChoice::Specific(i) => self.engines.get(*i).map(|e| e.label.clone()).unwrap_or_default(),
            EngineChoice::Download => tr!("GDAL descarcat de pe internet").into(),
        }
    }
}

impl RisApp {
    /// Desenează fereastra modulului. Tema modulului (albastru închis / light) se aplică
    /// numai pe durata acestei ferestre; la final se revine la stilul aplicației Cadastru.
    pub fn ui(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let app_theme = ctx.theme();
        let prev = ctx.style_of(app_theme);
        let style = match &self.style {
            Some((k, st)) if *k == self.theme => st.clone(),
            _ => {
                let mut st = (*prev).clone();
                st.visuals = self.theme.visuals();
                let st = Arc::new(st);
                self.style = Some((self.theme, st.clone()));
                st
            }
        };
        ctx.set_style_of(app_theme, style.clone());
        root.set_style(style);
        self.frame(root);
        ctx.set_style_of(app_theme, prev);
    }

    fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.poll();
        let pal = self.theme.palette();

        // drag & drop de foldere / .gdb / .zip
        let dropped: Vec<PathBuf> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() && !self.running {
            self.add_paths(dropped);
        }

        egui::Panel::top("reindex_top").show(ui, |ui| {
            ui.add_space(6.0);
            if self.logo.is_none() {
                let img = egui::ColorImage::from_rgba_unmultiplied([256, 256], super::LOGO_RGBA);
                self.logo = Some(ctx.load_texture("reindex_logo", img, egui::TextureOptions::LINEAR));
            }
            ui.horizontal(|ui| {
                if let Some(t) = &self.logo {
                    ui.add(egui::Image::new((t.id(), egui::vec2(36.0, 36.0))));
                }
                ui.heading(RichText::new("Refacere Index Spatial").strong());
                ui.label(RichText::new(tr!("File Geodatabase (.gdb) / arhive .zip")).color(pal.weak));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut dark = self.theme == theme::ThemeKind::DarkBlue;
                    if theme::theme_switch(ui, &mut dark) {
                        self.theme = if dark { theme::ThemeKind::DarkBlue } else { theme::ThemeKind::Light };
                        self.theme.save();
                        ctx.request_repaint();
                    }
                    ui.add_space(8.0);
                    if about::info_button(ui, 34.0, &pal)
                        .on_hover_text(tr!("Despre Refacere Index Spațial (autor, licență)"))
                        .clicked()
                    {
                        self.about.open = true;
                    }
                });
            });
            ui.add_space(4.0);
            ui.add_enabled_ui(!self.running, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr!("📁 Adauga folder sau .gdb...")).clicked() {
                        if let Some(dirs) = rfd::FileDialog::new()
                            .set_title(tr!("Alege un folder sau un .gdb"))
                            .pick_folders()
                        {
                            self.add_paths(dirs);
                        }
                    }
                    if ui.button(tr!("🗜 Adauga arhive .zip...")).clicked() {
                        if let Some(files) = rfd::FileDialog::new()
                            .set_title(tr!("Alege arhive .zip care contin .gdb"))
                            .add_filter(tr!("Arhive zip"), &["zip"])
                            .pick_files()
                        {
                            self.add_paths(files);
                        }
                    }
                    if ui.button(tr!("🗑 Goleste lista")).clicked() {
                        self.sources.clear();
                    }
                    ui.separator();
                    ui.label(tr!("Motor:"));
                    let label = self.engine_choice_label();
                    egui::ComboBox::from_id_salt("reindex_engine")
                        .selected_text(label)
                        .width(380.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.choice, EngineChoice::Auto, tr!("Automat (Pro > Desktop > QGIS > GDAL > descarcare)"));
                            for (i, e) in self.engines.iter().enumerate() {
                                ui.selectable_value(&mut self.choice, EngineChoice::Specific(i), e.label.clone());
                            }
                            ui.selectable_value(&mut self.choice, EngineChoice::Download, tr!("GDAL descarcat de pe internet"));
                        });
                    if ui.button("🔄").on_hover_text(tr!("Redetecteaza motoarele GIS")).clicked() {
                        self.engines = engine::detect_engines();
                        self.choice = EngineChoice::Auto;
                        self.log.push(tr!(
                            "Redetectare: {}",
                            if self.engines.is_empty() {
                                tr!("niciun motor local").to_string()
                            } else {
                                self.engines.iter().map(|e| e.label.clone()).collect::<Vec<_>>().join("; ")
                            }
                        ));
                    }
                });
            });
            ui.add_space(6.0);
        });

        egui::Panel::bottom("reindex_bottom")
            .resizable(true)
            .default_size(230.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let n_sel = self.sources.iter().filter(|s| s.selected).count();
                    let btn = egui::Button::new(RichText::new(tr!("▶  START")).size(18.0).strong().color(pal.start_text))
                        .fill(pal.start_btn)
                        .min_size(egui::vec2(140.0, 36.0));
                    if ui.add_enabled(!self.running && n_sel > 0, btn).clicked() {
                        self.start(&ctx);
                    }
                    if self.running {
                        ui.spinner();
                        let frac = if self.total_count > 0 {
                            self.done_count as f32 / self.total_count as f32
                        } else {
                            0.0
                        };
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .text(format!("{} / {}", self.done_count, self.total_count))
                                .desired_width(300.0),
                        );
                    } else {
                        ui.label(tr!("{} obiecte selectate din {}", n_sel, self.sources.len()));
                    }
                    if ui.button(tr!("Copiaza jurnalul")).clicked() {
                        ui.ctx().copy_text(self.log.join("\n"));
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(tr!("Jurnal")).strong());
                egui::Frame::new().fill(pal.log_bg).inner_margin(6.0).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for l in &self.log {
                                let c = if l.contains("SUCCES") || l.contains("[OK]") {
                                    pal.ok
                                } else if l.contains("ESUAT") || l.contains("EROARE") || l.contains("esuat") {
                                    pal.err
                                } else if l.contains("Atentie") || l.contains("indisponibil") {
                                    pal.warn
                                } else {
                                    pal.text
                                };
                                ui.label(RichText::new(l).monospace().color(c));
                            }
                        });
                });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr!("Obiecte selectate")).strong());
                if !self.running {
                    if ui.small_button(tr!("toate")).clicked() {
                        self.sources.iter_mut().for_each(|s| s.selected = true);
                    }
                    if ui.small_button(tr!("niciunul")).clicked() {
                        self.sources.iter_mut().for_each(|s| s.selected = false);
                    }
                }
            });
            ui.separator();
            if self.sources.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(tr!("Adauga un folder, un .gdb sau arhive .zip (sau trage-le aici)"))
                            .weak()
                            .size(16.0),
                    );
                });
                return;
            }
            let mut remove: Option<usize> = None;
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("reindex_sources")
                    .striped(true)
                    .num_columns(9)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        for h in [
                            "",
                            tr!("Tip"),
                            tr!("Nume"),
                            tr!("Folder"),
                            tr!(".gdb continut"),
                            tr!("Dimensiune"),
                            tr!("Stare"),
                            tr!("Motor folosit"),
                            "",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for (i, s) in self.sources.iter_mut().enumerate() {
                            ui.add_enabled(!self.running, egui::Checkbox::without_text(&mut s.selected));
                            ui.label(match s.kind {
                                SourceKind::Gdb => "GDB",
                                SourceKind::Zip => "ZIP",
                            });
                            ui.label(s.path.file_name().unwrap_or_default().to_string_lossy())
                                .on_hover_text(s.path.display().to_string());
                            ui.label(
                                RichText::new(s.path.parent().map(|p| p.display().to_string()).unwrap_or_default())
                                    .color(pal.weak),
                            );
                            let g = s.gdbs.join(", ");
                            ui.label(if g.len() > 50 { format!("{}…", &g.chars().take(50).collect::<String>()) } else { g.clone() })
                                .on_hover_text(g);
                            ui.label(util::human_size(s.size));
                            let (txt, col) = match s.status {
                                Status::Pending => (tr!("in asteptare"), pal.weak),
                                Status::Running => (tr!("in lucru..."), pal.warn),
                                Status::Ok => (tr!("SUCCES"), pal.ok),
                                Status::Failed => (tr!("ESUAT"), pal.err),
                            };
                            let r = ui.label(RichText::new(txt).color(col).strong());
                            if !s.message.is_empty() {
                                r.on_hover_text(&s.message);
                            }
                            ui.label(if s.engine_used.is_empty() { "-" } else { &s.engine_used });
                            if ui.add_enabled(!self.running, egui::Button::new("✖").small()).on_hover_text(tr!("Scoate din lista")).clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
            });
            if let Some(i) = remove {
                self.sources.remove(i);
            }
        });

        // fereastra cu rezultatul final
        let mut close = false;
        if let Some((report, path)) = &self.report {
            let all_ok = self.sources.iter().all(|s| s.status != Status::Failed);
            egui::Window::new(if all_ok { tr!("Finalizat cu succes") } else { tr!("Finalizat cu erori") })
                .id(egui::Id::unique("reindex_result"))
                .collapsible(false)
                .resizable(true)
                .default_width(640.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label(
                        RichText::new(if all_ok {
                            tr!("✔ Toate obiectele au fost reindexate.")
                        } else {
                            tr!("✖ Unele obiecte au esuat (originalele lor nu au fost modificate).")
                        })
                            .color(if all_ok { pal.ok } else { pal.err })
                            .strong(),
                    );
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        ui.label(RichText::new(report).monospace());
                    });
                    if let Some(p) = path {
                        ui.label(tr!("Raport salvat in: {}", p.display()));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(tr!("OK")).clicked() {
                            close = true;
                        }
                        if let Some(p) = path {
                            if ui.button(tr!("Deschide raportul")).clicked() {
                                let _ = open_path(p);
                            }
                        }
                    });
                });
        }
        if close {
            self.report = None;
        }
        self.about.show(&ctx, &pal, self.logo.as_ref());
    }
}

fn open_path(p: &std::path::Path) -> std::io::Result<()> {
    let mut c = std::process::Command::new("explorer.exe");
    c.arg(p);
    c.spawn().map(|_| ())
}
