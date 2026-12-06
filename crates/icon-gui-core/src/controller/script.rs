//! The test hook every shell runs: `ICON_APPKIT_SCRIPT`, `ICON_WIN32_SCRIPT`
//! and `ICON_GTK_SCRIPT` hold the same mini-language, parsed here so the
//! three agree on what a step means. A shell runs one step per frame (a
//! `wait:` holds the next), carrying each out with its own widgets.
//!
//! Steps, separated by `;`:
//! - `wait:SECONDS` holds the next step.
//! - `dump:FILE.ppm` writes the selected machine's screen (640x240, P6) and
//!   prints the status line.
//! - `shot:FILE.png` saves the main window as drawn; `shot:WINDOW-ID@FILE.png`
//!   another window (`files.window`, `printer.window`, `nvram.window`...).
//! - `type:TEXT` types into the selected machine (a literal `\r` is Enter).
//! - `lines:TEXT` types as the Type Text window does (a literal `\n` ends a line).
//! - `open:NAME` and `select:NAME` open or select a name in the Files window.
//! - `drop:PATH` drops a host file on the Files window's list.
//! - `answer:REPLY` answers the next question the app asks instead of showing
//!   it: `yes`, `no`, `text:VALUE`, `cancel`, `pick:PATH[,PATH]`.
//! - `set:ID=VALUE` sets a value-carrying control as if the user had:
//!   `b:1` / `b:0`, `i:N` (a choice by position) or `t:TEXT`.
//! - `menu:ID` opens the right-click menu of a library row (`machine.N`,
//!   `network.ID`, `netmachine.ID.N`), `screen` or `files`, and prints it.
//! - `key:KEY[+KEY...]` presses host keys (by [`super::keys::Key`] name) in
//!   order through the real input path, then releases them in reverse.
//! - `size:WIDTHxHEIGHT` resizes the main window (as the user would).
//! - `quit` asks the app to quit, as its close box does.
//! - anything else is a widget id: what clicking that control does.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::keys::Key;
use super::{Answer, ControlValue, Effect};

/// One step of a test script.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Wait(Duration),
    Dump(PathBuf),
    /// A window by its id, or the main window.
    Shot { window: Option<String>, path: PathBuf },
    Type(String),
    Lines(String),
    Open(String),
    Select(String),
    Drop(PathBuf),
    Answer(Reply),
    Set { id: String, value: ControlValue },
    Menu(String),
    Keys(Vec<Key>),
    Size(i32, i32),
    Quit,
    /// A widget id.
    Widget(String),
    /// A step that could not be read, and why.
    Bad(String),
}

/// A scripted answer to the next question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Yes,
    No,
    Text(Option<String>),
    Pick(Vec<PathBuf>),
}

impl Reply {
    /// The answer this reply gives to `effect`, if `effect` asks something.
    pub fn answer(&self, effect: &Effect) -> Option<Answer> {
        Some(match effect {
            Effect::Confirm(s) => Answer::Confirmed { purpose: s.purpose, yes: *self == Reply::Yes },
            Effect::AskText(s) => Answer::Text {
                purpose: s.purpose,
                text: match self {
                    Reply::Text(t) => t.clone(),
                    Reply::Yes => Some(s.initial.clone()),
                    _ => None,
                },
            },
            Effect::PickFile(s) => Answer::Picked {
                purpose: s.purpose,
                paths: match self {
                    Reply::Pick(p) => p.clone(),
                    _ => Vec::new(),
                },
            },
            Effect::Toast(_) | Effect::Alert { .. } | Effect::CaptureMouse(_) | Effect::Reveal(_) | Effect::CopyImage(_) | Effect::Quit => return None,
        })
    }
}

/// Every step of `script`, in order (empty steps skipped).
pub fn parse(script: &str) -> Vec<Step> {
    script.split(';').map(str::trim).filter(|s| !s.is_empty()).map(step).collect()
}

