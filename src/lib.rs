#[cfg(not(target_arch = "wasm32"))]
use color_eyre::Result;
#[cfg(not(target_arch = "wasm32"))]
use crossterm::event::{self, KeyCode, KeyEvent};
use rand::{RngExt, SeedableRng};
#[cfg(not(target_arch = "wasm32"))]
use ratatui::DefaultTerminal;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text as RatatuiText};
use ratatui::widgets::{Block, Clear, List, ListItem, Paragraph};
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use serde_json::from_reader;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
#[cfg(not(target_arch = "wasm32"))]
use std::io::BufReader;

#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
mod throbber;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum PracticeType {
    Casing,
    Conjugation,
    Sentence,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
    Nightmare,
}

impl Difficulty {
    /// Word-frequency threshold: how frequent a word must be to be asked.
    pub fn threshold(self) -> f32 {
        match self {
            Difficulty::Easy => 0.005,
            Difficulty::Medium => 0.001,
            Difficulty::Hard => 0.00001,
            Difficulty::Nightmare => 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Settings {
    pub practice: PracticeType,
    pub genders: Vec<Gender>, // only used by Casing / Sentence
    pub difficulty: Difficulty,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            practice: PracticeType::Casing,
            genders: vec![Gender::Masculine, Gender::Feminine, Gender::Neuter],
            difficulty: Difficulty::Easy,
        }
    }
}

/// Both stores hold the same serde JSON: `settings.json` in the working
/// directory natively, a localStorage key of the same name in a browser tab.
const SETTINGS_KEY: &str = "settings.json";

/// Write the settings, to `settings.json` natively or to localStorage on wasm.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_settings(settings: &Settings) -> std::io::Result<()> {
    let json = serde_json::to_string(settings).map_err(std::io::Error::other)?;
    std::fs::write(SETTINGS_KEY, json)
}

#[cfg(target_arch = "wasm32")]
pub fn save_settings(settings: &Settings) -> std::io::Result<()> {
    let json = serde_json::to_string(settings).map_err(std::io::Error::other)?;
    // a browser that blocks storage (private mode) has nowhere to put them
    let storage = storage().ok_or_else(|| std::io::Error::other("no localStorage"))?;
    storage
        .set_item(SETTINGS_KEY, &json)
        .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
    Ok(())
}

/// Settings from the store, when one exists and parses. Asks nothing.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_saved_settings() -> Option<Settings> {
    parse_settings(&std::fs::read_to_string(SETTINGS_KEY).ok()?)
}

#[cfg(target_arch = "wasm32")]
pub fn load_saved_settings() -> Option<Settings> {
    parse_settings(&storage()?.get_item(SETTINGS_KEY).ok()??)
}

