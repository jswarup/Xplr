// tests.rs -------------------------------------------------------------------------------------------------------
use crate::{
    app::Explorer,
    browser::{Browser, Sort, Travel},
    files::{self, Change, Clipboard},
    preview,
    search::{self, Query},
    ui,
};
use eframe::egui::*;
use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use tempfile::tempdir;

// Desktop regression tests covering browsing, editing, search, preview and UI flows.

// Include an implicit folder, an empty folder and two different compression methods.
fn sample_zip(path: &Path) {
    use std::io::{Cursor, Write};
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.add_directory("empty/", stored).unwrap();
    zip.start_file(
        "docs/hello.cpp",
        stored.compression_method(CompressionMethod::Deflated),
    )
    .unwrap();
    zip.write_all(b"int main() { return 42; }").unwrap();
    zip.start_file("docs/icon.png", stored).unwrap();
    let mut out = Cursor::new(Vec::new());
    image::RgbImage::new(12, 9)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    zip.write_all(out.get_ref()).unwrap();
    zip.finish().unwrap();
}

// A double click enters the archive and previews never hand virtual paths to the editor.
#[test]
fn zip_navigation_preview_and_history() {
    use crate::history::Kind;
    let dir = tempdir().unwrap();
    let root = dir.path();
    let file = root.join("sample.ZIP");
    sample_zip(&file);
    let before = fs::read(&file).unwrap();
    let (ctx, mut app) = make_app(root);
    let row = pane_label(&mut app, &ctx, "sample.ZIP");
    click(&mut app, &ctx, row);
    assert!(app.archive().is_none() && app.browser.is_selected(0));
    click(&mut app, &ctx, row);
    ready(&mut app);
    assert_eq!(app.archive(), Some(file.as_path()), "{:?}", app.error);
    assert_eq!(app.browser.visible_len(), 2);
    assert_eq!(app.browser.entry(0).name, "docs");
    let recent = app.recents().At(Kind::File, 0).clone();
    assert_eq!(recent.kind, Kind::Archive);
    app.browser.select(0, false, false);
    tap(&mut app, &ctx, Key::Enter);
    ready(&mut app);
    assert_eq!(app.browser.folder(), file.join("docs"));
    assert_eq!(app.browser.entry(0).size, Some(25));
    app.browser.set_query("cpp");
    app.browser.filter();
    assert_eq!(app.browser.visible_len(), 1);
    app.browser.select(0, false, false);
    for key in [Key::F2, Key::Delete, Key::F4] {
        tap(&mut app, &ctx, key);
    }
    app.find_in_files();
    app.copy(&ctx, true);
    app.change(&ctx, Change::NewFolder("invalid".into()));
    assert!(app.dialog.is_none() && app.editor.is_none() && app.clipboard.is_none() && !app.busy());
    tap(&mut app, &ctx, Key::Space);
    pane_label(&mut app, &ctx, "return 42");
    assert!(app.editor.is_none());
    tap(&mut app, &ctx, Key::Escape);
    assert_eq!(app.browser.query(), "cpp");
    app.browser.clear_query();
    app.browser.filter();
    app.open(&ctx, 1);
    pane_label(&mut app, &ctx, "12 × 9 px");
    tap(&mut app, &ctx, Key::Escape);
    app.history(&ctx, true);
    ready(&mut app);
    assert_eq!(app.browser.folder(), file);
    app.history(&ctx, false);
    ready(&mut app);
    assert_eq!(app.browser.folder(), file.join("docs"));
    app.up(&ctx);
    ready(&mut app);
    app.up(&ctx);
    ready(&mut app);
    assert_eq!(app.browser.folder(), root);
    assert!(app.writable_folder());
    app.open_recent(&ctx, recent);
    ready(&mut app);
    assert_eq!(app.browser.folder(), file);
    app.open(&ctx, 1);
    ready(&mut app);
    assert_eq!(app.browser.folder(), file.join("empty"));
    assert_eq!(app.browser.visible_len(), 0);
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

// Failed loads leave navigation intact and a .zip directory stays writable.
#[test]
fn zip_errors_and_real_directory() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("folder.zip");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("broken.zip");
    fs::write(&file, b"broken").unwrap();
    let (ctx, mut app) = make_app(&folder);
    assert!(app.writable_folder());
    app.open(&ctx, 0);
    ready(&mut app);
    assert!(app.error.is_some());
    assert_eq!(app.browser.folder(), folder);
    assert!(app.browser.back().is_empty());
    sample_zip(&file);
    app.submit_address(&ctx, file.join("docs").to_str().unwrap());
    ready(&mut app);
    assert_eq!(app.archive(), Some(file.as_path()));
    let text = file.join("docs").join("hello.cpp");
    assert!(crate::archive::Read(&file, &text, 8).is_err());
    assert!(crate::archive::Read(&file, &folder, 1024).is_err());
    fs::write(&file, b"replaced").unwrap();
    app.refresh(&ctx);
    ready(&mut app);
    assert!(app.error.is_some() && !app.writable_folder());
}

#[test]
fn create_rename_move_and_collision() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let from = root.join("first.txt");
    fs::write(&from, "hello").unwrap();
    let new = root.join("second.txt");
    Change::Rename(from.clone(), "second.txt".into())
        .apply(root)
        .unwrap();
    assert!(!from.exists());
    fs::write(&from, "other").unwrap();
    assert!(
        Change::Rename(from.clone(), "second.txt".into())
            .apply(root)
            .is_err()
    );
    let folder = Change::NewFolder("destination".into())
        .apply(root)
        .unwrap()
        .remove(0);
    Change::Move(vec![new.clone()], folder.clone())
        .apply(root)
        .unwrap();
    assert!(!new.exists());
    assert_eq!(
        fs::read_to_string(folder.join("second.txt")).unwrap(),
        "hello"
    );
    assert_eq!(fs::read_to_string(from).unwrap(), "other");
    for invalid in ["", ".", "..", "../outside", r"a\b", "a/b", "  "] {
        assert!(Change::NewFolder(invalid.into()).apply(root).is_err());
    }
}

#[test]
fn recursive_copy_never_overwrites_or_recurses_into_itself() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src");
    let inner = src.join("inner");
    fs::create_dir_all(&inner).unwrap();
    fs::write(inner.join("hello"), "world").unwrap();
    let copy = || {
        Change::Paste(Clipboard {
            paths: vec![src.clone()],
            cut: false,
        })
    };
    assert!(copy().apply(&inner).is_err());
    let dest = copy().apply(dir.path()).unwrap().remove(0);
    assert_eq!(
        fs::read_to_string(dest.join("inner/hello")).unwrap(),
        "world"
    );
    assert!(copy().apply(dir.path()).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn history_filter_multi_selection_and_sort() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("sub")).unwrap();
    for (name, data) in [("a.txt", "abc"), ("B.txt", "1"), (".hidden", "")] {
        fs::write(root.join(name), data).unwrap();
    }
    let mut browser = Browser::new(root.into());
    browser
        .loaded(root.into(), Travel::Refresh, files::list(root).unwrap())
        .unwrap();
    assert_eq!(browser.visible_len(), 3);
    assert!(browser.entry(0).folder);
    browser.select(1, false, false);
    browser.step(1, true);
    assert_eq!(browser.selected_count(), 2);
    browser.sort_by(Sort::Size);
    assert_eq!(browser.entry(1).name, "a.txt");
    assert_eq!(browser.selected_count(), 2);
    browser.set_query("b.TXT");
    browser.filter();
    assert_eq!(browser.visible_len(), 1);
    assert!(!browser.has_selection());
    browser
        .loaded(root.join("sub"), Travel::Visit, vec![])
        .unwrap();
    browser
        .loaded(root.into(), Travel::Back, files::list(root).unwrap())
        .unwrap();
    assert_eq!(browser.forward(), &[root.join("sub")]);
    assert!(browser.query().is_empty());
    browser.set_show_hidden(true);
    assert_eq!(browser.visible_len(), 4);
}

