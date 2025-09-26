use anyhow::{anyhow, Context, Result};
use image::DynamicImage;
use pdfium_render::prelude::*;

/// Rendu PDF avec pdfium-render. On rend Pdfium 'static (Box::leak) pour simplifier les lifetimes.
pub struct PdfRenderer {
    pdfium: &'static Pdfium,
    doc: Option<PdfDocument<'static>>,
}

impl PdfRenderer {
    /// Essaie d'abord une DLL locale (./pdfium.*), sinon la bibliothèque système.
    pub fn new() -> Result<Self> {
        let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./"))
            .or_else(|_| Pdfium::bind_to_system_library())
            .map_err(|e| anyhow!("Pdfium introuvable (placez pdfium.* à côté de l'exe ou dans le PATH): {e}"))?;

        // Pdfium vit toute la durée du process
        let pdfium_box = Box::new(Pdfium::new(bindings));
        let pdfium: &'static Pdfium = Box::leak(pdfium_box);

        Ok(Self { pdfium, doc: None })
    }

    /// Ouvre un PDF. Retourne le nombre de pages.
    pub fn open_path(&mut self, path: &str) -> Result<usize> {
        let doc = self
            .pdfium
            .load_pdf_from_file(path, None)
            .with_context(|| format!("Open PDF: {path}"))?;

        let pages = doc.pages().len() as usize;

        // Prolonge la lifetime du document vers 'static (sécurisé car pdfium est 'static)
        let doc_static: PdfDocument<'static> =
            unsafe { std::mem::transmute::<PdfDocument<'_>, PdfDocument<'static>>(doc) };

        self.doc = Some(doc_static);
        Ok(pages)
    }

    /// Taille page en points PDF (72 dpi).
    pub fn size_of(&self, page_index: usize) -> Result<(f32, f32)> {
        let doc = self.doc.as_ref().ok_or_else(|| anyhow!("No PDF opened"))?;
        let page = doc.pages().get(page_index as u16).context("Invalid page index")?;
        Ok((page.width().value, page.height().value))
    }

    /// Rendu RGBA8 de la page à une résolution donnée (dpi).
    pub fn render_rgba(&self, page_index: usize, dpi: f32) -> Result<DynamicImage> {
        let doc = self.doc.as_ref().ok_or_else(|| anyhow!("No PDF opened"))?;
        let page = doc.pages().get(page_index as u16).context("Invalid page index")?;

        // points -> pixels
        let scale = dpi / 72.0;
        let width_px  = (page.width().value  * scale).round() as i32;
        let height_px = (page.height().value * scale).round() as i32;

        let cfg = PdfRenderConfig::new()
            .set_target_width(width_px)
            .set_maximum_height(height_px)
            .render_form_data(true);

        // as_image() retourne directement un DynamicImage
        let img: DynamicImage = page.render_with_config(&cfg)?.as_image();

        // Facultatif : si tu veux un buffer RGBA8 garanti
        // let rgba = img.as_rgba8().ok_or_else(|| anyhow!("to RGBA8 failed"))?.to_vec();
        // let buf: ImageBuffer<Rgba<u8>, Vec<u8>> =
        //     ImageBuffer::from_vec(width_px as u32, height_px as u32, rgba)
        //         .ok_or_else(|| anyhow!("Buffer size mismatch"))?;
        // return Ok(DynamicImage::ImageRgba8(buf));

        Ok(img)
    }
}
