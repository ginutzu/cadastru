//! Teme: "Albastru" (inchisa, inspirata din paleta ancpi.ro) si "Light".
//! Contine si comutatorul clasic soare / semiluna.
//! (Preluat din proiectul RefacereIndexSpatial; în Cadastru tema se aplică numai în
//! fereastra Refacere index spațial, prin `visuals()`.)

use cadastru::i18n::tr;
use eframe::egui::{self, Color32, CornerRadius, Stroke, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Light,
    DarkBlue,
}

/// Culorile folosite de aplicatie in afara widget-urilor egui.
#[derive(Clone, Copy)]
pub struct Palette {
    pub log_bg: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub ok: Color32,
    pub err: Color32,
    pub warn: Color32,
    pub start_btn: Color32,
    pub start_text: Color32,
    /// Fundalul ferestrei Despre.
    pub panel: Color32,
    /// Accentul principal (titluri, linkuri, chenare).
    pub accent: Color32,
    /// Culoarea pictogramei de info si a licentei.
    pub info: Color32,
    pub border: Color32,
    pub btn: Color32,
    pub btn_hover: Color32,
}

// Paleta ancpi.ro (masurata pe site): fundal #16263F, panouri #13213A,
// cel mai inchis #081120, accent #1D4F8F / #23386C, galben #FFD400,
// text #E3EAF4, link #8CBCFF.
const NAVY: Color32 = Color32::from_rgb(22, 38, 63);
const NAVY_PANEL: Color32 = Color32::from_rgb(19, 33, 58);
const NAVY_DEEP: Color32 = Color32::from_rgb(8, 17, 32);
const NAVY_WIDGET: Color32 = Color32::from_rgb(35, 56, 108);
const NAVY_HOVER: Color32 = Color32::from_rgb(45, 72, 135);
const ACCENT: Color32 = Color32::from_rgb(29, 79, 143);
const GOLD: Color32 = Color32::from_rgb(255, 212, 0);
const ICE: Color32 = Color32::from_rgb(227, 234, 244);
const LINK: Color32 = Color32::from_rgb(140, 188, 255);

impl ThemeKind {
    pub fn palette(self) -> Palette {
        match self {
            ThemeKind::DarkBlue => Palette {
                log_bg: NAVY_DEEP,
                text: ICE,
                weak: Color32::from_rgb(150, 170, 200),
                ok: Color32::from_rgb(110, 210, 140),
                err: Color32::from_rgb(255, 115, 110),
                warn: GOLD,
                start_btn: GOLD,
                start_text: NAVY_DEEP,
                panel: NAVY_PANEL,
                accent: LINK,
                info: GOLD,
                border: NAVY_WIDGET,
                btn: NAVY_WIDGET,
                btn_hover: NAVY_HOVER,
            },
            ThemeKind::Light => Palette {
                log_bg: Color32::from_rgb(244, 247, 251),
                text: Color32::from_rgb(25, 35, 55),
                weak: Color32::from_rgb(95, 110, 135),
                ok: Color32::from_rgb(20, 130, 60),
                err: Color32::from_rgb(195, 40, 35),
                warn: Color32::from_rgb(170, 110, 0),
                start_btn: ACCENT,
                start_text: Color32::WHITE,
                panel: Color32::WHITE,
                accent: ACCENT,
                info: ACCENT,
                border: Color32::from_rgb(190, 205, 225),
                btn: Color32::from_rgb(228, 235, 245),
                btn_hover: Color32::from_rgb(210, 223, 241),
            },
        }
    }