// The cursor and Shift anchor follow the same files through reordering and refresh.
#[test]
fn range_selection_keeps_both_endpoints() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for name in ["a", "b", "c", "d"] {
        fs::write(root.join(name), "").unwrap();
    }
    let (ctx, mut app) = make_app(root);
    app.browser.select(1, false, false);
    app.browser.step(1, true);
    app.browser.sort_by(Sort::Name);
    app.browser.step(-1, true);
    assert_eq!(
        app.browser.selection(),
        [root.join("d"), root.join("c"), root.join("b")]
    );
    app.browser.step(1, true);
    fs::write(root.join("e"), "").unwrap();
    app.refresh(&ctx);
    ready(&mut app);
    app.browser.step(1, true);
    assert_eq!(app.browser.selection(), [root.join("b")]);
}

// Narrowing and widening the filter preserves the chosen order until the next sort.
#[test]
fn filtering_keeps_sort_order_across_hidden_items_and_refresh() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("doc.txt"), "1").unwrap();
    fs::write(root.join("other"), "22").unwrap();
    fs::write(root.join(".doc"), "333").unwrap();
    let mut browser = Browser::new(root.into());
    browser
        .loaded(root.into(), Travel::Refresh, files::list(root).unwrap())
        .unwrap();
    browser.set_query("DOC");
    browser.filter();
    browser.select(1, false, false);
    browser.sort_by(Sort::Size);
    assert_eq!(browser.selection(), [root.join("doc.txt")]);
    browser.set_show_hidden(true);
    browser.clear_query();
    browser.filter();
    assert_eq!(browser.visible_len(), 4);
    assert_eq!(browser.entry(0).name, "docs");
    assert_eq!(browser.entry(1).name, ".doc");
    assert_eq!(browser.entry(2).name, "other");
    assert_eq!(browser.entry(3).name, "doc.txt");
    browser.select(1, false, false);
    browser.select(2, true, false);
    browser.sort_by(Sort::Size);
    assert_eq!(browser.selection(), [root.join("other"), root.join(".doc")]);
    browser.set_query("missing");
    browser.filter();
    assert_eq!(browser.visible_len(), 0);
    fs::write(root.join("missing"), "4").unwrap();
    browser
        .loaded(root.into(), Travel::Refresh, files::list(root).unwrap())
        .unwrap();
    assert_eq!(browser.visible_len(), 1);
    assert_eq!(browser.entry(0).name, "missing");
    assert!(!browser.has_selection());
}

#[test]
fn replace_groups_case_words_unicode_and_single_match() {
    let q = Query {
        find: "(café) (\\d+)".into(),
        regex: true,
        ..Default::default()
    };
    assert_eq!(
        q.replace("café 2, CAFÉ 3", r"$2-\U$1", false, Some(1))
            .unwrap(),
        "café 2, 3-CAFÉ"
    );
    let q = Query {
        find: "word".into(),
        whole: true,
        ..Default::default()
    };
    assert_eq!(
        q.replace("WORD word Words", "text", true, None).unwrap(),
        "TEXT text Words"
    );
    assert_eq!(q.replace("word", "$1", false, None).unwrap(), "$1");
    assert!(
        Query {
            find: "[".into(),
            regex: true,
            ..Default::default()
        }
        .compile()
        .is_err()
    );
}

#[test]
fn replacement_expands_whole_match_and_numbered_groups() {
    let query = Query {
        find: r"([a-z]+):(\d+)".into(),
        regex: true,
        ..Default::default()
    };
    let output = query
        .replace("id:42", "$2/$1 [$&] $0 $$", false, None)
        .unwrap();
    assert_eq!(output, "42/id [id:42] id:42 $");
}

#[test]
fn replacement_distinguishes_optional_and_unknown_groups() {
    let query = Query {
        find: r"(\d+)(px)?".into(),
        regex: true,
        ..Default::default()
    };
    assert_eq!(
        query.replace("7 8px", "$2[$1]$3", false, None).unwrap(),
        "[7]$3 px[8]$3"
    );
    assert_eq!(
        query.replace("7", "$10/$01/$99", false, None).unwrap(),
        "70/71/$99"
    );
}

#[test]
fn replacement_uses_two_digits_when_available() {
    let query = Query {
        find: "(.)".repeat(10),
        regex: true,
        ..Default::default()
    };
    assert_eq!(
        query
            .replace("abcdefghij", "$10$100$11", false, None)
            .unwrap(),
        "jj0a1"
    );
}

#[test]
fn replacement_preserves_literal_mode_and_unknown_escapes() {
    let mut query = Query {
        find: "item".into(),
        ..Default::default()
    };
    let input = r"$0\n\t\\\q$\n$";
    assert_eq!(query.replace("item", input, false, None).unwrap(), input);
    query.regex = true;
    assert_eq!(
        query.replace("item", input, false, None).unwrap(),
        "item\n\t\\\\q$\\n$"
    );
}

#[test]
fn replacement_case_commands_apply_to_one_capture() {
    let query = Query {
        find: "(.+)".into(),
        regex: true,
        ..Default::default()
    };
    let output = query
        .replace("ßÉa", r"\u\L$1|\U$1|\l$1|$1", true, None)
        .unwrap();
    assert_eq!(output, "SSéa|SSÉA|ßÉa|ßÉa");
}

#[test]
fn preserve_case_follows_words_and_separated_identifiers() {
    let query = Query {
        find: r"\S+".into(),
        regex: true,
        ..Default::default()
    };
    assert_eq!(
        query
            .replace("NEW Old title", "pageName", true, None)
            .unwrap(),
        "PAGENAME PageName pagename"
    );
    assert_eq!(
        query.replace("abc_DEF", "Tag_Name", true, None).unwrap(),
        "tag_NAME"
    );
    assert_eq!(
        query.replace("UP-Down", "left-right", true, None).unwrap(),
        "LEFT-Right"
    );
}

#[test]
fn repeated_capture_expansion_respects_editor_limit() {
    let query = Query {
        find: "(.+)".into(),
        regex: true,
        ..Default::default()
    };
    let input = "x".repeat(8192);
    assert!(
        query
            .replace(&input, &"$1".repeat(513), false, None)
            .is_err()
    );
}

// Exclusions apply to nested directories, even when a file has the same name.
#[test]
fn folder_search_includes_files_named_like_excluded_directories() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("target"), "needle").unwrap();
    fs::create_dir(root.join("node_modules")).unwrap();
    fs::write(root.join("node_modules/ignored"), "needle").unwrap();
    let re = regex::Regex::new("needle").unwrap();
    let results = search::scan(root, &re, Arc::default());
    assert_eq!(results.files.len(), 1);
    assert_eq!(results.files[0].path, root.join("target"));
    let explicit = search::scan(&root.join("node_modules"), &re, Arc::default());
    assert_eq!(explicit.files.len(), 1);
}

// A save must never produce binary text that the editor refuses to reopen.
#[test]
fn reject_null_bytes_in_file_and_folder_edits() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.txt");
    fs::write(&path, "before").unwrap();
    assert!(search::save(&path, "before", "a\0b").is_err());
    let query = Query {
        find: "before".into(),
        ..Default::default()
    };
    let results = search::scan(dir.path(), &query.compile().unwrap(), Arc::default());
    let note = search::replace_files(results, query, "a\0b".into(), false);
    assert!(note.contains("Skipped 1"), "{note}");
    assert_eq!(search::read(&path).unwrap(), "before");
}

// A partial preview must never reach the write step.
#[test]
fn folder_replacement_refuses_incomplete_results() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a"), "x").unwrap();
    fs::write(root.join("b"), "x".repeat(20_000)).unwrap();
    let query = Query {
        find: "x".into(),
        ..Default::default()
    };
    let results = search::scan(root, &query.compile().unwrap(), Arc::default());
    assert!(results.limited);
    assert_eq!(results.hits, 1);
    assert_eq!(results.rows.len(), 2);
    assert_eq!(results.files.len(), 1);
    search::replace_files(results, query, "y".into(), false);
    assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "x");
}

// At the exact limit, count all matches but keep just the heading and three excerpts.
#[test]
fn folder_search_accepts_the_exact_hit_limit() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("many"), "x".repeat(20_000)).unwrap();
    let re = regex::Regex::new("x").unwrap();
    let results = search::scan(dir.path(), &re, Arc::default());
    assert!(!results.limited);
    assert_eq!(results.hits, 20_000);
    assert_eq!(results.files[0].hits, 20_000);
    assert_eq!(results.rows.len(), 4);
}

