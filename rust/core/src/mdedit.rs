//! Правка заметки по строкам (как в «Знаниях»): Enter режет строку, список продолжается.

/// Enter в строке `t` с курсором на байте `at`: что встаёт на место строки (две строки через \n или пустая)
/// и где курсор в новой строке. Список продолжается; Enter на пустом пункте завершает его.
pub fn split(t: &str, at: usize) -> (String, usize) {
    let at = at.min(t.len());
    let at = (0..=at).rev().find(|k| t.is_char_boundary(*k)).unwrap_or(0);
    let (a, b) = t.split_at(at);
    let indent = &t[..t.len() - t.trim_start().len()];
    let lead = t.trim_start();
    let marker = if lead.starts_with("- [ ] ") || lead.starts_with("- [x] ") || lead.starts_with("- [X] ") {
        Some((6, "- [ ] ".to_string()))
    } else if lead.starts_with("- ") || lead.starts_with("* ") || lead.starts_with("+ ") {
        Some((2, lead[..2].to_string()))
    } else if lead.starts_with("> ") { Some((2, "> ".to_string())) }
    else {
        let digits = lead.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && lead.get(digits..digits + 2).is_some_and(|s| s == ". " || s == ") ") {
            let next = lead[..digits].parse::<u64>().unwrap_or(1).saturating_add(1);
            Some((digits + 2, format!("{}{} ", next, &lead[digits..digits + 1])))
        } else { None }
    };
    let Some((marker_len, next)) = marker else { return (format!("{a}\n{}", b.trim_start()), 0) };
    let current = &lead[marker_len..];
    if current.trim().is_empty() && b.trim().is_empty() {
        return (String::new(), 0);
    }
    let pre = if at >= indent.len() + marker_len { format!("{indent}{next}") } else { String::new() };
    (format!("{a}\n{pre}{}", b.trim_start()), pre.len())
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn enter_continues_lists_without_copying_text() {
        assert_eq!(split("Строка", "Строка".len()), ("Строка\n".into(), 0));
        assert_eq!(split("Строка", 0), ("\nСтрока".into(), 0));
        assert_eq!(split("- [x] Сделано", "- [x] Сделано".len()), ("- [x] Сделано\n- [ ] ".into(), 6));
        assert_eq!(split("4. Четвёртый", "4. Четвёртый".len()), ("4. Четвёртый\n5. ".into(), 3));
        assert_eq!(split("  9) пункт", "  9) пункт".len()), ("  9) пункт\n  10) ".into(), 6));
        assert_eq!(split("- ", 2), (String::new(), 0));
    }
}
