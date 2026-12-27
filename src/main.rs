use german_casing_trainer::{App, SettingsPopup, load_saved_settings, parse_json};

fn main() {
    println!("welcome to german casing trainer!");

    let seed = match std::env::var("WORD_SEED") {
        Ok(seed) => Some(seed.parse::<u64>().expect("WORD_SEED must be a u64")),
        Err(_) => None,
    };

    // reading saved settings asks nothing; the popup asks whatever it needs,
    // once there is a terminal to draw on
    let saved = load_saved_settings();

    // filtering happens inside the app so changed settings take effect mid-run
    let all_words = match parse_json("all.json") {
        Ok(data) => data,
        Err(e) => panic!("error while parsing json: {e}"),
    };

    let _ = color_eyre::install();
    let _ = ratatui::run(|terminal| {
        let mut app = App::new(all_words, saved.clone().unwrap_or_default(), seed);
        // with settings saved the flow opens on the resume step, otherwise on
        // the practice type
        app.popup = Some(SettingsPopup::new(saved));
        app.run(terminal)
    });
}
