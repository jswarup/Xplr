// search.rs ------------------------------------------------------------------------------------------------------
use crate::pedestel::flux::replacement;
use regex::{Regex, RegexBuilder};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

// Single-file and folder-wide regex search and replacement built on Flux templates.

const FILE_LIMIT: usize = 4 * 1024 * 1024;
const REPLACEMENT_TOO_LARGE: &str = "Replacement exceeds 4 MiB.";
const MAX_HITS: u32 = 20_000;
const SNAPSHOT_LIMIT: usize = 64 * 1024 * 1024;

pub fn read(path: &Path) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if crate::files::is_link(&meta) || !meta.is_file() || meta.len() > FILE_LIMIT as u64 {
        return Err(io::Error::other(
            "Choose a regular UTF-8 text file up to 4 MiB.",
        ));
    }
    let mut s = String::new();
    File::open(path)?
        .take(FILE_LIMIT as u64 + 1)
        .read_to_string(&mut s)?;
    if s.contains('\0') || s.len() > FILE_LIMIT {
        return Err(io::Error::other("Binary or oversized file."));
    }
    Ok(s)
}

pub fn save(path: &Path, original: &str, next: &str) -> io::Result<()> {
    if next.len() > FILE_LIMIT {
        return Err(io::Error::other("The edited file exceeds 4 MiB."));
    }
    if next.contains('\0') {
        return Err(io::Error::other("Text files cannot contain null bytes."));
    }
    let meta = fs::symlink_metadata(path)?;
    if meta.permissions().readonly() {
        return Err(io::Error::other("File is read-only."));
    }
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing file folder."))?;
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    temp.write_all(next.as_bytes())?;
    temp.as_file().set_permissions(meta.permissions())?;
    temp.as_file().sync_all()?;
    if read(path)? != original {
        return Err(io::Error::other(
            "File changed on disk. Reopen it before saving.",
        ));
    }
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Search pattern and matching options shared by editor and folder search.
#[derive(Default, Clone, PartialEq)]
pub struct Query {
    pub find: String,
    pub case: bool,
    pub whole: bool,
    pub regex: bool,
}

impl Query {
    pub fn compile(&self) -> Result<Regex, String> {
        if self.find.is_empty() {
            return Err("Enter search text.".into());
        }
        let mut pattern = if self.regex {
            self.find.clone()
        } else {
            regex::escape(&self.find)
        };
        if self.whole {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case)
            .multi_line(true)
            .crlf(true)
            .build()
            .map_err(|e| e.to_string())
    }

    pub fn replace(
        &self,
        text: &str,
        replacement: &str,
        preserve: bool,
        only: Option<usize>,
    ) -> Result<String, String> {
        Replacement::new(self, replacement, preserve)?.apply(text, only)
    }
}

/// Compiled expression and replacement template shared by every file in one operation.
struct Replacement<'a> {
    _pattern: Regex,
    _template: replacement::Template<'a>,
    _preserve: bool,
}

impl<'a> Replacement<'a> {
    // Resolve capture references against the expression that will produce them.
    fn new(query: &Query, replacement: &'a str, preserve: bool) -> Result<Self, String> {
        let pattern = query.compile()?;
        let groups = u32::try_from(pattern.captures_len()).unwrap_or(u32::MAX);
        Ok(Self {
            _pattern: pattern,
            _template: replacement::Template::New(replacement, query.regex, groups),
            _preserve: preserve,
        })
    }

    // Expand one match or all matches while enforcing the editor's byte limit.
    fn apply(&self, text: &str, only: Option<usize>) -> Result<String, String> {
        let mut output = String::with_capacity(text.len().min(FILE_LIMIT));
        let mut end = 0;
        for (i, groups) in self._pattern.captures_iter(text).enumerate() {
            if only.is_some_and(|n| n != i) {
                continue;
            }
            let m = groups.get(0).unwrap();
            output.push_str(&text[end..m.start()]);
            self._template
                .Append(&mut output, &groups, self._preserve, FILE_LIMIT)
                .map_err(|()| REPLACEMENT_TOO_LARGE)?;
            end = m.end();
            if only.is_some() {
                break;
            }
        }
        output.push_str(&text[end..]);
        if output.len() > FILE_LIMIT {
            return Err(REPLACEMENT_TOO_LARGE.into());
        }
        Ok(output)
    }
}

