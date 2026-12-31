// replacement.rs -------------------------------------------------------------------------------------------------
use regex::Captures;
use std::borrow::Cow;

// Compile replacement text once per query and borrow captured values from the searched file.

/// A capture inserted at a byte boundary in the literal text.
struct Insertion {
    offset: usize,
    group: usize,
    case: String,
}

/// Decoded literal text with ordered capture insertions.
pub(crate) struct Template<'a> {
    text: Cow<'a, str>,
    insertions: Vec<Insertion>,
}

impl<'a> Template<'a> {
    // Resolve capture numbers against the expression, including optional groups.
    pub(crate) fn new(input: &'a str, regex: bool, groups: usize) -> Self {
        if !regex || !input.contains(['$', '\\']) {
            return Self {
                text: Cow::Borrowed(input),
                insertions: Vec::new(),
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
                        Some(c @ '0'..='9') => c as usize - '0' as usize,
                        other => {
                            text.push('$');
                            text.extend(other);
                            continue;
                        }
                    };
                    // Only consume another digit if the two-digit group exists.
                    if group != 0
                        && let Some(digit) = chars.peek().and_then(|c| c.to_digit(10))
                        && group * 10 + (digit as usize) < groups
                    {
                        group = group * 10 + digit as usize;
                        chars.next();
                    }
                    insertions.push(Insertion {
                        offset: text.len(),
                        group,
                        case: std::mem::take(&mut case),
                    });
                }
                _ => text.push(ch),
            }
        }
        Self {
            text: Cow::Owned(text),
            insertions,
        }
    }

    // Cap repeated expansion while writing directly into the result.
    pub(crate) fn append(
        &self,
        out: &mut String,
        captures: &Captures<'_>,
        preserve: bool,
        max_bytes: usize,
    ) -> Result<(), ()> {
        let mut start = 0;
        for slot in &self.insertions {
            out.push_str(&self.text[start..slot.offset]);
            start = slot.offset;
            if let Some(value) = captures.get(slot.group) {
                apply_case(out, value.as_str(), &slot.case);
            } else if slot.group >= captures.len() {
                // Unknown group numbers stay literal. Optional groups can expand to nothing.
                out.push('$');
                out.push_str(&slot.group.to_string());
            }
            if out.len() > max_bytes {
                return Err(());
            }
        }
        if preserve && self.insertions.is_empty() {
            preserve_case(out, &captures[0], &self.text);
        } else {
            out.push_str(&self.text[start..]);
        }
        (out.len() <= max_bytes).then_some(()).ok_or(())
    }
}

// Lowercase commands consume one character. Uppercase commands consume the remaining text.
fn apply_case(out: &mut String, value: &str, commands: &str) {
    let mut chars = value.chars();
    for command in commands.bytes() {
        match command {
            b'U' => {
                out.extend(chars.flat_map(char::to_uppercase));
                return;
            }
            b'L' => {
                out.extend(chars.flat_map(char::to_lowercase));
                return;
            }
            _ => {
                let Some(ch) = chars.next() else { return };
                if command == b'u' {
                    out.extend(ch.to_uppercase());
                } else {
                    out.extend(ch.to_lowercase());
                }
            }
        }
    }
    out.push_str(chars.as_str());
}

// Copy case per word when both identifiers share one unambiguous separator.
fn preserve_case(out: &mut String, matched: &str, replacement: &str) {
    let mut separators = ['-', '_'].into_iter().filter(|&sep| {
        matched.contains(sep) && matched.matches(sep).count() == replacement.matches(sep).count()
    });
    if let (Some(sep), None) = (separators.next(), separators.next()) {
        for (i, (source, target)) in matched.split(sep).zip(replacement.split(sep)).enumerate() {
            if i > 0 {
                out.push(sep);
            }
            copy_word_case(out, source, target);
        }
    } else {
        copy_word_case(out, matched, replacement);
    }
}

fn copy_word_case(out: &mut String, source: &str, target: &str) {
    let Some(first) = source.chars().next() else {
        out.push_str(target);
        return;
    };
    if source.to_uppercase() == source {
        out.push_str(&target.to_uppercase());
    } else if source.to_lowercase() == source {
        out.push_str(&target.to_lowercase());
    } else if first.is_uppercase() {
        apply_case(out, target, "u");
    } else if first.is_lowercase() {
        apply_case(out, target, "l");
    } else {
        out.push_str(target);
    }
}

//-------------------------------------------------------------------------------------------------
