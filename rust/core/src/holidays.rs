//! Regional public holidays, generated offline by assets/holidays/generate.py.
use std::collections::HashMap;

pub fn region(locale: &str) -> Option<String> {
    let mut parts = locale.split(['-', '_', '.', '@']);
    parts.next()?;
    let mut tag = parts.next()?;
    if tag.len() == 4 { tag = parts.next()?; } // optional script
    (tag.len() == 2 && tag.bytes().all(|b| b.is_ascii_alphabetic())).then(|| tag.to_ascii_uppercase())
}

pub type Calendar = HashMap<&'static str, (&'static str, &'static str)>;

pub fn calendar(country: &str) -> Calendar {
    let mut days = Calendar::new();
    for row in include_str!("../../assets/holidays/public.tsv").lines() {
        let mut fields = row.split('\t');
        if fields.next() != Some(country) { continue; }
        if let (Some(en), Some(ru), Some(dates)) = (fields.next(), fields.next(), fields.next()) {
            for date in dates.split_whitespace() {
                days.insert(date, (en, if ru.is_empty() { en } else { ru }));
            }
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn region_is_independent_of_language() {
        assert_eq!(region("ru_BY.UTF-8").as_deref(), Some("BY"));
        assert_eq!(region("en-RU").as_deref(), Some("RU"));
        assert_eq!(region("zh-Hans-CN").as_deref(), Some("CN"));
        assert_eq!(region("ru"), None);
    }
    #[test]
    fn different_national_days() {
        let ru = calendar("RU");
        let by = calendar("BY");
        assert_eq!(ru["2026-06-12"].1, "День России");
        assert!(!by.contains_key("2026-06-12"));
        assert!(by["2026-07-03"].1.contains("Беларус"));
        assert!(!ru.contains_key("2026-07-03"));
        assert_eq!(ru["2026-04-12"].0, "Orthodox Easter");
        assert_eq!(by["2026-04-05"].1, "Католическая Пасха");
    }
}