/// Snapshot of one file matched during a folder scan and whether it is included.
pub struct FileMatch {
    pub path: PathBuf,
    pub original: String,
    pub hits: u32,
    pub included: bool,
}

/// One file heading or clickable excerpt, indexed into the scan's immutable text snapshots.
pub enum PreviewRow {
    File(u32),
    Match {
        file: u32,
        index: u32,
        line: u32,
        range: Range<usize>,
    },
}

/// Aggregate results and limit flags returned by a folder scan.
#[derive(Default)]
pub struct Results {
    pub files: Vec<FileMatch>,
    pub rows: Vec<PreviewRow>,
    pub hits: u32,
    pub skipped: u32,
    pub limited: bool,
}

// Count every hit within the budget, retaining only the first three excerpts per file.
pub fn scan(folder: &Path, re: &Regex, cancel: Arc<AtomicBool>) -> Results {
    let mut result = Results::default();
    let mut bytes = 0;
    let entries = walkdir::WalkDir::new(folder)
        .follow_root_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            if !e.file_type().is_dir() {
                return true;
            }
            if !e.metadata().is_ok_and(|meta| !crate::files::is_link(&meta)) {
                return false;
            }
            e.depth() == 0
                || !matches!(
                    e.file_name().to_str(),
                    Some(".git" | ".svn" | ".hg" | "target" | "node_modules")
                )
        });
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            result.limited = true;
            break;
        }
        let Ok(item) = entry else {
            result.skipped += 1;
            continue;
        };
        if !item.file_type().is_file() {
            continue;
        }
        let Ok(original) = read(item.path()) else {
            result.skipped += 1;
            continue;
        };
        let mut preview = [None; 3];
        let mut hits = 0u32;
        let budget = MAX_HITS - result.hits;
        for hit in re.find_iter(&original).take((budget + 1) as usize) {
            if let Some(slot) = preview.get_mut(hits as usize) {
                *slot = Some(hit);
            }
            hits += 1;
        }
        if hits == 0 {
            continue;
        }
        bytes += original.len();
        if hits > budget || bytes > SNAPSHOT_LIMIT {
            result.limited = true;
            break;
        }
        let file = result.files.len() as u32;
        result.hits += hits;
        result.rows.push(PreviewRow::File(file));
        let mut line = 1;
        let mut previous = 0;
        for (index, hit) in preview.into_iter().flatten().enumerate() {
            line += original[previous..hit.start()].matches('\n').count() as u32;
            previous = hit.start();
            result.rows.push(PreviewRow::Match {
                file,
                index: index as u32,
                line,
                range: hit.range(),
            });
        }
        result.files.push(FileMatch {
            path: item.into_path(),
            original,
            hits,
            included: true,
        });
    }
    result
}

// Only complete previews can be applied. Each save rechecks the file on disk.
pub fn replace_files(result: Results, query: Query, replacement: String, preserve: bool) -> String {
    if result.limited {
        return "Incomplete search. No files updated.".into();
    }
    let operation = match Replacement::new(&query, &replacement, preserve) {
        Ok(operation) => operation,
        Err(error) => {
            return error;
        }
    };
    let mut changed = 0u32;
    let mut skipped = 0u32;
    let mut first = None;
    for file in result.files.into_iter().filter(|f| f.included) {
        let outcome = operation.apply(&file.original, None).and_then(|next| {
            if next == file.original {
                return Ok(false);
            }
            save(&file.path, &file.original, &next).map_err(|e| e.to_string())?;
            Ok(true)
        });
        match outcome {
            Ok(true) => changed += 1,
            Ok(false) => {}
            Err(e) => {
                skipped += 1;
                first.get_or_insert_with(|| format!("{} — {e}", file.path.display()));
            }
        }
    }
    let mut note = format!("Updated {changed} files.");
    if let Some(first) = first {
        note.push_str(&format!(" Skipped {skipped}. {first}"));
    }
    note
}

//-------------------------------------------------------------------------------------------------
