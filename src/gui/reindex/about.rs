//! Butonul de info (ⓘ) si fereastra "Despre" - acelasi model ca in aplicatia
//! SIRUTA (autor, licenta MIT romana / engleza, cod QR pentru donatii),
//! adaptat la temele acestei aplicatii (albastru inchis / light).
//! (Preluat din proiectul RefacereIndexSpatial.)

use cadastru::i18n::tr;
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Painter, Rect, RichText, Stroke, pos2, vec2};

use super::theme::Palette;

/// Fereastra Despre: distanta minima fata de marginile ferestrei principale.
const ABOUT_MARGIN: f32 = 12.0;
/// Estimare initiala pentru inaltimea ferestrei Despre fara caseta licentei.
const ABOUT_OVERHEAD_EST: f32 = 440.0;
const LICENSE_MIN_H: f32 = 60.0;
const LICENSE_MAX_H: f32 = 240.0;
/// Latura codului QR (puncte).
const QR_SIDE: f32 = 150.0;

const QR_DONATIE: &str = include_str!("../../../assets/reindex_qr_donatie.txt");
pub const QR_DONATIE_URL: &str = "https://www.paypal.com/donate/?hosted_button_id=UKVCUAS5N86Q8&source=qr";

pub struct About {
    pub open: bool,
    license_ro: bool,
    overhead: f32,
}

impl Default for About {
    fn default() -> Self {
        About { open: false, license_ro: true, overhead: ABOUT_OVERHEAD_EST }
    }
}

/// Buton-pictograma rotunjit cu "i" in cerc.
pub fn info_button(ui: &mut egui::Ui, size: f32, pal: &Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), egui::Sense::click());
    let p = ui.painter();
    let hovered = resp.hovered();
    p.rect_filled(rect, CornerRadius::same(8), if hovered { pal.btn_hover } else { pal.btn });
    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(if hovered { 1.5 } else { 1.0 }, if hovered { pal.info } else { pal.border }),
        egui::StrokeKind::Inside,
    );
    if hovered {
        // stralucire discreta
        for (i, a) in [(2.0, 40u8), (4.0, 18u8)] {
            p.rect_stroke(
                rect.expand(i),
                CornerRadius::same((8.0 + i) as u8),
                Stroke::new(1.5, with_alpha(pal.info, a)),
                egui::StrokeKind::Outside,
            );
        }
    }
    icon_info(p, rect.shrink(size * 0.18), pal.info);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "i" in cerc.
fn icon_info(p: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let r = s * 0.42;
    p.circle_stroke(c, r, Stroke::new(2.0, color));
    p.circle_filled(c + vec2(0.0, -r * 0.48), s * 0.065, color);
    p.line_segment([c + vec2(0.0, -r * 0.12), c + vec2(0.0, r * 0.55)], Stroke::new(s * 0.11, color));
}

fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Codul QR (PayPal) pe fond alb, cu module aliniate la pixelii ecranului.
fn qr_code(ui: &mut egui::Ui, side: f32, accent: Color32) -> egui::Response {
    const QUIET: usize = 3;
    let rows: Vec<&[u8]> = QR_DONATIE
        .lines()
        .map(|l| l.trim().as_bytes())
        .filter(|l| !l.is_empty())
        .collect();
    let n = rows.len().max(1);
    let total = (n + 2 * QUIET) as f32;
    let ppp = ui.ctx().pixels_per_point();
    let module_px = ((side * ppp) / total).floor().max(1.0);
    let m = module_px / ppp;
    let size = m * total;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let origin = pos2((rect.min.x * ppp).round() / ppp, (rect.min.y * ppp).round() / ppp);
    let tile = Rect::from_min_size(origin, vec2(size, size));
    let p = ui.painter();
    p.rect_filled(tile, CornerRadius::same(6), Color32::WHITE);
    p.rect_stroke(tile, CornerRadius::same(6), Stroke::new(1.5, accent), egui::StrokeKind::Outside);
    let mut mesh = egui::Mesh::default();
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0;
        while x < row.len() {
            if row[x] != b'1' {
                x += 1;
                continue;
            }
            let start = x;
            while x < row.len() && row[x] == b'1' {
                x += 1;
            }
            let r = Rect::from_min_size(
                origin + vec2((start + QUIET) as f32 * m, (y + QUIET) as f32 * m),
                vec2((x - start) as f32 * m, m),
            );
            mesh.add_colored_rect(r, Color32::BLACK);
        }
    }
    p.add(egui::Shape::mesh(mesh));
    resp
}

