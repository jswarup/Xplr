// preview.rs -----------------------------------------------------------------------------------------------------
use crate::{archive, editor::ReadOnlyText, files::Entry};
use eframe::egui::{self, ColorImage, TextureHandle, Ui};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::{
    io::{BufRead, Cursor, Seek},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

// Image preview loading, rotation, scaling and PNG export state.

pub fn supported(entry: &Entry) -> bool {
    !entry.folder && !entry.link && image_extension(&entry.key)
}

fn image_extension(key: &str) -> bool {
    matches!(
        key.rsplit_once('.').map(|(_, s)| s),
        Some("jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "ico")
    )
}

/// Decoded preview image, dimensions and shared full-resolution source for PNG export.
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
    read_pixels(ImageReader::open(path).map_err(|e| e.to_string())?)
}

// Use the same decoder limits for disk images and in-memory ZIP members.
fn read_pixels(mut reader: ImageReader<impl BufRead + Seek>) -> Result<DynamicImage, String> {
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
    Ok(thumbnail(read_image(path)?))
}

fn thumbnail(image: DynamicImage) -> Decoded {
    let dimensions = (image.width(), image.height());
    let rgba = if image.width().max(image.height()) > 1600 {
        image.thumbnail(1600, 1600).into_rgba8()
    } else {
        image.to_rgba8()
    };
    let pixels =
        ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba);
    Decoded {
        pixels,
        dimensions,
        source: Arc::new(image),
    }
}

/// Payload returned by one background preview request.
enum Content {
    Image(Decoded),
    Text(String),
}

/// Result envelope tagged with the originating preview generation.
struct Loaded {
    generation: u64,
    result: Result<Content, String>,
    member: Option<archive::MemberInfo>,
}

// Read a single member on demand. Never launch files or follow links from an archive.
fn read_member(root: &Path, path: &Path) -> (Result<Content, String>, Option<archive::MemberInfo>) {
    let image = image_extension(
        &path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase(),
    );
    let result = if image {
        archive::Read(root, path, 64 * 1024 * 1024)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                let reader = ImageReader::new(Cursor::new(bytes))
                    .with_guessed_format()
                    .map_err(|e| e.to_string())?;
                Ok(Content::Image(thumbnail(read_pixels(reader)?)))
            })
    } else {
        archive::ReadText(root, path, 4 * 1024 * 1024)
            .map(Content::Text)
            .map_err(|e| e.to_string())
    };
    let member = if result.is_err() {
        archive::Stat(root, path).ok()
    } else {
        None
    };
    (result, member)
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

/// Owns image preview loading, displayed texture, rotation state and export channel.
#[derive(Default)]
pub struct Preview {
    _path: PathBuf,
    _generation: u64,
    _loading: Option<Receiver<Loaded>>,
    _text: Option<ReadOnlyText>,
    // Keep the displayed texture and its full-resolution export source together.
    _loaded: Option<(TextureHandle, Arc<DynamicImage>)>,
    _member: Option<archive::MemberInfo>,
    _caption: String,
    _expanded: bool,
    _turns: u8,
    _saving: Option<Receiver<Result<PathBuf, String>>>,
    _saved_copy: bool,
    _message: String,
}

impl Preview {
    pub fn loaded(&self, path: &Path) -> bool {
        self._path == path && (self._loaded.is_some() || self._text.is_some())
    }

    pub fn expanded(&self) -> bool {
        self._expanded
    }

    pub fn take_saved_copy(&mut self) -> bool {
        std::mem::take(&mut self._saved_copy)
    }

    pub fn saving(&self) -> bool {
        self._saving.is_some()
    }

    pub fn invalidate(&mut self) {
        self._generation = self._generation.wrapping_add(1);
        self._path.clear();
        self._text = None;
        self._loaded = None;
        self._member = None;
        self._loading = None;
        self._caption.clear();
        self._message.clear();
        self._expanded = false;
    }

    pub fn report_error(&mut self, message: String) {
        self._message = message;
    }

