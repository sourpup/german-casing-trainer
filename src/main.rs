use german_casing_trainer::{App, Settings, load_settings, parse_json};

fn main() {
    println!("welcome to german casing trainer!");

    let seed = match std::env::var("WORD_SEED") {
        Ok(seed) => Some(seed.parse::<u64>().expect("WORD_SEED must be a u64")),
        Err(_) => None,
    };

    let settings = match load_settings() {
        Ok(settings) => settings,
        Err(e) => {
            println!("error while selecting settings: {e}");
            Settings::default()
        }
    };

    // filtering happens inside the app so changed settings take effect mid-run
    let all_words = match parse_json("all.json") {
        Ok(data) => data,
        Err(e) => panic!("error while parsing json: {e}"),
    };

    let _ = color_eyre::install();
    let _ = ratatui::run(|terminal| App::new(all_words, settings, seed).run(terminal));
}
