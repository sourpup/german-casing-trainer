use german_casing_trainer::{App, Settings, get_nouns, load_settings, parse_json};

fn main() {
    println!("welcome to german casing trainer!");

    let settings = match load_settings() {
        Ok(settings) => settings,
        Err(e) => {
            println!("error while selecting settings: {e}");
            Settings::default()
        }
    };

    let all_words = parse_json("all.json");

    let all_nouns = match all_words {
        Ok(data) => get_nouns(data, settings.frequency),
        Err(e) => panic!("error while parsing json: {e}"),
    };

    let nouns = match all_nouns {
        Ok(data) => data,
        Err(e) => panic!("error while removing non-nouns: {e}"),
    };

    let _ = color_eyre::install();
    let _ = ratatui::run(|terminal| App::new(nouns, settings, None).run(terminal));
}