/// One step.
pub fn step(s: &str) -> Step {
    let bad = |why: &str| Step::Bad(format!("{s}: {why}"));
    if let Some(secs) = s.strip_prefix("wait:") {
        return match secs.trim().parse::<f64>() {
            Ok(n) if n >= 0.0 && n.is_finite() => Step::Wait(Duration::from_secs_f64(n)),
            _ => bad("not a number of seconds"),
        };
    }
    if let Some(p) = s.strip_prefix("dump:") {
        return Step::Dump(PathBuf::from(p));
    }
    if let Some(p) = s.strip_prefix("shot:") {
        // A window id never holds a path separator or a drive's colon.
        return match p.split_once('@') {
            Some((id, path)) if !id.is_empty() && !id.contains(['\\', '/', ':']) => Step::Shot { window: Some(id.to_string()), path: PathBuf::from(path) },
            _ => Step::Shot { window: None, path: PathBuf::from(p) },
        };
    }
    if let Some(t) = s.strip_prefix("type:") {
        return Step::Type(t.replace("\\r", "\r"));
    }
    if let Some(t) = s.strip_prefix("lines:") {
        return Step::Lines(t.replace("\\n", "\n"));
    }
    if let Some(n) = s.strip_prefix("open:") {
        return Step::Open(n.to_string());
    }
    if let Some(n) = s.strip_prefix("select:") {
        return Step::Select(n.to_string());
    }
    if let Some(p) = s.strip_prefix("drop:") {
        return Step::Drop(PathBuf::from(p));
    }
    if let Some(r) = s.strip_prefix("answer:") {
        return match r {
            "yes" | "ok" => Step::Answer(Reply::Yes),
            "no" => Step::Answer(Reply::No),
            "cancel" => Step::Answer(Reply::Text(None)),
            _ => match (r.strip_prefix("text:"), r.strip_prefix("pick:")) {
                (Some(t), _) => Step::Answer(Reply::Text(Some(t.to_string()))),
                (_, Some(p)) => Step::Answer(Reply::Pick(p.split(',').filter(|x| !x.is_empty()).map(PathBuf::from).collect())),
                _ => bad("answer with yes, no, cancel, text:VALUE or pick:PATH"),
            },
        };
    }
    if let Some(r) = s.strip_prefix("set:") {
        let Some((id, v)) = r.split_once('=') else { return bad("set:ID=VALUE") };
        let value = match v.split_once(':') {
            Some(("b", b)) => ControlValue::Bool(b == "1" || b == "true"),
            Some(("i", n)) => match n.parse() {
                Ok(n) => ControlValue::Index(n),
                Err(_) => return bad("i: takes a position"),
            },
            Some(("t", t)) => ControlValue::Text(t.to_string()),
            _ => return bad("a value is b:0/1, i:N or t:TEXT"),
        };
        return Step::Set { id: id.to_string(), value };
    }
    if let Some(id) = s.strip_prefix("menu:") {
        return Step::Menu(id.to_string());
    }
    if let Some(k) = s.strip_prefix("key:") {
        let keys: Option<Vec<Key>> = k.split('+').map(|n| Key::from_name(n.trim())).collect();
        return match keys {
            Some(k) if !k.is_empty() => Step::Keys(k),
            _ => bad("not a key name (KeyA, Enter, ControlLeft...)"),
        };
    }
    if let Some(sz) = s.strip_prefix("size:") {
        return match sz.split_once('x').map(|(w, h)| (w.parse(), h.parse())) {
            Some((Ok(w), Ok(h))) if w > 0 && h > 0 => Step::Size(w, h),
            _ => bad("size:WIDTHxHEIGHT"),
        };
    }
    if s == "quit" {
        return Step::Quit;
    }
    Step::Widget(s.to_string())
}

/// A running script: the steps left, the wait in progress and the answers
/// queued for the next questions. A shell asks [`Runner::due`] once a frame
/// and carries out what it gets; before it shows a question it asks
/// [`Runner::reply`] whether the script answers it.
#[derive(Debug, Default)]
pub struct Runner {
    steps: VecDeque<Step>,
    until: Option<Instant>,
    replies: VecDeque<Reply>,
}

impl Runner {
    pub fn new(script: &str) -> Self {
        Self { steps: parse(script).into(), ..Default::default() }
    }

    /// The script in environment variable `var`, or none.
    pub fn from_env(var: &str) -> Self {
        std::env::var(var).map(|s| Self::new(&s)).unwrap_or_default()
    }

    /// Steps are left (or a wait is running).
    pub fn active(&self) -> bool {
        !self.steps.is_empty() || self.until.is_some()
    }

    /// The step to carry out now, if one is due. `wait:` and `answer:` are
    /// dealt with here (a wait holds what follows; an answer is queued), so
    /// this never returns them. Each step is logged to stderr.
    pub fn due(&mut self) -> Option<Step> {
        if self.until.is_some_and(|t| Instant::now() < t) {
            return None;
        }
        self.until = None;
        loop {
            let step = self.steps.pop_front()?;
            eprintln!("script: {}", describe(&step));
            match step {
                Step::Wait(d) => {
                    self.until = Some(Instant::now() + d);
                    return None;
                }
                Step::Answer(r) => self.replies.push_back(r),
                other => return Some(other),
            }
        }
    }

