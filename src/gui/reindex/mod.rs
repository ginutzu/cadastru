//! Instrumente > „Refacere index spațial (.gdb)…”: modulul RefacereIndexSpatial
//! (același autor, licență MIT) integrat în Cadastru și deschis într-o fereastră separată
//! a sistemului (viewport egui „deferred”), cu aceleași funcții ca aplicația de sine stătătoare:
//!
//! - `scan`: găsirea surselor (.gdb și arhive .zip care conțin .gdb);
//! - `engine`: detectarea și rularea motoarelor GIS (ArcGIS Pro, ArcGIS Desktop, QGIS /
//!   OSGeo4W, GDAL din PATH, GDAL descărcat prin micromamba + conda-forge);
//! - `worker`: copia de lucru, reindexarea cu trecere la motorul următor, suprascrierea
//!   originalului în același format și raportul;
//! - `theme`, `about`: tema albastru închis / light și fereastra Despre;
//! - `app`: interfața.
//!
//! Dosarul de lucru și setările sunt cele ale aplicației originale:
//! `%LOCALAPPDATA%\RefacereIndexSpatial`.

mod about;
mod app;
mod engine;
mod scan;
mod theme;
mod util;
mod worker;

use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub use app::RisApp;

/// Versiunea modulului preluat (proiectul RefacereIndexSpatial).
pub const RIS_VERSION: &str = "1.0.0";

/// Logo-ul modulului, 256 × 256 RGBA.
pub(crate) const LOGO_RGBA: &[u8] = include_bytes!("../../../assets/reindex_logo_256.rgba");

/// Identificatorul ferestrei.
pub fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("cadastru_refacere_index_spatial")
}

fn icon() -> Arc<egui::IconData> {
    static ICON: OnceLock<Arc<egui::IconData>> = OnceLock::new();
    ICON.get_or_init(|| {
        Arc::new(egui::IconData {
            rgba: LOGO_RGBA.to_vec(),
            width: 256,
            height: 256,
        })
    })
    .clone()
}

/// Starea ferestrei, păstrată în aplicație: lista și jurnalul rămân la redeschidere,
/// iar o reindexare pornită continuă și cu fereastra închisă.
#[derive(Default)]
pub struct ReindexWin {
    state: Option<Arc<Mutex<RisApp>>>,
    open: Arc<AtomicBool>,
}

impl ReindexWin {
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Relaxed)
    }

    /// Deschide fereastra (sau o aduce în față dacă e deja deschisă).
    pub fn open(&mut self, ctx: &egui::Context) {
        if self.is_open() {
            ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Focus);
            return;
        }
        if self.state.is_none() {
            #[allow(unused_mut)]
            let mut app = RisApp::new();
            // doar în versiunea de test (debug): listă precompletată, pentru capturi
            #[cfg(debug_assertions)]
            if let Ok(p) = std::env::var("CADASTRU_REINDEX_TEST_PATHS") {
                app.add_paths(std::env::split_paths(&p).collect());
            }
            self.state = Some(Arc::new(Mutex::new(app)));
        }
        self.open.store(true, Ordering::Relaxed);
    }

    /// Se apelează la fiecare cadru al ferestrei principale.
    pub fn show(&self, ctx: &egui::Context) {
        if !self.is_open() {
            return;
        }
        let Some(state) = self.state.clone() else { return };
        let open = self.open.clone();
        let builder = egui::ViewportBuilder::default()
            .with_title("Refacere Index Spatial")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([760.0, 480.0])
            .with_drag_and_drop(true)
            .with_icon(icon());
        ctx.show_viewport_deferred(viewport_id(), builder, move |ui, _class| {
            if ui.input(|i| i.viewport().close_requested()) {
                open.store(false, Ordering::Relaxed);
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
            if let Ok(mut app) = state.lock() {
                app.ui(ui);
            }
        });
    }
}
