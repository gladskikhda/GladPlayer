//! Нативные окна ОС для выбора файлов и папки (ADR-0021).
//!
//! Свой диалог приложения удалён: система умеет то же самое и выглядит как у
//! всех остальных программ. Окно открывает отдельный поток — UI-поток не ждёт
//! его закрытия и продолжает перерисовывать окно (INV-4). Ответ приходит по
//! каналу, UI-поток забирает его без блокировки (`try_recv`).
//!
//! Источник выбора подменяется в тестах: системное окно в CI не открывается,
//! а проверять надо сам ход — запрос ушёл, ответ пришёл, файлы добавились.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

use gladplayer_library::import::SUPPORTED_EXTENSIONS;
use gladplayer_ui::i18n;

use crate::library_client::LibraryClient;
use crate::state::AppState;

/// Что выбирает окно ОС.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    /// Файлы: мультивыбор.
    Files,
    /// Каталог.
    Folder,
}

/// Ответ окна ОС.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogOutcome {
    /// Пользователь выбрал пути; `kind` — что выбирали.
    Selected {
        /// Что выбирали: файлы или каталог.
        kind: DialogKind,
        /// Выбранные пути.
        paths: Vec<PathBuf>,
    },
    /// Окно закрыли без выбора.
    Cancelled,
}

/// Источник выбора путей.
///
/// Системное окно — [`SystemPicker`]; тесты подставляют подделку, чтобы не
/// открывать настоящее окно ОС.
pub trait Picker: Send + Sync + 'static {
    /// Выбрать пути по роду запроса; `None` — пользователь отказался.
    fn pick(&self, kind: DialogKind) -> Option<Vec<PathBuf>>;
}

/// Системное окно ОС.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemPicker;

impl Picker for SystemPicker {
    fn pick(&self, kind: DialogKind) -> Option<Vec<PathBuf>> {
        let title = match kind {
            DialogKind::Files => i18n::t("dialog.file.title"),
            DialogKind::Folder => i18n::t("dialog.folder.title"),
        };
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if let Some(dir) = start_dir() {
            dialog = dialog.set_directory(dir);
        }
        match kind {
            // Фильтр по расширениям делает сама ОС: приложение знает
            // поддерживаемые форматы (`library::import::SUPPORTED_EXTENSIONS`).
            DialogKind::Files => dialog
                .add_filter(i18n::t("dialog.filter.audio"), SUPPORTED_EXTENSIONS)
                .pick_files(),
            // У каталога фильтр бессмыслен: выбирают папку, а не файл. Окно ОС
            // отдаёт один каталог — список из одного пути.
            DialogKind::Folder => dialog.pick_folder().map(|path| vec![path]),
        }
    }
}

/// Каталог, с которого открывается окно: домашний каталог пользователя.
///
/// Настройки корня библиотеки у приложения нет (`store::Config`), а домашний
/// каталог — единственное место, о котором пользователь знает.
fn start_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Открытое окно ОС: ждёт ответа.
///
/// Живёт в состоянии приложения, а не в виджете (INV-5): ответ окна — часть
/// состояния интерфейса, и все окна приложения видят его одинаково.
#[derive(Clone, Debug, Default)]
pub struct NativeDialog {
    /// Приёмник ответа; `None` — окно не открыто.
    pending: Arc<Mutex<Option<PendingDialog>>>,
}

/// Открытое окно: что выбирают и где придёт ответ.
#[derive(Debug)]
struct PendingDialog {
    /// Что выбирают: файлы или каталог.
    kind: DialogKind,
    /// Приёмник ответа из потока окна.
    receiver: Receiver<DialogOutcome>,
}

impl NativeDialog {
    /// Новое окно: ничего не открыто.
    pub fn new() -> Self {
        Self::default()
    }

