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
use gladplayer_ui::widgets::frame::{
    FrameAction, FrameButton, TITLE_HEIGHT, WindowFrame, button_rect,
};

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

/// Рамка в headless-окне, прямоугольник, который она заняла, и действие,
/// запрошенное кнопками в последнем кадре.
fn frame() -> (Harness<'static>, egui::Rect, Arc<Mutex<FrameAction>>) {
    frame_with_native_drag(true)
}

/// Рамка с заданным режимом перетаскивания.
fn frame_with_native_drag(native: bool) -> (Harness<'static>, egui::Rect, Arc<Mutex<FrameAction>>) {
    let captured: Arc<Mutex<Option<egui::Rect>>> = Arc::new(Mutex::new(None));
    let action: Arc<Mutex<FrameAction>> = Arc::new(Mutex::new(FrameAction::None));
    let sink = Arc::clone(&captured);
    let action_sink = Arc::clone(&action);
    let mut harness = Harness::new_ui(move |ui| {
        *sink.lock().expect("замок не отравлен") = Some(ui.max_rect());
        let outcome = WindowFrame::new("Player")
            .with_native_drag(native)
            .show(ui, &theme::DARK);
        *action_sink.lock().expect("замок не отравлен") = outcome.action;
    });
    harness.run();
    let rect = captured
        .lock()
        .expect("замок не отравлен")
        .expect("рамка отрисована");
    (harness, rect, action)
}

/// Центр титульной полосы — по вертикали там, где стоят кнопки окна.
fn title_bar_y(window: egui::Rect) -> f32 {
    window.top() + TITLE_HEIGHT / 2.0
}

#[test]
fn close_button_requests_close() {
    let (mut harness, window, action) = frame();
    // Кнопка закрытия: зона `x = w-19 … w-10` (docs/02-ui-spec.md, §1).
    let pos = egui::pos2(window.right() - 14.5, title_bar_y(window));

    press(&mut harness, pos);
    release(&mut harness, pos);

    assert_eq!(
        *action.lock().expect("замок не отравлен"),
        FrameAction::Close,
        "клик по крестику должен возвращать FrameAction::Close"
    );
}

#[test]
fn minimize_button_requests_minimize() {
    let (mut harness, window, action) = frame();
    // Кнопка «свернуть»: зона `x = w-56 … w-46` (docs/02-ui-spec.md, §1).
    let pos = egui::pos2(window.right() - 51.0, title_bar_y(window));

    press(&mut harness, pos);
    release(&mut harness, pos);

    assert_eq!(
        *action.lock().expect("замок не отравлен"),
        FrameAction::Minimize,
        "клик по кнопке «свернуть» должен возвращать FrameAction::Minimize"
    );
}

#[test]
fn title_bar_drag_requests_start_drag() {
    let (mut harness, window, _action) = frame();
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

/// Без нативного drag (три окна приложения) рамка не шлёт `StartDrag`:
/// перетаскиванием управляет `app`.
#[test]
fn title_bar_without_native_drag_does_not_start_drag() {
    let (mut harness, window, _action) = frame_with_native_drag(false);
    let start = egui::pos2(window.left() + 120.0, title_bar_y(window));
    let end = egui::pos2(window.left() + 240.0, window.top() + 75.0);

    press(&mut harness, start);
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(end));
    harness.step();

    assert!(
        !commands(&harness)
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::StartDrag)),
        "без нативного drag команда StartDrag не отправляется"
    );
}

#[test]
fn title_bar_click_does_not_close_window() {
    let (mut harness, window, action) = frame();
    let pos = egui::pos2(window.left() + 120.0, title_bar_y(window));

    press(&mut harness, pos);
    release(&mut harness, pos);

    assert_eq!(
        *action.lock().expect("замок не отравлен"),
        FrameAction::None,
        "клик по заголовку не должен ничего закрывать"
    );
}

#[test]
fn button_hit_rects_are_centred_on_the_glyphs() {
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 170.0));
    let y = window.top() + TITLE_HEIGHT / 2.0;
    for (button, x) in [
        (FrameButton::Minimize, window.right() - 51.0),
        (FrameButton::Maximize, window.right() - 31.5),
        (FrameButton::Close, window.right() - 14.5),
    ] {
        let rect = button_rect(window, button);
        assert_eq!(rect.center(), egui::pos2(x, y));
        // Ширина ограничена минимальным шагом между центрами кнопок (17 px),
        // чтобы хит-зоны «Развернуть» и «Закрыть» не перекрывались.
        assert_eq!(rect.size(), egui::vec2(17.0, 22.0));
    }
}

/// У дочерних окон скрыты «свернуть» и «развернуть»: клики на их старых местах
/// ничего не делают, а перетаскивание работает до самой кнопки закрытия.
#[test]
fn hidden_minimize_and_maximize_do_not_fire_and_allow_drag() {
    let action: Arc<Mutex<FrameAction>> = Arc::new(Mutex::new(FrameAction::None));
    let captured: Arc<Mutex<Option<egui::Rect>>> = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&captured);
    let action_sink = Arc::clone(&action);
    let mut harness = Harness::new_ui(move |ui| {
        *sink.lock().expect("замок не отравлен") = Some(ui.max_rect());
        let outcome = WindowFrame::new("Playlist")
            .with_minimize(false)
            .with_maximize(false)
            .with_native_drag(true)
            .show(ui, &theme::DARK);
        *action_sink.lock().expect("замок не отравлен") = outcome.action;
    });
    harness.run();
    let window = captured
        .lock()
        .expect("замок не отравлен")
        .expect("рамка отрисована");

    // Клик по старому месту «свернуть» не вызывает Minimize.
    let min_pos = egui::pos2(window.right() - 51.0, title_bar_y(window));
    press(&mut harness, min_pos);
    release(&mut harness, min_pos);
    assert_eq!(
        *action.lock().expect("замок не отравлен"),
        FrameAction::None
    );

    // Клик по старому месту «развернуть» не вызывает Maximize.
    let max_pos = egui::pos2(window.right() - 31.5, title_bar_y(window));
    press(&mut harness, max_pos);
    release(&mut harness, max_pos);
    assert_eq!(
        *action.lock().expect("замок не отравлен"),
        FrameAction::None
    );

    // Перетаскивание со старого места «развернуть» запускает drag окна.
    press(&mut harness, max_pos);
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(egui::pos2(
            window.left() + 100.0,
            window.top() + 80.0,
        )));
    harness.step();
    assert!(
        commands(&harness)
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::StartDrag)),
        "при скрытых кнопках свернуть/развернуть drag должен доходить до крестика"
    );

    // Кнопка закрытия по-прежнему работает.
    let close_pos = egui::pos2(window.right() - 14.5, title_bar_y(window));
    press(&mut harness, close_pos);
    release(&mut harness, close_pos);
    assert_eq!(
        *action.lock().expect("замок не отравлен"),
        FrameAction::Close
    );
}