impl About {
    pub fn show(&mut self, ctx: &egui::Context, pal: &Palette, logo: Option<&egui::TextureHandle>) {
        if !self.open {
            return;
        }
        let screen_h = ctx.content_rect().height();
        let license_h = (screen_h - 2.0 * ABOUT_MARGIN - self.overhead - 22.0).clamp(LICENSE_MIN_H, LICENSE_MAX_H);
        let mut license_box_h = 0.0f32;
        let modal = egui::Modal::new(egui::Id::unique("reindex_despre"))
            .frame(
                egui::Frame::new()
                    .fill(pal.panel)
                    .corner_radius(CornerRadius::same(14))
                    .stroke(Stroke::new(1.5, pal.accent))
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.horizontal(|ui| {
                    if let Some(t) = logo {
                        ui.add(egui::Image::new((t.id(), vec2(64.0, 64.0))));
                    }
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Refacere Index Spațial").size(26.0).strong().color(pal.accent));
                        ui.label(
                            RichText::new(tr!(
                                "Versiunea {} · modul integrat în Cadastru {}",
                                super::RIS_VERSION,
                                env!("CARGO_PKG_VERSION")
                            ))
                            .color(pal.weak),
                        );
                    });
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(tr!(
                        "Reconstruiește indexul spațial pentru ESRI File Geodatabase (.gdb), direct sau din arhive .zip, folosind ArcGIS Pro, ArcGIS Desktop, QGIS sau GDAL, și suprascrie originalele în același format."
                    ))
                    .color(pal.text),
                );
                ui.add_space(12.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        egui::Grid::new("reindex_despre_grid").num_columns(2).spacing(vec2(14.0, 8.0)).show(ui, |ui| {
                            ui.label(RichText::new(tr!("Autor")).color(pal.weak));
                            ui.label(RichText::new("Ginu Popescu").size(15.5).strong().color(pal.text));
                            ui.end_row();
                            ui.label(RichText::new(tr!("E-mail")).color(pal.weak));
                            ui.hyperlink_to(
                                RichText::new("scriemiaici@protonmail.me").color(pal.accent),
                                "mailto:scriemiaici@protonmail.me",
                            );
                            ui.end_row();
                            ui.label(RichText::new(tr!("Licență")).color(pal.weak));
                            ui.label(RichText::new("MIT").size(15.5).strong().color(pal.info));
                            ui.end_row();
                            ui.label(RichText::new(tr!("Motoare")).color(pal.weak));
                            ui.label(RichText::new("ArcGIS Pro · ArcGIS Desktop · QGIS · GDAL").color(pal.text));
                            ui.end_row();
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr!("Textul licenței:")).color(pal.weak));
                            ui.selectable_value(&mut self.license_ro, true, "Română");
                            ui.selectable_value(&mut self.license_ro, false, "English (original)");
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        ui.allocate_ui_with_layout(vec2(QR_SIDE, QR_SIDE + 24.0), Layout::top_down(Align::Center), |ui| {
                            ui.add_space(2.0);
                            qr_code(ui, QR_SIDE, pal.accent).on_hover_text(tr!("Scanează cu telefonul pentru o donație (PayPal)"));
                            ui.add_space(4.0);
                            ui.hyperlink_to(RichText::new(tr!("Donație · PayPal")).size(12.5).color(pal.accent), QR_DONATIE_URL);
                        });
                    });
                });
                ui.add_space(4.0);
                let license_box = egui::Frame::new()
                    .fill(pal.log_bg)
                    .corner_radius(CornerRadius::same(8))
                    .stroke(Stroke::new(1.0, pal.border))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(license_h).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let src = if self.license_ro { MIT_LICENSE_RO } else { MIT_LICENSE };
                            let text = src.split("\n\n").map(|p| p.replace('\n', " ")).collect::<Vec<_>>().join("\n\n");
                            ui.label(RichText::new(text).size(12.5).color(pal.weak));
                        });
                    });
                license_box_h = license_box.response.rect.height();
                if self.license_ro {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr!("Traducere cu caracter informativ; în caz de neconcordanță, prevalează textul original în limba engleză."))
                            .italics()
                            .size(11.5)
                            .color(pal.weak),
                    );
                }
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(tr!("   Închide   ")).color(pal.accent))).clicked() {
                        self.open = false;
                    }
                });
            });
        let overhead = modal.response.rect.height() - license_box_h;
        if license_box_h > 0.0 && (overhead - self.overhead).abs() > 0.5 {
            self.overhead = overhead;
            ctx.request_repaint();
        }
        if modal.should_close() {
            self.open = false;
        }
    }
}

pub const MIT_LICENSE_RO: &str = "Licența MIT

Drepturi de autor (c) 2026 Ginu Popescu

Se acordă prin prezenta permisiunea, în mod gratuit, oricărei persoane care obține o copie a acestui software și a fișierelor de documentație asociate (denumite în continuare „Software-ul”), de a folosi Software-ul fără restricții, inclusiv, fără a se limita la, drepturile de a utiliza, copia, modifica, îmbina, publica, distribui, sublicenția și/sau vinde copii ale Software-ului, precum și de a permite persoanelor cărora le este furnizat Software-ul să facă același lucru, cu respectarea următoarelor condiții:

Notificarea privind drepturile de autor de mai sus și prezenta notificare de permisiune trebuie incluse în toate copiile sau în toate părțile substanțiale ale Software-ului.

SOFTWARE-UL ESTE FURNIZAT „CA ATARE”, FĂRĂ NICIO GARANȚIE DE NICIUN FEL, EXPRESĂ SAU IMPLICITĂ, INCLUSIV, DAR FĂRĂ A SE LIMITA LA, GARANȚIILE DE VANDABILITATE, DE ADECVARE PENTRU UN ANUMIT SCOP ȘI DE NEÎNCĂLCARE A DREPTURILOR. ÎN NICIUN CAZ AUTORII SAU DEȚINĂTORII DREPTURILOR DE AUTOR NU VOR FI RĂSPUNZĂTORI PENTRU NICIO PRETENȚIE, DAUNĂ SAU ALTĂ RĂSPUNDERE, FIE ÎNTR-O ACȚIUNE CONTRACTUALĂ, DELICTUALĂ SAU DE ALTĂ NATURĂ, CARE DECURGE DIN SAU ESTE ÎN LEGĂTURĂ CU SOFTWARE-UL ORI CU UTILIZAREA SAU ALTE OPERAȚIUNI CU SOFTWARE-UL.";

pub const MIT_LICENSE: &str = "MIT License

Copyright (c) 2026 Ginu Popescu

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the \"Software\"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.";