// A shared template must expand each file's own captures, including hits beyond the preview.
#[test]
fn folder_replacement_expands_all_captures_across_files() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a"), "item-1 item-2 item-3 item-4").unwrap();
    fs::write(root.join("b"), "part-5").unwrap();
    fs::write(root.join("c"), "no matches").unwrap();
    let query = Query {
        find: r"([a-z]+)-(\d+)".into(),
        regex: true,
        ..Default::default()
    };
    let results = search::scan(root, &query.compile().unwrap(), Arc::default());
    assert_eq!(results.hits, 5);
    assert_eq!(results.rows.len(), 6);
    let note = search::replace_files(results, query, r"$2:\U$1".into(), false);
    assert_eq!(note, "Updated 2 files.");
    assert_eq!(
        fs::read_to_string(root.join("a")).unwrap(),
        "1:ITEM 2:ITEM 3:ITEM 4:ITEM"
    );
    assert_eq!(fs::read_to_string(root.join("b")).unwrap(), "5:PART");
    assert_eq!(fs::read_to_string(root.join("c")).unwrap(), "no matches");
}

#[test]
fn folder_replacement_respects_preview_and_concurrent_changes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("sub")).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    for name in ["a", "b", "sub/c", ".git/d"] {
        fs::write(root.join(name), "hello\r\nHELLO").unwrap();
    }
    fs::write(root.join("binary"), b"hello\0").unwrap();
    let q = Query {
        find: "hello".into(),
        ..Default::default()
    };
    let mut results = search::scan(root, &q.compile().unwrap(), Arc::default());
    assert_eq!(results.files.len(), 3);
    assert_eq!(results.skipped, 1);
    results
        .files
        .iter_mut()
        .find(|f| f.path.ends_with("b"))
        .unwrap()
        .included = false;
    fs::write(root.join("a"), "changed externally").unwrap();
    let note = search::replace_files(results, q, "bye".into(), true);
    assert!(note.contains("Updated 1"), "{note}");
    assert_eq!(
        fs::read_to_string(root.join("a")).unwrap(),
        "changed externally"
    );
    assert_eq!(
        fs::read_to_string(root.join("b")).unwrap(),
        "hello\r\nHELLO"
    );
    assert_eq!(
        fs::read_to_string(root.join("sub/c")).unwrap(),
        "bye\r\nBYE"
    );
    assert_eq!(
        fs::read_to_string(root.join(".git/d")).unwrap(),
        "hello\r\nHELLO"
    );
}

#[test]
fn image_preview_is_proportional_and_rejects_corrupt_input() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("picture.png");
    image::RgbImage::from_pixel(1920, 960, image::Rgb([15, 100, 225]))
        .save(&file)
        .unwrap();
    let decoded = preview::decode(&file).unwrap();
    assert_eq!(decoded.dimensions, (1920, 960));
    assert_eq!(decoded.pixels.size, [1600, 800]);
    assert_eq!(decoded.pixels.pixels[0], Color32::from_rgb(15, 100, 225));
    fs::write(&file, b"no image").unwrap();
    assert!(preview::decode(&file).is_err());
}

fn ready(app: &mut Explorer) {
    let start = Instant::now();
    while app.busy() {
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
        app.poll();
    }
}

fn frame(app: &mut Explorer, ctx: &Context, events: Vec<Event>) {
    let modifiers = events
        .iter()
        .find_map(|e| match e {
            Event::Key { modifiers, .. } => Some(*modifiers),
            _ => None,
        })
        .unwrap_or_default();
    let input = RawInput {
        modifiers,
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 720.))),
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.draw(ctx));
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn tap(app: &mut Explorer, ctx: &Context, button: Key) {
    let down = key(button, Modifiers::NONE);
    let mut up = down.clone();
    if let Event::Key { pressed, .. } = &mut up {
        *pressed = false;
    }
    frame(app, ctx, vec![down, up]);
}

// A language override changes rendered spans without dirtying the document or its disk contents.
#[test]
fn gui_cpp_header_language_switch_preserves_text() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("widget.h");
    let source = "class Widget { int n; }; // café\r\n";
    fs::write(&path, source).unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(0, false, false);
    app.edit();
    let draw = |app: &mut Explorer| ctx.run(RawInput::default(), |ctx| app.draw(ctx));
    let color = |app: &mut Explorer| {
        draw(app)
            .shapes
            .into_iter()
            .find_map(|shape| {
                if let Shape::Text(t) = shape.shape
                    && t.galley.text() == source
                {
                    return Some(t.galley.job.sections[0].format.color);
                }
                None
            })
            .expect("The complete source is visible in the editor")
    };
    let c = color(&mut app);
    let picker = draw(&mut app)
        .shapes
        .into_iter()
        .find_map(|shape| {
            if let Shape::Text(t) = shape.shape
                && t.galley.text() == "C"
                && t.pos.x > 240.
            {
                return Some(t.pos + vec2(3., 7.));
            }
            None
        })
        .expect("The .h language defaults to C");
    click(&mut app, &ctx, picker);
    let cpp = pane_label(&mut app, &ctx, "C++");
    click(&mut app, &ctx, cpp);
    assert_ne!(color(&mut app), c);
    click(&mut app, &ctx, picker);
    pane_label(&mut app, &ctx, "Plain text");
    tap(&mut app, &ctx, Key::Escape);
    assert_eq!(app.viewing(), Some(path.as_path()));
    tap(&mut app, &ctx, Key::Escape);
    assert!(app.editor.is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
}

// The live layouter must use the text after the paste in this same frame.
#[test]
fn gui_cpp_paste_styles_and_saves_unicode() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("main.cpp");
    fs::write(&path, "").unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(0, false, false);
    app.edit();
    frame(&mut app, &ctx, vec![]);
    ctx.memory_mut(|m| m.request_focus(Id::new(("document", &path))));
    let source = "const auto label = u8\"café 🍒\"; // hello\n";
    let output = ctx.run(
        RawInput {
            events: vec![Event::Paste(source.into())],
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    assert!(output.shapes.iter().any(|shape| {
        matches!(&shape.shape, Shape::Text(t) if t.galley.text() == source
            && t.galley.job.sections.len() > 3)
    }));
    frame(&mut app, &ctx, vec![key(Key::S, Modifiers::COMMAND)]);
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn gui_edit_save_and_discard_prompt() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("draft.txt");
    fs::write(&path, "Example").unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(0, false, false);
    app.edit();
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, pos2(390., 304.));
    frame(&mut app, &ctx, vec![Event::Text(" edit".into())]);
    frame(&mut app, &ctx, vec![key(Key::S, Modifiers::COMMAND)]);
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains(" edit"), "file content was {saved:?}");
    frame(&mut app, &ctx, vec![Event::Text(" unsaved".into())]);
    frame(&mut app, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(app.editor.is_some());
    let cancel = pane_label(&mut app, &ctx, "Cancel");
    click(&mut app, &ctx, cancel);
    pane_label(&mut app, &ctx, "Unsaved");
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
}

// A window close is postponed until the user explicitly discards the dirty buffer.
#[test]
fn confirm_discard_resumes_window_close() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("draft.txt");
    fs::write(&path, "Original").unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(0, false, false);
    app.edit();
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, pos2(390., 304.));
    frame(&mut app, &ctx, vec![Event::Text(" draft".into())]);

    let input = || RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 720.))),
        ..Default::default()
    };
    let mut close = input();
    close
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .events
        .push(ViewportEvent::Close);
    let output = ctx.run(close, |ctx| app.draw(ctx));
    assert!(
        output.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    frame(&mut app, &ctx, vec![]);
    let output = ctx.run(input(), |ctx| app.draw(ctx));
    let pos = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(label) if label.galley.text() == "Discard" => {
                Some(label.pos + vec2(4., 7.))
            }
            _ => None,
        })
        .unwrap();
    let press = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(&mut app, &ctx, vec![Event::PointerMoved(pos), press(true)]);
    let mut release = input();
    release.events.push(press(false));
    let output = ctx.run(release, |ctx| app.draw(ctx));
    assert!(
        output.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Close)
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "Original");
}

