//! Superscripts, subscripts and math-font glyphs. PDFs and Word files carry these as raised or
//! lowered runs or as glyphs in symbol fonts. Without help they flatten: 10⁷ becomes "107" and
//! the minus in L⁻¹ disappears. The readers use these helpers to keep them as Unicode.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Super,
    Sub,
}

const SUPER: &[(char, char)] = &[
    ('0', '⁰'),
    ('1', '¹'),
    ('2', '²'),
    ('3', '³'),
    ('4', '⁴'),
    ('5', '⁵'),
    ('6', '⁶'),
    ('7', '⁷'),
    ('8', '⁸'),
    ('9', '⁹'),
    ('+', '⁺'),
    ('-', '⁻'),
    ('−', '⁻'),
    ('=', '⁼'),
    ('(', '⁽'),
    (')', '⁾'),
    ('a', 'ᵃ'),
    ('b', 'ᵇ'),
    ('c', 'ᶜ'),
    ('d', 'ᵈ'),
    ('e', 'ᵉ'),
    ('f', 'ᶠ'),
    ('g', 'ᵍ'),
    ('h', 'ʰ'),
    ('i', 'ⁱ'),
    ('j', 'ʲ'),
    ('k', 'ᵏ'),
    ('l', 'ˡ'),
    ('m', 'ᵐ'),
    ('n', 'ⁿ'),
    ('o', 'ᵒ'),
    ('p', 'ᵖ'),
    ('r', 'ʳ'),
    ('s', 'ˢ'),
    ('t', 'ᵗ'),
    ('u', 'ᵘ'),
    ('v', 'ᵛ'),
    ('w', 'ʷ'),
    ('x', 'ˣ'),
    ('y', 'ʸ'),
    ('z', 'ᶻ'),
];

const SUB: &[(char, char)] = &[
    ('0', '₀'),
    ('1', '₁'),
    ('2', '₂'),
    ('3', '₃'),
    ('4', '₄'),
    ('5', '₅'),
    ('6', '₆'),
    ('7', '₇'),
    ('8', '₈'),
    ('9', '₉'),
    ('+', '₊'),
    ('-', '₋'),
    ('−', '₋'),
    ('=', '₌'),
    ('(', '₍'),
    (')', '₎'),
    ('a', 'ₐ'),
    ('e', 'ₑ'),
    ('h', 'ₕ'),
    ('i', 'ᵢ'),
    ('j', 'ⱼ'),
    ('k', 'ₖ'),
    ('l', 'ₗ'),
    ('m', 'ₘ'),
    ('n', 'ₙ'),
    ('o', 'ₒ'),
    ('p', 'ₚ'),
    ('r', 'ᵣ'),
    ('s', 'ₛ'),
    ('t', 'ₜ'),
    ('u', 'ᵤ'),
    ('v', 'ᵥ'),
    ('x', 'ₓ'),
];

/// Turns a raised or lowered run into Unicode super or subscripts. `None` when any character
/// has no such form (then the run is better left as plain text than half converted).
pub fn to_script(run: &str, script: Script) -> Option<String> {
    let table = match script {
        Script::Super => SUPER,
        Script::Sub => SUB,
    };
    if run.is_empty() {
        return None;
    }
    run.chars()
        .map(|c| table.iter().find(|(from, _)| *from == c).map(|(_, to)| *to))
        .collect()
}

/// The plain character for a Unicode super or subscript, so that "H2O" finds "H₂O".
pub fn unscript(c: char) -> Option<char> {
    match c {
        '⁺' | '₊' => Some('+'),
        '⁻' | '₋' => Some('-'),
        '⁼' | '₌' => Some('='),
        '⁽' | '₍' => Some('('),
        '⁾' | '₎' => Some(')'),
        '¹' => Some('1'),
        '²' => Some('2'),
        '³' => Some('3'),
        '⁰' | '⁴'..='⁹' => char::from_digit(c as u32 - '⁰' as u32, 10),
        '₀'..='₉' => char::from_digit(c as u32 - '₀' as u32, 10),
        _ => SUPER
            .iter()
            .chain(SUB)
            .find(|(_, to)| *to == c)
            .map(|(from, _)| *from),
    }
}

/// Glyphs that pdfium reports as control characters or as plain letters because the font maps
/// its symbols onto low or letter codes. Looked up by the font's name. `None` leaves the
/// character as it is (a control character is then dropped).
pub fn symbol_font_char(c: char, font: &str) -> Option<char> {
    let f = font.to_ascii_lowercase();
    // Strip a subset prefix such as "ABCDEF+".
    let f = f.rsplit('+').next().unwrap_or(&f);
    if f.starts_with("cmex") {
        return Some(match c {
            'P' | 'X' => '∑',
            'Q' | 'Y' => '∏',
            'R' | 'Z' => '∫',
            'S' | '[' => '∪',
            'T' | '\\' => '∩',
            'p'..='t' => '√',
            _ => return None,
        });
    }
    if f.starts_with("cmsy") {
        return Some(match c {
            '\u{0}' => '−',
            '\u{1}' => '·',
            '\u{2}' => '×',
            '\u{3}' => '∗',
            '\u{6}' => '±',
            '\u{7}' => '∓',
            '\u{14}' => '≤',
            '\u{15}' => '≥',
            '\u{18}' => '∼',
            '\u{19}' => '≈',
            '\u{21}' => '→',
            '\u{31}' => '∞',
            _ => return None,
        });
    }
    // Adobe's math symbol font (AdvMacMthSyN). Seen in print: code 2 is the minus of "L⁻¹",
    // code 3 the times sign of "1 × 10⁶".
    if f.contains("mthsy") {
        return match c {
            '\u{2}' => Some('−'),
            '\u{3}' => Some('×'),
            _ => None,
        };
    }
    None
}