    /// Aspectul egui al temei (aplicat de fereastra modulului numai pe durata cadrului ei).
    pub fn visuals(self) -> egui::Visuals {
        match self {
            ThemeKind::DarkBlue => {
                let mut v = egui::Visuals::dark();
                v.panel_fill = NAVY;
                v.window_fill = NAVY_PANEL;
                v.extreme_bg_color = NAVY_DEEP;
                v.faint_bg_color = NAVY_PANEL;
                v.hyperlink_color = LINK;
                v.override_text_color = Some(ICE);
                v.window_stroke = Stroke::new(1.0, ACCENT);
                v.selection.bg_fill = ACCENT;
                v.selection.stroke = Stroke::new(1.0, ICE);
                v.widgets.noninteractive.bg_fill = NAVY;
                v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, NAVY_WIDGET);
                v.widgets.inactive.bg_fill = NAVY_WIDGET;
                v.widgets.inactive.weak_bg_fill = NAVY_WIDGET;
                v.widgets.hovered.bg_fill = NAVY_HOVER;
                v.widgets.hovered.weak_bg_fill = NAVY_HOVER;
                v.widgets.hovered.bg_stroke = Stroke::new(1.0, LINK);
                v.widgets.active.bg_fill = ACCENT;
                v.widgets.active.weak_bg_fill = ACCENT;
                v.widgets.open.weak_bg_fill = NAVY_WIDGET;
                v
            }
            ThemeKind::Light => {
                let mut v = egui::Visuals::light();
                let bg = Color32::from_rgb(250, 251, 253);
                v.panel_fill = bg;
                v.window_fill = Color32::WHITE;
                v.extreme_bg_color = Color32::WHITE;
                v.faint_bg_color = Color32::from_rgb(236, 241, 248);
                v.hyperlink_color = ACCENT;
                v.override_text_color = Some(Color32::from_rgb(25, 35, 55));
                v.selection.bg_fill = Color32::from_rgb(190, 212, 240);
                v.selection.stroke = Stroke::new(1.0, ACCENT);
                v.widgets.inactive.bg_fill = Color32::from_rgb(228, 235, 245);
                v.widgets.inactive.weak_bg_fill = Color32::from_rgb(228, 235, 245);
                v.widgets.hovered.bg_fill = Color32::from_rgb(210, 223, 241);
                v.widgets.hovered.weak_bg_fill = Color32::from_rgb(210, 223, 241);
                v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
                v.widgets.active.bg_fill = Color32::from_rgb(190, 212, 240);
                v.widgets.active.weak_bg_fill = Color32::from_rgb(190, 212, 240);
                v
            }
        }
    }

    fn settings_file() -> std::path::PathBuf {
        super::util::app_data_dir().join("setari.txt")
    }

    /// Tema salvata la ultima utilizare (implicit: albastru inchis).
    pub fn load() -> Self {
        match std::fs::read_to_string(Self::settings_file()) {
            Ok(s) if s.contains("tema=light") => ThemeKind::Light,
            _ => ThemeKind::DarkBlue,
        }
    }

    pub fn save(self) {
        let _ = std::fs::create_dir_all(super::util::app_data_dir());
        let v = match self {
            ThemeKind::Light => "tema=light\n",
            ThemeKind::DarkBlue => "tema=albastru\n",
        };
        let _ = std::fs::write(Self::settings_file(), v);
    }
}

/// Comutator clasic: soare in stanga (light), semiluna in dreapta (inchis).
/// Intoarce true daca s-a schimbat.
pub fn theme_switch(ui: &mut egui::Ui, dark: &mut bool) -> bool {
    let size = Vec2::new(58.0, 28.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *dark = !*dark;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *dark);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let r = rect.height() / 2.0;
        // pista
        let track_light = Color32::from_rgb(160, 200, 240);
        let track_dark = NAVY_DEEP;
        let track = lerp_color(track_light, track_dark, t);
        p.rect(
            rect,
            CornerRadius::same(r as u8),
            track,
            Stroke::new(1.5, lerp_color(ACCENT, LINK, t)),
            egui::StrokeKind::Inside,
        );
        // stelute pe pista in modul inchis
        if t > 0.5 {
            let a = ((t - 0.5) * 2.0 * 255.0) as u8;
            for (dx, dy, s) in [(10.0, -5.0, 1.3), (17.0, 4.0, 1.0), (24.0, -2.0, 0.8)] {
                p.circle_filled(
                    egui::pos2(rect.left() + dx, rect.center().y + dy),
                    s,
                    Color32::from_rgba_unmultiplied(255, 255, 255, a),
                );
            }
        }
        // butonul (knob)
        let kx = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
        let c = egui::pos2(kx, rect.center().y);
        let kr = r - 3.0;
        let knob = lerp_color(Color32::from_rgb(255, 255, 255), NAVY_WIDGET, t);
        p.circle(c, kr, knob, Stroke::new(1.0, lerp_color(ACCENT, GOLD, t)));
        if t < 0.5 {
            // soare
            let sun = Color32::from_rgb(245, 170, 0);
            p.circle_filled(c, kr * 0.42, sun);
            for i in 0..8 {
                let ang = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::angled(ang);
                p.line_segment([c + d * kr * 0.58, c + d * kr * 0.82], Stroke::new(1.6, sun));
            }
        } else {
            // semiluna: disc galben acoperit partial de un disc de culoarea butonului
            p.circle_filled(c, kr * 0.62, GOLD);
            p.circle_filled(c + Vec2::new(kr * 0.32, -kr * 0.22), kr * 0.55, knob);
        }
    }
    let tip = if *dark {
        tr!("Tema: albastru inchis (click pentru light)")
    } else {
        tr!("Tema: light (click pentru albastru inchis)")
    };
    resp.on_hover_text(tip).changed()
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}