#[test]
fn gui_internal_copy_paste_then_cut_paste() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let file = root.join("notes.txt");
    fs::write(&file, "sample").unwrap();
    let dest = root.join("destination");
    fs::create_dir(&dest).unwrap();
    let (ctx, mut app) = make_app(root);
    app.browser.select(1, false, false);
    frame(&mut app, &ctx, vec![Event::Copy]);
    app.visit(&ctx, dest.clone());
    ready(&mut app);
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste(file.display().to_string())],
    );
    ready(&mut app);
    assert_eq!(
        fs::read_to_string(dest.join("notes.txt")).unwrap(),
        "sample"
    );
    assert!(file.exists());
    let next = root.join("second");
    fs::create_dir(&next).unwrap();
    frame(&mut app, &ctx, vec![Event::Cut]);
    app.visit(&ctx, next.clone());
    ready(&mut app);
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste(dest.join("notes.txt").display().to_string())],
    );
    ready(&mut app);
    assert!(next.join("notes.txt").is_file());
    assert!(!dest.join("notes.txt").exists());
    assert!(app.clipboard.is_none());
}

fn click(app: &mut Explorer, ctx: &Context, pos: Pos2) {
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}

fn make_app(path: &Path) -> (Context, Explorer) {
    let ctx = Context::default();
    ui::configure(&ctx);
    let mut app = Explorer::new(&ctx, path.to_owned());
    app.classic = false;
    app.quick_access = false;
    app.set_view(ui::View::Details);
    app.set_compact(false);
    app.set_extensions(true);
    app.set_click_preview(false);
    app.set_icons_only(false);
    app.browser.set_show_hidden(false);
    app.icon_theme = ui::IconTheme::Xplr;
    ready(&mut app);
    frame(&mut app, &ctx, vec![]);
    (ctx, app)
}

fn pane_label(app: &mut Explorer, ctx: &Context, text: &str) -> Pos2 {
    let start = Instant::now();
    loop {
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 720.))),
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
        for shape in output.shapes {
            if let Shape::Text(t) = shape.shape
                && t.pos.x > 240.
                && t.galley.text().contains(text)
            {
                return t.pos + vec2(4., 7.);
            }
        }
        assert!(start.elapsed() < Duration::from_secs(5), "Missing {text}");
        thread::sleep(Duration::from_millis(3));
    }
}

// A clean start reads only submitted history, preserving exact Unicode and replacement syntax.
#[test]
fn history_round_trip_and_selective_removal() {
    use crate::history::{History, Kind};
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings/history");
    let mut history = History::Load(&path).unwrap();
    for kind in [
        Kind::Create,
        Kind::Rename,
        Kind::Move,
        Kind::Find,
        Kind::Replace,
        Kind::Filter,
        Kind::Address,
    ] {
        history.Remember(kind, "  $1\\é\t\r\n ");
        history.Remember(kind, "second");
        history.Remember(kind, "  $1\\é\t\r\n ");
        history.Remember(kind, "");
        assert_eq!(history.Len(kind), 2);
    }
    for i in 0..30 {
        history.Remember(Kind::Filter, &i.to_string());
    }
    history.Visit(Kind::Folder, dir.path());
    history.Visit(Kind::External, &path);
    history.Visit(Kind::File, &path);
    history.Save(&path).unwrap();
    let mut loaded = History::Load(&path).unwrap();
    assert_eq!(loaded.Len(Kind::Filter), 32);
    assert_eq!(loaded.Len(Kind::File), 1);
    assert_eq!(loaded.At(Kind::File, 0).kind, Kind::File);
    assert_eq!(
        loaded.At(Kind::Folder, 0).value,
        dir.path().to_str().unwrap()
    );
    assert_eq!(loaded.At(Kind::Replace, 0).value, "  $1\\é\t\r\n ");
    loaded.Remove(Kind::Replace, 0);
    loaded.Clear(Kind::Rename);
    loaded.Save(&path).unwrap();
    let loaded = History::Load(&path).unwrap();
    assert_eq!(loaded.Len(Kind::Rename), 0);
    assert_eq!(loaded.Len(Kind::Create), 2);
    assert_eq!(loaded.At(Kind::Replace, 0).value, "second");
    assert_eq!(loaded.Len(Kind::Find), 2);
    fs::write(&path, b"XPLR1\x02\xff\xff\xff\xff").unwrap();
    assert!(History::Load(&path).is_err());
}

// Find a visible label anywhere in the window, including popup rows on the left.
fn history_label(app: &mut Explorer, ctx: &Context, name: &str) -> Pos2 {
    let draw = |app: &mut Explorer| ctx.run(RawInput::default(), |ctx| app.draw(ctx));
    draw(app);
    let output = draw(app);
    output
        .shapes
        .iter()
        .find_map(|shape| {
            if let Shape::Text(t) = &shape.shape
                && t.galley.text() == name
                && shape.clip_rect.contains(t.pos)
            {
                return Some(t.visual_bounding_rect().center());
            }
            None
        })
        .unwrap_or_else(|| panic!("Missing {name}"))
}

// Match a popup path row by suffix, allowing left-trimming with ".../".
fn history_row(app: &mut Explorer, ctx: &Context, suffix: &str) -> Pos2 {
    let draw = |app: &mut Explorer| ctx.run(RawInput::default(), |ctx| app.draw(ctx));
    draw(app);
    let output = draw(app);
    output
        .shapes
        .iter()
        .find_map(|shape| {
            if let Shape::Text(t) = &shape.shape
                && t.galley.text().ends_with(suffix)
                && shape.clip_rect.contains(t.pos)
            {
                return Some(t.visual_bounding_rect().center());
            }
            None
        })
        .unwrap_or_else(|| panic!("Missing row ending with {suffix}"))
}

// A right-edge X must not navigate or delete the file. Reopening another row follows its parent.
#[test]
fn gui_history_files_reopen_and_remove() {
    use crate::history::Kind;
    let dir = tempdir().unwrap();
    let root = dir.path();
    let other = root.join("child");
    fs::create_dir(&other).unwrap();
    fs::write(root.join("first.txt"), "first").unwrap();
    fs::write(root.join("second.txt"), "second").unwrap();
    let (ctx, mut app) = make_app(root);
    for pos in [1, 2] {
        app.browser.select(pos, false, false);
        app.edit();
        frame(&mut app, &ctx, vec![]);
        tap(&mut app, &ctx, Key::Escape);
        ready(&mut app);
    }
    assert_eq!(app.recents().Len(Kind::File), 2);
    app.visit(&ctx, root.join("missing"));
    ready(&mut app);
    assert_eq!(app.recents().Len(Kind::Folder), 1);
    app.visit(&ctx, other.clone());
    ready(&mut app);
    let menu = history_label(&mut app, &ctx, "Recent files");
    click(&mut app, &ctx, menu);
    let cross = history_label(&mut app, &ctx, egui_phosphor::regular::X);
    click(&mut app, &ctx, cross);
    assert_eq!(app.recents().Len(Kind::File), 1);
    assert_eq!(app.browser.folder(), other);
    assert!(app.viewing().is_none() && !app.busy());
    assert!(root.join("second.txt").is_file());
    let remaining = app.recents().At(Kind::File, 0).clone();
    assert_eq!(Path::new(&remaining.value), root.join("first.txt"));
    let row = history_row(&mut app, &ctx, "first.txt");
    click(&mut app, &ctx, row);
    ready(&mut app);
    assert_eq!(app.browser.folder(), root);
    assert_eq!(app.viewing(), Some(root.join("first.txt").as_path()));
    assert_eq!(app.browser.selection(), [root.join("first.txt")]);
}