/// localStorage in the browser tab, when there is one and the browser allows it.
#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn parse_settings(json: &str) -> Option<Settings> {
    match serde_json::from_str(json) {
        Ok(data) => Some(data),
        Err(e) => {
            println!("error loading previous settings: {e}");
            None
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum PopupStep {
    ResumeSession,
    PracticeType,
    Tenses,
    Genders,
    Difficulty,
}

/// Practice types in menu order: the label shown, and what picking it sets.
const PRACTICE_TYPES: &[(&str, PracticeType)] = &[
    ("casing trainer", PracticeType::Casing),
    ("verb conjugation", PracticeType::Conjugation),
    ("sentence formation", PracticeType::Sentence),
];

/// Genders in menu order, same shape as [`PRACTICE_TYPES`].
const GENDERS: &[(&str, Gender)] = &[
    ("masculine", Gender::Masculine),
    ("feminine", Gender::Feminine),
    ("neuter", Gender::Neuter),
];

const DIFFICULTIES: &[(&str, Difficulty)] = &[
    ("easy", Difficulty::Easy),
    ("medium", Difficulty::Medium),
    ("hard", Difficulty::Hard),
    ("nightmare", Difficulty::Nightmare),
];

pub struct SettingsPopup {
    pub step: PopupStep,
    pub cursor: usize,
    /// Settings from `settings.json`, when there is a session to resume. Their
    /// presence is what puts the flow on the resume step.
    saved: Option<Settings>,
    /// Choices made so far. Unset fields keep their defaults until the
    /// matching menu step lands (commits 5c-5e).
    pending: Settings,
}

impl SettingsPopup {
    /// Toggle the multiselect option under the cursor. At least one gender
    /// stays selected: an empty list would leave nothing to ask about.
    fn toggle(&mut self) {
        if self.step != PopupStep::Genders {
            return;
        }
        let gender = GENDERS[self.cursor].1.clone();
        match self.pending.genders.iter().position(|g| *g == gender) {
            Some(position) => {
                if self.pending.genders.len() > 1 {
                    self.pending.genders.remove(position);
                }
            }
            None => self.pending.genders.push(gender),
        }
    }

    /// `[x] ` or `[ ] ` for the multiselect options, nothing on the steps that
    /// pick a single one.
    fn selection(&self, index: usize) -> &'static str {
        match self.step {
            PopupStep::Genders if self.pending.genders.contains(&GENDERS[index].1) => "[x] ",
            PopupStep::Genders => "[ ] ",
            _ => "",
        }
    }
    /// `saved` are the settings from `settings.json`, if any. They decide both
    /// the first step and what `yes` on it applies.
    pub fn new(saved: Option<Settings>) -> Self {
        Self {
            // nothing saved: there is no session to resume, so the questions
            // start at the practice type
            step: match saved {
                Some(_) => PopupStep::ResumeSession,
                None => PopupStep::PracticeType,
            },
            cursor: 0,
            saved,
            pending: Settings::default(),
        }
    }

    /// Commit the highlighted choice. Returns the settings to apply — and so
    /// closes the popup — once the flow ends: `yes` on the resume step loads
    /// the saved settings outright, the final step applies what was chosen.
    fn confirm(&mut self) -> Option<Settings> {
        // the resume step is only reached with settings saved
        let resume = self.step == PopupStep::ResumeSession
            && self.options().get(self.cursor) == Some(&"yes");
        if resume {
            return self.saved.clone();
        }

        match self.step {
            PopupStep::ResumeSession => self.step = PopupStep::PracticeType,
            PopupStep::PracticeType => {
                self.pending.practice = PRACTICE_TYPES[self.cursor].1.clone();
                // the casing trainer conjugates nothing
                self.step = match self.pending.practice {
                    PracticeType::Casing => PopupStep::Genders,
                    _ => PopupStep::Tenses,
                };
            }
            // verb conjugation genders no words
            PopupStep::Tenses if self.pending.practice == PracticeType::Conjugation => {
                self.step = PopupStep::Difficulty;
            }
            PopupStep::Tenses => self.step = PopupStep::Genders,
            PopupStep::Genders => self.step = PopupStep::Difficulty,
            PopupStep::Difficulty => {
                self.pending.difficulty = DIFFICULTIES[self.cursor].1;
                return Some(self.pending.clone());
            }
        }
        self.cursor = 0;
        None
    }

    /// Options for the current step; todo until commits 5c-5e.
    fn options(&self) -> Vec<&'static str> {
        match self.step {
            PopupStep::ResumeSession => vec!["yes", "no"],
            PopupStep::PracticeType => PRACTICE_TYPES.iter().map(|(label, _)| *label).collect(),
            PopupStep::Tenses => vec!["todo"],
            PopupStep::Genders => GENDERS.iter().map(|(label, _)| *label).collect(),
            PopupStep::Difficulty => DIFFICULTIES.iter().map(|(label, _)| *label).collect(),
        }
    }

    /// Question shown for the current step.
    fn question(&self) -> &'static str {
        match self.step {
            PopupStep::ResumeSession => "Resume previous session?",
            PopupStep::PracticeType => "What would you like to practice?",
            PopupStep::Tenses => "Which tenses?",
            PopupStep::Genders => "Which genders?",
            PopupStep::Difficulty => "Select difficulty",
        }
    }
}

#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub enum Gender {
    #[serde(rename(deserialize = "m", serialize = "m"))]
    Masculine,
    #[serde(rename(deserialize = "f", serialize = "f"))]
    Feminine,
    #[serde(rename(deserialize = "n", serialize = "n"))]
    Neuter,
}

