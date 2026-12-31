// icons.rs -------------------------------------------------------------------------------------------------------
use super::*;

// File type icon themes, badges and persistence.

/// The saved file icon style used by the tree, listing and picker.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum IconTheme {
    #[default]
    Xplr,
    Paper,
    Labels,
    Ink,
}

// Classify exact names and compound extensions before the final suffix.
fn file_mark(key: &str) -> (&'static str, Color32) {
    let code = Color32::from_rgb(12, 117, 125);
    let data = Color32::from_rgb(27, 126, 84);
    let archive = Color32::from_rgb(177, 90, 17);
    let purple = Color32::from_rgb(120, 73, 186);
    match key {
        "readme" | "readme.md" | "readme.txt" => return (ic::INFO, BLUE),
        "makefile" | "dockerfile" | "cargo.toml" | "package.json" | ".gitignore" | ".env" => {
            return (ic::GEAR_SIX, MUTED);
        }
        _ => {}
    }
    let (base, ext) = key.rsplit_once('.').unwrap_or((key, ""));
    if (base.ends_with(".test") || base.ends_with(".spec"))
        && matches!(ext, "ts" | "js" | "tsx" | "jsx" | "py" | "rs")
    {
        return (ic::CHECK, data);
    }
    match ext {
        "pdf" | "pptx" | "ppt" | "odp" => (ic::FILE_TEXT, RED),
        "jpg" | "png" | "jpeg" | "svg" | "bmp" | "webp" | "gif" | "heic" | "tiff" | "tif"
        | "ico" | "avif" => (ic::IMAGE, purple),
        "rs" | "js" | "html" | "css" | "ts" | "tsx" | "jsx" | "py" | "cpp" | "c" | "h" | "hpp"
        | "java" | "go" | "cs" | "sh" | "rb" | "php" | "kt" | "swift" | "lua" => (ic::CODE, code),
        "toml" | "json" | "jsonc" | "yaml" | "yml" | "ini" | "xml" | "cfg" | "lock" => {
            (ic::GEAR_SIX, archive)
        }
        "doc" | "docx" | "txt" | "md" | "rtf" | "odt" | "log" => (ic::FILE_TEXT, BLUE),
        "csv" | "tsv" | "xlsx" | "xls" | "ods" | "sql" | "db" => (ic::TABLE, data),
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "aac" => {
            (ic::MUSIC_NOTES, Color32::from_rgb(184, 53, 116))
        }
        "mp4" | "mov" | "avi" | "mkv" | "webm" => (ic::FILM_STRIP, purple),
        "zip" | "7z" | "gz" | "tar" | "rar" | "xz" | "bz2" | "tgz" => (ic::PACKAGE, archive),
        _ => (ic::FILE, MUTED),
    }
}

// Keep labels legible even in 18-point tree rows.
fn file_label(key: &str) -> &str {
    match key {
        "readme" | "readme.md" | "readme.txt" => "DOC",
        "makefile" => "MK",
        "dockerfile" => "DKR",
        ".gitignore" => "GIT",
        _ => match key.rsplit_once('.') {
            Some((_, "jpeg")) => "JPG",
            Some((_, "json")) => "JSN",
            Some((_, "html")) => "HTM",
            Some((_, "yaml")) => "YML",
            Some((_, ext)) if !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric()) => {
                &ext[..ext.len().min(3)]
            }
            _ => "FILE",
        },
    }
}

// Draw a folded sheet using normalized coordinates so each view shares the same geometry.
fn paper(ui: &Ui, at: Pos2, size: f32, glyph: &str, color: Color32) {
    let p = |x, y| at + vec2(x, y) * size;
    let fold = p(0.09, -0.5);
    let edge = p(0.395, -0.195);
    ui.painter().add(Shape::convex_polygon(
        vec![p(-0.395, -0.5), fold, edge, p(0.395, 0.5), p(-0.395, 0.5)],
        color,
        Stroke::NONE,
    ));
    ui.painter().add(Shape::convex_polygon(
        vec![fold, edge, p(0.09, -0.195)],
        WHITE.gamma_multiply(0.55),
        Stroke::NONE,
    ));
    centered(ui, p(0., 0.1), glyph, size * 0.62, WHITE);
}

impl IconTheme {
    pub const ALL: [Self; 4] = [Self::Xplr, Self::Paper, Self::Labels, Self::Ink];

