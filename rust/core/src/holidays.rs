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

/// A shared icon alone does not make two observances a single holiday.
#[derive(Clone, Default)]
pub struct Mark {
    pub icon: &'static str,
    group: String,
}

impl Mark {
    pub fn from_title(title: &str, public: bool) -> Self {
        let name = title.trim().to_lowercase().replace('’', "'");
        let icon = match name.as_str() {
            "новый год" | "новогодние каникулы" | "новогодние праздники"
            | "new year" | "new year's day" | "new year holidays" | "new year holiday" | "new year's holiday" => "tree",
            "рождество" | "рождество христово" | "православное рождество" | "католическое рождество"
            | "christmas" | "christmas day" | "orthodox christmas" | "orthodox christmas day" | "catholic christmas day" => "christmas",
            "пасха" | "православная пасха" | "католическая пасха" | "светлое христово воскресение"
            | "easter" | "easter sunday" | "orthodox easter" | "orthodox easter sunday" | "catholic easter" => "egg",
            "день святого валентина" | "день всех влюблённых" | "valentine's day" => "heart",
            "день защитника отечества" | "defender of the fatherland day" => "shield",
            "8 марта" | "международный женский день" | "день женщин" | "international women's day" | "women's day" => "tulip",
            "праздник весны и труда" | "праздник труда" | "день труда" | "labor day" | "labour day" | "holiday of spring and labor" | "may day" => "sprout",
            "день победы" | "victory day" => "victory",
            "день россии" | "russia day" => "russia",
            "день независимости республики беларусь" | "день независимости беларуси"
            | "independence day of the republic of belarus (day of the republic)" => "belarus",
            "день знаний" | "knowledge day" => "book",
            "день народного единства" | "unity day" | "national unity day" => "unity",
            _ if public && name.starts_with("рождество христово (") => "christmas",
            _ if public && name.starts_with("день независимости республики беларусь") => "belarus",
            _ if public => "nova",
            _ => return Self::default(),
        };
        Self { icon, group: if icon == "tree" { "new-year".into() } else { name } }
    }

    pub fn regional(country: &str, date: &str, english: &str) -> Self {
        // Russian January breaks can include a transferred day off (e.g. 9 January 2026).
        if country == "RU" && date.get(5..10).is_some_and(|md| ("01-01"..="01-10").contains(&md))
            && english.starts_with("Day off (substituted from 01/") {
            return Self::from_title("New Year", true);
        }
        Self::from_title(english, true)
    }

    pub fn joins(&self, other: &Self) -> bool {
        !self.group.is_empty() && self.group == other.group
    }

    pub fn add(&mut self, mark: &Self) {
        // A named celebration takes precedence over a generic day off or a long break.
        if self.icon.is_empty() || self.icon == "nova" || (self.icon == "tree" && mark.icon != "nova") {
            *self = mark.clone();
        }
    }
}

/// Paint each connected stretch once, splitting it at week and month boundaries.
pub fn row_span(month: &[Mark], i: usize, column: usize) -> usize {
    if column > 0 && i > 0 && month[i].joins(&month[i - 1]) {
        return 0;
    }
    1 + month[i + 1..].iter().take(6 - column).take_while(|m| month[i].joins(m)).count()
}

#[test]
fn january_ribbons() {
    let days = calendar("RU");
    let marks: Vec<_> = (1..=9).map(|d| {
        let day = format!("2026-01-{d:02}");
        Mark::regional("RU", &day, days[day.as_str()].0)
    }).collect();
    assert_eq!((0..9).map(|i| row_span(&marks, i, (3+i)%7)).collect::<Vec<_>>(), [4,0,0,0,2,0,1,2,0]);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_year_spans_weeks_but_not_christmas() {
        let ru = calendar("RU");
        let days: Vec<_> = (1..=9).map(|d| {
            let date = format!("2026-01-{d:02}");
            Mark::regional("RU", &date, ru[date.as_str()].0)
        }).collect();
        assert_eq!(days[6].icon, "christmas");
        for (i, pair) in days.windows(2).enumerate() {
            assert_eq!(pair[0].joins(&pair[1]), !matches!(i, 5 | 6));
        }
        assert_eq!(days[8].icon, "tree");
        assert!(!Mark::default().joins(&Mark::default()));
        assert!(!Mark::from_title("A", true).joins(&Mark::from_title("B", true)));
        assert!(Mark::from_title("Festival", true).joins(&Mark::from_title("Festival", true)));
        assert_eq!(Mark::from_title("Планы на Новый год", false).icon, "");
    }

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