/// Does this look like R? Used to tag a code fence with its language.
pub fn looks_like_r<'a>(lines: impl IntoIterator<Item = &'a str>) -> bool {
    lines.into_iter().any(|l| {
        [
            "<-",
            "library(",
            "function(",
            "data.frame(",
            "%>%",
            "|>",
            "ggplot(",
        ]
        .iter()
        .any(|m| l.contains(m))
    })
}

/// A character of Word's Symbol font (`w:sym`), which stores Greek letters and math signs at
/// Latin codes. Word writes the code as 0xF0xx, so the high byte is ignored.
pub fn symbol_font_code(font: &str, code: u32) -> Option<char> {
    if !font.eq_ignore_ascii_case("symbol") {
        return None;
    }
    Some(match code & 0xFF {
        0x41 => 'Α',
        0x42 => 'Β',
        0x43 => 'Χ',
        0x44 => 'Δ',
        0x45 => 'Ε',
        0x46 => 'Φ',
        0x47 => 'Γ',
        0x48 => 'Η',
        0x49 => 'Ι',
        0x4B => 'Κ',
        0x4C => 'Λ',
        0x4D => 'Μ',
        0x4E => 'Ν',
        0x4F => 'Ο',
        0x50 => 'Π',
        0x51 => 'Θ',
        0x52 => 'Ρ',
        0x53 => 'Σ',
        0x54 => 'Τ',
        0x55 => 'Υ',
        0x57 => 'Ω',
        0x58 => 'Ξ',
        0x59 => 'Ψ',
        0x5A => 'Ζ',
        0x61 => 'α',
        0x62 => 'β',
        0x63 => 'χ',
        0x64 => 'δ',
        0x65 => 'ε',
        0x66 => 'φ',
        0x67 => 'γ',
        0x68 => 'η',
        0x69 => 'ι',
        0x6B => 'κ',
        0x6C => 'λ',
        0x6D => 'μ',
        0x6E => 'ν',
        0x6F => 'ο',
        0x70 => 'π',
        0x71 => 'θ',
        0x72 => 'ρ',
        0x73 => 'σ',
        0x74 => 'τ',
        0x75 => 'υ',
        0x77 => 'ω',
        0x78 => 'ξ',
        0x79 => 'ψ',
        0x7A => 'ζ',
        0xA3 => '≤',
        0xA5 => '∞',
        0xAC => '←',
        0xAE => '→',
        0xB0 => '°',
        0xB1 => '±',
        0xB3 => '≥',
        0xB4 => '×',
        0xB5 => '∝',
        0xB7 => '•',
        0xB8 => '÷',
        0xB9 => '≠',
        0xBA => '≡',
        0xBB => '≈',
        0xD6 => '√',
        0xE5 => '∑',
        0xF2 => '∫',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_become_unicode_only_when_every_character_maps() {
        assert_eq!(to_script("7", Script::Super).as_deref(), Some("⁷"));
        assert_eq!(to_script("−2", Script::Super).as_deref(), Some("⁻²"));
        assert_eq!(to_script("2+", Script::Super).as_deref(), Some("²⁺"));
        assert_eq!(to_script("2", Script::Sub).as_deref(), Some("₂"));
        assert_eq!(to_script("k", Script::Sub).as_deref(), Some("ₖ"));
        assert_eq!(to_script("model", Script::Sub), None);
        assert_eq!(to_script("", Script::Sub), None);
    }

    #[test]
    fn scripts_map_back_to_plain_characters() {
        let all: String = "⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉⁺⁻₋ⁿₖ"
            .chars()
            .filter_map(unscript)
            .collect();
        assert_eq!(all, "01234567890123456789+--nk");
        assert_eq!(unscript('a'), None);
    }

    #[test]
    fn word_symbol_font_codes_become_greek_and_math_signs() {
        assert_eq!(symbol_font_code("Symbol", 0xF061), Some('α'));
        assert_eq!(symbol_font_code("Symbol", 0xF0B1), Some('±'));
        assert_eq!(symbol_font_code("Symbol", 0xF0FF), None);
        assert_eq!(symbol_font_code("Wingdings", 0x41), None);
    }

    #[test]
    fn symbol_fonts_give_their_glyphs() {
        assert_eq!(symbol_font_char('P', "CMEX9"), Some('∑'));
        assert_eq!(symbol_font_char('P', "ABCDEF+CMEX10"), Some('∑'));
        assert_eq!(symbol_font_char('P', "NimbusRomNo9L-Regu"), None);
        assert_eq!(symbol_font_char('\u{2}', "AdvMacMthSyN"), Some('−'));
        assert_eq!(symbol_font_char('\u{3}', "AdvMacMthSyN"), Some('×'));
        assert_eq!(symbol_font_char('\u{2}', "AdvTimes"), None);
        assert_eq!(symbol_font_char('\u{2}', "CMSY10"), Some('×'));
    }
}
