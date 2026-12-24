//! Internal throbber animation module for terminal loading indicators.
//!
//! This module provides a loading animation used internally by the
//! application to indicate progress during long-running operations like
//! parsing the JSON word database.
//!
//! **Note:** This is an internal implementation detail and not part of
//! the public API. It is hidden from generated documentation via
//! `#[doc(hidden)]` in the parent module.
//!
//! Used by: [`parse_json`](crate::parse_json)

#![allow(unused)]
use std::io::Write;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// `⠋   ⠙   ⠹   ⠸   ⠼   ⠴   ⠦   ⠧   ⠇   ⠏`
pub const DEFAULT_F: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
/// `◐   ◓   ◑   ◒`
pub const CIRCLE_F: [&str; 4] = ["◐", "◓", "◑", "◒"];
/// `|   /   -   \`
pub const ROTATE_F: [&str; 4] = ["|", "/", "-", "\\"];
/// `[=  ]   [ = ]   [  =]   [ = ]`
pub const MOVE_EQ_F: [&str; 4] = ["[=  ]", "[ = ]", "[  =]", "[ = ]"];
/// `[-  ]   [ - ]   [  -]   [ - ]`
pub const MOVE_MIN_F: [&str; 4] = ["[-  ]", "[ - ]", "[  -]", "[ - ]"];
/// `[=    ]   [==   ]   [ ==  ]   [  == ]   [   ==]   [    =]   [   ==]   [  == ]   [ ==  ]   [==   ]`
pub const MOVE_EQ_LONG_F: [&str; 10] = [
    "[=    ]", "[==   ]", "[ ==  ]", "[  == ]", "[   ==]", "[    =]", "[   ==]", "[  == ]",
    "[ ==  ]", "[==   ]",
];
/// `[-    ]   [--   ]   [ --  ]   [  -- ]   [   --]   [    -]   [   --]   [  -- ]   [ --  ]   [--   ]`
pub const MOVE_MIN_LONG_F: [&str; 10] = [
    "[-    ]", "[--   ]", "[ --  ]", "[  -- ]", "[   --]", "[    -]", "[   --]", "[  -- ]",
    "[ --  ]", "[--   ]",
];

/// Representation of a throbber animation. It can start, succeed, fail or finish at any point.
///
/// Note that the Throbber thread gets spawned on the first call to [`start`](Throbber::start) or [`start_with_msg`](Throbber::start_with_msg). After that, the thread only ever gets parked.
/// If you want to end the thread, you must drop the Throbber object.
pub struct Throbber {
    anim: Option<ThrobberAnim>,
    message: String,
    interval: Duration,
    frames: &'static [&'static str],
}

struct ThrobberAnim {
    thread: JoinHandle<()>,
    sender: Sender<ThrobberSignal>,
}

enum ThrobberSignal {
    Start,
    Finish,
    Succ(String),
    Fail(String),
    ChMsg(String),
    ChInt(Duration),
    ChFrames(&'static [&'static str]),
    End,
}

impl Default for Throbber {
    /// # Default Values
    ///
    /// - message: `""`
    /// - interval: `Duration::from_millis(200)`
    /// - frames: `DEFAULT_F (⠋   ⠙   ⠹   ⠸   ⠼   ⠴   ⠦   ⠧   ⠇   ⠏)`
    fn default() -> Self {
        Self {
            anim: None,
            message: "".to_owned(),
            interval: Duration::from_millis(200),
            frames: &DEFAULT_F,
        }
    }
}

impl Drop for Throbber {
    fn drop(&mut self) {
        if let Some(anim) = self.anim.take() {
            anim.sender.send(ThrobberSignal::End).unwrap();
            anim.thread.thread().unpark();
            anim.thread.join().unwrap();
        }
    }
}

