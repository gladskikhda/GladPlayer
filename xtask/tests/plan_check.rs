//! Проверка сверки плана с репозиторием: разбор секций, блоков и карты файлов.
//!
//! Фикстуры собираются во временном каталоге: тест проверяет инструмент на
//! маленьком плане, а не на плане вехи.

use std::fs;
use std::path::{Path, PathBuf};

use xtask::{plan_check, workspace_root};

/// Каталог для фикстур: уникальный на тест.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slate-plan-check-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

/// Код файла движка: им заполняется и репозиторий, и план.
fn engine_code() -> String {
    "pub fn start() {}\n".to_owned()
}

/// Код файла движка во второй редакции: он отличается от первой.
fn engine_code_v2() -> String {
    "pub fn start() { /* вторая редакция */ }\n".to_owned()
}

/// План с одной секцией и двумя блоками одного файла.
///
/// `marker` — строка перед вторым блоком: по ней инструмент решает, заменяет
/// блок файл («описать») или дописывается в конец («дописать»).
fn two_block_plan(marker: &str, first: &str, second: &str) -> String {
    format!(
        "# План\n\
         \n\
         ## Глобальные ограничения\n\
         \n\
         ## Карта файлов\n\
         \n\
         **Закрытые задачи: 3.**\n\
         \n\
         | Файл | Ответственность | Задача |\n\
         |---|---|---|\n\
         | `audio/src/engine.rs` | движок | 3 |\n\
         \n\
         ## Цепочка PR\n\
         \n\
         ---\n\
         \n\
         ### Task 3: ядро\n\
         \n\
         `audio/src/engine.rs` — файл целиком:\n\
         \n\
         ```rust\n\
         {first}```\n\
         \n\
         {marker}\n\
         \n\
         ```rust\n\
         {second}```\n",
        first = first,
        marker = marker,
        second = second,
    )
}

/// План с одной секцией: код совпадает с репозиторием, карта файлов верна.
fn clean_plan() -> String {
    format!(
        "# План\n\
         \n\
         ## Глобальные ограничения\n\
         \n\
         ## Карта файлов\n\
         \n\
         **Закрытые задачи: 3.**\n\
         \n\
         | Файл | Ответственность | Задача |\n\
         |---|---|---|\n\
         | `audio/src/engine.rs` | движок | 3 |\n\
         \n\
         ## Цепочка PR\n\
         \n\
         ---\n\
         \n\
         ### Task 3: ядро\n\
         \n\
         `audio/src/engine.rs` — файл целиком:\n\
         \n\
         ```rust\n\
         {code}```\n",
        code = engine_code()
    )
}

/// Код файла очереди: им заполняется и репозиторий, и план.
fn queue_code() -> String {
    "pub fn new() -> Self\n{\n    Self::default()\n}\n".to_owned()
}

/// Код генератора фикстур: им заполняется и репозиторий, и план.
fn fixtures_code() -> String {
    "pub fn generate() {}\n".to_owned()
}

/// План с одной секцией и файлом крейта `xtask`.
fn xtask_plan() -> String {
    format!(
        "# План\n\
         \n\
         ## Глобальные ограничения\n\
         \n\
         ## Карта файлов\n\
         \n\
         **Закрытые задачи: 7.**\n\
         \n\
         | Файл | Ответственность | Задача |\n\
         |---|---|---|\n\
         | `xtask/src/fixtures.rs` | генератор фикстур | 7 |\n\
         \n\
         ## Цепочка PR\n\
         \n\
         ---\n\
         \n\
         ### Task 7: фикстуры\n\
         \n\
         `xtask/src/fixtures.rs` — файл целиком:\n\
         \n\
         ```rust\n\
         {code}```\n",
        code = fixtures_code()
    )
}

/// План с одной секцией и файлом крейта `library`.
fn library_plan() -> String {
    format!(
        "# План\n\
         \n\
         ## Глобальные ограничения\n\
         \n\
         ## Карта файлов\n\
         \n\
         **Закрытые задачи: 6.**\n\
         \n\
         | Файл | Ответственность | Задача |\n\
         |---|---|---|\n\
         | `library/src/queue.rs` | очередь | 6 |\n\
         \n\
         ## Цепочка PR\n\
         \n\
         ---\n\
         \n\
         ### Task 6: очередь\n\
         \n\
         `library/src/queue.rs` — файл целиком:\n\
         \n\
         ```rust\n\
         {code}```\n",
        code = queue_code()
    )
}

/// Записать фикстуры: репозиторий с файлом и план.
fn fixture(dir: &Path, code: &str, plan: &str) -> PathBuf {
    fixture_at(dir, "audio/src/engine.rs", code, plan)
}

