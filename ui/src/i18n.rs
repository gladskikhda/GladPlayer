//! Строки интерфейса.
//!
//! Правило INV-9: пользовательские строки не пишутся в разметке —
//! только через [`t`] по ключу из `ui/i18n/{ru,en}.toml`.
//! Ключи точечные (`window.player.title`), язык переключается без перезапуска.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Язык интерфейса.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Language {
    /// Русский.
    #[default]
    Ru,
    /// Английский.
    En,
}

impl Language {
    /// Язык по коду (`ru`, `en`); неизвестный код — русский.
    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" => Language::En,
            _ => Language::Ru,
        }
    }

    /// Код языка для `config.toml` (`ru` / `en`).
    pub fn code(self) -> &'static str {
        match self {
            Language::Ru => "ru",
            Language::En => "en",
        }
    }
}

static RU: OnceLock<HashMap<String, String>> = OnceLock::new();
static EN: OnceLock<HashMap<String, String>> = OnceLock::new();
static CURRENT: AtomicU8 = AtomicU8::new(0);

fn table(language: Language) -> &'static HashMap<String, String> {
    match language {
        Language::Ru => RU.get_or_init(|| parse(include_str!("../i18n/ru.toml"))),
        Language::En => EN.get_or_init(|| parse(include_str!("../i18n/en.toml"))),
    }
}

/// Разбор таблицы строк: вложенные TOML-ключи разворачиваются в точечные.
fn parse(source: &str) -> HashMap<String, String> {
    let mut flat = HashMap::new();
    // Битая таблица не должна ронять приложение: строки просто
    // не найдутся, и `t` вернёт сам ключ.
    if let Ok(table) = toml::from_str::<toml::Table>(source) {
        flatten(&toml::Value::Table(table), "", &mut flat);
    }
    flat
}

fn flatten(value: &toml::Value, prefix: &str, out: &mut HashMap<String, String>) {
    match value {
        toml::Value::Table(table) => {
            for (key, child) in table {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(child, &path, out);
            }
        }
        toml::Value::String(text) => {
            out.insert(prefix.to_owned(), text.clone());
        }
        _ => {}
    }
}

/// Текущий язык интерфейса.
pub fn language() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Language::En,
        _ => Language::Ru,
    }
}

/// Сменить язык интерфейса без перезапуска приложения.
pub fn set_language(language: Language) {
    let code = match language {
        Language::En => 1,
        Language::Ru => 0,
    };
    CURRENT.store(code, Ordering::Relaxed);
}

/// Строка по ключу для текущего языка.
pub fn t(key: &str) -> String {
    t_for(language(), key)
}

/// Строка по ключу для указанного языка.
///
/// Неизвестный ключ возвращается как есть: это видно в интерфейсе
/// и сразу обнаруживается проверкой строк (`xtask lint-i18n`, M4-3).
pub fn t_for(language: Language, key: &str) -> String {
    table(language)
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_owned())
}

/// Строка по ключу с подстановкой значений: `{имя}` в шаблоне заменяется
/// значением из списка.
///
/// Нужна счётчикам: числа не переводятся, а формат («N из M») — переводимая
/// строка (INV-9). Поэтому формат лежит в таблице, а числа подставляются
/// данные.
pub fn t_with(key: &str, values: &[(&str, &str)]) -> String {
    t_with_for(language(), key, values)
}

/// Строка по ключу с подстановкой значений для указанного языка.
///
/// Значения подставляются за один проход: подставленная строка, содержащая
/// `{имя}` другого параметра (например, тег исполнителя `"{title}"`), не
/// подвергается повторной подстановке.
pub fn t_with_for(language: Language, key: &str, values: &[(&str, &str)]) -> String {
    let template = t_for(language, key);
    if values.is_empty() || !template.contains('{') {
        return template;
    }
    let mut out = String::with_capacity(template.len());
    let mut rest = template.as_str();
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('}') {
            let name = &after_open[..close];
            if let Some((_, replacement)) = values.iter().find(|(k, _)| *k == name) {
                out.push_str(replacement);
                rest = &after_open[close + 1..];
                continue;
            }
        }
        out.push('{');
        rest = after_open;
    }
    out.push_str(rest);
    out
}

/// Отсортированный список ключей языка — для проверки полноты таблиц.
pub fn keys(language: Language) -> Vec<String> {
    let mut keys: Vec<String> = table(language).keys().cloned().collect();
    keys.sort();
    keys
}