impl Throbber {
    /// Creates a new Throbber object.
    pub fn new<S: Into<String>>(
        message: S,
        interval: Duration,
        frames: &'static [&'static str],
    ) -> Self {
        Self {
            anim: None,
            message: message.into(),
            interval,
            frames,
        }
    }

    /// Sets the message displayed next to the throbber.
    pub fn message<S: Into<String>>(mut self, msg: S) -> Self {
        self.set_message(msg);
        self
    }

    /// Sets the message displayed next to the throbber.
    pub fn set_message<S: Into<String>>(&mut self, msg: S) {
        self.message = msg.into();
        if let Some(ref anim) = self.anim {
            anim.sender
                .send(ThrobberSignal::ChMsg(self.message.clone()))
                .unwrap();
            anim.thread.thread().unpark();
        }
    }

    /// Sets the animation frame interval, i.e. the time between frames.
    pub fn interval<D: Into<Duration>>(mut self, interval: D) -> Self {
        self.set_interval(interval);
        self
    }

    /// Sets the animation frame interval, i.e. the time between frames.
    pub fn set_interval<D: Into<Duration>>(&mut self, interval: D) {
        self.interval = interval.into();
        if let Some(ref anim) = self.anim {
            anim.sender
                .send(ThrobberSignal::ChInt(self.interval))
                .unwrap();
            anim.thread.thread().unpark();
        }
    }

    /// Sets the animation frames.
    pub fn frames(mut self, frames: &'static [&'static str]) -> Self {
        self.set_frames(frames);
        self
    }

    /// Sets the animation frames.
    pub fn set_frames(&mut self, frames: &'static [&'static str]) {
        self.frames = frames;
        if let Some(ref anim) = self.anim {
            anim.sender
                .send(ThrobberSignal::ChFrames(self.frames))
                .unwrap();
            anim.thread.thread().unpark();
        }
    }

    /// Starts the animation.
    ///
    /// If this is the first call to [`start`](Throbber::start), a new thread gets created to play the animation. Otherwise the thread that already exists gets unparked and starts the animation again.
    pub fn start(&mut self) {
        if let Some(ref anim) = self.anim {
            anim.sender.send(ThrobberSignal::Start).unwrap();
            anim.thread.thread().unpark();
            return;
        }

        let (sender, receiver): (Sender<ThrobberSignal>, Receiver<ThrobberSignal>) =
            mpsc::channel();

        let msg = self.message.clone();
        let interval = self.interval;
        let frames = self.frames;
        let thread = thread::spawn(move || animation_thread(receiver, msg, interval, frames));

        self.anim = Some(ThrobberAnim { thread, sender });
    }

    /// Starts the animation with the specified `msg`.
    ///
    /// Equivalent to `throbber.set_message(msg); throbber.start();`.
    pub fn start_with_msg<S: Into<String>>(&mut self, msg: S) {
        self.set_message(msg);
        self.start();
    }

    /// Stops the current animation, leaving a blank line.
    pub fn finish(&mut self) {
        if let Some(ref anim) = self.anim {
            anim.sender.send(ThrobberSignal::Finish).unwrap();
            anim.thread.thread().unpark();
        }
    }

    /// Stops the current animation and prints `msg` as a *success message* (`✔`).
    pub fn success<S: Into<String>>(&mut self, msg: S) {
        let msg = msg.into();
        if let Some(ref anim) = self.anim {
            anim.sender.send(ThrobberSignal::Succ(msg)).unwrap();
            anim.thread.thread().unpark();
        } else {
            println!("\x1B[2K\r✔ {}", msg);
        }
    }

    /// Stops the current animation and prints `msg` as a *fail message* (`✖`).
    ///
    /// This still prints to stdout, *not* stderr.
    pub fn fail<S: Into<String>>(&mut self, msg: S) {
        let msg = msg.into();
        if let Some(ref anim) = self.anim {
            anim.sender.send(ThrobberSignal::Fail(msg)).unwrap();
            anim.thread.thread().unpark();
        } else {
            println!("\x1B[2K\r✖ {}", msg);
        }
    }
}