/// Записать фикстуры: репозиторий с файлом по произвольному пути и план.
fn fixture_at(dir: &Path, relative: &str, code: &str, plan: &str) -> PathBuf {
    let file = dir.join(relative);
    fs::create_dir_all(file.parent().expect("каталог файла")).expect("каталог создаётся");
    fs::write(&file, code).expect("файл записывается");
    let plan_path = dir.join("plan.md");
    fs::write(&plan_path, plan).expect("план записывается");
    plan_path
}

#[test]
fn clean_plan_passes() {
    let dir = temp_dir("clean_plan_passes");
    let plan_path = fixture(&dir, &engine_code(), &clean_plan());

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "чистый план не должен давать нарушений: {violations:#?}"
    );
}

#[test]
fn code_mismatch_is_reported() {
    let dir = temp_dir("code_mismatch_is_reported");
    let plan_path = fixture(&dir, "pub fn start() { other() }\n", &clean_plan());

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert_eq!(
        violations.len(),
        1,
        "ожидалось одно нарушение: {violations:#?}"
    );
    assert_eq!(violations[0].rule, plan_check::MISMATCH_RULE);
    assert!(violations[0].message.contains("audio/src/engine.rs"));
}

#[test]
fn unmapped_block_is_reported() {
    let dir = temp_dir("unmapped_block_is_reported");
    let plan = clean_plan().replace("`audio/src/engine.rs` — файл целиком:", "Блок без файла:");
    let plan_path = fixture(&dir, &engine_code(), &plan);

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert_eq!(
        violations.len(),
        1,
        "ожидалось одно нарушение: {violations:#?}"
    );
    assert_eq!(violations[0].rule, plan_check::UNMAPPED_RULE);
}

#[test]
fn map_mismatch_is_reported() {
    let dir = temp_dir("map_mismatch_is_reported");
    let plan = clean_plan().replace(
        "| `audio/src/engine.rs` | движок | 3 |",
        "| `audio/src/engine.rs` | движок | 4 |",
    );
    let plan_path = fixture(&dir, &engine_code(), &plan);

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert_eq!(
        violations.len(),
        1,
        "ожидалось одно нарушение: {violations:#?}"
    );
    assert_eq!(violations[0].rule, plan_check::MAP_MISMATCH_RULE);
}

#[test]
fn map_missing_is_reported() {
    let dir = temp_dir("map_missing_is_reported");
    let plan = clean_plan().replace("| `audio/src/engine.rs` | движок | 3 |\n", "");
    let plan_path = fixture(&dir, &engine_code(), &plan);

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert_eq!(
        violations.len(),
        1,
        "ожидалось одно нарушение: {violations:#?}"
    );
    assert_eq!(violations[0].rule, plan_check::MAP_MISSING_RULE);
}

#[test]
fn missing_scope_is_reported() {
    let dir = temp_dir("missing_scope_is_reported");
    let plan = clean_plan().replace("**Закрытые задачи: 3.**\n", "");
    let plan_path = fixture(&dir, &engine_code(), &plan);

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert_eq!(
        violations.len(),
        1,
        "ожидалось одно нарушение: {violations:#?}"
    );
    assert_eq!(violations[0].rule, plan_check::SCOPE_RULE);
}

#[test]
fn workspace_plan_is_clean() {
    let root = workspace_root();
    let plan_path = root.join(plan_check::DEFAULT_PLAN);

    let violations = plan_check::check_plan(&root, &plan_path);

    assert!(
        violations.is_empty(),
        "план вехи разошёлся с репозиторием: {violations:#?}"
    );
}

#[test]
fn describe_word_is_not_an_append_marker() {
    let dir = temp_dir("describe_word_is_not_an_append_marker");
    // Слово «описать» — не маркер дописывания: второй блок заменяет файл
    // целиком, а не приписывается к первому.
    let plan = two_block_plan(
        "`audio/src/engine.rs` — описать поведение:",
        &engine_code(),
        &engine_code_v2(),
    );
    let plan_path = fixture(&dir, &engine_code_v2(), &plan);

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "слово «описать» не должно считаться маркером дописывания: {violations:#?}"
    );
}

#[test]
fn append_word_still_appends() {
    let dir = temp_dir("append_word_still_appends");
    // Маркер «дописать» по-прежнему дописывает блок в конец файла.
    let plan = two_block_plan(
        "В конец `audio/src/engine.rs` дописать:",
        &engine_code(),
        &engine_code_v2(),
    );
    let plan_path = fixture(
        &dir,
        &format!("{}{}", engine_code(), engine_code_v2()),
        &plan,
    );

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "маркер «дописать» должен дописывать блок в конец файла: {violations:#?}"
    );
}

