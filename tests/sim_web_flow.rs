//! Simulates web.rs's frame loop natively: scripted key input, fake fetch that
//! resolves a few frames later. Guards the state machine that only runs for
//! difficulties the embed does not cover, where no other test reaches.
use german_casing_trainer::{App, Difficulty, Input, SettingsPopup, Word, parse_words};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

enum Fetch {
    Idle,
    Loading,
    Ready(Difficulty, Vec<Word>),
    Failed(String),
}

#[test]
fn sim_web_flow_hard_and_nightmare() {
    let hard = parse_words(&std::fs::read_to_string("assets/words-hard.json").unwrap()).unwrap();
    let nightmare =
        parse_words(&std::fs::read_to_string("assets/words-nightmare.json").unwrap()).unwrap();
    for (picked, downs, list) in [
        (Difficulty::Hard, 2usize, hard),
        (Difficulty::Nightmare, 3, nightmare),
    ] {
        // the fetch resolves two frames after it starts, so the Loading arm
        // runs too, as it does in a browser
        run_case(picked, downs, Ok(list), 2);
    }
}

#[test]
fn sim_web_flow_failed_fetch_keeps_showing_the_reason() {
    run_case(Difficulty::Hard, 2, Err("HTTP 404".to_string()), 1);
}

/// Drives the frame loop from web.rs: popup answers for the casing flow down
/// to `picked`, then a fetch of `result` landing `after` frames in. Returns
/// once the first question is ready, panics if the loop gets stuck.
fn run_case(picked: Difficulty, downs: usize, result: Result<Vec<Word>, String>, after: u32) {
    let embed = parse_words(include_str!("../assets/words-easy-medium.json")).unwrap();
    let mut app = App::new(embed, Default::default(), None);
    app.popup = Some(SettingsPopup::new(None));

    let mut inputs: VecDeque<Input> = VecDeque::new();
    inputs.push_back(Input::Enter); // casing trainer
    inputs.push_back(Input::Enter); // genders (all selected)
    for _ in 0..downs {
        inputs.push_back(Input::Down);
    }
    inputs.push_back(Input::Enter); // confirm difficulty

    let mut loaded = Difficulty::Medium;
    let fetch: Rc<RefCell<Fetch>> = Rc::new(RefCell::new(Fetch::Idle));
    let mut pending = Some(result);
    let mut frames_left = after;

    for frame_no in 1..=20 {
        while let Some(input) = inputs.pop_front() {
            app.handle_input(input);
        }
        if app.popup.is_none() && loaded.threshold() > app.settings.difficulty.threshold() {
            // mirrors web.rs: the state goes into a local first, because a
            // match scrutinee's temporaries live until the match ends
            let current = std::mem::replace(&mut *fetch.borrow_mut(), Fetch::Idle);
            match current {
                Fetch::Idle => {
                    println!("frame {frame_no}: fetch started");
                    *fetch.borrow_mut() = Fetch::Loading;
                    continue; // "loading words…" stands in for the trainer
                }
                Fetch::Loading => {
                    if frames_left == 0 {
                        let outcome = pending.take().expect("resolves once");
                        *fetch.borrow_mut() = match outcome {
                            Ok(words) => Fetch::Ready(picked, words),
                            Err(reason) => Fetch::Failed(reason),
                        };
                    } else {
                        // restore what the replace took out, as web.rs does, or
                        // the next frame would start the fetch again
                        *fetch.borrow_mut() = Fetch::Loading;
                        frames_left -= 1;
                    }
                    continue;
                }
                Fetch::Failed(reason) => {
                    println!("frame {frame_no}: showing failure: {reason}");
                    // web.rs keeps the reason on screen until a reload; the
                    // re-borrow here is what the old scrutinee made panic
                    *fetch.borrow_mut() = Fetch::Failed(reason);
                    return;
                }
                Fetch::Ready(difficulty, words) => {
                    println!("frame {frame_no}: adopting {difficulty:?}");
                    app.all_words = words;
                    loaded = difficulty;
                    let settings = app.settings.clone();
                    app.apply_settings(settings);
                    println!("  filtered words: {}", app.words.len());
                    // falls through to ensure_question, as in web.rs
                }
            }
        }
        app.ensure_question();
        if !app.answer.is_empty() {
            println!(
                "frame {frame_no}: question ready: {:?}",
                app.messages.first()
            );
            assert_eq!(app.settings.difficulty, picked);
            assert_eq!(loaded, picked);
            assert!(!app.words.is_empty());
            return;
        }
        panic!("{picked:?}: no question after 20 frames");
    }
    panic!("{picked:?}: stuck after 20 frames");
}
