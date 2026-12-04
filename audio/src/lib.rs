//! Аудио-движок GladPlayer: декодер, ресемплер, эквалайзер, вывод.
//!
//! Потоки и обмен описаны в `docs/03-architecture.md`, §2 и §5.

/// Состояние транспорта плеера.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Transport {
    /// Ничего не загружено.
    #[default]
    Stopped,
    /// Идёт декодирование, звук ещё не играет.
    Loading,
    /// Воспроизведение.
    Playing,
    /// Пауза.
    Paused,
}
