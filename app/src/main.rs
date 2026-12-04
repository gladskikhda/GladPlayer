//! Точка входа GladPlayer.
//!
//! Здесь живут окна, цикл событий и диспетчеризация команд
//! (см. `docs/03-architecture.md`, §2 и §6).

mod brand;
mod state;

use state::AppState;

/// Состояние приложения на старте.
fn main() {
    // Окна появятся в M0-2 (см. `docs/09-roadmap.md`).
    let _state = AppState::default();
    let _ = (brand::APP_NAME, brand::APP_VERSION);
}