// Selecting a stored replacement only fills the field. The user must still invoke Replace.
#[test]
fn gui_history_find_and_replace_recall() {
    use crate::history::Kind;
    let dir = tempdir().unwrap();
    let path = dir.path().join("sample.txt");
    fs::write(&path, "needle needle").unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.recents().Remember(Kind::Find, "needle");
    app.recents().Remember(Kind::Replace, "thread");
    app.browser.select(0, false, false);
    app.edit();
    let arrow = |app: &mut Explorer, hint: &str| {
        let y = pane_label(app, &ctx, hint).y;
        let output = ctx.run(RawInput::default(), |ctx| app.draw(ctx));
        output
            .shapes
            .into_iter()
            .rev()
            .find_map(|shape| {
                if let Shape::Text(t) = shape.shape
                    && t.galley.text() == egui_phosphor::regular::CARET_DOWN
                    && t.pos.x > 240.
                    && (t.visual_bounding_rect().center().y - y).abs() < 10.
                {
                    return Some(t.visual_bounding_rect().center());
                }
                None
            })
            .expect("History dropdown beside input")
    };
    let find = arrow(&mut app, "Find text");
    click(&mut app, &ctx, find);
    let needle = history_label(&mut app, &ctx, "needle");
    click(&mut app, &ctx, needle);
    assert_eq!(
        app.editor
            .as_ref()
            .and_then(|e| e.match_status())
            .as_deref(),
        Some("1 of 2")
    );
    let toggle_replace = pane_label(&mut app, &ctx, egui_phosphor::regular::ARROWS_LEFT_RIGHT);
    click(&mut app, &ctx, toggle_replace);
    let replace = arrow(&mut app, "Replace with");
    click(&mut app, &ctx, replace);
    let thread = history_label(&mut app, &ctx, "thread");
    click(&mut app, &ctx, thread);
    pane_label(&mut app, &ctx, "thread");
    pane_label(&mut app, &ctx, "needle needle");
    let action = history_label(&mut app, &ctx, "Replace all");
    click(&mut app, &ctx, action);
    pane_label(&mut app, &ctx, "thread thread");
    assert_eq!(fs::read_to_string(&path).unwrap(), "needle needle");
    let other = dir.path().join("other.txt");
    fs::write(&other, "other").unwrap();
    app.recents().Visit(Kind::File, &other);
    let item = app.recents().At(Kind::File, 0).clone();
    app.open_recent(&ctx, item);
    assert!(!app.busy());
    assert_eq!(app.viewing(), Some(path.as_path()));
    pane_label(&mut app, &ctx, "Save your edits");
}

// The live name filter records complete values, not every incremental keystroke.
#[test]
fn gui_history_filter_and_folder() {
    use crate::history::Kind;
    let dir = tempdir().unwrap();
    let root = dir.path();
    let child = root.join("child");
    fs::create_dir(&child).unwrap();
    fs::write(root.join("needle.txt"), "test").unwrap();
    let (ctx, mut app) = make_app(root);
    frame(&mut app, &ctx, vec![key(Key::F, Modifiers::COMMAND)]);
    frame(&mut app, &ctx, vec![Event::Text("need".into())]);
    frame(&mut app, &ctx, vec![Event::Text("le".into())]);
    tap(&mut app, &ctx, Key::Enter);
    assert_eq!(app.recents().Len(Kind::Filter), 1);
    assert_eq!(app.recents().At(Kind::Filter, 0).value, "needle");
    app.visit(&ctx, child);
    ready(&mut app);
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, pos2(778., 26.));
    let previous = history_label(&mut app, &ctx, root.to_str().unwrap());
    click(&mut app, &ctx, previous);
    ready(&mut app);
    assert_eq!(app.browser.folder(), root);
    click(&mut app, &ctx, pos2(1090., 26.));
    let filter = history_label(&mut app, &ctx, "needle");
    click(&mut app, &ctx, filter);
    assert_eq!(app.browser.query(), "needle");
    assert_eq!(app.browser.visible_len(), 1);
}

// Choosing a dialog entry fills the input, and only confirming it starts the operation.
#[test]
fn gui_history_name_dialog_and_clear() {
    use crate::{app::Dialog, history::Kind};
    let dir = tempdir().unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.recents().Remember(Kind::Create, "Work folder");
    app.recents().Remember(Kind::Rename, "Keep this");
    app.prompt(Dialog::Create);
    history_label(&mut app, &ctx, "Create");
    let output = ctx.run(RawInput::default(), |ctx| app.draw(ctx));
    let button = output
        .shapes
        .into_iter()
        .find_map(|shape| {
            if let Shape::Text(t) = shape.shape
                && t.galley.text() == egui_phosphor::regular::CARET_DOWN
                && t.pos.x > 560.
                && t.pos.y > 240.
            {
                return Some(t.visual_bounding_rect().center());
            }
            None
        })
        .expect("New folder dropdown");
    click(&mut app, &ctx, button);
    let row = history_label(&mut app, &ctx, "Work folder");
    click(&mut app, &ctx, row);
    assert_eq!(app.input, "Work folder");
    assert!(app.dialog.is_some() && !app.busy());
    click(&mut app, &ctx, button);
    let clear = history_label(&mut app, &ctx, "Clear list");
    click(&mut app, &ctx, clear);
    assert_eq!(app.recents().Len(Kind::Create), 0);
    assert_eq!(app.recents().Len(Kind::Rename), 1);
    assert_eq!(app.input, "Work folder");
    assert!(app.dialog.is_some());
    tap(&mut app, &ctx, Key::Escape);
    let create = history_label(&mut app, &ctx, "Create");
    click(&mut app, &ctx, create);
    ready(&mut app);
    assert!(dir.path().join("Work folder").is_dir());
    assert_eq!(app.recents().At(Kind::Create, 0).value, "Work folder");
}

// Back finishes a live find even when the user never clicked Next.
#[test]
fn gui_history_keeps_last_find_on_escape() {
    use crate::history::Kind;
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("note.txt"), "text").unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(0, false, false);
    app.find_in_files();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("tex".into())]);
    frame(&mut app, &ctx, vec![Event::Text("t".into())]);
    tap(&mut app, &ctx, Key::Escape);
    assert_eq!(app.recents().Len(Kind::Find), 1);
    assert_eq!(app.recents().At(Kind::Find, 0).value, "text");
}