fn animation_thread(
    receiver: Receiver<ThrobberSignal>,
    mut msg: String,
    mut interval: Duration,
    mut frames: &'static [&'static str],
) {
    let mut play_anim = true;
    let mut frame = 0;
    loop {
        match receiver.try_recv() {
            Ok(ThrobberSignal::Start) => {
                play_anim = true;
                continue;
            }
            Ok(ThrobberSignal::Finish) => {
                print!("\x1B[2K\r");
                std::io::stdout().flush().unwrap();
                play_anim = false;
                continue;
            }
            Ok(ThrobberSignal::Succ(succ_msg)) => {
                println!("\x1B[2K\r✔ {}", succ_msg);
                play_anim = false;
                continue;
            }
            Ok(ThrobberSignal::Fail(fail_msg)) => {
                println!("\x1B[2K\r✖ {}", fail_msg);
                play_anim = false;
                continue;
            }
            Ok(ThrobberSignal::ChMsg(new_msg)) => {
                msg = new_msg;
                continue;
            }
            Ok(ThrobberSignal::ChInt(new_dur)) => {
                interval = new_dur;
                continue;
            }
            Ok(ThrobberSignal::ChFrames(new_frames)) => {
                frames = new_frames;
                frame = 0;
                continue;
            }
            Ok(ThrobberSignal::End) => {
                print!("\x1B[2K\r");
                std::io::stdout().flush().unwrap();
                break;
            }
            Err(TryRecvError::Disconnected) => {
                print!("\x1B[2K\r");
                std::io::stdout().flush().unwrap();
                break;
            }
            Err(TryRecvError::Empty) => {
                if !play_anim {
                    thread::park();
                    continue;
                }
            }
        }
        print!("\x1B[2K\r");
        print!("{} {}", frames[frame], msg);
        std::io::stdout().flush().unwrap();
        thread::sleep(interval);
        frame = (frame + 1) % frames.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_throbber_default_creation() {
        let throbber = Throbber::default();
        // Verify default state exists
        assert!(!DEFAULT_F.is_empty());
    }

    #[test]
    fn test_throbber_builder_pattern() {
        let throbber = Throbber::default()
            .message("testing")
            .frames(&CIRCLE_F)
            .interval(std::time::Duration::from_millis(50));

        // Builder should not panic
        drop(throbber);
    }

    #[test]
    fn test_throbber_lifecycle() {
        let mut throbber = Throbber::default();

        // Start should not panic
        throbber.start();

        // Let it run briefly
        std::thread::sleep(std::time::Duration::from_millis(10));

        // Finish should not panic
        throbber.finish();
    }

    #[test]
    fn test_throbber_success_message() {
        let mut throbber = Throbber::default();
        throbber.start();
        throbber.success("done");
        // Should not panic
    }

    #[test]
    fn test_throbber_fail_message() {
        let mut throbber = Throbber::default();
        throbber.start();
        throbber.fail("error");
        // Should not panic
    }

    #[test]
    fn test_all_frame_constants_are_valid() {
        // Verify all predefined frame arrays are not empty
        assert!(!DEFAULT_F.is_empty(), "DEFAULT_F should not be empty");
        assert!(!CIRCLE_F.is_empty(), "CIRCLE_F should not be empty");
        assert!(!ROTATE_F.is_empty(), "ROTATE_F should not be empty");
        assert!(!MOVE_EQ_F.is_empty(), "MOVE_EQ_F should not be empty");
        assert!(!MOVE_MIN_F.is_empty(), "MOVE_MIN_F should not be empty");
        assert!(!MOVE_EQ_LONG_F.is_empty(), "MOVE_EQ_LONG_F should not be empty");
        assert!(!MOVE_MIN_LONG_F.is_empty(), "MOVE_MIN_LONG_F should not be empty");
    }

    #[test]
    fn test_throbber_accepts_all_frame_types() {
        // Test that throbber can be configured with each frame type
        let frame_sets: &[&[&str]] = &[
            &DEFAULT_F,
            &CIRCLE_F,
            &ROTATE_F,
            &MOVE_EQ_F,
            &MOVE_MIN_F,
        ];

        for frames in frame_sets.iter() {
            let mut throbber = Throbber::default();
            throbber.set_frames(frames);
            // Should not panic
        }
    }
}
