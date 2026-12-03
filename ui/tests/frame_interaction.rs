//! Интерактив рамки окна: закрытие и перетаскивание.
//!
//! События ввода отправляются прямо в egui (`egui_kittest`), поэтому тест
//! не требует окна ОС и работает в CI на всех трёх платформах.
//!
//! Кадры выполняются по одному (`step`): команды viewport живут в выводе
//! того кадра, в котором они отправлены, а `run` может прогнать лишний
//! кадр и затереть вывод.

use std::sync::{Arc, Mutex};

use egui_kittest::Harness;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::frame::{TITLE_HEIGHT, WindowFrame};

/// Команды viewport, отправленные виджетом в последнем кадре.
fn commands(harness: &Harness<'_>) -> Vec<egui::ViewportCommand> {
    harness
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|viewport| viewport.commands.clone())
        .unwrap_or_default()
}

fn press(harness: &mut Harness<'_>, pos: egui::Pos2) {
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
}

fn release(harness: &mut Harness<'_>, pos: egui::Pos2) {
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
}

/// Рамка в headless-окне и прямоугольник, который она заняла.
fn frame() -> (Harness<'static>, egui::Rect) {
    let captured: Arc<Mutex<Option<egui::Rect>>> = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&captured);
    let mut harness = Harness::new_ui(move |ui| {
        *sink.lock().expect("замок не отравлен") = Some(ui.max_rect());
        WindowFrame::new("Player").show(ui, &theme::DARK);
    });
    harness.run();
    let rect = captured
        .lock()
        .expect("замок не отравлен")
        .expect("рамка отрисована");
    (harness, rect)
}

/// Центр титульной полосы — по вертикали там, где стоят кнопки окна.
fn title_bar_y(window: egui::Rect) -> f32 {
    window.top() + TITLE_HEIGHT / 2.0
}

#[test]
fn close_button_requests_close() {
    let (mut harness, window) = frame();
    // Кнопка закрытия: зона `x = w-19 … w-10` (docs/02-ui-spec.md, §1).
    let pos = egui::pos2(window.right() - 14.5, title_bar_y(window));

    press(&mut harness, pos);
    release(&mut harness, pos);

    assert!(
        commands(&harness)
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Close)),
        "клик по крестику должен отправлять ViewportCommand::Close"
    );
}

#[test]
fn minimize_button_requests_minimize() {
    let (mut harness, window) = frame();
    // Кнопка «свернуть»: зона `x = w-56 … w-46` (docs/02-ui-spec.md, §1).
    let pos = egui::pos2(window.right() - 51.0, title_bar_y(window));

    press(&mut harness, pos);
    release(&mut harness, pos);

    assert!(
        commands(&harness)
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Minimized(true))),
        "клик по кнопке «свернуть» должен отправлять ViewportCommand::Minimized(true)"
    );
}

#[test]
fn title_bar_drag_requests_start_drag() {
    let (mut harness, window) = frame();
    let start = egui::pos2(window.left() + 120.0, title_bar_y(window));
    let end = egui::pos2(window.left() + 240.0, window.top() + 75.0);

    press(&mut harness, start);
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(end));
    harness.step();

    assert!(
        commands(&harness)
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::StartDrag)),
        "перетаскивание за титул должно отправлять ViewportCommand::StartDrag"
    );
}

#[test]
fn title_bar_click_does_not_close_window() {
    let (mut harness, window) = frame();
    let pos = egui::pos2(window.left() + 120.0, title_bar_y(window));

    press(&mut harness, pos);
    release(&mut harness, pos);

    assert!(
        !commands(&harness)
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Close)),
        "клик по заголовку не должен закрывать окно"
    );
}