    /// The scripted answer to `effect`, when it asks something and an
    /// `answer:` step is waiting for it.
    pub fn reply(&mut self, effect: &Effect) -> Option<Answer> {
        let a = self.replies.front()?.answer(effect)?;
        self.replies.pop_front();
        eprintln!("script: answered {a:?}");
        Some(a)
    }
}

/// A step as the log shows it.
fn describe(step: &Step) -> String {
    match step {
        Step::Wait(d) => format!("wait {:.1}s", d.as_secs_f64()),
        other => format!("{other:?}"),
    }
}

/// A screen dump as the `dump:` step writes it: binary PPM of `rgba`.
pub fn ppm(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
    rgba.chunks(4).for_each(|p| out.extend_from_slice(&p[..3]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{ConfirmSpec, PickSpec};

    #[test]
    fn the_smoke_test_script_reads_as_it_did() {
        let steps = parse("wait:1;shot:OFF.png;power.0;wait:15;dump:DUMP;shot:ON.png;quit");
        assert_eq!(
            steps,
            vec![
                Step::Wait(Duration::from_secs(1)),
                Step::Shot { window: None, path: "OFF.png".into() },
                Step::Widget("power.0".into()),
                Step::Wait(Duration::from_secs(15)),
                Step::Dump("DUMP".into()),
                Step::Shot { window: None, path: "ON.png".into() },
                Step::Quit,
            ]
        );
    }

    #[test]
    fn a_window_shot_names_its_window_but_a_windows_path_is_a_path() {
        assert_eq!(step("shot:files.window@/tmp/f.png"), Step::Shot { window: Some("files.window".into()), path: "/tmp/f.png".into() });
        assert_eq!(step(r"shot:C:\a@b\x.png"), Step::Shot { window: None, path: r"C:\a@b\x.png".into() });
    }

    #[test]
    fn typed_text_keeps_its_escapes() {
        assert_eq!(step(r"type:dir\r"), Step::Type("dir\r".into()));
        assert_eq!(step(r"lines:a\nb"), Step::Lines("a\nb".into()));
    }

    #[test]
    fn answers_set_values_keys_and_sizes() {
        assert_eq!(step("answer:pick:/a,/b"), Step::Answer(Reply::Pick(vec!["/a".into(), "/b".into()])));
        assert_eq!(step("answer:text:Lab 3"), Step::Answer(Reply::Text(Some("Lab 3".into()))));
        assert_eq!(step("set:newnet.kind=i:1"), Step::Set { id: "newnet.kind".into(), value: ControlValue::Index(1) });
        assert_eq!(step("set:newnet.name=t:Solo"), Step::Set { id: "newnet.name".into(), value: ControlValue::Text("Solo".into()) });
        assert_eq!(step("key:ControlLeft+AltLeft"), Step::Keys(vec![Key::ControlLeft, Key::AltLeft]));
        assert_eq!(step("size:800x600"), Step::Size(800, 600));
        assert!(matches!(step("key:Nope"), Step::Bad(_)));
        assert!(matches!(step("wait:soon"), Step::Bad(_)));
    }

    #[test]
    fn a_reply_answers_only_a_question() {
        let c = Effect::Confirm(ConfirmSpec { purpose: "p", title: String::new(), message: String::new(), yes: "OK".into(), destructive: false });
        assert_eq!(Reply::Yes.answer(&c), Some(Answer::Confirmed { purpose: "p", yes: true }));
        let pick = Effect::PickFile(PickSpec::open("q", "t"));
        assert_eq!(Reply::Pick(vec!["/x".into()]).answer(&pick), Some(Answer::Picked { purpose: "q", paths: vec!["/x".into()] }));
        assert_eq!(Reply::Yes.answer(&Effect::Toast("hi".into())), None);
    }

    #[test]
    fn the_runner_waits_and_queues_answers() {
        let mut r = Runner::new("answer:yes;power.0;wait:30;quit");
        assert_eq!(r.due(), Some(Step::Widget("power.0".into())));
        let c = Effect::Confirm(ConfirmSpec { purpose: "p", title: String::new(), message: String::new(), yes: "OK".into(), destructive: false });
        assert_eq!(r.reply(&Effect::Toast("x".into())), None);
        assert_eq!(r.reply(&c), Some(Answer::Confirmed { purpose: "p", yes: true }));
        assert_eq!(r.reply(&c), None);
        assert_eq!(r.due(), None);
        assert!(r.active());
        assert_eq!(r.due(), None, "still waiting");
    }

    #[test]
    fn a_dump_is_a_p6_ppm() {
        let p = ppm(&[1, 2, 3, 255, 4, 5, 6, 255], 2, 1);
        assert_eq!(p, b"P6\n2 1\n255\n\x01\x02\x03\x04\x05\x06");
    }
}