    pub fn show(&mut self, ui: &mut Ui, path: &Path, archive: Option<&Path>) {
        // Start a new request immediately when the user switches previews.
        if path != self._path {
            self._generation = self._generation.wrapping_add(1);
            let generation = self._generation;
            self._path = path.into();
            self._text = None;
            self._turns = 0;
            self._caption.clear();
            self._message.clear();
            self._loaded = None;
            self._member = None;
            self._expanded = false;
            let (tx, rx) = mpsc::channel();
            self._loading = Some(rx);
            let path = path.to_owned();
            let root = archive.map(PathBuf::from);
            let ctx = ui.ctx().clone();
            thread::spawn(move || {
                let (result, member) = match root {
                    Some(root) => read_member(&root, &path),
                    None => (decode(&path).map(Content::Image), None),
                };
                let _ = tx.send(Loaded {
                    generation,
                    result,
                    member,
                });
                ctx.request_repaint();
            });
            ui.spinner();
            return;
        }
        if let Some(rx) = &self._loading {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    return;
                }
                Ok(loaded) if loaded.generation == self._generation && path == self._path => {
                    match loaded.result {
                        Ok(Content::Text(text)) => {
                            self._text = Some(ReadOnlyText::new(path, text));
                        }
                        Ok(Content::Image(decoded)) => {
                            self._caption =
                                format!("{} × {} px", decoded.dimensions.0, decoded.dimensions.1);
                            let texture = ui.ctx().load_texture(
                                "preview",
                                decoded.pixels,
                                Default::default(),
                            );
                            self._loaded = Some((texture, decoded.source));
                        }
                        Err(err) => {
                            self._caption = format!("Preview unavailable. {err}");
                            self._member = loaded.member;
                        }
                    }
                    self._loading = None;
                }
                Ok(_) => {
                    // Drop stale results from an earlier preview request.
                    self._loading = None;
                }
                Err(_) => {
                    if path == self._path {
                        self._caption = "Preview interrupted.".into();
                    }
                    self._loading = None;
                }
            }
        }
        if let Some(text) = &mut self._text {
            text.show(ui, path);
            return;
        }
        let Some((tex, source)) = &self._loaded else {
            ui.label(&self._caption);
            if let Some(info) = &self._member {
                ui.add_space(6.);
                let modified = info.modified.map_or_else(
                    || "—".to_string(),
                    |t| {
                        chrono::DateTime::<chrono::Local>::from(t)
                            .format("%Y-%m-%d %H:%M")
                            .to_string()
                    },
                );
                ui.weak(format!(
                    "Size: {} bytes  ·  Compressed: {} bytes  ·  Modified: {modified}  ·  Method: {}{}{}",
                    info.size,
                    info.compressed_size,
                    info.compression,
                    if info.encrypted {
                        "  ·  Encrypted"
                    } else {
                        ""
                    },
                    if info.symlink { "  ·  Symlink" } else { "" },
                ));
            }
            if !self._message.is_empty() {
                ui.label(&self._message);
            }
            return;
        };
        if let Some(rx) = &self._saving {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                result => {
                    self._message = match result {
                        Ok(Ok(path)) => {
                            self._saved_copy = true;
                            format!("Saved {}", path.display())
                        }
                        Ok(Err(err)) => format!("Cannot save copy. {err}"),
                        Err(_) => "Saving was interrupted.".into(),
                    };
                    self._saving = None;
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.weak(&self._caption);
            ui.separator();
            if self._saving.is_some() {
                ui.disable();
            }
            if ui
                .button(format!(
                    "{}  Rotate left",
                    egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE
                ))
                .clicked()
            {
                self._turns = (self._turns + 3) % 4;
            }
            if ui
                .button(format!(
                    "{}  Rotate right",
                    egui_phosphor::regular::ARROW_CLOCKWISE
                ))
                .clicked()
            {
                self._turns = (self._turns + 1) % 4;
            }
            if archive.is_none() && ui.button("Save PNG copy").clicked() {
                let (tx, rx) = mpsc::channel();
                self._saving = Some(rx);
                self._message = "Saving…".into();
                let file = path.to_path_buf();
                let source = Arc::clone(source);
                let turns = self._turns;
                let ctx = ui.ctx().clone();
                thread::spawn(move || {
                    let _ = tx.send(save_copy(&file, &source, turns));
                    ctx.request_repaint();
                });
            }
        });
        if !self._message.is_empty() {
            ui.label(&self._message);
        }
        ui.add_space(10.);
        let turns = self._turns;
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
            self._expanded = true;
        }
        if self._expanded {
            let modal = egui::Modal::new(egui::Id::new("image")).show(ui.ctx(), |ui| {
                paint(ui, ui.ctx().content_rect().size() * 0.9)
            });
            if modal.inner || modal.should_close() {
                self._expanded = false;
            }
        }
    }
}

//-------------------------------------------------------------------------------------------------
