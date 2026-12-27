use std::time::Duration;
use termlens::{Key, Terminal};

struct RemoveSettingsOnDrop;

impl Drop for RemoveSettingsOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file("settings.json");
    }
}

#[test]
fn easy_mode_input() -> termlens::Result<()> {
    let _settings_cleanup = RemoveSettingsOnDrop;
    std::fs::remove_file("settings.json").ok();

    let mut terminal = Terminal::builder()
        .size(80, 24)
        .env_clear()
        .env("WORD_SEED", "6767")
        // the word file is 69 MB and parsed after the prompts; on a cold cache
        // or a busy machine that alone eats several seconds
        .timeout(Duration::from_secs(30))
        .spawn(env!("CARGO_BIN_EXE_german-casing-trainer"))?;

    // nothing saved yet, so the flow opens on the practice type
    terminal.wait_until(|screen| screen.contains("What would you like to practice?"))?;

    // the popup comes up first: no question is drawn behind it
    let screen = terminal.screen();
    assert!(
        !screen.contains("given the word"),
        "expected no question behind the popup, screen was:\n{screen}"
    );

    terminal.send(Key::Enter)?;

    // "casing trainer" conjugates nothing, so the tenses question is skipped
    terminal.wait_until(|screen| screen.contains("Which genders?"))?;
    terminal.send(Key::Enter)?;

    terminal.wait_until(|screen| screen.contains("Select difficulty"))?;
    terminal.send(Key::Down)?;
    terminal.send(Key::Enter)?;

    // the popup reached the settings the prompts used to ask for, so the same
    // seed still produces the same question
    terminal.wait_until(|screen| screen.contains("Gymnasium"))?;

    let written = std::fs::read_to_string("settings.json")?;
    assert!(
        written.contains("\"difficulty\":\"Medium\""),
        "expected Medium difficulty in settings.json, got: {written}"
    );

    for c in "das Gymnasium".chars() {
        terminal.send(Key::Char(c))?;
    }
    terminal.send(Key::Enter)?;

    terminal.wait_until(|screen| screen.contains("answer"))?;

    terminal.wait_idle(Duration::from_millis(50))?;
    let screen = terminal.screen();
    assert!(
        screen.contains("correct answer!"),
        "expected a correct-answer verdict, screen was:\n{screen}"
    );
    insta::assert_snapshot!(terminal.screen());

    terminal.send(Key::Enter)?;
    terminal.wait_idle(Duration::from_secs(2))?;
    for c in "lol".chars() {
        terminal.send(Key::Char(c))?;
    }
    terminal.send(Key::Enter)?;
    terminal.wait_until(|screen| screen.contains("answer"))?;

    terminal.wait_idle(Duration::from_millis(50))?;
    let screen = terminal.screen();
    assert!(
        screen.contains("incorrect"),
        "expected an incorrect-answer verdict, screen was:\n{screen}"
    );
    insta::assert_snapshot!(terminal.screen());

    terminal.send(Key::Esc)?;
    assert!(
        terminal.wait_exit()?.success(),
        "expected a clean exit after escape"
    );

    Ok(())
}