    /// Открыть системное окно ОС.
    ///
    /// Повторное нажатие открытое окно не сбрасывает: пользователь может
    /// закрыть его и выбрать заново.
    pub fn open(&self, kind: DialogKind) {
        self.open_with(kind, Arc::new(SystemPicker));
    }

    /// Открыть окно с заданным источником выбора — точка подмены для тестов.
    pub fn open_with(&self, kind: DialogKind, picker: Arc<dyn Picker>) {
        {
            let guard = self.lock();
            if guard.is_some() {
                // Окно уже открыто: второе не открываем, пока первое не
                // закрыто.
                return;
            }
        }
        let (sender, receiver) = channel();
        // Поток окна живёт, пока окно открыто: он блокируется в системном
        // выборе и отдаёт ответ по каналу.
        let spawned = std::thread::Builder::new()
            .name("native-dialog".to_owned())
            .spawn(move || {
                let outcome = match picker.pick(kind) {
                    Some(paths) => DialogOutcome::Selected { kind, paths },
                    None => DialogOutcome::Cancelled,
                };
                // Приёмник могли забыть (окно закрыли вместе с приложением) —
                // тогда ответу некуда идти, и это не ошибка.
                let _ = sender.send(outcome);
            });
        if let Err(error) = spawned {
            tracing::warn!("не удалось запустить поток диалога выбора файлов: {error}");
            return;
        }
        *self.lock() = Some(PendingDialog { kind, receiver });
    }

    /// Ответ окна, если он уже есть; `None` — окно ещё открыто.
    pub fn poll(&self) -> Option<DialogOutcome> {
        let mut guard = self.lock();
        let outcome = {
            let pending = guard.as_ref()?;
            match pending.receiver.try_recv() {
                Ok(outcome) => outcome,
                Err(TryRecvError::Empty) => return None,
                // Поток окна закончился, а ответа не прислал: считаем, что
                // пользователь закрыл окно.
                Err(TryRecvError::Disconnected) => DialogOutcome::Cancelled,
            }
        };
        *guard = None;
        Some(outcome)
    }

    /// Открыто ли окно.
    pub fn is_open(&self) -> bool {
        self.lock().is_some()
    }

    /// Что выбирает открытое окно; `None` — окно не открыто.
    pub fn kind(&self) -> Option<DialogKind> {
        self.lock().as_ref().map(|pending| pending.kind)
    }