#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum Case {
    Nominative,
    Accusative,
    Dative,
    Genitive,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Translations {
    pub en: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub enum WordType {
    #[serde(rename = "noun")]
    Noun,
    #[serde(rename = "verb")]
    Verb,
    #[serde(rename = "adjective")]
    Adjective,
}

// lemma is the base word, not including the article
#[derive(Deserialize, Debug, Clone)]
pub struct Word {
    #[serde(rename = "type")]
    pub word_type: WordType,
    pub gender: Option<Gender>,
    pub lemma: String,
    pub frequency: f32,
    pub translations: Translations,
}

/// Parse the word list from a string. No filesystem, no progress animation.
pub fn parse_words(json: &str) -> std::result::Result<Vec<Word>, serde_json::Error> {
    serde_json::from_str(json)
}

/// Read and parse the word list from `file_name`, with the loading throbber.
#[cfg(not(target_arch = "wasm32"))]
pub fn parse_json(file_name: &str) -> std::result::Result<Vec<Word>, serde_json::Error> {
    use throbber::{CIRCLE_F, Throbber};
    let mut throbber = Throbber::default()
        .message("loading words...")
        .frames(&CIRCLE_F);

    throbber.start();
    let file = File::open(file_name).unwrap();
    let reader = BufReader::new(file);
    from_reader::<_, Vec<Word>>(reader)
}

/// Words a session can draw from: gendered, frequent enough for the
/// difficulty, and in one of the selected genders.
fn filter_words(words: &[Word], settings: &Settings) -> Vec<Word> {
    words
        .iter()
        .filter(|w| w.gender.is_some() && w.frequency > settings.difficulty.threshold())
        .filter(|w| settings.genders.contains(w.gender.as_ref().unwrap()))
        .cloned()
        .collect()
}

pub fn get_article(case: Case, gender: &Gender) -> String {
    match case {
        Case::Nominative => match gender {
            Gender::Masculine => "der".to_string(),
            Gender::Feminine => "die".to_string(),
            Gender::Neuter => "das".to_string(),
        },
        Case::Accusative => match gender {
            Gender::Masculine => "den".to_string(),
            Gender::Feminine => "die".to_string(),
            Gender::Neuter => "das".to_string(),
        },
        Case::Dative => match gender {
            Gender::Masculine => "dem".to_string(),
            Gender::Feminine => "der".to_string(),
            Gender::Neuter => "dem".to_string(),
        },
        Case::Genitive => match gender {
            Gender::Masculine => "des".to_string(),
            Gender::Feminine => "der".to_string(),
            Gender::Neuter => "des".to_string(),
        },
    }
}

/// App holds the state of the application
pub struct App {
    /// Current value of the input box
    pub input: String,
    /// Position of cursor in the editor area.
    pub character_index: usize,
    /// Current input mode
    pub input_mode: InputMode,
    /// History of recorded messages
    pub messages: Vec<String>,
    pub words: Vec<Word>,
    /// Everything parsed from the word file, unfiltered. `words` is re-derived
    /// from this whenever settings change.
    pub all_words: Vec<Word>,
    pub settings: Settings,
    pub answer: String,
    pub seed: Option<u64>,
    pub popup: Option<SettingsPopup>,
    /// A settings save failure waiting to be shown. `messages` is replaced on
    /// every new question, so it cannot hold the error itself.
    save_error: Option<String>,
}

// TODO: add
pub fn generate_noun_question(
    nouns: Vec<Word>,
    settings: Settings,
    seed: Option<u64>,
) -> Vec<String> {
    let mut rng = rand::rng();
    let index = match seed.clone() {
        Some(seed) => rand::rngs::StdRng::seed_from_u64(seed).random_range(0..nouns.len()),
        None => rng.random_range(0..nouns.len()),
    };
    // let index = rng.random_range(0..nouns.len());
    let word = &nouns[index];

    let mut new_string = "given the word '".to_string();
    new_string.push_str(word.lemma.as_str());
    new_string.push_str("', with definitions and info:");
    let mut messages = vec![new_string];

    for definition in word.translations.en.clone() {
        new_string = "- ".to_string();
        new_string.push_str(definition.as_str());
        messages.push(new_string);
    }

    messages.push(" ".to_string());

    if let PracticeType::Casing = settings.practice {
        match word.gender {
            Some(Gender::Masculine) => messages.push("gender: masculine".to_string()),
            Some(Gender::Feminine) => messages.push("gender: feminine".to_string()),
            Some(Gender::Neuter) => messages.push("gender: neuter".to_string()),
            None => panic!("no gender???"),
        }
    }

    let case = match seed {
        Some(seed) => match rand::rngs::StdRng::seed_from_u64(seed).random_range(0..4) {
            1 => {
                messages.push("case: accusative".to_string());
                Case::Accusative
            }
            2 => {
                messages.push("case: dative".to_string());
                Case::Dative
            }
            3 => {
                messages.push("case: genitive".to_string());
                Case::Genitive
            }
            _ => {
                messages.push("case: nominative".to_string());
                Case::Nominative
            }
        },
        None => match rng.random_range(0..4) {
            1 => {
                messages.push("case: accusative".to_string());
                Case::Accusative
            }
            2 => {
                messages.push("case: dative".to_string());
                Case::Dative
            }
            3 => {
                messages.push("case: genitive".to_string());
                Case::Genitive
            }
            _ => {
                messages.push("case: nominative".to_string());
                Case::Nominative
            }
        },
    };

    messages.push(" ".to_string());
    messages.push("what is the definite article + word?".to_string());

    let article = get_article(case, word.gender.as_ref().unwrap());
    new_string = article;
    new_string.push_str(" ");
    new_string.push_str(word.lemma.as_str());
    messages.push(new_string);

    messages
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputMode {
    Question,
    Answer,
}

/// A key press in terms the app cares about, so neither the event loop nor the
/// UI names a terminal crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Char(char),
    Enter,
    Esc,
    Backspace,
    Left,
    Right,
    Up,
    Down,
    Space,
    Ignore,
}

/// Native keys only; the browser binary maps its own key codes instead.
#[cfg(not(target_arch = "wasm32"))]
impl From<KeyEvent> for Input {
    fn from(key: KeyEvent) -> Self {
        match key.code {
            KeyCode::Char(' ') => Self::Space,
            KeyCode::Char(c) => Self::Char(c),
            KeyCode::Enter => Self::Enter,
            KeyCode::Esc => Self::Esc,
            KeyCode::Backspace => Self::Backspace,
            KeyCode::Left => Self::Left,
            KeyCode::Right => Self::Right,
            KeyCode::Up => Self::Up,
            KeyCode::Down => Self::Down,
            _ => Self::Ignore,
        }
    }
}

impl App {
    pub fn new(words: Vec<Word>, settings: Settings, seed: Option<u64>) -> Self {
        let all_words = words;
        let words = filter_words(&all_words, &settings);
        Self {
            input: String::new(),
            input_mode: InputMode::Question,
            messages: Vec::new(),
            character_index: 0,
            words: words,
            all_words: all_words,
            settings: settings,
            answer: String::new(),
            seed: seed,
            popup: None,
            save_error: None,
        }
    }

    fn move_cursor_left(&mut self) {
        let cursor_moved_left = self.character_index.saturating_sub(1);
        self.character_index = self.clamp_cursor(cursor_moved_left);
    }

    fn move_cursor_right(&mut self) {
        let cursor_moved_right = self.character_index.saturating_add(1);
        self.character_index = self.clamp_cursor(cursor_moved_right);
    }

    fn enter_char(&mut self, new_char: char) {
        let index = self.byte_index();
        self.input.insert(index, new_char);
        self.move_cursor_right();
    }

    /// Returns the byte index based on the character position.
    ///
    /// Since each character in a string can contain multiple bytes, it's necessary to calculate
    /// the byte index based on the index of the character.
    fn byte_index(&self) -> usize {
        self.input
            .char_indices()
            .map(|(i, _)| i)
            .nth(self.character_index)
            .unwrap_or(self.input.len())
    }

    fn delete_char(&mut self) {
        let is_not_cursor_leftmost = self.character_index != 0;
        if is_not_cursor_leftmost {
            // Method "remove" is not used on the saved text for deleting the selected char.
            // Reason: Using remove on String works on bytes instead of the chars.
            // Using remove would require special care because of char boundaries.

            let current_index = self.character_index;
            let from_left_to_current_index = current_index - 1;

            // Getting all characters before the selected character.
            let before_char_to_delete = self.input.chars().take(from_left_to_current_index);
            // Getting all characters after selected character.
            let after_char_to_delete = self.input.chars().skip(current_index);

            // Put all characters together except the selected one.
            // By leaving the selected one out, it is forgotten and therefore deleted.
            self.input = before_char_to_delete.chain(after_char_to_delete).collect();
            self.move_cursor_left();
        }
    }

    fn clamp_cursor(&self, new_cursor_pos: usize) -> usize {
        new_cursor_pos.clamp(0, self.input.chars().count())
    }

    const fn reset_cursor(&mut self) {
        self.character_index = 0;
    }

    fn submit_message(&mut self) {
        self.messages.push("‾‾‾‾‾‾‾‾‾‾‾‾".to_string());
        self.messages.push(" ".to_string());
        self.messages.push(" ".to_string());

        if self.input == self.answer {
            self.messages.push("correct answer!".to_string());
        } else {
            self.messages.push("incorrect".to_string());
            let mut new_string = "correct answer: ".to_string();
            new_string.push_str(self.answer.as_str());
            self.messages.push(new_string);
        }
        let mut new_string = "your answer: ".to_string();
        new_string.push_str(self.input.as_str());
        self.messages.push(new_string);

        self.input.clear();
        self.reset_cursor();
        self.input_mode = InputMode::Answer;
    }

    /// Adopt new settings mid-run: re-filter the word list and force the next
    /// question to regenerate.
    pub fn apply_settings(&mut self, settings: Settings) {
        self.words = filter_words(&self.all_words, &settings);
        self.settings = settings;
        self.answer = String::new();
    }

    /// Ask for the next word and replace the message list with it, keeping any
    /// error still waiting to be shown.
    fn next_question(&mut self) {
        let mut messages =
            generate_noun_question(self.words.clone(), self.settings.clone(), self.seed);
        self.answer = messages.pop().unwrap();
        if let Some(error) = self.save_error.take() {
            messages.push(error);
        }
        self.messages = messages;
    }

    /// The "no question while the popup is up" invariant, shared by both loops:
    /// the popup would otherwise open over the first question, and the settings
    /// it collects are the ones that question should be generated from.
    pub fn ensure_question(&mut self) {
        if self.answer.is_empty() && self.popup.is_none() {
            self.next_question();
        }
    }

    fn handle_popup_input(&mut self, input: Input) {
        // taken out of self so the completion path can borrow self mutably
        let Some(mut popup) = self.popup.take() else {
            return;
        };
        let count = popup.options().len();
        match input {
            Input::Up => popup.cursor = popup.cursor.saturating_sub(1),
            Input::Down => popup.cursor = (popup.cursor + 1).min(count.saturating_sub(1)),
            Input::Enter => {
                if let Some(settings) = popup.confirm() {
                    self.popup = None;
                    if let Err(e) = save_settings(&settings) {
                        self.save_error = Some(format!("error saving settings: {e}"));
                    }
                    self.apply_settings(settings);
                    return;
                }
            }
            Input::Esc => return,
            Input::Space => popup.toggle(),
            _ => {}
        }
        self.popup = Some(popup);
    }

    /// The single input entry point for both loops. Returns whether to keep
    /// running: `false` is `Esc` outside the popup, which ends the session.
    pub fn handle_input(&mut self, input: Input) -> bool {
        if self.popup.is_some() {
            self.handle_popup_input(input);
            return true;
        }
        match self.input_mode {
            InputMode::Answer => match input {
                Input::Enter => {
                    self.answer = String::new();
                    self.input_mode = InputMode::Question;
                }
                Input::Esc => return false,
                _ => {}
            },
            InputMode::Question => match input {
                Input::Enter => self.submit_message(),
                Input::Char('/') => {
                    self.popup = Some(SettingsPopup::new(load_saved_settings()));
                }
                Input::Char(c) => self.enter_char(c),
                Input::Space => self.enter_char(' '),
                Input::Backspace => self.delete_char(),
                Input::Left => self.move_cursor_left(),
                Input::Right => self.move_cursor_right(),
                Input::Esc => return false,
                _ => {}
            },
        }
        true
    }

    /// Native loop, unchanged in behaviour: blocking read, then the shared step.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn run(mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        loop {
            self.ensure_question();
            terminal.draw(|frame| self.render(frame))?;
            let key = event::read()?.as_key_press_event();
            if key.is_some_and(|key| !self.handle_input(key.into())) {
                return Ok(());
            }
        }
    }

    pub fn render(&self, frame: &mut Frame) {
        let layout = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(3),
        ]);
        let [help_area, messages_area, input_area] = frame.area().layout(&layout);

        let (msg, style) = match self.input_mode {
            InputMode::Question => (
                vec!["Press ".into(), "esc".bold(), " to exit".into()],
                Style::default().add_modifier(Modifier::RAPID_BLINK),
            ),
            InputMode::Answer => (
                vec![
                    "Press ".into(),
                    "Enter".bold(),
                    " to continue, ".into(),
                    "Esc".bold(),
                    " to quit.".into(),
                ],
                Style::default(),
            ),
        };
        let text = RatatuiText::from(Line::from(msg)).patch_style(style);
        let help_message = Paragraph::new(text);
        frame.render_widget(help_message, help_area);

        let input = Paragraph::new(self.input.as_str())
            .style(match self.input_mode {
                InputMode::Answer => Style::default(),
                InputMode::Question => Style::default().fg(Color::Yellow),
            })
            .block(Block::bordered().title("Input"));
        frame.render_widget(input, input_area);
        match self.input_mode {
            // Hide the cursor. `Frame` does this by default, so we don't need to do anything here
            // Make the cursor visible and ask ratatui to put it at the specified coordinates after
            // rendering
            #[expect(clippy::cast_possible_truncation)]
            InputMode::Question => frame.set_cursor_position(Position::new(
                // Draw the cursor at the current position in the input field.
                // This position can be controlled via the left and right arrow key
                input_area.x + self.character_index as u16 + 1,
                // Move one line down, from the border to the input line
                input_area.y + 1,
            )),
            InputMode::Answer => {}
        }

        let messages: Vec<ListItem> = self
            .messages
            .iter()
            .enumerate()
            .map(|(_i, m)| {
                let content = Line::from(Span::raw(format!("{m}")));
                ListItem::new(content)
            })
            .collect();
        let messages = List::new(messages).block(Block::bordered().title("Messages"));
        frame.render_widget(messages, messages_area);

        if let Some(popup) = &self.popup {
            let area = centered_rect(frame.area(), 50, 60);
            frame.render_widget(Clear, area); // wipe what's behind the popup
            let outer = Block::bordered().title("Settings Selection");
            let inner = outer.inner(area);
            frame.render_widget(outer, area);
            // help on top, then the question and the options — each in its own
            // border; the options area gets the larger share
            let [help_area, question_area, options_area] = Layout::vertical([
                Constraint::Length(3), // one line per key hint
                Constraint::Length(3), // the question, bordered
                Constraint::Min(0),    // the options, bordered
            ])
            .areas(inner);
            frame.render_widget(
                Paragraph::new(RatatuiText::from(vec![
                    Line::from("(Esc) quit | (Enter) select"),
                    Line::from("(↑) move up | (↓) move down"),
                    Line::from("(Space) toggle"),
                ])),
                help_area,
            );
            frame.render_widget(
                Paragraph::new(popup.question()).block(Block::bordered()),
                question_area,
            );
            let items = popup
                .options()
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let marker = if i == popup.cursor { "> " } else { "  " };
                    ListItem::new(format!("{marker}{}{o}", popup.selection(i)))
                })
                .collect::<Vec<_>>();
            frame.render_widget(List::new(items).block(Block::bordered()), options_area);
        }
    }
}

fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    let [_, mid, _] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Percentage(width),
        Constraint::Fill(1),
    ])
    .areas(area);
    let [_, mid, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Percentage(height),
        Constraint::Fill(1),
    ])
    .areas(mid);
    mid
}

#[cfg(test)]
mod tests {
    use super::App;
    use super::Input;
    use super::PopupStep;
    use super::Settings;
    use super::SettingsPopup;
    use super::Word;
    use super::load_saved_settings;
    use insta::assert_snapshot;
    use ratatui::{Terminal as Rat_Term, backend::TestBackend};

    fn generate_settings() -> Settings {
        use super::Gender;

        let settings = super::Settings {
            practice: super::PracticeType::Casing,
            genders: vec![Gender::Masculine, Gender::Feminine, Gender::Neuter],
            difficulty: super::Difficulty::Easy,
        };

        settings
    }

    /// `settings.json` sits at a fixed path, so the tests that touch it take
    /// turns and each starts and ends without one. The guard is only held for
    /// its Drop, never read.
    struct SettingsFile(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

    impl SettingsFile {
        fn new() -> Self {
            static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let guard = LOCK
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            std::fs::remove_file("settings.json").ok();
            SettingsFile(guard)
        }
    }

    impl Drop for SettingsFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file("settings.json");
            let _ = std::fs::remove_dir("settings.json");
        }
    }

    fn generate_nouns() -> Vec<Word> {
        use super::Gender;

        let word = |lemma: &str, gender: Gender, frequency: f32| Word {
            word_type: super::WordType::Noun,
            lemma: lemma.to_string(),
            gender: Some(gender),
            frequency,
            translations: super::Translations {
                en: vec!["Table".to_string()],
            },
        };

        vec![
            word("Tisch", Gender::Masculine, 0.99),
            word("Mauer", Gender::Feminine, 0.002),
            word("Tier", Gender::Neuter, 0.5),
            word("Atom", Gender::Neuter, 0.0000001),
        ]
    }

    #[test]
    fn test_parse_words_reads_a_word_list() {
        // the shape the web binary will hand to parse_words after a fetch
        let words = super::parse_words(
            r#"[{"type":"noun","gender":"m","lemma":"Tisch","frequency":0.99,"translations":{"en":["table"]}}]"#,
        )
        .unwrap();

        assert_eq!(words.len(), 1);
        assert_eq!(words[0].lemma, "Tisch");
        assert_eq!(words[0].word_type, super::WordType::Noun);
        assert_eq!(words[0].gender, Some(super::Gender::Masculine));
    }

    #[test]
    fn test_difficulty_thresholds() {
        use super::Difficulty::*;

        assert_eq!(Easy.threshold(), 0.005);
        assert_eq!(Medium.threshold(), 0.001);
        assert_eq!(Hard.threshold(), 0.00001);
        assert_eq!(Nightmare.threshold(), 0.0);
    }

    #[test]
    fn test_start_app_with_seed() {
        let settings = generate_settings();
        let nouns = generate_nouns();

        let app = App::new(nouns, settings, Some(42));
        let mut terminal = Rat_Term::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        assert_snapshot!(terminal.backend());
    }

    #[test]
    fn test_start_app_no_seed() {
        let settings = generate_settings();
        let nouns = generate_nouns();

        let app = App::new(nouns, settings, None);
        let mut terminal = Rat_Term::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        assert_snapshot!(terminal.backend());
    }

    #[test]
    fn test_settings_popup() {
        let settings = generate_settings();
        let nouns = generate_nouns();

        let mut app = App::new(nouns, settings, Some(42));
        app.popup = Some(SettingsPopup::new(Some(generate_settings())));
        let mut terminal = Rat_Term::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        assert_snapshot!(terminal.backend());
    }

    #[test]
    fn test_apply_settings_refilters_words() {
        use super::Difficulty::*;
        use super::Gender;
        use super::PracticeType;

        let mut app = App::new(generate_nouns(), generate_settings(), Some(42));
        // easy threshold 0.005 keeps Tisch and Tier only
        assert_eq!(app.words.len(), 2);

        // medium (0.001) plus a gender restriction
        app.apply_settings(super::Settings {
            practice: PracticeType::Casing,
            genders: vec![Gender::Masculine],
            difficulty: Medium,
        });
        let lemmas: Vec<&str> = app.words.iter().map(|w| w.lemma.as_str()).collect();
        assert_eq!(lemmas, vec!["Tisch"]);
        assert_eq!(app.settings.difficulty, Medium);
        assert!(app.answer.is_empty(), "question should regenerate");
    }

    /// With nothing saved there is no session to resume, so the flow starts at
    /// the practice type instead of asking about a file that isn't there.
    #[test]
    fn test_popup_starts_at_practice_type_without_saved_settings() {
        assert_eq!(SettingsPopup::new(None).step, PopupStep::PracticeType);
        assert_eq!(
            SettingsPopup::new(Some(generate_settings())).step,
            PopupStep::ResumeSession
        );
    }

    /// Each practice type is only asked the steps it can use: the casing
    /// trainer conjugates nothing, verb conjugation genders no words.
    #[test]
    fn test_popup_asks_only_the_steps_that_apply() {
        // practice type option, then the steps it walks
        let flows: [(usize, &[PopupStep]); 3] = [
            (0, &[PopupStep::Genders, PopupStep::Difficulty]),
            (1, &[PopupStep::Tenses, PopupStep::Difficulty]),
            (
                2,
                &[PopupStep::Tenses, PopupStep::Genders, PopupStep::Difficulty],
            ),
        ];

        for (option, steps) in flows {
            let mut popup = SettingsPopup::new(None);
            popup.cursor = option;

            for step in steps {
                popup.confirm();
                assert_eq!(popup.step, *step, "practice type option {option}");
            }
            assert!(popup.confirm().is_some(), "option {option} should end");
        }
    }

    /// `handle_input` is the one entry point both loops use: `/` opens the
    /// popup, the arrows walk it, `Enter` selects, and `Esc` outside the popup
    /// ends the session.
    #[test]
    fn test_handle_input_drives_the_popup() {
        let _settings = SettingsFile::new();

        let mut app = App::new(generate_nouns(), generate_settings(), Some(42));
        assert!(app.handle_input(Input::Char('/')));
        assert_eq!(app.popup.as_ref().unwrap().step, PopupStep::PracticeType);

        // "verb conjugation" is the second option
        app.handle_input(Input::Down);
        assert_eq!(app.popup.as_ref().unwrap().cursor, 1);
        app.handle_input(Input::Up);
        assert_eq!(app.popup.as_ref().unwrap().cursor, 0);

        // casing trainer: practice type, then genders, then difficulty
        app.handle_input(Input::Enter);
        assert_eq!(app.popup.as_ref().unwrap().step, PopupStep::Genders);
        app.handle_input(Input::Enter);
        assert_eq!(app.popup.as_ref().unwrap().step, PopupStep::Difficulty);
        app.handle_input(Input::Enter);
        assert!(app.popup.is_none());
        assert_eq!(app.settings.practice, super::PracticeType::Casing);

        assert!(!app.handle_input(Input::Esc), "Esc should end the run");
    }

    /// The difficulty step is the last one: it records its choice, applies it
    /// and closes the flow.
    #[test]
    fn test_popup_difficulty_step_records_choice() {
        use super::Difficulty;

        let _settings = SettingsFile::new();

        let mut app = App::new(generate_nouns(), generate_settings(), Some(42));
        app.popup = Some(SettingsPopup::new(None));

        // past the practice type and the gender step
        app.handle_input(Input::Enter);
        app.handle_input(Input::Enter);
        assert_eq!(app.popup.as_ref().unwrap().step, PopupStep::Difficulty);

        // "medium" is the second option
        app.handle_input(Input::Down);
        app.handle_input(Input::Enter);

        assert_eq!(app.settings.difficulty, Difficulty::Medium);
        assert!(app.popup.is_none());
        // medium lets Mauer in that easy had already dropped
        let lemmas: Vec<&str> = app.words.iter().map(|w| w.lemma.as_str()).collect();
        assert_eq!(lemmas, vec!["Tisch", "Mauer", "Tier"]);
    }

    /// The gender step toggles selections rather than picking one, and never
    /// lets the list run empty.
    #[test]
    fn test_popup_gender_multiselect() {
        use super::Gender;

        let _settings = SettingsFile::new();

        let mut app = App::new(generate_nouns(), generate_settings(), Some(42));
        app.popup = Some(SettingsPopup::new(None));
        // past the practice type
        app.handle_input(Input::Enter);
        assert_eq!(app.popup.as_ref().unwrap().step, PopupStep::Genders);

        // masculine off, then feminine: only neuter is left
        app.handle_input(Input::Space);
        app.handle_input(Input::Down);
        app.handle_input(Input::Space);
        // and the last one cannot be removed
        app.handle_input(Input::Down);
        app.handle_input(Input::Space);

        for _ in 0..2 {
            app.handle_input(Input::Enter);
        }

        assert_eq!(app.settings.genders, vec![Gender::Neuter]);
        // easy keeps Tier above the threshold; Atom is too rare
        let lemmas: Vec<&str> = app.words.iter().map(|w| w.lemma.as_str()).collect();
        assert_eq!(lemmas, vec!["Tier"]);
    }

    /// The gender step shows what is selected, not only where the cursor is.
    #[test]
    fn test_settings_popup_genders() {
        let mut app = App::new(generate_nouns(), generate_settings(), Some(42));
        app.popup = Some(SettingsPopup::new(None));
        app.handle_input(Input::Enter);
        app.handle_input(Input::Space);

        let mut terminal = Rat_Term::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        assert_snapshot!(terminal.backend());
    }

    /// The practice type menu records its choice rather than leaving the
    /// default in place.
    #[test]
    fn test_popup_practice_type_menu_records_choice() {
        use super::PracticeType;

        let _settings = SettingsFile::new();

        let mut app = App::new(generate_nouns(), generate_settings(), Some(42));
        app.popup = Some(SettingsPopup::new(None));

        // "verb conjugation" is the second option
        app.handle_input(Input::Down);
        assert_eq!(app.popup.as_ref().unwrap().cursor, 1);

        for _ in 0..3 {
            app.handle_input(Input::Enter);
        }

        assert_eq!(app.settings.practice, PracticeType::Conjugation);
    }

    #[test]
    fn test_popup_applies_settings_on_completion() {
        use super::Difficulty;
        use super::Gender;

        let _settings = SettingsFile::new();

        // hard + neuter only leaves just Tier
        let hard_neuter = Settings {
            practice: super::PracticeType::Casing,
            genders: vec![Gender::Neuter],
            difficulty: Difficulty::Hard,
        };
        let mut app = App::new(generate_nouns(), hard_neuter, Some(42));
        assert_eq!(app.words.len(), 1);

        app.popup = Some(SettingsPopup::new(None));
        // step through the questions to the end
        for _ in 0..3 {
            app.handle_input(Input::Enter);
        }
        assert!(app.popup.is_none());
        assert_eq!(app.settings.genders, Settings::default().genders);
        assert_eq!(app.settings.difficulty, Difficulty::Easy);
        assert_eq!(app.words.len(), 2);
        assert!(app.answer.is_empty(), "question should regenerate");
    }

    #[test]
    fn test_popup_resume_yes_loads_saved_settings() {
        use super::Difficulty;
        use super::Gender;

        let _settings = SettingsFile::new();

        let saved = r#"{"practice":"Sentence","genders":["f"],"difficulty":"Hard"}"#;
        std::fs::write("settings.json", saved).unwrap();

        let mut app = App::new(generate_nouns(), generate_settings(), Some(42));
        app.popup = Some(SettingsPopup::new(load_saved_settings()));

        // "yes" is already highlighted: it applies and closes at once
        app.handle_input(Input::Enter);

        assert!(app.popup.is_none());
        assert_eq!(app.settings.practice, super::PracticeType::Sentence);
        assert_eq!(app.settings.genders, vec![Gender::Feminine]);
        assert_eq!(app.settings.difficulty, Difficulty::Hard);
        // Mauer is the only feminine word left above Hard's threshold
        let lemmas: Vec<&str> = app.words.iter().map(|w| w.lemma.as_str()).collect();
        assert_eq!(lemmas, vec!["Mauer"]);
    }

    #[test]
    fn test_save_settings_round_trip() {
        let _settings = SettingsFile::new();

        let settings = Settings {
            practice: super::PracticeType::Sentence,
            genders: vec![super::Gender::Neuter],
            difficulty: super::Difficulty::Nightmare,
        };
        super::save_settings(&settings).unwrap();

        assert_eq!(super::load_saved_settings(), Some(settings));
    }

    /// A store holding garbage counts as no settings at all, so the popup asks
    /// from scratch instead of failing to open. Both stores parse the same way.
    #[test]
    fn test_corrupt_saved_settings_are_ignored() {
        let _settings = SettingsFile::new();
        std::fs::write("settings.json", "{not json").unwrap();

        assert_eq!(load_saved_settings(), None);
    }

    #[test]
    fn test_save_failure_reaches_the_messages() {
        // a directory cannot be overwritten, so the save has to fail
        let _settings = SettingsFile::new();
        std::fs::create_dir("settings.json").unwrap();

        let mut app = App::new(generate_nouns(), generate_settings(), Some(42));
        app.popup = Some(SettingsPopup::new(None));
        for _ in 0..3 {
            app.handle_input(Input::Enter);
        }

        app.next_question();
        let shown = app.messages.join("\n");
        assert!(
            shown.contains("error saving settings"),
            "expected a save error, messages were:\n{shown}"
        );
        // the error is shown once, not on every question after it
        app.next_question();
        assert!(!app.messages.join("\n").contains("error saving settings"));
    }

    #[test]
    fn test_throbber_integration_with_parse_pattern() {
        use super::throbber::Throbber;

        // Simulate the pattern used in parse_json function
        let mut throbber = Throbber::default()
            .message("parsing word database...")
            .interval(std::time::Duration::from_millis(100));

        throbber.start();
        std::thread::sleep(std::time::Duration::from_millis(10));

        throbber.success("database loaded");
    }
}
