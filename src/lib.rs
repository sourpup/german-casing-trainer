use color_eyre::Result;
use crossterm::event::{self, KeyCode, KeyEventKind};
use inquire::{Confirm, Select};
use rand::{RngExt, SeedableRng};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text as RatatuiText};
use ratatui::widgets::{Block, Clear, List, ListItem, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use serde::{Deserialize, Serialize};
use serde_json::from_reader;
use std::fs::File;
use std::io::{BufReader, Write};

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
    /// Word-frequency threshold; replaces the magic f32s in settings_select.
    pub fn threshold(self) -> f32 {
        match self {
            Difficulty::Easy => 0.005,
            Difficulty::Medium => 0.001,
            Difficulty::Hard => 0.00001,
            Difficulty::Nightmare => 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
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

pub fn load_settings() -> Result<Settings, serde_json::Error> {
    let file = File::open("settings.json");
    match file {
        Ok(file) => {
            let reader = BufReader::new(file);
            let data = from_reader::<_, Settings>(reader);
            match data {
                Ok(data) => {
                    let resume = Confirm::new("Resume previous session?")
                        .with_default(true)
                        .prompt()
                        .unwrap();

                    match resume {
                        true => Ok(data),
                        false => settings_select(),
                    }
                }

                Err(e) => {
                    println!("error loading previous settings: {e}");
                    settings_select()
                }
            }
        }
        Err(e) => {
            println!("error loading settings: {e}");
            settings_select()
        }
    }
}

fn settings_select() -> Result<Settings, serde_json::Error> {
    let mut settings = Settings::default();
    // determine what practice type the user wants
    let options = vec!["casing trainer", "verb conjugation", "sentence formation"];
    let mode_query = Select::new("please select training mode.", options.clone()).prompt();

    settings.practice = match mode_query {
        Ok(mode_query) => match options.into_iter().position(|x| x == mode_query) {
            Some(0) => PracticeType::Casing,
            Some(1) => PracticeType::Conjugation,
            Some(2) => PracticeType::Sentence,
            _ => {
                println!("error while selecting mode: unexpected mode selected");
                PracticeType::Casing
            }
        },
        Err(_) => {
            eprintln!("error while selecting mode");
            PracticeType::Casing
        }
    };

    let freq_options = vec!["Easy", "Medium", "Difficult", "Nightmare"];
    let freq_query = Select::new("please select word difficulty", freq_options.clone()).prompt();
    settings.difficulty = match freq_query {
        Ok(freq_query) => match freq_options.into_iter().position(|x| x == freq_query) {
            Some(0) => Difficulty::Easy,
            Some(1) => Difficulty::Medium,
            Some(2) => Difficulty::Hard,
            Some(3) => Difficulty::Nightmare,
            _ => {
                println!("error while selecting difficulty: unexpected difficulty selected");
                Difficulty::Easy
            }
        },
        Err(_) => {
            eprintln!("error while selecting difficulty");
            Difficulty::Easy
        }
    };

    let j = serde_json::to_string(&settings)?;
    let buffer = File::create("settings.json");
    match buffer {
        Ok(mut buffer) => {
            let resp = buffer.write_fmt(format_args!("{}", j));
            match resp {
                Ok(_) => println!("successfully wrote to disk."),
                Err(e) => println!("error writing to disk: {e}"),
            }
        }
        Err(e) => println!("error writing settings to disk: {e}"),
    }

    Ok(settings)
}

pub enum PopupStep {
    ResumeSession,
    PracticeType,
    Tenses,
    Genders,
    Difficulty,
}

pub struct SettingsPopup {
    pub step: PopupStep,
    pub cursor: usize,
}

impl SettingsPopup {
    fn new() -> Self {
        Self {
            step: PopupStep::ResumeSession,
            cursor: 0,
        }
    }

    /// Options for the current step; placeholder until commit 5.
    fn options(&self) -> Vec<&'static str> {
        match self.step {
            PopupStep::ResumeSession => vec!["yes", "no"],
            PopupStep::PracticeType => vec![
                "casing trainer",
                "verb conjugation",
                "sentence formation",
            ],
            PopupStep::Tenses | PopupStep::Genders | PopupStep::Difficulty => vec!["todo"],
        }
    }

    /// Question shown for the current step; placeholder until commit 5.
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

pub fn get_nouns(
    mut data: Vec<Word>,
    frequency: f32,
) -> std::result::Result<Vec<Word>, serde_json::Error> {
    data.retain(|x| x.gender.is_some() && x.frequency > frequency);
    Ok(data)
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
    pub settings: Settings,
    pub answer: String,
    pub seed: Option<u64>,
    pub popup: Option<SettingsPopup>,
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

impl App {
    pub const fn new(words: Vec<Word>, settings: Settings, seed: Option<u64>) -> Self {
        Self {
            input: String::new(),
            input_mode: InputMode::Question,
            messages: Vec::new(),
            character_index: 0,
            words: words,
            settings: settings,
            answer: String::new(),
            seed: seed,
            popup: None,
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

    fn handle_popup_key(&mut self, code: KeyCode) {
        let Some(popup) = self.popup.as_mut() else {
            return;
        };
        let count = popup.options().len();
        match code {
            KeyCode::Up => popup.cursor = popup.cursor.saturating_sub(1),
            KeyCode::Down => popup.cursor = (popup.cursor + 1).min(count.saturating_sub(1)),
            KeyCode::Enter => { /* commit step — lands in commits 3/5 */ }
            KeyCode::Esc => self.popup = None,
            _ => {}
        }
    }

    pub fn run(mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        loop {
            if self.answer.is_empty() {
                let mut messages =
                    generate_noun_question(self.words.clone(), self.settings.clone(), self.seed);
                self.answer = messages.pop().unwrap();
                self.messages = messages;
            }

            terminal.draw(|frame| self.render(frame))?;

            if let Some(key) = event::read()?.as_key_press_event() {
                if self.popup.is_some() {
                    if key.kind == KeyEventKind::Press {
                        self.handle_popup_key(key.code);
                    }
                    continue;
                }
                match self.input_mode {
                    InputMode::Answer => match key.code {
                        KeyCode::Enter => {
                            self.answer = String::new();
                            self.input_mode = InputMode::Question;
                        }
                        KeyCode::Esc => {
                            return Ok(());
                        }
                        _ => {}
                    },
                    InputMode::Question if key.kind == KeyEventKind::Press => match key.code {
                        KeyCode::Enter => self.submit_message(),
                        KeyCode::Char('/') => self.popup = Some(SettingsPopup::new()),
                        KeyCode::Char(to_insert) => self.enter_char(to_insert),
                        KeyCode::Backspace => self.delete_char(),
                        KeyCode::Left => self.move_cursor_left(),
                        KeyCode::Right => self.move_cursor_right(),
                        KeyCode::Esc => return Ok(()),
                        _ => {}
                    },
                    InputMode::Question => {}
                }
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
                Constraint::Length(3), // two key hints + a blank separator
                Constraint::Length(3), // the question, bordered
                Constraint::Min(0),    // the options, bordered
            ])
            .areas(inner);
            frame.render_widget(
                Paragraph::new(RatatuiText::from(vec![
                    Line::from("(Esc) quit | (Enter) select"),
                    Line::from("(↑) move up | (↓) move down"),
                    Line::from(""),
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
                    ListItem::new(format!("{marker}{o}"))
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
    use super::Settings;
    use super::SettingsPopup;
    use super::Word;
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

    fn generate_nouns() -> Vec<Word> {
        use super::Gender;

        let trans = super::Translations {
            en: vec!["Table".to_string()],
        };
        let word = Word {
            word_type: super::WordType::Noun,
            lemma: "Tisch".to_string(),
            gender: Some(Gender::Masculine),
            frequency: 0.99,
            translations: trans,
        };

        vec![word]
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
        app.popup = Some(SettingsPopup::new());
        let mut terminal = Rat_Term::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        assert_snapshot!(terminal.backend());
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