    /// Захват приёмника: яд залипает при отравленном мьютексе.
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<PendingDialog>> {
        self.pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

/// Применить ответ окна ОС: файлы — в плейлист, каталог — в обход.
///
/// Каталог обходится в io-пуле: UI-поток только отправляет запрос и разбирает
/// готовый результат (INV-4, `docs/05-playlist.md` §2).
pub fn apply_outcome(outcome: DialogOutcome, state: &mut AppState, library: &mut LibraryClient) {
    let DialogOutcome::Selected { kind, paths } = outcome else {
        // Окно закрыли без выбора: делать нечего.
        return;
    };
    match kind {
        // Выбранные файлы: сразу в плейлист, в конец.
        DialogKind::Files => library.add_tracks(state, &paths, None),
        // Выбранный каталог: рекурсивный обход.
        DialogKind::Folder => {
            if library.submit_scan(paths, None) {
                // Идёт обход: на месте кнопки «+ ФАЙЛ/ПАПКА» — «Отмена» (§4.2).
                state.start_scan();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Подделка окна ОС: отдаёт заранее заданные пути.
    #[derive(Debug)]
    struct FakePicker {
        /// Что отдаёт окно: `None` — пользователь отказался.
        answer: Option<Vec<PathBuf>>,
        /// Сколько раз окно позвали.
        calls: AtomicUsize,
    }

    impl FakePicker {
        /// Новое окно с ответом.
        fn new(answer: Option<Vec<PathBuf>>) -> Arc<Self> {
            Arc::new(Self {
                answer,
                calls: AtomicUsize::new(0),
            })
        }
    }

    impl Picker for FakePicker {
        fn pick(&self, _kind: DialogKind) -> Option<Vec<PathBuf>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.answer.clone()
        }
    }

    /// Окно, которое не отвечает, пока его не отпустят.
    #[derive(Debug)]
    struct BlockingPicker {
        /// Сигнал отпускания: поток окна ждёт его.
        release: Mutex<Option<Receiver<()>>>,
    }

    impl Picker for BlockingPicker {
        fn pick(&self, _kind: DialogKind) -> Option<Vec<PathBuf>> {
            let release = self
                .release
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .take();
            if let Some(release) = release {
                let _ = release.recv();
            }
            Some(vec![PathBuf::from("/music/song.mp3")])
        }
    }

    /// Ждать ответа окна: поток отвечает сразу, но ответ приходит по каналу.
    fn wait_for_outcome(dialog: &NativeDialog) -> Option<DialogOutcome> {
        for _ in 0..1000 {
            if let Some(outcome) = dialog.poll() {
                return Some(outcome);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        None
    }

    /// Выбранные файлы приходят ответом окна.
    #[test]
    fn the_chosen_files_come_back_as_an_answer() {
        let dialog = NativeDialog::new();
        let picker = FakePicker::new(Some(vec![PathBuf::from("/music/song.mp3")]));

        dialog.open_with(DialogKind::Files, picker.clone());

        let outcome = wait_for_outcome(&dialog).expect("ответ окна");
        assert_eq!(
            outcome,
            DialogOutcome::Selected {
                kind: DialogKind::Files,
                paths: vec![PathBuf::from("/music/song.mp3")],
            }
        );
        assert_eq!(
            picker.calls.load(Ordering::SeqCst),
            1,
            "окно позвали один раз"
        );
    }

    /// Закрытое без выбора окно — это отмена, а не пустой список.
    #[test]
    fn a_closed_window_is_a_cancellation() {
        let dialog = NativeDialog::new();
        dialog.open_with(DialogKind::Folder, FakePicker::new(None));

        let outcome = wait_for_outcome(&dialog).expect("ответ окна");
        assert_eq!(outcome, DialogOutcome::Cancelled);
    }

    /// Пока окно открыто, ответа нет: UI-поток не ждёт (INV-4).
    #[test]
    fn an_open_window_has_no_answer_yet() {
        let dialog = NativeDialog::new();
        // Окно, которое не отвечает, пока его не отпустят.
        let (release, released) = channel();
        let picker = Arc::new(BlockingPicker {
            release: Mutex::new(Some(released)),
        });

        dialog.open_with(DialogKind::Files, picker);

        assert!(dialog.poll().is_none(), "окно ещё открыто — ответа нет");
        release.send(()).expect("окно отпущено");
        let outcome = wait_for_outcome(&dialog).expect("ответ окна");
        assert_eq!(
            outcome,
            DialogOutcome::Selected {
                kind: DialogKind::Files,
                paths: vec![PathBuf::from("/music/song.mp3")],
            }
        );
    }

    /// Второе окно не открывается, пока первое не закрыто.
    #[test]
    fn a_second_window_does_not_replace_the_first() {
        let dialog = NativeDialog::new();
        let first = FakePicker::new(Some(vec![PathBuf::from("/music/one.mp3")]));
        let second = FakePicker::new(Some(vec![PathBuf::from("/music/two.mp3")]));

        dialog.open_with(DialogKind::Files, first.clone());
        dialog.open_with(DialogKind::Files, second.clone());

        let outcome = wait_for_outcome(&dialog).expect("ответ окна");
        assert_eq!(
            outcome,
            DialogOutcome::Selected {
                kind: DialogKind::Files,
                paths: vec![PathBuf::from("/music/one.mp3")],
            },
            "ответ первого окна"
        );
        assert_eq!(
            second.calls.load(Ordering::SeqCst),
            0,
            "второе окно не открыто"
        );
    }
}
