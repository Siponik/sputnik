"""Rebuild with Python holidays==0.111. No network access at runtime."""
from collections import defaultdict
from datetime import date
from pathlib import Path
from dateutil.easter import easter, EASTER_ORTHODOX
import holidays

years = range(2020, 2037)
with Path(__file__).with_name("public.tsv").open("w", encoding="utf-8", newline="") as out:
    for code in sorted(holidays.list_supported_countries(include_aliases=False)):
        languages = holidays.country_holidays(code).supported_languages
        ru = next((lang for lang in languages if lang.split("_")[0] == "ru"), "en_US")
        def calendar(lang):
            return holidays.country_holidays(code, years=years, language=lang, observed=False)
        en = calendar("en_US")
        local = calendar(ru) if ru != "en_US" else en
        grouped = defaultdict(list)
        for year in years:
            if code == "RU":
                day = easter(year, EASTER_ORTHODOX)
                local[day], en[day] = "Православная Пасха", "Orthodox Easter"
        for day in sorted(en):
            if day.year not in years:
                continue
            title = local.get(day, en[day])
            if code == "RU" and day == date(day.year, 1, 1):
                title, english = "Новый год", "New Year's Day"
            else:
                english = en[day]
            grouped[english, title if title != english else ""].append(day.isoformat())
        for (english, title), days in grouped.items():
            print(code, english, title, " ".join(days), sep="\t", file=out)
