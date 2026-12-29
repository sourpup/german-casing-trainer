//! Browser entry point: the same `App` and `render`, drawn into the DOM by
//! ratzilla instead of a pty. Build with `trunk serve`.

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::{cell::RefCell, collections::VecDeque, error::Error, rc::Rc};

    use german_casing_trainer::{App, Input, SettingsPopup, load_saved_settings, parse_words};
    use ratzilla::{DomBackend, WebRenderer, event::KeyEvent};

    const TERMINAL_ID: &str = "trainer-terminal";

    /// Easy and medium words only, filtered out of `all.json` (every word with
    /// a gender and a frequency above the medium threshold). `Difficulty::threshold`
    /// picks the cut, so one list at the medium level covers both; Hard and
    /// Nightmare need the fetch path, not an embed.
    const WORDS: &str = include_str!("../../assets/words-easy-medium.json");

    fn from_key(event: KeyEvent) -> Input {
        use ratzilla::event::KeyCode;
        match event.code {
            KeyCode::Char(' ') => Input::Space,
            KeyCode::Char(c) => Input::Char(c),
            KeyCode::Enter => Input::Enter,
            KeyCode::Esc => Input::Esc,
            KeyCode::Backspace => Input::Backspace,
            KeyCode::Left => Input::Left,
            KeyCode::Right => Input::Right,
            KeyCode::Up => Input::Up,
            KeyCode::Down => Input::Down,
            _ => Input::Ignore,
        }
    }

    pub fn run() -> Result<(), Box<dyn Error>> {
        console_error_panic_hook::set_once();

        let terminal = ratatui::Terminal::new(DomBackend::new_by_id(TERMINAL_ID)?)?;
        let inputs: Rc<RefCell<VecDeque<Input>>> = Rc::new(RefCell::new(VecDeque::new()));

        // keydown fires outside the frame loop: queue it, never touch App here
        terminal.on_key_event({
            let inputs = Rc::clone(&inputs);
            move |event| inputs.borrow_mut().push_back(from_key(event))
        });

        // WORD_SEED has no meaning in a browser, so the session is unseeded
        let saved = load_saved_settings();
        let mut app = App::new(parse_words(WORDS)?, saved.clone().unwrap_or_default(), None);
        // settings from localStorage put the flow on the resume step
        app.popup = Some(SettingsPopup::new(saved));

        let mut quit = false;
        terminal.draw_web(move |frame| {
            while let Some(input) = inputs.borrow_mut().pop_front() {
                if !app.handle_input(input) {
                    quit = true;
                }
            }
            // a browser tab has no shell to return to, so Esc says so instead
            if quit {
                frame.render_widget(
                    ratatui::widgets::Paragraph::new("refresh the page to play again"),
                    frame.area(),
                );
                return;
            }
            app.ensure_question();
            app.render(frame);
        });

        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(not(target_arch = "wasm32"))]
    unimplemented!("supposed to only run on wasm32-unknown-unknown");

    #[cfg(target_arch = "wasm32")]
    wasm::run()
}
