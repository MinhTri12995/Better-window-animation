//! Two languages. Every text stands in the code in both, side by side, so none can be forgotten.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

static EN: AtomicBool = AtomicBool::new(false);
pub fn en() -> bool { EN.load(Relaxed) }

/// "vi", "en", or anything else for the language Windows is shown in.
pub fn choose(l: &str) { EN.store(match l { "en" => true, "vi" => false, _ => unsafe { GetUserDefaultUILanguage() & 0x3ff != 0x2a } }, Relaxed); }

pub fn tr<'a>(vi: &'a str, english: &'a str) -> &'a str { if en() { english } else { vi } }

/// `format!` with a pattern for each language: `say!("Còn {} phút", "{} minutes left", n)`.
#[macro_export]
macro_rules! say { ($vi:literal, $en:literal $(, $a:expr)* $(,)?) => { if $crate::lang::en() { format!($en $(, $a)*) } else { format!($vi $(, $a)*) } }; }

#[cfg(test)]
mod tests {
    /// Looks through the program's own text for a line that speaks only one language.
    #[test]
    fn nothing_is_left_untranslated() {
        let mut bad = vec![];
        for f in std::fs::read_dir("src").unwrap().flatten() {
            let s = std::fs::read_to_string(f.path()).unwrap().replace("\r\n", "\n");
            let s = s.split("#[cfg(test)]\nmod tests").next().unwrap();
            for (n, l) in s.lines().enumerate() {
                let vi = |c: char| "ăâđêôơưĂÂĐÊÔƠƯ".contains(c) || ('\u{1ea0}'..='\u{1ef9}').contains(&c) || "àáãèéìíòóõùúýÀÁÉÍÒÓÚÝĩũ".contains(c);
                // what belongs to the lunar calendar, to reading typed Vietnamese, or is marked as such
                if l.trim_start().starts_with("//") || l.contains("// vi") { continue; }
                let l = l.replace("tr(\"", "\u{1}").replace("say!(\"", "\u{1}").replace("both!(\"", "\u{1}");
                if l.split('"').skip(1).step_by(1).any(|p| p.chars().any(vi)) && !l.contains('\u{1}') { bad.push(format!("{}:{}", f.path().display(), n + 1)); }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
