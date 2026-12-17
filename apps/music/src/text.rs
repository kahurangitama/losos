//! Tag and file-name text -> printable ASCII (the system font has nothing else). Cyrillic and accented Latin are
//! transliterated.

/// A short display string.
#[derive(Clone, Copy)]
pub struct Label {
    buf: [u8; 96],
    len: u8,
}

impl Label {
    pub const fn new() -> Self {
        Self { buf: [0; 96], len: 0 }
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn put(&mut self, s: &str) {
        for &b in s.as_bytes() {
            if (self.len as usize) < self.buf.len() && !(b == b' ' && self.len == 0) {
                self.buf[self.len as usize] = b;
                self.len += 1;
            }
        }
    }

    pub fn push(&mut self, c: char) {
        match c {
            ' '..='~' => self.put(c.encode_utf8(&mut [0; 4])),
            '\t' | '\u{a0}' => self.put(" "),
            '\0'..='\u{1f}' | '\u{feff}' | '\u{300}'..='\u{36f}' => {}
            _ => self.put(translit(c)),
        }
    }

    pub fn trim(mut self) -> Self {
        while self.len > 0 && self.buf[self.len as usize - 1] == b' ' {
            self.len -= 1;
        }
        self
    }

    pub fn from_utf8(b: &[u8]) -> Self {
        let mut l = Self::new();
        for chunk in b.utf8_chunks() {
            chunk.valid().chars().for_each(|c| l.push(c));
        }
        l.trim()
    }
}

fn translit(c: char) -> &'static str {
    const UPPER: [&str; 32] = [
        "A", "B", "V", "G", "D", "E", "Zh", "Z", "I", "Y", "K", "L", "M", "N", "O", "P", "R", "S", "T", "U", "F", "Kh",
        "Ts", "Ch", "Sh", "Shch", "", "Y", "", "E", "Yu", "Ya",
    ];
    const LOWER: [&str; 32] = [
        "a", "b", "v", "g", "d", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s", "t", "u", "f", "kh",
        "ts", "ch", "sh", "shch", "", "y", "", "e", "yu", "ya",
    ];
    match c {
        'А'..='Я' => UPPER[c as usize - 'А' as usize],
        'а'..='я' => LOWER[c as usize - 'а' as usize],
        'І' => "I", 'і' => "i", 'Ї' => "Yi", 'ї' => "yi", 'Є' => "Ye", 'є' => "ye", 'Ґ' => "G", 'ґ' => "g",
        'Ё' => "Yo", 'ё' => "yo", 'Ў' => "U", 'ў' => "u",
        'À'..='Å' | 'Ą' => "A", 'à'..='å' | 'ą' => "a", 'Æ' => "AE", 'æ' => "ae",
        'Ç' | 'Ć' | 'Č' => "C", 'ç' | 'ć' | 'č' => "c",
        'È'..='Ë' | 'Ę' | 'Ě' => "E", 'è'..='ë' | 'ę' | 'ě' => "e",
        'Ì'..='Ï' => "I", 'ì'..='ï' => "i", 'Ł' => "L", 'ł' => "l",
        'Ñ' | 'Ń' => "N", 'ñ' | 'ń' => "n",
        'Ò'..='Ö' | 'Ø' => "O", 'ò'..='ö' | 'ø' => "o", 'Œ' => "OE", 'œ' => "oe",
        'Ś' | 'Š' => "S", 'ś' | 'š' => "s", 'ß' => "ss",
        'Ù'..='Ü' | 'Ů' => "U", 'ù'..='ü' | 'ů' => "u",
        'Ý' => "Y", 'ý' | 'ÿ' => "y", 'Ź' | 'Ż' | 'Ž' => "Z", 'ź' | 'ż' | 'ž' => "z",
        '‘' | '’' | 'ʼ' => "'", '“' | '”' | '«' | '»' => "\"", '–' | '—' => "-", '…' => "...",
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::Label;

    #[test]
    fn transliterates() {
        assert_eq!(Label::from_utf8("Океан Ельзи — Обійми".as_bytes()).as_str(), "Okean Elzi - Obiymi");
        assert_eq!(Label::from_utf8("Beyoncé  ".as_bytes()).as_str(), "Beyonce");
        assert_eq!(Label::from_utf8("坂本".as_bytes()).as_str(), "??");
    }
}
