//! Browser entry point: the same `App` and `render`, drawn into the DOM by
//! ratzilla instead of a pty. Build with `trunk serve`.

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::{cell::RefCell, collections::VecDeque, error::Error, rc::Rc};

    use german_casing_trainer::{
        App, Difficulty, Input, SettingsPopup, Word, load_saved_settings, parse_words,
    };
    use ratzilla::{DomBackend, WebRenderer, event::KeyEvent};
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{Response, window};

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

    /// State of the word-list fetch, shared by the frame loop and the future
    /// that performs it.
    enum Fetch {
        /// Nothing in flight; a fetch for the selected difficulty may start.
        Idle,
        /// A fetch is running.
        Loading,
        /// A fetch finished; the words wait to be adopted.
        Ready(Difficulty, Vec<Word>),
        /// A fetch failed; the `String` is the reason to show.
        Failed(String),
    }

    /// The asset Trunk serves beside the page, for each difficulty the embed
    /// does not cover.
    fn words_asset(difficulty: Difficulty) -> &'static str {
        match difficulty {
            Difficulty::Hard => "words-hard.json",
            Difficulty::Nightmare => "words-nightmare.json",
            Difficulty::Easy | Difficulty::Medium => {
                unreachable!("easy and medium are covered by the embed")
            }
        }
    }

    fn js_error(value: wasm_bindgen::JsValue) -> String {
        value.as_string().unwrap_or_else(|| "unknown error".to_string())
    }

    /// Fetch and parse one per-difficulty word list.
    async fn fetch_words(asset: &'static str) -> Result<Vec<Word>, String> {
        let win = window().ok_or_else(|| "no window".to_string())?;
        let response = JsFuture::from(win.fetch_with_str(asset))
            .await
            .map_err(js_error)?
            .dyn_into::<Response>()
            .map_err(|_| "fetch did not return a response".to_string())?;
        if !response.ok() {
            return Err(format!("HTTP {}", response.status()));
        }
        let text = JsFuture::from(response.text().map_err(js_error)?)
            .await
            .map_err(js_error)?
            .as_string()
            .ok_or_else(|| "response body is not text".to_string())?;
        parse_words(&text).map_err(|e| e.to_string())
    }

    /// Start fetching `difficulty`'s list; the outcome lands in `fetch`.
    fn start_fetch(difficulty: Difficulty, fetch: Rc<RefCell<Fetch>>) {
        *fetch.borrow_mut() = Fetch::Loading;
        let asset = words_asset(difficulty);
        spawn_local(async move {
            *fetch.borrow_mut() = match fetch_words(asset).await {
                Ok(words) => Fetch::Ready(difficulty, words),
                Err(reason) => Fetch::Failed(reason),
            };
        });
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

        // Difficulty the current `all_words` is cut at. The embed covers easy
        // and medium; anything harder is fetched before it can be asked.
        let mut loaded = Difficulty::Medium;
        let fetch: Rc<RefCell<Fetch>> = Rc::new(RefCell::new(Fetch::Idle));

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
            // Hard and nightmare need words the embed does not carry. Once the
            // settings popup is out of the way, fetch the list the selected
            // difficulty needs and show a notice while the request is in flight.
            if app.popup.is_none() && loaded.threshold() > app.settings.difficulty.threshold() {
                // a match scrutinee's temporaries live until the match ends, so
                // the state goes into a local first: the arms re-borrow `fetch`
                let current = std::mem::replace(&mut *fetch.borrow_mut(), Fetch::Idle);
                match current {
                    Fetch::Idle => {
                        start_fetch(app.settings.difficulty, Rc::clone(&fetch));
                        frame.render_widget(
                            ratatui::widgets::Paragraph::new("loading words…"),
                            frame.area(),
                        );
                        return;
                    }
                    Fetch::Loading => {
                        *fetch.borrow_mut() = Fetch::Loading;
                        frame.render_widget(
                            ratatui::widgets::Paragraph::new("loading words…"),
                            frame.area(),
                        );
                        return;
                    }
                    Fetch::Ready(difficulty, words) => {
                        app.all_words = words;
                        loaded = difficulty;
                        let settings = app.settings.clone();
                        app.apply_settings(settings);
                    }
                    Fetch::Failed(reason) => {
                        frame.render_widget(
                            ratatui::widgets::Paragraph::new(format!(
                                "could not load words: {reason}"
                            )),
                            frame.area(),
                        );
                        *fetch.borrow_mut() = Fetch::Failed(reason);
                        return;
                    }
                }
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