#[test]
fn append_word_is_case_insensitive() {
    let dir = temp_dir("append_word_is_case_insensitive");
    // Маркер «Дописать» (с заглавной) — тоже маркер дописывания: план пишет
    // его с заглавной в секции задачи 4.
    let plan = two_block_plan(
        "В конец `audio/src/engine.rs` Дописать:",
        &engine_code(),
        &engine_code_v2(),
    );
    let plan_path = fixture(
        &dir,
        &format!("{}{}", engine_code(), engine_code_v2()),
        &plan,
    );

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "маркер «Дописать» должен дописывать блок в конец файла: {violations:#?}"
    );
}

#[test]
fn library_file_is_recognised() {
    let dir = temp_dir("library_file_is_recognised");
    // Файл крейта `library` — такой же код закрытой секции, как и файл
    // крейта `audio`: сопоставлять его обязательно, иначе секция задачи 6
    // даёт `block-unmapped`.
    let plan_path = fixture_at(&dir, "library/src/queue.rs", &queue_code(), &library_plan());

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "файл крейта library должен распознаваться: {violations:#?}"
    );
}

#[test]
fn xtask_file_is_recognised() {
    let dir = temp_dir("xtask_file_is_recognised");
    // Файл крейта `xtask` — такой же код закрытой секции, как и файлы
    // крейтов `audio` и `library`: сопоставлять его обязательно, иначе
    // секция задачи 7 даёт `block-unmapped`.
    let plan_path = fixture_at(
        &dir,
        "xtask/src/fixtures.rs",
        &fixtures_code(),
        &xtask_plan(),
    );

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "файл крейта xtask должен распознаваться: {violations:#?}"
    );
}

/// Код файла состояния плеера: им заполняется и репозиторий, и план.
fn app_code() -> String {
    "pub struct AppState {\n    pub volume: f32,\n}\n".to_owned()
}

/// План с одной секцией и файлом крейта `app`.
fn app_plan() -> String {
    format!(
        "# План\n\
         \n\
         ## Глобальные ограничения\n\
         \n\
         ## Карта файлов\n\
         \n\
         **Закрытые задачи: 13.**\n\
         \n\
         | Файл | Ответственность | Задача |\n\
         |---|---|---|\n\
         | `app/src/state.rs` | состояние плеера | 13 |\n\
         \n\
         ## Цепочка PR\n\
         \n\
         ---\n\
         \n\
         ### Task 13: связка с интерфейсом\n\
         \n\
         `app/src/state.rs` — файл целиком:\n\
         \n\
         ```rust\n\
         {code}```\n",
        code = app_code()
    )
}

/// Код файла бенчмарка: им заполняется и репозиторий, и план.
fn bench_code() -> String {
    "fn audio_callback(c: &mut Criterion) {}\n".to_owned()
}

/// План с одной секцией и файлом бенчмарка крейта `audio`.
fn bench_plan() -> String {
    format!(
        "# План\n\
         \n\
         ## Глобальные ограничения\n\
         \n\
         ## Карта файлов\n\
         \n\
         **Закрытые задачи: 14.**\n\
         \n\
         | Файл | Ответственность | Задача |\n\
         |---|---|---|\n\
         | `audio/benches/callback.rs` | бюджет колбэка | 14 |\n\
         \n\
         ## Цепочка PR\n\
         \n\
         ---\n\
         \n\
         ### Task 14: закрытие вехи M1\n\
         \n\
         `audio/benches/callback.rs` — файл целиком:\n\
         \n\
         ```rust\n\
         {code}```\n",
        code = bench_code()
    )
}

#[test]
fn app_file_is_recognised() {
    let dir = temp_dir("app_file_is_recognised");
    // Файл крейта `app` — такой же код закрытой секции, как и файлы крейтов
    // `audio`, `library` и `xtask`: сопоставлять его обязательно, иначе
    // секция задачи 13 даёт `block-unmapped`.
    let plan_path = fixture_at(&dir, "app/src/state.rs", &app_code(), &app_plan());

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "файл крейта app должен распознаваться: {violations:#?}"
    );
}

#[test]
fn bench_file_is_recognised() {
    let dir = temp_dir("bench_file_is_recognised");
    // Файл бенчмарка крейта `audio` — снимок бюджета колбэка в плане: он тоже
    // сверяется с репозиторием, иначе секция задачи 14 даёт `block-unmapped`.
    let plan_path = fixture_at(
        &dir,
        "audio/benches/callback.rs",
        &bench_code(),
        &bench_plan(),
    );

    let violations = plan_check::check_plan(&dir, &plan_path);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "файл бенчмарка должен распознаваться: {violations:#?}"
    );
}
