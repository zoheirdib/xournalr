use anyhow::Result;
use eframe::{
    egui,
    egui::{Color32, ColorImage, Pos2, Shape, Stroke, TextureHandle, Vec2},
};
use image::{DynamicImage, GenericImageView};
use std::time::{SystemTime, UNIX_EPOCH};

use xournalr_core::{Layer, NotesDoc, NotesPage, Stroke as InkStroke, StrokePoint, ToolKind};
use xournalr_io_pdf::PdfRenderer;

fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter("info").init();
    let opts = eframe::NativeOptions::default();
    eframe::run_native("XournalR (native)", opts, Box::new(|_cc| Box::new(App::new()))).map_err(Into::into)
}

struct App {
    pdf: PdfRenderer,
    pages: Vec<PageTex>,
    zoom: f32,
    doc: NotesDoc,
    active_layer: usize,
    tool: ToolKind,
    tool_width: f32,
    tool_color: Color32,
    drawing: Option<usize>, // index du stroke en cours
}

struct PageTex {
    size: Vec2,
    tex: TextureHandle,
}

impl App {
    fn new() -> Self {
        Self {
            pdf: PdfRenderer::new().expect("pdfium init"),
            pages: vec![],
            zoom: 1.5,
            doc: NotesDoc::new(),
            active_layer: 0,
            tool: ToolKind::Pen,
            tool_width: 3.0,
            tool_color: Color32::from_rgb(26, 26, 26),
            drawing: None,
        }
    }

    fn open_pdf(&mut self, ctx: &egui::Context, path: &str) {
        if let Ok(n) = self.pdf.open_path(path) {
            self.pages.clear();
            self.doc.pages.clear();

            for i in 0..n {
                let (w, h) = self.pdf.size_of(i).unwrap_or((595.0, 842.0));
                // Rendu à dpi = zoom * 72
                let img = self.pdf.render_rgba(i, self.zoom * 72.0).expect("render");
                let (tw, th) = img.dimensions();
                let tex = Self::image_to_texture(ctx, img);
                self.pages.push(PageTex {
                    size: Vec2::new(tw as f32, th as f32),
                    tex,
                });
                self.doc.pages.push(NotesPage {
                    width: w,
                    height: h,
                    layers: vec![Layer {
                        name: "Ink".into(),
                        visible: true,
                        strokes: vec![],
                    }],
                });
            }
        }
    }

    fn image_to_texture(ctx: &egui::Context, img: DynamicImage) -> TextureHandle {
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let ci = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
        ctx.load_texture("page", ci, egui::TextureOptions::LINEAR)
    }

    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // --- Barre d'outils ---
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Ouvrir PDF").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                        self.open_pdf(ctx, path.to_string_lossy().as_ref());
                    }
                }
                ui.separator();

                ui.label("Outil:");
                ui.selectable_value(&mut self.tool, ToolKind::Pen, "Stylo");
                ui.selectable_value(&mut self.tool, ToolKind::Highlighter, "Surligneur");

                ui.add(egui::Slider::new(&mut self.tool_width, 1.0..=16.0).text("épaisseur"));

                ui.separator();
                ui.label("Couleur:");
                if ui.button("Noir").clicked() { self.tool_color = Color32::from_rgb(20,20,20); }
                if ui.button("Rouge").clicked() { self.tool_color = Color32::from_rgb(220,40,40); }
                if ui.button("Bleu").clicked() { self.tool_color = Color32::from_rgb(40,80,220); }
                if ui.button("Vert").clicked() { self.tool_color = Color32::from_rgb(50,160,60); }
                if ui.button("Jaune").clicked() { self.tool_color = Color32::from_rgb(240,210,50); }
            });
        });

        // --- Zone centrale ---
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.pages.is_empty() {
                ui.heading("Ouvrez un PDF pour commencer");
                return;
            }

            egui::ScrollArea::both().show(ui, |ui| {
                for (pi, ptex) in self.pages.iter().enumerate() {
                    // image PDF (forcer la taille affichée)
                    let _img_resp = ui.add(egui::Image::new(&ptex.tex).fit_to_exact_size(ptex.size));

                    // Painter overlay pour dessiner par-dessus
                    let (resp, painter) = ui.allocate_painter(ptex.size, egui::Sense::drag());

                    // Souris comme stylo : clic gauche maintenu
                    let inside = ui.rect_contains_pointer(resp.rect);
                    let primary_down = ui.input(|i| i.pointer.primary_down());

                    // Début de trait : première frame de maintien à l'intérieur
                    if inside && primary_down && self.drawing.is_none() {
                        let rgb = self.tool_color;
                        let packed =
                            ((rgb.r() as u32) << 16) | ((rgb.g() as u32) << 8) | (rgb.b() as u32);

                        let stroke = InkStroke {
                            tool: self.tool.clone(),
                            color: packed,
                            width: self.tool_width,
                            points: vec![],
                        };
                        if let Some(page) = self.doc.pages.get_mut(pi) {
                            page.layers[self.active_layer].strokes.push(stroke);
                            self.drawing = Some(page.layers[self.active_layer].strokes.len() - 1);
                        }
                    }

                    // Pendant le maintien : on échantillonne la position de la souris
                    if primary_down {
                        if let Some(si) = self.drawing {
                            if let Some(pointer) = ui.input(|i| i.pointer.latest_pos()) {
                                let pos = pointer - resp.rect.min; // coords locales
                                let pt = StrokePoint { x: pos.x, y: pos.y, p: 1.0, t: Self::now_ms() };
                                if let Some(page) = self.doc.pages.get_mut(pi) {
                                    if let Some(layer) = page.layers.get_mut(self.active_layer) {
                                        if let Some(stroke) = layer.strokes.get_mut(si) {
                                            // évite les doublons consécutifs
                                            if stroke.points.last().map(|q| (q.x, q.y)) != Some((pt.x, pt.y)) {
                                                stroke.points.push(pt);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Fin de trait : on relâche
                    if ui.input(|i| i.pointer.any_released()) {
                        self.drawing = None;
                    }

                    // Rendu des traits
                    if let Some(page) = self.doc.pages.get(pi) {
                        for s in &page.layers[self.active_layer].strokes {
                            if s.points.len() < 2 { continue; }

                            let mut pts: Vec<Pos2> = Vec::with_capacity(s.points.len());
                            for p in &s.points {
                                pts.push(resp.rect.min + egui::vec2(p.x, p.y));
                            }

                            let mut color = Color32::from_rgb(
                                ((s.color >> 16) & 0xFF) as u8,
                                ((s.color >>  8) & 0xFF) as u8,
                                ( s.color        & 0xFF) as u8,
                            );

                            let w = if matches!(s.tool, ToolKind::Highlighter) {
                                // surligneur = plus épais + alpha faible
                                color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 64);
                                s.width * 1.6
                            } else {
                                s.width
                            };

                            painter.add(Shape::line(pts, Stroke { width: w, color }));
                        }
                    }

                    ui.add_space(24.0);
                }
            });
        });
    }
}