    pub fn id(self) -> &'static str {
        match self {
            Self::Xplr => "xplr",
            Self::Paper => "paper",
            Self::Labels => "labels",
            Self::Ink => "ink",
        }
    }

    pub fn from_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|theme| theme.id() == id.trim())
            .unwrap_or_default()
    }

    fn name(self) -> &'static str {
        match self {
            Self::Xplr => "Xplr",
            Self::Paper => "Paper",
            Self::Labels => "Labels",
            Self::Ink => "Ink",
        }
    }

    pub fn folder(self, ui: &Ui, at: Pos2, size: f32, key: &str, open: bool) {
        let color = match key {
            "src" | "lib" | "tests" => Color32::from_rgb(12, 117, 125),
            "assets" | "images" | "pictures" => Color32::from_rgb(120, 73, 186),
            ".git" | "build" | "target" => MUTED,
            _ => BLUE,
        };
        let glyph = if open { ic::FOLDER_OPEN } else { ic::FOLDER };
        match self {
            Self::Ink => centered(ui, at, glyph, size, INK),
            Self::Paper => centered(ui, at, glyph, size, color),
            Self::Labels => {
                let rect = Rect::from_center_size(at, vec2(size, size * 0.72));
                ui.painter().rect_filled(rect, size * 0.14, color);
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        rect.min - vec2(0., size * 0.1),
                        vec2(size * 0.5, size * 0.3),
                    ),
                    size * 0.09,
                    color,
                );
                centered(
                    ui,
                    at,
                    if open {
                        ic::CARET_DOWN
                    } else {
                        ic::CARET_RIGHT
                    },
                    size * 0.56,
                    WHITE,
                );
            }
            Self::Xplr => folder_icon(ui, at, size, false),
        }
    }

    fn file(self, ui: &Ui, at: Pos2, size: f32, key: &str) {
        let (glyph, color) = file_mark(key);
        let bounds = Rect::from_center_size(at, Vec2::splat(size));
        match self {
            Self::Xplr => {
                ui.painter()
                    .rect_filled(bounds, size * 0.22, color.gamma_multiply(0.11));
                centered(ui, at, glyph, size * 0.79, color);
            }
            Self::Paper => paper(ui, at, size, glyph, color),
            Self::Labels => {
                let label = file_label(key).to_ascii_uppercase();
                let scale = if label.len() <= 2 {
                    0.55
                } else {
                    1.5 / label.len() as f32
                };
                ui.painter().rect_filled(bounds, size * 0.19, color);
                ui.painter().text(
                    at,
                    Align2::CENTER_CENTER,
                    label,
                    FontId::monospace(size * scale),
                    WHITE,
                );
            }
            Self::Ink => centered(ui, at, glyph, size, INK),
        }
    }

    pub fn item(self, ui: &Ui, at: Pos2, size: f32, entry: &Entry) {
        if entry.folder && entry.path.parent().is_none() {
            centered(ui, at, ic::HARD_DRIVE, size, BLUE);
        } else if entry.folder {
            self.folder(ui, at, size, &entry.key, false);
        } else {
            self.file(ui, at, size, &entry.key);
        }
        if entry.link {
            let corner = at + vec2(-0.34, 0.24) * size;
            ui.painter().circle_filled(corner, size * 0.26, WHITE);
            centered(ui, corner, ic::ARROW_UP_RIGHT, size * 0.46, BLUE);
        }
    }

    pub fn option(self, ui: &mut Ui, selected: bool) -> bool {
        let (row, res) = ui.allocate_exact_size(vec2(256., 29.), Sense::click());
        if selected || res.hovered() {
            ui.painter()
                .rect_filled(row, 5, if selected { ACTIVE } else { HOVER });
        }
        if selected {
            centered(ui, row.left_center() + vec2(13., 0.), ic::CHECK, 15., BLUE);
        }
        label(
            ui,
            row.with_min_x(row.left() + 27.),
            self.name(),
            14.,
            if selected { BLUE } else { INK },
        );
        let first = row.right_center() - vec2(108., 0.);
        self.folder(ui, first, 18., "src", false);
        for (i, key) in ["main.rs", "data.json", "photo.png", "file.pdf"]
            .into_iter()
            .enumerate()
        {
            self.file(ui, first + vec2((i + 1) as f32 * 23., 0.), 18., key);
        }
        res.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_themes_round_trip_and_unknown_settings_fall_back() {
        for theme in IconTheme::ALL {
            assert_eq!(IconTheme::from_id(theme.id()), theme);
        }
        assert_eq!(IconTheme::from_id("removed"), IconTheme::Xplr);
    }

    #[test]
    fn specific_file_names_and_compound_suffixes_win() {
        assert_eq!(file_mark("readme.md").0, ic::INFO);
        assert_eq!(file_mark("notes.md").0, ic::FILE_TEXT);
        assert_eq!(file_mark(".gitignore").0, ic::GEAR_SIX);
        assert_eq!(file_mark("foo.test.ts").0, ic::CHECK);
        assert_eq!(file_mark("foo.ts").0, ic::CODE);
        assert_eq!(file_mark("foo.unknown-type").0, ic::FILE);
        assert_eq!(file_mark("main.rs").0, ic::CODE);
    }

    #[test]
    fn badges_fit_small_views_and_handle_unusual_paths() {
        for (name, expected) in [
            ("file", "FILE"),
            ("file.", "FILE"),
            ("tool.rs", "rs"),
            ("猫.json", "JSN"),
            ("x.verylong", "ver"),
            ("x.图像", "FILE"),
            (".gitignore", "GIT"),
        ] {
            assert_eq!(file_label(name), expected);
        }
    }
}

//-------------------------------------------------------------------------------------------------