// Two rapid clicks on different rows must not open the second item.
#[test]
fn gui_open_requires_two_clicks_on_the_same_folder() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let second = root.join("second");
    fs::create_dir(root.join("first")).unwrap();
    fs::create_dir(&second).unwrap();
    let (ctx, mut app) = make_app(root);
    let one = pane_label(&mut app, &ctx, "first");
    let two = pane_label(&mut app, &ctx, "second");
    click(&mut app, &ctx, one);
    click(&mut app, &ctx, two);
    assert!(!app.busy());
    assert_eq!(app.browser.folder(), root);
    assert_eq!(app.browser.selection(), std::slice::from_ref(&second));
    click(&mut app, &ctx, two);
    ready(&mut app);
    assert_eq!(app.browser.folder(), second);
    for (button, path) in [
        (PointerButton::Extra1, root),
        (PointerButton::Extra2, second.as_path()),
    ] {
        frame(
            &mut app,
            &ctx,
            vec![Event::PointerButton {
                pos: Pos2::ZERO,
                button,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        ready(&mut app);
        assert_eq!(app.browser.folder(), path);
    }
}

// Drive actual menu controls and the status bar without writing user preferences.
#[test]
fn gui_view_controls_keep_selection_and_file_identity() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("budget.2026.csv");
    fs::write(&file, "2026").unwrap();
    fs::create_dir(dir.path().join("folder.v1")).unwrap();
    fs::write(dir.path().join(".hidden"), "").unwrap();
    let (ctx, mut app) = make_app(dir.path());
    let choose = |app: &mut Explorer, label: &str| {
        let pos = pane_label(app, &ctx, label);
        click(app, &ctx, pos);
    };
    choose(&mut app, "budget.2026.csv");
    choose(&mut app, "View");
    choose(&mut app, "Tiles");
    assert_eq!(app.view(), ui::View::Tiles);
    assert_eq!(app.browser.selection(), std::slice::from_ref(&file));
    choose(&mut app, "View");
    choose(&mut app, "Compact view");
    assert!(app.compact());
    choose(&mut app, "File name extensions");
    assert!(!app.extensions());
    choose(&mut app, "Hidden items");
    assert_eq!(app.browser.visible_len(), 3);
    assert_eq!(app.browser.selection(), std::slice::from_ref(&file));
    tap(&mut app, &ctx, Key::Escape);
    click(&mut app, &ctx, pos2(1060., 703.));
    assert_eq!(app.view(), ui::View::Details);
    let output = ctx.run(RawInput::default(), |ctx| app.draw(ctx));
    let has = |name: &str| {
        output.shapes.iter().any(|shape| {
        matches!(&shape.shape, Shape::Text(t) if t.pos.x > 240. && t.galley.text() == name)
    })
    };
    assert!(has("budget.2026") && has(".hidden") && has("folder.v1"));
    assert!(!has("budget.2026.csv"));
    app.browser.set_query(".csv");
    app.browser.filter();
    assert_eq!(app.browser.visible_len(), 1);
    assert_eq!(app.browser.entry(0).path, file);
    click(&mut app, &ctx, pos2(1090., 703.));
    assert_eq!(app.view(), ui::View::Large);
}

// Going up to This PC must not replace the layout chosen for a folder.
#[cfg(windows)]
#[test]
fn gui_this_pc_and_folders_remember_separate_views() {
    let dir = tempdir().unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.set_view(ui::View::List);
    app.visit(&ctx, crate::platform::root());
    ready(&mut app);
    app.set_view(ui::View::Tiles);
    app.history(&ctx, true);
    ready(&mut app);
    assert_eq!(app.view(), ui::View::List);
    app.history(&ctx, false);
    ready(&mut app);
    assert_eq!(app.view(), ui::View::Tiles);
    for view in ui::View::ALL {
        assert_eq!(ui::View::from_name(view.name()), Some(view));
    }
    assert_eq!(ui::View::from_name("unknown"), None);
}

// Check both command bars at the minimum supported window size.
#[test]
fn gui_narrow_window_keeps_sort_and_view_accessible() {
    let dir = tempdir().unwrap();
    let (ctx, mut app) = make_app(dir.path());
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(740., 460.));
    for classic in [false, true] {
        app.classic = classic;
        let draw = |app: &mut Explorer| {
            ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| app.draw(ctx),
            )
        };
        draw(&mut app);
        let output = draw(&mut app);
        for title in ["New folder", "Sort", "View", "Options"] {
            assert!(
                output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, Shape::Text(t) if t.galley.text() == title
                    && screen.contains_rect(t.visual_bounding_rect())
                    && shape.clip_rect.contains_rect(t.visual_bounding_rect()))
                }),
                "Missing {title}"
            );
        }
    }
}

// Each layout uses its own column count for selection and preview.
#[test]
fn arrows_select_and_space_previews_in_all_layouts() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.txt"), "first").unwrap();
    image::RgbImage::new(4, 2).save(root.join("b.png")).unwrap();
    fs::write(root.join("c.txt"), "third").unwrap();
    for view in ui::View::ALL {
        let (ctx, mut app) = make_app(root);
        app.set_view(view);
        let (next, previous) = if view == ui::View::Details {
            (Key::ArrowDown, Key::ArrowUp)
        } else {
            (Key::ArrowRight, Key::ArrowLeft)
        };
        frame(&mut app, &ctx, vec![]);
        for name in ["a.txt", "b.png", "c.txt"] {
            frame(&mut app, &ctx, vec![key(next, Modifiers::NONE)]);
            assert_eq!(app.browser.selection(), vec![root.join(name)]);
            assert!(app.viewing().is_none());
        }
        frame(&mut app, &ctx, vec![key(previous, Modifiers::SHIFT)]);
        assert_eq!(app.browser.selected_count(), 2);
        tap(&mut app, &ctx, Key::Space);
        assert!(app.viewing().is_none());
        frame(&mut app, &ctx, vec![key(previous, Modifiers::NONE)]);
        tap(&mut app, &ctx, Key::Space);
        assert_eq!(app.viewing(), Some(root.join("a.txt").as_path()));
    }
}

// Opening an unsupported file from the listing should explain why it stayed closed.
#[test]
fn failed_preview_reports_error_in_listing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("binary.dat");
    fs::write(&path, [0, 1]).unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(0, false, false);
    tap(&mut app, &ctx, Key::Space);
    assert!(
        app.error
            .as_deref()
            .is_some_and(|e| e.contains("Cannot preview binary.dat"))
    );
    assert!(app.viewing().is_none());
    assert_eq!(app.browser.selection(), [path]);
}

// The preview shows three excerpts but navigation and replacement use the full count.
#[test]
fn folder_preview_opens_the_clicked_unicode_match() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = root.join("hits.txt");
    let text = format!(
        "first needle\n\n{}needle\nthird needle\nlast needle",
        "é".repeat(80)
    );
    fs::write(&path, text).unwrap();
    let (ctx, mut app) = make_app(root);
    app.find_in_files();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("needle".into())]);
    let search = pane_label(&mut app, &ctx, "Search folder");
    click(&mut app, &ctx, search);
    pane_label(&mut app, &ctx, "4 matches in 1 file");
    let third = pane_label(&mut app, &ctx, "4   third needle");
    click(&mut app, &ctx, third);
    assert_eq!(
        app.editor
            .as_ref()
            .and_then(|e| e.match_status())
            .as_deref(),
        Some("3 of 4")
    );
    assert_eq!(app.viewing(), Some(path.as_path()));
    assert_eq!(
        app.recents().At(crate::history::Kind::File, 0).value,
        path.to_str().unwrap()
    );
    assert_eq!(
        app.recents().At(crate::history::Kind::Find, 0).value,
        "needle"
    );
}

#[test]
fn sibling_switch_keeps_find_and_folder_results() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.txt"), "needle").unwrap();
    fs::write(root.join("b.txt"), "needle needle").unwrap();
    fs::write(root.join("c.bin"), [0, 1]).unwrap();
    image::RgbImage::new(4, 2).save(root.join("d.png")).unwrap();
    let (ctx, mut app) = make_app(root);
    app.find_in_files();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("needle".into())]);
    let toggle_replace = pane_label(&mut app, &ctx, egui_phosphor::regular::ARROWS_LEFT_RIGHT);
    click(&mut app, &ctx, toggle_replace);
    let replacement = pane_label(&mut app, &ctx, "Replace with");
    click(&mut app, &ctx, replacement);
    frame(&mut app, &ctx, vec![Event::Text("thread".into())]);
    let search = pane_label(&mut app, &ctx, "Search folder");
    click(&mut app, &ctx, search);
    let result = pane_label(&mut app, &ctx, "a.txt");
    click(&mut app, &ctx, result);
    assert_eq!(
        app.editor
            .as_ref()
            .and_then(|e| e.match_status())
            .as_deref(),
        Some("1 of 1")
    );
    for name in ["b.txt", "d.png", "b.txt"] {
        let pos = tree_pos(&mut app, &ctx, name);
        click(&mut app, &ctx, pos);
        assert_eq!(app.viewing(), Some(root.join(name).as_path()));
        if name == "b.txt" {
            assert_eq!(
                app.editor
                    .as_ref()
                    .and_then(|e| e.match_status())
                    .as_deref(),
                Some("1 of 2")
            );
            pane_label(&mut app, &ctx, "thread");
        } else {
            pane_label(&mut app, &ctx, "4 × 2 px");
        }
        let pos = tree_pos(&mut app, &ctx, "c.bin");
        click(&mut app, &ctx, pos);
        pane_label(&mut app, &ctx, "Cannot preview c.bin");
        assert_eq!(app.viewing(), Some(root.join(name).as_path()));
        assert_eq!(app.browser.selection(), vec![root.join(name)]);
    }
    tap(&mut app, &ctx, Key::Escape);
    pane_label(&mut app, &ctx, "3 matches in 2 files");
    let result = pane_label(&mut app, &ctx, "b.txt");
    click(&mut app, &ctx, result);
    let image = tree_pos(&mut app, &ctx, "d.png");
    click(&mut app, &ctx, image);
    pane_label(&mut app, &ctx, "4 × 2 px");
    tap(&mut app, &ctx, Key::Escape);
    pane_label(&mut app, &ctx, "3 matches in 2 files");
    pane_label(&mut app, &ctx, "thread");
}

