// syntax.rs ------------------------------------------------------------------------------------------------------
#![allow(non_snake_case)]

use crate::ui::style::INK;
use eframe::egui::{
    Color32, FontId, TextFormat,
    text::{LayoutJob, LayoutSection},
};
use std::path::Path;

// Classify the exact text passed to egui. Only the display layout owns styles.

const MAX_BYTES: usize = 512 * 1024;
const MAX_SECTIONS: usize = 32 * 1024;
pub(super) const FONT_SIZE: f32 = 15.;

/// Syntax selected for one open document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Language {
    Plain,
    C,
    Cpp,
    Rust,
    Json,
    Toml,
    Markdown,
}

impl Language {
    pub(super) const ALL: [Self; 7] = [
        Self::Plain,
        Self::C,
        Self::Cpp,
        Self::Rust,
        Self::Json,
        Self::Toml,
        Self::Markdown,
    ];

    // Detect from the real filename, independent of the browser's extension setting.
    fn Detect(path: &Path) -> Self {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if matches!(ext, "C" | "H") {
            return Self::Cpp;
        }
        match ext.to_ascii_lowercase().as_str() {
            "c" | "h" => Self::C,
            "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h++" | "ipp" | "inl" | "tpp"
            | "ixx" | "cppm" => Self::Cpp,
            "rs" => Self::Rust,
            "json" => Self::Json,
            "toml" => Self::Toml,
            "md" | "markdown" => Self::Markdown,
            _ => Self::Plain,
        }
    }

    pub(super) fn Name(self) -> &'static str {
        match self {
            Self::Plain => "Plain text",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Rust => "Rust",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Markdown => "Markdown",
        }
    }
}

/// Foreground roles leave font metrics unchanged across language and selection changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Plain,
    Keyword,
    Type,
    Function,
    Directive,
    String,
    Comment,
    Number,
}

impl Kind {
    fn Color(self) -> Color32 {
        match self {
            Self::Plain => INK,
            Self::Keyword => Color32::from_rgb(0, 51, 187),
            Self::Type => Color32::from_rgb(22, 109, 128),
            Self::Function => Color32::from_rgb(121, 94, 38),
            Self::Directive => Color32::from_rgb(135, 35, 153),
            Self::String => Color32::from_rgb(163, 21, 21),
            Self::Comment => Color32::from_rgb(0, 112, 40),
            Self::Number => Color32::from_rgb(9, 115, 88),
        }
    }
}

//-------------------------------------------------------------------------------------------------

/// Owns one document's language and its last styled layout, including any dense-text fallback.
pub(super) struct Syntax {
    _language: Language,
    _job: LayoutJob,
}

impl Syntax {
    // Open with the filename's default until a user selects another language.
    pub(super) fn New(path: &Path) -> Self {
        Self {
            _language: Language::Detect(path),
            _job: LayoutJob::default(),
        }
    }

    pub(super) fn Language(&self) -> Language {
        self._language
    }

    pub(super) fn SetLanguage(&mut self, language: Language) {
        if self._language != language {
            self._language = language;
            self._job = LayoutJob::default();
        }
    }

    // egui can lay out again mid-keystroke, before response.changed() is available.
    pub(super) fn Layout(&mut self, source: &str, width: f32) -> LayoutJob {
        let font = FontId::monospace(FONT_SIZE);
        if self._language == Language::Plain || source.is_empty() || source.len() > MAX_BYTES {
            return LayoutJob::simple(source.into(), font, INK, width);
        }
        if self._job.text != source {
            self._job = Highlight(self._language, source, font);
        }
        self._job.wrap.max_width = width;
        self._job.clone()
    }
}

// Coalesce adjacent runs and cap layout memory for files with many tiny tokens.
fn Highlight(language: Language, source: &str, font: FontId) -> LayoutJob {
    let mut job = LayoutJob {
        text: source.into(),
        ..Default::default()
    };
    let mut start = 0;
    let mut lineStart = true;
    while start < source.len() {
        let rest = &source[start..];
        let (len, kind) = Token(language, rest, lineStart);
        let end = start + len;
        let token = &source[start..end];
        if token.ends_with('\n') {
            lineStart = true;
        } else if !token.trim().is_empty() {
            lineStart = false;
        }
        let color = kind.Color();
        if let Some(last) = job.sections.last_mut()
            && last.format.color == color
        {
            last.byte_range.end = end;
        } else if job.sections.len() == MAX_SECTIONS {
            return LayoutJob::simple(job.text, font, INK, f32::INFINITY);
        } else {
            job.sections.push(LayoutSection {
                leading_space: 0.,
                byte_range: start..end,
                format: TextFormat::simple(font.clone(), color),
            });
        }
        start = end;
    }
    job
}

