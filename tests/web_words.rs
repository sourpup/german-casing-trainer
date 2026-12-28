use german_casing_trainer::{Difficulty, parse_words};

/// The web binary embeds `assets/words-easy-medium.json` instead of reading
/// `all.json`, so nothing else checks that it parses and still covers both
/// difficulties it claims to.
#[test]
fn embedded_web_word_list_covers_easy_and_medium() {
    let words = parse_words(include_str!("../assets/words-easy-medium.json")).unwrap();

    for difficulty in [Difficulty::Easy, Difficulty::Medium] {
        let threshold = difficulty.threshold();
        let count = words
            .iter()
            .filter(|w| w.gender.is_some() && w.frequency > threshold)
            .count();
        assert!(count > 0, "{difficulty:?} would have no words to ask");
    }
}