#[cfg(windows)]
#[test]
fn typed_folder_case_does_not_duplicate_tree_branches() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("MixedCase/Étage")).unwrap();
    let typed = root.join("mixedcase/étage");
    if !typed.is_dir() {
        return; // A case-sensitive volume has no such alias.
    }
    fs::write(typed.join("notes.txt"), "test").unwrap();
    let (ctx, mut app) = make_app(root);
    tree_labels(&mut app, &ctx);
    app.submit_address(&ctx, typed.to_str().unwrap());
    ready(&mut app);
    assert!(app.error.is_none());
    app.browser.select(0, false, false);
    app.view_selected(&ctx);
    tree_labels(&mut app, &ctx);
    for parent in [root, typed.parent().unwrap()] {
        let children = app.tree.rows().iter().filter(|row| {
            matches!(&row.node, crate::tree::Node::Folder(path) if path.parent() == Some(parent))
        });
        assert_eq!(children.count(), 1);
    }
    assert_eq!(tree_files(&app), ["notes.txt"]);
}

#[test]
fn gui_theme_previews_and_file_icons_follow_the_view() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("main.RS"), "fn main() {}").unwrap();
    let (ctx, mut app) = make_app(dir.path());
    let draw = |app: &mut Explorer| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 720.))),
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    };
    click(&mut app, &ctx, pos2(80., 690.));
    let popup = draw(&mut app);
    for name in ["File icon theme", "Xplr", "Paper", "Labels", "Ink"] {
        assert!(
            popup
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape, Shape::Text(t) if t.galley.text() == name)),
            "Missing {name}"
        );
    }
    frame(&mut app, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    app.icon_theme = ui::IconTheme::Labels;
    let has_icon = |app: &mut Explorer, size: f32| {
        draw(app).shapes.iter().any(|shape| {
            matches!(&shape.shape,
            Shape::Text(t) if t.galley.text() == "RS" &&
                t.galley.job.sections[0].format.font_id.size == size * 0.55)
        })
    };
    assert!(has_icon(&mut app, 20.));
    app.classic = true;
    assert!(has_icon(&mut app, 20.));
    app.set_compact(true);
    assert!(has_icon(&mut app, 16.));
    app.set_view(ui::View::Large);
    assert!(has_icon(&mut app, 68.));
    app.browser.select(0, false, false);
    app.edit();
    tree_pos(&mut app, &ctx, "main.RS");
    assert!(has_icon(&mut app, 18.));
}

#[test]
fn failed_navigation_does_not_change_history() {
    let dir = tempdir().unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.visit(&ctx, dir.path().join("missing"));
    ready(&mut app);
    assert!(app.error.is_some());
    assert_eq!(app.browser.folder(), dir.path());
    assert!(app.browser.back().is_empty());
}

#[test]
fn gui_click_keyboard_editor_and_grid() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("notes.txt"), "one two").unwrap();
    let (ctx, mut app) = make_app(dir.path());
    let file = pane_label(&mut app, &ctx, "notes.txt");
    click(&mut app, &ctx, file);
    assert_eq!(app.browser.selected_count(), 1);
    assert!(app.viewing().is_none());
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::F4,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(app.editor.is_some());
    frame(&mut app, &ctx, vec![]);
    app.editor = None;
    app.classic = true;
    app.set_view(ui::View::Large);

    frame(&mut app, &ctx, vec![]);
    assert!(app.columns > 1);
}

#[test]
fn gui_image_selection_waits_for_space_to_preview() {
    let dir = tempdir().unwrap();
    image::RgbImage::new(64, 48)
        .save(dir.path().join("preview.png"))
        .unwrap();
    let (ctx, mut app) = make_app(dir.path());
    let file = pane_label(&mut app, &ctx, "preview.png");
    click(&mut app, &ctx, file);
    assert!(app.viewing().is_none());
    tap(&mut app, &ctx, Key::Space);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.preview_path(),
        Some(dir.path().join("preview.png").as_path())
    );
    let start = Instant::now();
    loop {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 720.))),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| app.draw(ctx));
        if output.shapes.iter().any(
            |s| matches!(&s.shape,Shape::Text(t) if t.galley.text()=="64 × 48 px" && t.pos.x>240.),
        ) {
            assert!(output.shapes.iter().any(
                |s| matches!(&s.shape,Shape::Mesh(mesh) if mesh.texture_id!=TextureId::default())
            ));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(5));
    }
    frame(&mut app, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    tree_labels(&mut app, &ctx);
    assert!(app.preview_path().is_none() && tree_files(&app).is_empty());
    assert_eq!(
        app.recents().At(crate::history::Kind::File, 0).kind,
        crate::history::Kind::Image
    );
}

fn tree_labels(app: &mut Explorer, ctx: &Context) -> Vec<(String, Pos2)> {
    let start = Instant::now();
    loop {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 720.))),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| app.draw(ctx));
        if !app.busy() && !app.tree.loading() {
            return output
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    Shape::Text(t) if t.pos.x < 238. && shape.clip_rect.contains(t.pos) => {
                        Some((t.galley.text().to_string(), t.pos + vec2(4., 7.)))
                    }
                    _ => None,
                })
                .collect();
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(3));
    }
}

fn tree_pos(app: &mut Explorer, ctx: &Context, name: &str) -> Pos2 {
    let labels = tree_labels(app, ctx);
    labels
        .iter()
        .find(|(s, _)| s == name)
        .unwrap_or_else(|| panic!("Missing {name} in tree"))
        .1
}