//-------------------------------------------------------------------------------------------------

// Consume one complete token. Lengths are byte offsets into the original UTF-8 buffer.
fn Token(language: Language, text: &str, lineStart: bool) -> (usize, Kind) {
    use Language::*;
    let ch = text.chars().next().unwrap();
    if ch.is_whitespace() {
        return (ch.len_utf8(), Kind::Plain);
    }
    let lineEnd = || text.find('\n').unwrap_or(text.len());
    if language == Markdown {
        let line = lineEnd();
        if text.starts_with("~~~") || text.starts_with("```") {
            let fence = &text[..3];
            let end = text[line..].match_indices('\n').find_map(|(offset, _)| {
                let tail = text[line + offset + 1..].trim_start_matches([' ', '\t']);
                tail.starts_with(fence)
                    .then_some(text.len() - tail.len() + 3)
            });
            return (end.unwrap_or(text.len()), Kind::String);
        }
        return (
            line,
            if ch == '#' {
                Kind::Keyword
            } else {
                Kind::Plain
            },
        );
    }
    let code = matches!(language, C | Cpp | Rust);
    if (code && text.starts_with("//")) || (language == Toml && ch == '#') {
        return (lineEnd(), Kind::Comment);
    }
    if code && text.starts_with("/*") {
        return (BlockComment(text, language == Rust), Kind::Comment);
    }
    if lineStart && matches!(language, C | Cpp) && ch == '#' {
        let directive = text[1..].trim_start_matches([' ', '\t']);
        let name = &directive[..WordLen(directive)];
        let len = text.len() - directive.len() + name.len();
        if name == "include" {
            let path = text[len..].trim_start_matches([' ', '\t']);
            if path.starts_with('<')
                && let Some(end) = path.find(['>', '\n'])
                && path.as_bytes()[end] == b'>'
            {
                return (text.len() - path.len() + end + 1, Kind::Directive);
            }
        }
        return (len, Kind::Directive);
    }
    if language == Toml && lineStart && ch == '[' {
        let line = &text[..lineEnd()];
        return (
            line.rfind(']').map_or(line.len(), |pos| pos + 1),
            Kind::Type,
        );
    }
    if matches!(language, C | Cpp) && matches!(ch, 'R' | 'u' | 'U' | 'L') {
        // The encoding prefix is part of the literal, including on raw strings.
        let body = text
            .strip_prefix("u8")
            .or_else(|| text.strip_prefix(['u', 'U', 'L']))
            .unwrap_or(text);
        let prefix = text.len() - body.len();
        if language == Cpp
            && let Some(len) = CppRaw(body)
        {
            return (prefix + len, Kind::String);
        }
        if let Some(quote @ ('"' | '\'')) = body.chars().next() {
            return (prefix + Quoted(body, language, quote), Kind::String);
        }
    }
    if language == Rust
        && matches!(ch, 'r' | 'b' | 'c')
        && let Some(len) = RustRaw(text)
    {
        return (len, Kind::String);
    }
    if ch == '"' || (ch == '\'' && language != Json) {
        if language == Rust && ch == '\'' {
            let word = WordLen(&text[1..]);
            if word > 0 && !text[1 + word..].starts_with('\'') {
                return (1 + word, Kind::Type);
            }
        }
        let len = Quoted(text, language, ch);
        let next = text[len..].trim_start_matches([' ', '\t']);
        let key = (language == Json && next.starts_with(':'))
            || (language == Toml && next.starts_with('='));
        return (len, if key { Kind::Type } else { Kind::String });
    }
    if ch.is_ascii_digit() || (ch == '.' && text.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
    {
        return (NumberLen(text, language), Kind::Number);
    }
    if ch.is_alphabetic() || ch == '_' {
        let len = WordLen(text);
        let next = text[len..].trim_start_matches([' ', '\t']);
        return (len, Word(language, &text[..len], next));
    }
    (ch.len_utf8(), Kind::Plain)
}

// C comments end at the first closing marker. Rust also permits nested comments.
fn BlockComment(text: &str, nested: bool) -> usize {
    let mut depth = 1u32;
    let mut pos = 2;
    while let Some(offset) = text[pos..].find(['/', '*']) {
        pos += offset;
        if text[pos..].starts_with("*/") {
            depth -= 1;
            pos += 2;
            if depth == 0 {
                return pos;
            }
        } else if nested && text[pos..].starts_with("/*") {
            depth += 1;
            pos += 2;
        } else {
            pos += 1;
        }
    }
    text.len()
}

// C++ raw strings close only at the matching user-defined delimiter.
fn CppRaw(text: &str) -> Option<usize> {
    let body = text.strip_prefix("R\"")?;
    let open = body.bytes().take(17).position(|b| b == b'(')?;
    let delimiter = &body[..open];
    if !delimiter
        .bytes()
        .all(|b| b.is_ascii_graphic() && !matches!(b, b')' | b'\\'))
    {
        return None;
    }
    let start = text.len() - body.len() + open + 1;
    let end = text[start..].match_indices(')').find_map(|(pos, _)| {
        let after = start + pos + 1;
        text[after..]
            .strip_prefix(delimiter)?
            .starts_with('"')
            .then_some(after + open + 1)
    });
    Some(end.unwrap_or(text.len()))
}

// Match Rust raw string fences, including byte and C strings.
fn RustRaw(text: &str) -> Option<usize> {
    let body = text
        .strip_prefix(['b', 'c'])
        .unwrap_or(text)
        .strip_prefix('r')?;
    let hashes = body.bytes().take_while(|&b| b == b'#').count();
    if hashes > 255 || !body[hashes..].starts_with('"') {
        return None;
    }
    let start = text.len() - body.len() + hashes + 1;
    let end = text[start..].match_indices('"').find_map(|(pos, _)| {
        let after = start + pos + 1;
        text[after..]
            .starts_with(&body[..hashes])
            .then_some(after + hashes)
    });
    Some(end.unwrap_or(text.len()))
}

// Respect escapes, continued lines, and TOML's literal and multiline strings.
fn Quoted(text: &str, language: Language, quote: char) -> usize {
    let triple =
        language == Language::Toml && (text.starts_with("\"\"\"") || text.starts_with("'''"));
    let fence = if triple { 3 } else { 1 };
    let mut escaped = false;
    let mut chars = text[fence..].char_indices();
    while let Some((offset, ch)) = chars.next() {
        let pos = fence + offset;
        if escaped {
            if ch == '\r' && text[pos..].starts_with("\r\n") {
                chars.next();
            }
            escaped = false;
        } else if ch == '\\' && !(language == Language::Toml && quote == '\'') {
            escaped = true;
        } else if ch == quote && text[pos..].starts_with(&text[..fence]) {
            return pos + fence;
        } else if ch == '\n' && !triple && language != Language::Rust {
            return pos;
        }
    }
    text.len()
}

// Keep exponent signs and C++ digit separators within a numeric literal.
fn NumberLen(text: &str, language: Language) -> usize {
    let bytes = text.as_bytes();
    let mut pos = 1;
    while let Some(&b) = bytes.get(pos) {
        if b.is_ascii_alphanumeric()
            || b == b'_'
            || (b == b'.' && bytes.get(pos + 1) != Some(&b'.'))
            || (b == b'\'' && matches!(language, Language::C | Language::Cpp))
            || (matches!(b, b'+' | b'-') && matches!(bytes[pos - 1], b'e' | b'E' | b'p' | b'P'))
        {
            pos += 1;
        } else {
            break;
        }
    }
    pos
}

// Identifier lengths are byte offsets even when the name contains non-ASCII letters.
fn WordLen(text: &str) -> usize {
    text.find(|ch: char| !ch.is_alphanumeric() && ch != '_')
        .unwrap_or(text.len())
}

// Distinguish language keywords from calls and ordinary identifiers.
fn Word(language: Language, word: &str, next: &str) -> Kind {
    use Language::*;
    if matches!(language, Json | Toml) {
        return match word {
            _ if language == Toml && next.starts_with('=') => Kind::Type,
            "true" | "false" | "null" => Kind::Keyword,
            _ => Kind::Plain,
        };
    }
    if language == Rust {
        match word {
            "as" | "async" | "await" | "break" | "const" | "continue" | "crate" | "dyn"
            | "else" | "enum" | "extern" | "false" | "fn" | "for" | "if" | "impl" | "in"
            | "let" | "loop" | "match" | "mod" | "move" | "mut" | "pub" | "ref" | "return"
            | "self" | "static" | "struct" | "super" | "trait" | "true" | "type" | "unsafe"
            | "use" | "where" | "while" => return Kind::Keyword,
            "bool" | "char" | "str" | "usize" | "isize" | "i8" | "i16" | "i32" | "i64" | "i128"
            | "u8" | "u16" | "u32" | "u64" | "u128" | "f32" | "f64" => return Kind::Type,
            _ if next.starts_with('!') && !next.starts_with("!=") => return Kind::Directive,
            _ => {}
        }
    } else {
        match word {
            "void" | "char" | "short" | "int" | "long" | "float" | "double" | "signed"
            | "unsigned" | "bool" | "_Bool" | "size_t" | "wchar_t" | "char8_t" | "char16_t"
            | "char32_t" => return Kind::Type,
            "auto" | "break" | "case" | "const" | "continue" | "default" | "do" | "else"
            | "enum" | "extern" | "for" | "goto" | "if" | "inline" | "register" | "return"
            | "sizeof" | "static" | "struct" | "switch" | "typedef" | "union" | "volatile"
            | "while" | "true" | "false" | "nullptr" | "alignas" | "alignof" | "constexpr"
            | "static_assert" | "thread_local" => return Kind::Keyword,
            "restrict" | "_Alignas" | "_Alignof" | "_Atomic" | "_Complex" | "_Generic"
            | "_Noreturn" | "_Static_assert" | "_Thread_local" | "_BitInt" | "typeof"
            | "typeof_unqual"
                if language == C =>
            {
                return Kind::Keyword;
            }
            "and" | "and_eq" | "bitand" | "bitor" | "compl" | "not_eq" | "or_eq" | "xor_eq"
            | "asm" | "catch" | "class" | "concept" | "consteval" | "constinit" | "const_cast"
            | "co_await" | "co_return" | "co_yield" | "decltype" | "delete" | "dynamic_cast"
            | "explicit" | "export" | "final" | "friend" | "import" | "module" | "mutable"
            | "namespace" | "new" | "noexcept" | "not" | "operator" | "or" | "override"
            | "private" | "protected" | "public" | "reinterpret_cast" | "requires"
            | "static_cast" | "template" | "this" | "throw" | "try" | "typeid" | "typename"
            | "using" | "virtual" | "xor"
                if language == Cpp =>
            {
                return Kind::Keyword;
            }
            _ => {}
        }
    }
    if next.starts_with('(') {
        Kind::Function
    } else if word.starts_with(char::is_uppercase) || word.ends_with("_t") {
        Kind::Type
    } else {
        Kind::Plain
    }
}

//-------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // Check byte coverage, including unstyled gaps, so cursor and search positions cannot drift.
    fn Check(job: &LayoutJob, source: &str) {
        assert_eq!(job.text, source);
        let mut end = 0;
        for section in &job.sections {
            assert_eq!(section.byte_range.start, end);
            assert!(source.get(section.byte_range.clone()).is_some());
            end = section.byte_range.end;
        }
        assert_eq!(end, source.len());
    }

    // Verify that an entire sample has the intended foreground.
    fn Expect(job: &LayoutJob, sample: &str, kind: Kind) {
        let start = job.text.find(sample).unwrap();
        assert!(
            job.sections.iter().any(|section| {
                section.byte_range.start <= start
                    && section.byte_range.end >= start + sample.len()
                    && section.format.color == kind.Color()
            }),
            "{sample:?} should be {kind:?}"
        );
    }

    // A shared header may use either language. Switching must invalidate an unchanged buffer.
    #[test]
    fn HeaderLanguage() {
        for name in ["main.c", "types.h"] {
            assert_eq!(Language::Detect(Path::new(name)), Language::C);
        }
        for name in [
            "a.C", "a.cc", "a.CPP", "a.cxx", "a.hpp", "a.hh", "a.hxx", "a.ipp",
        ] {
            assert_eq!(Language::Detect(Path::new(name)), Language::Cpp);
        }
        let mut syntax = Syntax::New(Path::new("api.h"));
        let source = "class Point; int *restrict p;";
        let c = syntax.Layout(source, 200.);
        Expect(&c, "class", Kind::Plain);
        Expect(&c, "restrict", Kind::Keyword);
        syntax.SetLanguage(Language::Cpp);
        let cpp = syntax.Layout(source, 200.);
        Expect(&cpp, "class", Kind::Keyword);
        Expect(&cpp, "restrict", Kind::Plain);
        syntax.SetLanguage(Language::Plain);
        let plain = syntax.Layout(source, 200.);
        Expect(&plain, source, Kind::Plain);
    }

    // A comment marker inside a literal is data. A block comment may span CRLF lines.
    #[test]
    fn CSource() {
        let source = "  # include <stdio.h>\r\n#define SIZE 42\r\nint main(void) { /* 🍒\r\n int */ printf(\"\\\"//é\"); return 'x'; }";
        let mut syntax = Syntax::New(Path::new("main.c"));
        let job = syntax.Layout(source, 500.);
        Check(&job, source);
        Expect(&job, "# include <stdio.h>", Kind::Directive);
        Expect(&job, "#define", Kind::Directive);
        Expect(&job, "42", Kind::Number);
        Expect(&job, "main", Kind::Function);
        Expect(&job, "void", Kind::Type);
        Expect(&job, "/* 🍒\r\n int */", Kind::Comment);
        Expect(&job, "\"\\\"//é\"", Kind::String);
        Expect(&job, "return", Kind::Keyword);
        Expect(&job, "'x'", Kind::String);
    }

    // Exercise partial input, a custom raw delimiter and edits that keep the same byte count.
    #[test]
    fn CppTyping() {
        let mut syntax = Syntax::New(Path::new("main.cpp"));
        let raw = "u8R\"tag(中 )\" // class\n/* */)tag\"";
        let source =
            format!("template<typename T> auto s = {raw}; // done\nlog(L\"中\"); return 1'000;");
        for (end, _) in source.char_indices() {
            Check(&syntax.Layout(&source[..end], 400.), &source[..end]);
        }
        let job = syntax.Layout(&source, 400.);
        Expect(&job, "template", Kind::Keyword);
        Expect(&job, raw, Kind::String);
        Expect(&job, "L\"中\"", Kind::String);
        Expect(&job, "// done", Kind::Comment);
        Expect(&job, "1'000", Kind::Number);
        Expect(&syntax.Layout("while", 300.), "while", Kind::Keyword);
        Expect(&syntax.Layout("value", 300.), "value", Kind::Plain);
        assert_eq!(syntax.Layout("value", 240.).wrap.max_width, 240.);
    }

    // Check the language-specific rules and the default for an unknown extension.
    #[test]
    fn ProjectFiles() {
        for (file, source, token, kind) in [
            (
                "main.rs",
                "fn go<'a>() { /* /* x */ y */ }",
                "/* /* x */ y */",
                Kind::Comment,
            ),
            (
                "lib.rs",
                "let s = r#\"// é\"#;",
                "r#\"// é\"#",
                Kind::String,
            ),
            ("data.json", "{\"é\":true}", "\"é\"", Kind::Type),
            (
                "Cargo.toml",
                "[package]\nname = 'x#y' # note",
                "'x#y'",
                Kind::String,
            ),
            (
                "README.md",
                "# Title\n~~~c\nint x;\n~~~",
                "int x;",
                Kind::String,
            ),
            ("unknown", "int x;", "int x;", Kind::Plain),
        ] {
            let job = Syntax::New(Path::new(file)).Layout(source, 500.);
            Check(&job, source);
            Expect(&job, token, kind);
        }
    }

    // Overflowing either budget keeps the whole buffer editable and allows later recovery.
    #[test]
    fn PlainFallback() {
        let mut syntax = Syntax::New(Path::new("large.cpp"));
        for text in ["int ".repeat(MAX_BYTES / 4 + 1), "0 ".repeat(MAX_SECTIONS)] {
            let job = syntax.Layout(&text, 500.);
            Check(&job, &text);
            Expect(&job, &text, Kind::Plain);
        }
        Expect(&syntax.Layout("int", 500.), "int", Kind::Type);
    }
}

//-------------------------------------------------------------------------------------------------
