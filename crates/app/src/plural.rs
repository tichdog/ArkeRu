// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Singular and plural forms for counted messages ("1 item", "2 items").
//!
//! A counted message has the locale keys `<key>_one`, `<key>_few` and `<key>_other`. English needs
//! `_one` and `_other`; Russian also needs `_few` for 2-4 (and 22-24, and so on). Chinese has no
//! plural forms, so every key carries the same text there. Use [`tn!`] instead of `t!` for these
//! keys so the form always follows the number shown.

/// Locale key for `count`: `<key>_one`, `<key>_few` (Russian 2-4) or `<key>_other` (including
/// zero, as in "0 items").
pub(crate) fn plural_key(key: &str, count: usize) -> String {
    plural_key_in(key, count, &rust_i18n::locale())
}

/// [`plural_key`] with the language given, for tests and for callers that know it.
fn plural_key_in(key: &str, count: usize, locale: &str) -> String {
    let form = if locale.starts_with("ru") {
        let last_two = count % 100;
        let last = count % 10;
        if last == 1 && last_two != 11 {
            "one"
        } else if (2..=4).contains(&last) && !(12..=14).contains(&last_two) {
            "few"
        } else {
            "other"
        }
    } else if count == 1 {
        "one"
    } else {
        "other"
    };
    format!("{key}_{form}")
}

/// `t!` for a counted message: picks the form by `count` (a `usize`) and passes it, with digit
/// grouping, as `%{count}`. Other `name = value` arguments are passed through.
///
/// `tn!("extract.done", n)` reads `extract.done_one`, `extract.done_few` or `extract.done_other`.
macro_rules! tn {
    ($key:literal, $count:expr $(, $name:ident = $value:expr)* $(,)?) => {{
        let count: usize = $count;
        rust_i18n::t!(
            crate::plural::plural_key($key, count),
            count = arke_core::format::format_count(count)
            $(, $name = $value)*
        )
    }};
}

#[cfg(test)]
mod tests {

    use super::plural_key_in;

    #[test]
    fn one_is_singular_and_everything_else_plural() {
        assert_eq!(plural_key_in("extract.done", 1, "en"), "extract.done_one");
        assert_eq!(plural_key_in("extract.done", 0, "en"), "extract.done_other");
        assert_eq!(plural_key_in("extract.done", 2, "en"), "extract.done_other");
        assert_eq!(
            plural_key_in("extract.done", 21, "en"),
            "extract.done_other"
        );
    }

    #[test]
    fn russian_has_a_few_form_for_two_to_four() {
        for (n, form) in [
            (1, "one"),
            (2, "few"),
            (4, "few"),
            (5, "other"),
            (0, "other"),
            (11, "other"),
            (12, "other"),
            (14, "other"),
            (21, "one"),
            (22, "few"),
            (25, "other"),
            (101, "one"),
            (102, "few"),
            (111, "other"),
        ] {
            assert_eq!(
                plural_key_in("extract.done", n, "ru"),
                format!("extract.done_{form}"),
                "{n}"
            );
        }
    }

    #[test]
    fn english_reads_naturally_and_chinese_is_unchanged() {
        let en = |n: usize| tn!("extract.done", n, locale = "en").into_owned();
        assert_eq!(en(1), "Extracted 1 file");
        assert_eq!(en(2), "Extracted 2 files");
        assert_eq!(en(0), "Extracted 0 files");
        assert_eq!(en(1234), "Extracted 1,234 files");
        let zh = |n: usize| tn!("extract.done", n, locale = "zh-TW").into_owned();
        assert_eq!(zh(1), "已解壓縮 1 個檔案");
        assert_eq!(zh(3), "已解壓縮 3 個檔案");
        let ru = |n: usize| {
            let key = plural_key_in("extract.done", n, "ru");
            rust_i18n::t!(
                &key,
                locale = "ru",
                count = arke_core::format::format_count(n)
            )
            .into_owned()
        };
        assert_eq!(ru(1), "Извлечен 1 файл");
        assert_eq!(ru(2), "Извлечено 2 файла");
        assert_eq!(ru(5), "Извлечено файлов: 5");
        // Extra arguments are passed through.
        let compressed = tn!("compress.done", 1, name = "a.zip", locale = "en");
        assert_eq!(compressed, "Compressed 1 file into “a.zip”");
    }
}