fn tree_files(app: &Explorer) -> Vec<&str> {
    app.tree
        .rows()
        .iter()
        .filter_map(|r| match r.node {
            crate::tree::Node::File(i) => Some(app.browser.entries()[i].name.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn root_and_optional_shortcuts() {
    let root = crate::platform::root();
    let (ctx, mut app) = make_app(&root);
    let name = if cfg!(windows) { "This PC" } else { "/" };
    let labels = tree_labels(&mut app, &ctx);
    assert!(labels.iter().any(|(s, _)| s == name));
    assert!(!labels.iter().any(|(s, _)| s == "Quick access"));
    assert!(tree_files(&app).is_empty());
    assert!(app.browser.parent().is_none());
    app.quick_access = true;
    assert!(
        tree_labels(&mut app, &ctx)
            .iter()
            .any(|(s, _)| s == "Quick access")
    );
    if cfg!(windows) {
        assert!(
            app.browser
                .entries()
                .iter()
                .all(|e| e.folder && e.path.parent().is_none() && !e.kind.is_empty())
        );
        assert!(Change::NewFolder("blocked".into()).apply(&root).is_err());
    }
}

#[test]
fn tree_expands_independently_and_folder_click_navigates() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("nested/deeper")).unwrap();
    fs::write(root.join("nested/child.txt"), "abc").unwrap();
    let (ctx, mut app) = make_app(root);
    let folder = tree_pos(&mut app, &ctx, "nested");
    assert!(!app.tree.expanded(&root.join("nested")));
    click(&mut app, &ctx, folder - vec2(44., 0.));
    tree_labels(&mut app, &ctx);
    assert!(app.tree.expanded(&root.join("nested")));
    assert_eq!(app.browser.folder(), root);
    assert!(
        app.tree
            .rows()
            .iter()
            .any(|r| matches!(&r.node,crate::tree::Node::Folder(p) if p.ends_with("deeper")))
    );
    assert!(tree_files(&app).is_empty());
    let folder = tree_pos(&mut app, &ctx, "nested");
    click(&mut app, &ctx, folder);
    tree_labels(&mut app, &ctx);
    assert_eq!(app.browser.folder(), root.join("nested"));
    assert!(app.browser.entries().iter().any(|e| e.name == "child.txt"));
    assert!(tree_files(&app).is_empty());
}

#[test]
fn preview_shows_all_siblings_only_while_viewing() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("nested")).unwrap();
    for name in ["alpha.txt", "beta.txt", ".hidden", "nested/child.txt"] {
        fs::write(root.join(name), "abc").unwrap();
    }
    for classic in [false, true] {
        let (ctx, mut app) = make_app(root);
        app.classic = classic;
        app.set_click_preview(true);
        app.browser.set_query("alpha");
        app.browser.filter();
        tree_labels(&mut app, &ctx);
        assert!(tree_files(&app).is_empty());
        let file = pane_label(&mut app, &ctx, "alpha.txt");
        click(&mut app, &ctx, file);
        tree_labels(&mut app, &ctx);
        assert!(app.editor.is_some());
        assert_eq!(tree_files(&app), ["alpha.txt", "beta.txt"]);
        app.browser.set_show_hidden(true);
        tree_labels(&mut app, &ctx);
        assert_eq!(tree_files(&app), [".hidden", "alpha.txt", "beta.txt"]);
        let beta = tree_pos(&mut app, &ctx, "beta.txt");
        click(&mut app, &ctx, beta);
        assert_eq!(app.viewing(), Some(root.join("beta.txt").as_path()));
        frame(&mut app, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
        tree_labels(&mut app, &ctx);
        assert!(tree_files(&app).is_empty());
        assert_eq!(app.browser.query(), "alpha");
    }
}

#[test]
fn tree_follows_a_selection_beyond_the_first_page() {
    let dir = tempdir().unwrap();
    for i in 0..50 {
        fs::write(dir.path().join(format!("pic{i:02}.png")), []).unwrap();
    }
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(49, false, false);
    app.view_selected(&ctx);
    let labels = tree_labels(&mut app, &ctx);
    assert!(labels.iter().any(|(s, _)| s == "pic49.png"));
    assert!(!labels.iter().any(|(s, _)| s == "pic00.png"));
    let file = tree_pos(&mut app, &ctx, "pic48.png");
    click(&mut app, &ctx, file);
    assert_eq!(
        app.preview_path(),
        Some(dir.path().join("pic48.png").as_path())
    );
}

#[test]
fn editor_tree_switches_files_and_protects_edits() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.txt"), "original").unwrap();
    fs::write(root.join("b.txt"), "second").unwrap();
    image::RgbImage::new(32, 32)
        .save(root.join("c.png"))
        .unwrap();
    let (ctx, mut app) = make_app(root);
    app.browser.select(0, false, false);
    app.edit();
    let b = tree_pos(&mut app, &ctx, "b.txt");
    click(&mut app, &ctx, b);
    assert_eq!(app.browser.selection(), vec![root.join("b.txt")]);
    click(&mut app, &ctx, pos2(390., 304.));
    frame(&mut app, &ctx, vec![Event::Text(" edit".into())]);
    let a = tree_pos(&mut app, &ctx, "a.txt");
    click(&mut app, &ctx, a);
    assert_eq!(app.browser.selection(), vec![root.join("b.txt")]);
    app.visit(&ctx, root.parent().unwrap().into());
    assert!(!app.busy());
    assert_eq!(app.viewing(), Some(root.join("b.txt").as_path()));
    frame(&mut app, &ctx, vec![key(Key::S, Modifiers::COMMAND)]);
    assert!(
        fs::read_to_string(root.join("b.txt"))
            .unwrap()
            .contains(" edit")
    );
    assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "original");
    let c = tree_pos(&mut app, &ctx, "c.png");
    click(&mut app, &ctx, c);
    assert_eq!(app.preview_path(), Some(root.join("c.png").as_path()));
    assert!(
        app.editor
            .as_ref()
            .and_then(|e| e.document_path())
            .is_none()
    );
    assert_eq!(app.browser.selection(), vec![root.join("c.png")]);
    let a = tree_pos(&mut app, &ctx, "a.txt");
    click(&mut app, &ctx, a);
    assert!(app.preview_path().is_none() && app.editor.is_some());
}

#[test]
fn rotated_copy_keeps_source_and_refuses_overwrite() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("landscape.png");
    image::RgbImage::new(40, 20).save(&file).unwrap();
    let decoded = preview::decode(&file).unwrap();
    let copy = preview::save_copy(&file, &decoded.source, 1).unwrap();
    assert_eq!(image::image_dimensions(&file).unwrap(), (40, 20));
    assert_eq!(image::image_dimensions(&copy).unwrap(), (20, 40));
    assert!(preview::save_copy(&file, &decoded.source, 2).is_err());
    assert_eq!(image::image_dimensions(&copy).unwrap(), (20, 40));
}

#[test]
fn png_export_uses_full_resolution_preview_after_external_change() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("demo.png");
    let mut original = image::RgbImage::new(1920, 48);
    original.put_pixel(0, 0, image::Rgb([255, 0, 0]));
    original.save(&file).unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(0, false, false);
    tap(&mut app, &ctx, Key::Space);
    let rotate = pane_label(&mut app, &ctx, "Rotate right");
    click(&mut app, &ctx, rotate);
    image::RgbImage::new(25, 25).save(&file).unwrap();
    let save = pane_label(&mut app, &ctx, "Save PNG copy");
    click(&mut app, &ctx, save);
    pane_label(&mut app, &ctx, "Saved ");
    ready(&mut app);
    let copy = image::open(dir.path().join("demo - Edited.png"))
        .unwrap()
        .into_rgb8();
    assert_eq!(copy.dimensions(), (48, 1920));
    assert_eq!(copy.get_pixel(47, 0), original.get_pixel(0, 0));
    assert_eq!(image::image_dimensions(&file).unwrap(), (25, 25));
}

// The top path dropdown lists both recent folders and recent files and reopens files via open_recent.
#[test]
fn gui_top_path_dropdown_unifies_folders_and_files() {
    use crate::history::Kind;
    let dir = tempdir().unwrap();
    let root = dir.path();
    let child = root.join("child");
    let note = root.join("note.txt");
    fs::create_dir(&child).unwrap();
    fs::write(&note, "hello").unwrap();
    let (ctx, mut app) = make_app(root);
    app.recents().Visit(Kind::File, &note);
    app.visit(&ctx, child);
    ready(&mut app);
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, pos2(778., 26.));
    let row = history_row(&mut app, &ctx, "note.txt");
    click(&mut app, &ctx, row);
    ready(&mut app);
    assert_eq!(app.browser.folder(), root);
    assert_eq!(app.viewing(), Some(note.as_path()));
}

// F4 / Edit on a supported image opens the image preview instead of failing as UTF-8 text.
#[test]
fn gui_edit_shortcut_opens_image_preview() {
    let dir = tempdir().unwrap();
    let img = dir.path().join("photo.jpg");
    image::RgbImage::new(16, 12).save(&img).unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.browser.select(0, false, false);
    tap(&mut app, &ctx, Key::F4);
    assert!(app.error.is_none());
    assert!(app.editor.is_none());
    assert_eq!(app.preview_path(), Some(img.as_path()));
}

// Long recent paths are trimmed on the left with ".../" while keeping the filename intact.
#[test]
fn recent_paths_left_trim_with_ellipsis() {
    let dir = tempdir().unwrap();
    let (ctx, mut app) = make_app(dir.path());
    let long_path = r"C:\Users\example\Documents\Projects\Alpha\Beta\Gamma\Delta\report-final.txt";
    app.recents()
        .Visit(crate::history::Kind::File, Path::new(long_path));
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, pos2(778., 26.));
    let output = ctx.run(RawInput::default(), |ctx| app.draw(ctx));
    assert!(output.shapes.iter().any(|shape| {
        matches!(&shape.shape, Shape::Text(t)
            if t.galley.text().starts_with(".../")
                && t.galley.text().ends_with("report-final.txt"))
    }));
}

// Enabling "Icons only in toolbar" hides text labels for toolbar commands.
#[test]
fn icons_only_toolbar_hides_text_labels() {
    let dir = tempdir().unwrap();
    let (ctx, mut app) = make_app(dir.path());
    app.set_icons_only(true);
    let output = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 720.))),
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    let has_toolbar_text = |text: &str| {
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape, Shape::Text(t) if t.pos.y >= 52. && t.pos.y < 100. && t.galley.text() == text)
        })
    };
    assert!(!has_toolbar_text("New folder"));
    assert!(!has_toolbar_text("Sort"));
    assert!(!has_toolbar_text("View"));
}

//-------------------------------------------------------------------------------------------------
