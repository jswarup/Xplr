// replacement.rs -------------------------------------------------------------------------------------------------
use crate::pedestel::useg::USeg;
use regex::Captures;
use std::borrow::Cow;

// Compile replacement text once per query and borrow captured values from the searched file.

/// A capture inserted at a byte boundary in the literal text.
struct Insertion {
    offset: u32,
    group: u32,
    case: String,
}

/// Decoded literal text with ordered capture insertions.
pub(crate) struct Template<'a> {
    _text: Cow<'a, str>,
    _insertions: Vec<Insertion>,
}

#[allow(non_snake_case)]
impl<'a> Template<'a> {
    // Resolve capture numbers against the expression, including optional groups.
    pub(crate) fn New(input: &'a str, regex: bool, groups: u32) -> Self {
        if !regex || !input.contains(['$', '\\']) {
            return Self {
                _text: Cow::Borrowed(input),
                _insertions: Vec::new(),
            };
        }
        let mut text = String::with_capacity(input.len());
        let mut insertions = Vec::new();
        let mut case = String::new();
        let mut chars = input.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => match chars.next() {
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some('\\') => text.push('\\'),
                    Some(op @ ('u' | 'U' | 'l' | 'L')) => case.push(op),
                    Some(other) => {
                        text.push('\\');
                        text.push(other);
                    }
                    None => text.push('\\'),
                },
                '$' if chars.next_if_eq(&'$').is_some() => text.push('$'),
                '$' => {
                    let mut group = match chars.next() {
                        Some('&') => 0,
                        Some(c @ '0'..='9') => u32::from(c as u8 - b'0'),
                        other => {
                            text.push('$');
                            text.extend(other);
                            continue;
                        }
                    };
                    // Only consume another digit if the two-digit group exists.
                    if group != 0
                        && let Some(digit) = chars.peek().and_then(|c| c.to_digit(10))
                        && group * 10 + digit < groups
                    {
                        group = group * 10 + digit;
                        chars.next();
                    }
                    let offset = u32::try_from(text.len()).unwrap_or(u32::MAX);
                    insertions.push(Insertion {
                        offset,
                        group,
                        case: std::mem::take(&mut case),
                    });
                }
                _ => text.push(ch),
            }
        }
        Self {
            _text: Cow::Owned(text),
            _insertions: insertions,
        }
    }

    // Cap repeated expansion while writing directly into the result.
    pub(crate) fn Append(
        &self,
        out: &mut String,
        captures: &Captures<'_>,
        preserve: bool,
        maxBytes: usize,
    ) -> Result<(), ()> {
        let mut start = 0usize;
        let len = u32::try_from(self._insertions.len()).unwrap_or(u32::MAX);
        let ok = USeg::FromLen(len).Span(|index| {
            let slot = &self._insertions[index as usize];
            let end = slot.offset as usize;
            out.push_str(&self._text[start..end]);
            start = end;
            let group = slot.group as usize;
            if let Some(value) = captures.get(group) {
                ApplyCase(out, value.as_str(), &slot.case);
            } else if group >= captures.len() {
                // Unknown group numbers stay literal. Optional groups can expand to nothing.
                out.push('$');
                out.push_str(&slot.group.to_string());
            }
            out.len() <= maxBytes
        });
        if !ok {
            return Err(());
        }
        if preserve && self._insertions.is_empty() {
            PreserveCase(out, &captures[0], &self._text);
        } else {
            out.push_str(&self._text[start..]);
        }
        (out.len() <= maxBytes).then_some(()).ok_or(())
    }
}

//-------------------------------------------------------------------------------------------------

// Lowercase commands consume one character. Uppercase commands consume the remaining text.
#[allow(non_snake_case)]
fn ApplyCase(out: &mut String, value: &str, commands: &str) {
    let mut chars = value.chars();
    let bytes = commands.as_bytes();
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    let finished = USeg::FromLen(len).Span(|index| {
        let command = bytes[index as usize];
        match command {
            b'U' => {
                out.extend(chars.by_ref().flat_map(char::to_uppercase));
                false
            }
            b'L' => {
                out.extend(chars.by_ref().flat_map(char::to_lowercase));
                false
            }
            _ => {
                let Some(ch) = chars.next() else { return false };
                if command == b'u' {
                    out.extend(ch.to_uppercase());
                } else {
                    out.extend(ch.to_lowercase());
                }
                true
            }
        }
    });
    if finished {
        out.push_str(chars.as_str());
    }
}

// Copy case per word when both identifiers share one unambiguous separator.
#[allow(non_snake_case)]
fn PreserveCase(out: &mut String, matched: &str, replacement: &str) {
    let mut separators = ['-', '_'].into_iter().filter(|&sep| {
        matched.contains(sep) && matched.matches(sep).count() == replacement.matches(sep).count()
    });
    if let (Some(sep), None) = (separators.next(), separators.next()) {
        let sources: Vec<&str> = matched.split(sep).collect();
        let targets: Vec<&str> = replacement.split(sep).collect();
        let len = u32::try_from(sources.len().min(targets.len())).unwrap_or(u32::MAX);
        USeg::FromLen(len).Traverse(|index| {
            if index > 0 {
                out.push(sep);
            }
            let i = index as usize;
            CopyWordCase(out, sources[i], targets[i]);
        });
    } else {
        CopyWordCase(out, matched, replacement);
    }
}

// Apply the source word's casing pattern to the replacement word.
#[allow(non_snake_case)]
fn CopyWordCase(out: &mut String, source: &str, target: &str) {
    let Some(first) = source.chars().next() else {
        out.push_str(target);
        return;
    };
    if source.to_uppercase() == source {
        out.push_str(&target.to_uppercase());
    } else if source.to_lowercase() == source {
        out.push_str(&target.to_lowercase());
    } else if first.is_uppercase() {
        ApplyCase(out, target, "u");
    } else if first.is_lowercase() {
        ApplyCase(out, target, "l");
    } else {
        out.push_str(target);
    }
}

//-------------------------------------------------------------------------------------------------
