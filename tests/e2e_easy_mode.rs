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
        .timeout(Duration::from_secs(5))
        .spawn(env!("CARGO_BIN_EXE_german-casing-trainer"))?;

    terminal.wait_until(|screen| screen.contains("please select training mode"))?;
    terminal.send(Key::Enter)?;

    terminal.wait_until(|screen| screen.contains("please select word difficulty"))?;
    terminal.send(Key::Down)?;
    terminal.send(Key::Enter)?;

    terminal.wait_until(|screen| screen.contains("Gymnasium"))?;

    let written = std::fs::read_to_string("settings.json")?;
    assert!(
        written.contains("\"frequency\":0.001"),
        "expected Medium difficulty (0.001) in settings.json, got: {written}"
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
