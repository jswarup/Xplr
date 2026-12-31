use crate::files::Entry;
use eframe::egui::{self, ColorImage, TextureHandle, Ui};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

pub fn supported(entry: &Entry) -> bool {
    !entry.folder
        && !entry.link
        && matches!(
            entry.key.rsplit_once('.').map(|(_, s)| s),
            Some("jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "ico")
        )
}

pub struct Decoded {
    pub pixels: ColorImage,
    pub dimensions: (u32, u32),
    pub source: Arc<DynamicImage>,
}

fn read_image(path: &Path) -> Result<DynamicImage, String> {
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || crate::files::is_link(&meta) || meta.len() > 64 * 1024 * 1024 {
        return Err("Preview requires a regular image up to 64 MiB.".into());
    }
    let mut reader = ImageReader::open(path).map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(200 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    if decoder.total_bytes() > 160 * 1024 * 1024 {
        return Err("Image too large to preview.".into());
    }
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(image)
}

pub fn decode(path: &Path) -> Result<Decoded, String> {
    let image = read_image(path)?;
    let dimensions = (image.width(), image.height());
    let rgba = if image.width().max(image.height()) > 1600 {
        image.thumbnail(1600, 1600).into_rgba8()
    } else {
        image.to_rgba8()
    };
    let pixels =
        ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba);
    Ok(Decoded {
        pixels,
        dimensions,
        source: Arc::new(image),
    })
}

pub fn save_copy(path: &Path, source: &DynamicImage, turns: u8) -> Result<PathBuf, String> {
    let output = match turns % 4 {
        1 => &source.rotate90(),
        2 => &source.rotate180(),
        3 => &source.rotate270(),
        _ => source,
    };
    let folder = path.parent().ok_or("Missing image folder")?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    output
        .write_to(file.as_file_mut(), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(" - Edited.png");
    let result = folder.join(name);
    file.persist_noclobber(&result)
        .map_err(|e| e.error.to_string())?;
    Ok(result)
}

#[derive(Default)]
pub struct Preview {
    path: PathBuf,
    loading: Option<Receiver<Result<Decoded, String>>>,
    // Keep the displayed texture and its full-resolution export source together.
    loaded: Option<(TextureHandle, Arc<DynamicImage>)>,
    caption: String,
    pub expanded: bool,
    turns: u8,
    saving: Option<Receiver<Result<PathBuf, String>>>,
    pub saved_copy: bool,
    message: String,
}

impl Preview {
    pub fn saving(&self) -> bool {
        self.saving.is_some()
    }

    pub fn invalidate(&mut self) {
        self.path.clear();
        self.loaded = None;
        self.loading = None;
        self.message.clear();
        self.expanded = false;
    }

    pub fn report_error(&mut self, message: String) {
        self.message = message;
    }

    pub fn show(&mut self, ui: &mut Ui, path: &Path) {
        // Finish the previous decode before starting another sibling preview.
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    return;
                }
                Ok(Ok(decoded)) => {
                    if path == self.path {
                        self.caption =
                            format!("{} × {} px", decoded.dimensions.0, decoded.dimensions.1);
                        let texture =
                            ui.ctx()
                                .load_texture("preview", decoded.pixels, Default::default());
                        self.loaded = Some((texture, decoded.source));
                    }
                }
                Ok(Err(err)) => self.caption = format!("Preview unavailable. {err}"),
                Err(_) => self.caption = "Preview interrupted.".into(),
            }
            self.loading = None;
        }
        if path != self.path {
            self.path = path.into();
            self.turns = 0;
            self.message.clear();
            self.loaded = None;
            self.expanded = false;
            let (tx, rx) = mpsc::channel();
            self.loading = Some(rx);
            let path = path.to_owned();
            let ctx = ui.ctx().clone();
            thread::spawn(move || {
                let _ = tx.send(decode(&path));
                ctx.request_repaint();
            });
            ui.spinner();
            return;
        }
        let Some((tex, source)) = &self.loaded else {
            ui.label(&self.caption);
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
            return;
        };
        if let Some(rx) = &self.saving {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                result => {
                    self.message = match result {
                        Ok(Ok(path)) => {
                            self.saved_copy = true;
                            format!("Saved {}", path.display())
                        }
                        Ok(Err(err)) => format!("Cannot save copy. {err}"),
                        Err(_) => "Saving was interrupted.".into(),
                    };
                    self.saving = None;
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.weak(&self.caption);
            ui.separator();
            if self.saving.is_some() {
                ui.disable();
            }
            if ui
                .button(format!(
                    "{}  Rotate left",
                    egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE
                ))
                .clicked()
            {
                self.turns = (self.turns + 3) % 4;
            }
            if ui
                .button(format!(
                    "{}  Rotate right",
                    egui_phosphor::regular::ARROW_CLOCKWISE
                ))
                .clicked()
            {
                self.turns = (self.turns + 1) % 4;
            }
            if ui.button("Save PNG copy").clicked() {
                let (tx, rx) = mpsc::channel();
                self.saving = Some(rx);
                self.message = "Saving…".into();
                let file = path.to_path_buf();
                let source = Arc::clone(source);
                let turns = self.turns;
                let ctx = ui.ctx().clone();
                thread::spawn(move || {
                    let _ = tx.send(save_copy(&file, &source, turns));
                    ctx.request_repaint();
                });
            }
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        ui.add_space(10.);
        let turns = self.turns;
        let paint = |ui: &mut Ui, size: egui::Vec2| {
            let (rect, res) = ui.allocate_exact_size(size, egui::Sense::click());
            ui.painter().rect_filled(rect, 8, crate::ui::style::PALE);
            let native = tex.size_vec2();
            let oriented = if turns % 2 == 1 {
                egui::vec2(native.y, native.x)
            } else {
                native
            };
            let ratio = rect.shrink(10.).size() / oriented;
            let scaled = native * ratio.x.min(ratio.y).max(0.);
            egui::Image::new(tex)
                .rotate(
                    turns as f32 * std::f32::consts::FRAC_PI_2,
                    egui::Vec2::splat(0.5),
                )
                .paint_at(ui, egui::Rect::from_center_size(rect.center(), scaled));
            res.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked()
        };
        if paint(ui, ui.available_size()) {
            self.expanded = true;
        }
        if self.expanded {
            let modal = egui::Modal::new(egui::Id::new("image")).show(ui.ctx(), |ui| {
                paint(ui, ui.ctx().content_rect().size() * 0.9)
            });
            if modal.inner || modal.should_close() {
                self.expanded = false;
            }
        }
    }
}
