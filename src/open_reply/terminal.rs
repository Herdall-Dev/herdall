//! A guarded paste into the terminal pane an agent runs in, for agents without another way in.
//!
//! Only tmux and Rex: both address one exact pane over a local socket and need no macOS
//! permission. Enter approves whatever a dialog has selected, so it is pressed only while the
//! message stands alone in the agent's input box. Everything unexpected ends without Enter.
//!
//! What the guard relies on (measured with Gemini CLI 0.34 and 0.74, Antigravity CLI 1.6 and Grok
//! 1.0): in an empty input box the cursor stands two columns right of the prompt mark, placeholder
//! or not, and after a paste it stands behind the pasted text.
//!
//! A pane belongs to a window, not to a conversation. Antigravity and Grok tell nobody about
//! `/new` or `/resume`, so the pane itself has to show the end of the conversation that is answered.

use super::host::{ps, SessionHost};
use super::{not_listening, refused, unconfirmed};
use crate::protocol::{AgentKind, ProcessIdentity};
use anyhow::{anyhow, Context, Result};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, SystemTime};

const LOOKS_AFTER_PASTE: usize = 20;
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// So many characters of the message's end have to stand right before the cursor.
const TAIL_CHARS: usize = 30;
/// So many lines at the end of an answer are looked for on the screen.
const LAST_LINES: usize = 40;
/// So many letters of them have to be there, or a whole answer of at least the second length.
const PART_OF_ANSWER_LETTERS: usize = 60;
const WHOLE_ANSWER_LETTERS: usize = 30;
/// A computer that slept in between must not press Enter for a message the user has given up on.
const PASTE_WITHIN: Duration = Duration::from_secs(10);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(4);

/// Agents whose input box was measured.
pub fn is_supported(agent: AgentKind) -> bool {
    matches!(agent, AgentKind::Gemini | AgentKind::Antigravity | AgentKind::Grok)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pane {
    Tmux { socket: String, pane: String },
    Rex { block: String },
}

impl Pane {
    /// tmux first: tmux inside Rex sets both, and the agent sits in the inner one.
    pub fn of(host: &SessionHost) -> Option<Self> {
        if let (Some(socket), Some(pane)) = (&host.tmux_socket, &host.tmux_pane) {
            let is_id = pane.strip_prefix('%').is_some_and(|n| n.parse::<u32>().is_ok());
            return (is_id && socket.starts_with('/')).then(|| Self::Tmux {
                socket: socket.clone(),
                pane: pane.clone(),
            });
        }
        let block = host.rex_block.as_ref()?;
        let is_id = block
            .strip_prefix("block:")
            .is_some_and(|id| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
        is_id.then(|| Self::Rex { block: block.clone() })
    }
}

/// The newest texts Herdall knows of a conversation, to find it again on a screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastTexts {
    pub prompt: Option<String>,
    pub answer: Option<String>,
}

/// Puts `text` into the agent's input box and presses Enter. Blocking. Ok means only that Enter was
/// pressed; the agent's prompt hook is the proof.
pub fn paste(
    pane: &Pane,
    process: ProcessIdentity,
    home: &Path,
    last: &LastTexts,
    text: &str,
) -> Result<()> {
    let deadline = SystemTime::now() + PASTE_WITHIN;
    let opened: Result<Box<dyn Terminal>> = match pane {
        Pane::Tmux { socket, pane } => Ok(Box::new(Tmux::new(socket, pane))),
        Pane::Rex { block } => Rex::new(home, block).map(|rex| Box::new(rex) as _),
    };
    match opened {
        Ok(terminal) => paste_into(terminal.as_ref(), process, last, text, deadline),
        Err(e) => out_of_reach(e),
    }
}

/// The terminal program itself failed, and nothing was typed yet.
fn out_of_reach<T>(error: anyhow::Error) -> Result<T> {
    tracing::debug!("terminal: {error:#}");
    not_listening()
}

fn paste_into(
    terminal: &dyn Terminal,
    process: ProcessIdentity,
    last: &LastTexts,
    text: &str,
    deadline: SystemTime,
) -> Result<()> {
    let is_late = || SystemTime::now() > deadline;
    let is_in_front = || -> Result<bool> {
        Ok(crate::emit::process_start_time(process.pid) == Some(process.start_time_usec)
            && terminal.is_in_front(process.pid)?)
    };
    match is_in_front().and_then(|is_front| Ok((is_front, terminal.screen()?))) {
        Ok((true, screen)) if !screen.has_empty_box() => {
            return refused("its input box is not empty, or a question is open")
        }
        Ok((true, screen)) if !screen.shows(last) => {
            return refused("its window does not show this conversation")
        }
        Ok((true, _)) if is_late() => return refused("its terminal took too long"),
        Ok((true, _)) => {}
        Ok((false, _)) => return not_listening(),
        Err(e) => return out_of_reach(e),
    }
    let arrived = || -> Result<bool> {
        terminal.paste(text)?;
        for _ in 0..LOOKS_AFTER_PASTE {
            std::thread::sleep(LOOK_EVERY);
            if terminal.screen()?.box_ends_with(text) {
                return is_in_front();
            }
        }
        Ok(false)
    };
    if !arrived().unwrap_or(false) {
        return refused("the text did not arrive in its input box");
    }
    if is_late() {
        return refused("its terminal took too long");
    }
    terminal.press_enter().or_else(|_| unconfirmed())
}

trait Terminal {
    /// The process has the pane's keyboard, and the pane takes a bracketed paste.
    fn is_in_front(&self, pid: u32) -> Result<bool>;
    fn screen(&self) -> Result<Screen>;
    fn paste(&self, text: &str) -> Result<()>;
    fn press_enter(&self) -> Result<()>;
}

struct Screen {
    rows: Vec<String>,
    cursor_row: usize,
    cursor_column: usize,
}

impl Screen {
    /// The cursor stands right behind a prompt mark that has nothing but a frame before it.
    fn has_empty_box(&self) -> bool {
        let Some(row) = self.rows.get(self.cursor_row) else {
            return false;
        };
        let before: String = row.chars().take(self.cursor_column).collect();
        // tmux cuts the blanks at the end of a row.
        let missing = self.cursor_column - before.chars().count();
        let before = before + &" ".repeat(missing);
        static MARK: OnceLock<Regex> = OnceLock::new();
        MARK.get_or_init(|| Regex::new(r"^[\s│┃]*[>❯] $").expect("valid mark"))
            .is_match(&before)
    }

    /// The end of the conversation's last answer stands on the screen. Only letters and digits
    /// count: Markdown signs, frames and line breaks differ between the text and its drawing.
    ///
    /// "Would you like me to proceed?" ends many conversations, so a part of an answer has to be
    /// long, and a short answer needs the user's message with it.
    fn shows(&self, last: &LastTexts) -> bool {
        let letters = |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).collect() };
        // Grok writes the time at the end of a message's first row.
        static CLOCK: OnceLock<Regex> = OnceLock::new();
        let clock = CLOCK.get_or_init(|| Regex::new(r"\s\d{1,2}:\d\d(?: [AP]M)?[\s│┃█]*$").expect("valid clock"));
        let as_drawn: String = self.rows.iter().map(|r| letters(r)).collect();
        let no_clock: String = self.rows.iter().map(|r| letters(&clock.replace(r, ""))).collect();
        let is_shown = |part: &str| !part.is_empty() && (as_drawn.contains(part) || no_clock.contains(part));
        let count = |s: &str| s.chars().count();

        let answer = last.answer.as_deref().unwrap_or_default();
        let whole = letters(answer);
        if is_shown(&whole) && count(&whole) >= WHOLE_ANSWER_LETTERS {
            return true;
        }
        let lines: HashSet<String> = answer.lines().rev().take(LAST_LINES).map(letters).collect();
        let found: usize = lines.iter().filter(|l| is_shown(l)).map(|l| count(l)).sum();
        let prompt = letters(last.prompt.as_deref().unwrap_or_default());
        let prompt_end: String = prompt.chars().skip(count(&prompt).saturating_sub(TAIL_CHARS)).collect();
        found >= PART_OF_ANSWER_LETTERS || (is_shown(&whole) && is_shown(&prompt_end))
    }

    /// The box was empty before the paste, so it holds only our text when that text's end stands
    /// before the cursor and nothing behind it.
    fn box_ends_with(&self, text: &str) -> bool {
        if self.cursor_row >= self.rows.len() {
            return false;
        }
        let bare = |row: &str| -> String {
            row.trim_matches(|c: char| c.is_whitespace() || matches!(c, '│' | '┃' | '█'))
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect()
        };
        // A full row leaves the cursor on the next, empty one.
        let first = self.cursor_row.saturating_sub(TAIL_CHARS);
        let shown: String = self.rows[first..=self.cursor_row].iter().map(|r| bare(r)).collect();
        static COLLAPSED: OnceLock<Regex> = OnceLock::new();
        let is_collapsed = COLLAPSED
            .get_or_init(|| Regex::new(r"[>❯]\[Pasted[^\[\]]*\]$").expect("valid label"))
            .is_match(&shown);
        if is_collapsed {
            return true;
        }
        let all: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        if all.len() > TAIL_CHARS {
            let tail: String = all[all.len() - TAIL_CHARS..].iter().collect();
            return shown.ends_with(&tail);
        }
        let all: String = all.into_iter().collect();
        ['>', '❯'].iter().any(|mark| shown.ends_with(&format!("{mark}{all}")))
    }
}

struct Tmux {
    socket: String,
    pane: String,
}

impl Tmux {
    fn new(socket: &str, pane: &str) -> Self {
        Self {
            socket: socket.into(),
            pane: pane.into(),
        }
    }

    fn run(&self, args: &[&str], stdin: Option<&str>) -> Result<String> {
        let mut command = Command::new(crate::handoff::resolve_cli_program("tmux"));
        command.args(["-S", &self.socket]).args(args);
        output(command, stdin)
    }
}

impl Terminal for Tmux {
    fn is_in_front(&self, pid: u32) -> Result<bool> {
        let pane = self.run(
            &[
                "display-message",
                "-p",
                "-t",
                &self.pane,
                "#{pane_tty} #{bracket_paste_flag} #{pane_in_mode} #{pane_dead}",
            ],
            None,
        )?;
        let pane: Vec<&str> = pane.split_whitespace().collect();
        let Some(process) = ps(pid, "tty=,pgid=,tpgid=") else {
            return Ok(false);
        };
        let process: Vec<&str> = process.split_whitespace().collect();
        Ok(match (pane.as_slice(), process.as_slice()) {
            ([tty, takes_paste, in_mode, dead], [own_tty, group, front]) => {
                tty.strip_prefix("/dev/") == Some(*own_tty)
                    && group == front
                    && (*takes_paste, *in_mode, *dead) == ("1", "0", "0")
            }
            _ => false,
        })
    }

    fn screen(&self) -> Result<Screen> {
        // One call for both, so the cursor belongs to these rows.
        let out = self.run(
            &[
                "display-message",
                "-p",
                "-t",
                &self.pane,
                "#{cursor_y} #{cursor_x}",
                ";",
                "capture-pane",
                "-p",
                "-t",
                &self.pane,
            ],
            None,
        )?;
        let mut rows = out.lines().map(str::to_string);
        let cursor = rows.next().unwrap_or_default();
        let (row, column) = cursor.split_once(' ').context("tmux shows no cursor")?;
        Ok(Screen {
            cursor_row: row.parse()?,
            cursor_column: column.parse()?,
            rows: rows.collect(),
        })
    }

    fn paste(&self, text: &str) -> Result<()> {
        // Its own name: two replies at once must not take each other's text.
        let buffer = format!("herdall-{}", super::new_message_id());
        self.run(&["load-buffer", "-b", &buffer, "-"], Some(text))?;
        let pasted = self.run(&["paste-buffer", "-p", "-r", "-d", "-b", &buffer, "-t", &self.pane], None);
        if pasted.is_err() {
            let _ = self.run(&["delete-buffer", "-b", &buffer], None);
        }
        pasted.map(|_| ())
    }

    fn press_enter(&self) -> Result<()> {
        self.run(&["send-keys", "-t", &self.pane, "Enter"], None)?;
        Ok(())
    }
}

/// Rex 1.0: `block call` reads the terminal, `block.event` pastes with the paste marks.
struct Rex {
    program: PathBuf,
    block: String,
    session: String,
}

impl Rex {
    fn new(home: &Path, block: &str) -> Result<Self> {
        let program = home.join(
            "Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex",
        );
        if !program.is_file() {
            return not_listening();
        }
        let mut rex = Self {
            program,
            block: block.into(),
            session: String::new(),
        };
        rex.session = rex.session_of_block()?;
        Ok(rex)
    }

    fn run(&self, args: &[&str], stdin: Option<&str>) -> Result<String> {
        let mut command = Command::new(&self.program);
        command.args(["--autostart=false", "--timeout=3s"]).args(args);
        output(command, stdin)
    }

    fn session_of_block(&self) -> Result<String> {
        let info: Value =
            serde_json::from_str(&self.run(&["block", "inspect", "-s", &self.block, &self.block, "--json"], None)?)?;
        find_string(&info, "session_id")
            .filter(|s| s.starts_with("session:"))
            .context("Rex does not name the block's session")
    }

    fn call(&self, method: &str, args: Value) -> Result<Value> {
        let out = self.run(
            &["block", "call", "-s", &self.session, "-b", &self.block, method, &args.to_string()],
            None,
        )?;
        Ok(serde_json::from_str(&out)?)
    }
}

impl Terminal for Rex {
    fn is_in_front(&self, pid: u32) -> Result<bool> {
        let process = self.call("process", json!({}))?;
        let front = process["foreground"]["pid"].as_u64();
        // Gemini starts itself again as a child; both are one process group.
        let group = |pid: u32| ps(pid, "pgid=");
        let is_front = front.is_some_and(|f| f == u64::from(pid) || group(f as u32) == group(pid));
        let modes = self.call("modes", json!({}))?;
        let takes_paste = modes["modes"].as_array().is_some_and(|m| {
            m.iter().any(|m| m["name"] == "bracketed_paste" && m["set"] == true)
        });
        Ok(is_front && takes_paste)
    }

    fn screen(&self) -> Result<Screen> {
        let size = self.call("size", json!({}))?;
        let height = size["rows"].as_u64().context("Rex shows no size")? as usize;
        let drawn = self.call("format", json!({"format": "vt", "extra_cursor": true}))?;
        rex_screen(drawn["content"].as_str().unwrap_or_default(), height).context("Rex shows no cursor")
    }

    fn paste(&self, text: &str) -> Result<()> {
        let event = json!({
            "session_id": self.session,
            "block_id": self.block,
            "event": {"type": "paste", "payload": {"text": text}}
        });
        self.run(
            &["api", "call", "-s", &self.session, "block.event", "-"],
            Some(&event.to_string()),
        )?;
        Ok(())
    }

    fn press_enter(&self) -> Result<()> {
        self.run(&["send-key", "-s", &self.session, "-b", &self.block, "enter"], None)?;
        Ok(())
    }
}

/// Rex draws the scrollback and the whole screen, then puts the cursor to its place on the screen.
fn rex_screen(drawn: &str, height: usize) -> Option<Screen> {
    static CURSOR: OnceLock<Regex> = OnceLock::new();
    static FORWARD: OnceLock<Regex> = OnceLock::new();
    static OTHER: OnceLock<Regex> = OnceLock::new();
    let cursor = CURSOR
        .get_or_init(|| Regex::new(r"\x1b\[(\d+);(\d+)H$").expect("valid cursor"))
        .captures(drawn)?;
    let place = |i: usize| cursor[i].parse::<usize>().ok()?.checked_sub(1);
    let drawn = &drawn[..cursor.get(0)?.start()];
    let drawn = FORWARD
        .get_or_init(|| Regex::new(r"\x1b\[(\d*)C").expect("valid move"))
        .replace_all(drawn, |c: &regex::Captures| " ".repeat(c[1].parse().unwrap_or(1).min(1_000)));
    let drawn = OTHER
        .get_or_init(|| {
            Regex::new(r"\x1b\[[0-9;:?<=>]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[()][A-Z0-9]")
                .expect("valid sequences")
        })
        .replace_all(&drawn, "");
    let rows: Vec<&str> = drawn.split("\r\n").collect();
    let above = rows.len().checked_sub(height)?;
    Some(Screen {
        cursor_row: place(1)?,
        cursor_column: place(2)?,
        rows: rows[above..].iter().map(|r| r.to_string()).collect(),
    })
}

fn find_string(value: &Value, key: &str) -> Option<String> {
    match value {
        Value::Object(map) => match map.get(key) {
            Some(Value::String(s)) => Some(s.clone()),
            _ => map.values().find_map(|v| find_string(v, key)),
        },
        Value::Array(items) => items.iter().find_map(|v| find_string(v, key)),
        _ => None,
    }
}

fn output(mut command: Command, stdin: Option<&str>) -> Result<String> {
    let mut child = command
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
        });
        rx
    };
    let stdout = read(child.stdout.take().map(|p| Box::new(p) as _));
    let stderr = read(child.stderr.take().map(|p| Box::new(p) as _));
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let text = text.to_string();
        std::thread::spawn(move || pipe.write_all(text.as_bytes()));
    }
    let Ok(said) = stdout.recv_timeout(COMMAND_TIMEOUT) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(anyhow!("the terminal program does not answer"));
    };
    if !child.wait()?.success() {
        let why = stderr.recv_timeout(COMMAND_TIMEOUT).unwrap_or_default();
        return Err(anyhow!("{}", why.trim()));
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(rows: &[&str], cursor: (usize, usize)) -> Screen {
        Screen {
            rows: rows.iter().map(|r| r.to_string()).collect(),
            cursor_row: cursor.0,
            cursor_column: cursor.1,
        }
    }

    #[test]
    fn an_empty_box_is_told_from_a_draft_and_a_question() {
        for (row, column, empty) in [
            (" >   Type your message or @path/to/file", 3, true),
            (">", 2, true),
            ("  │ ❯                                 │", 6, true),
            (" > yarım taslak", 15, false),
            ("  │ ❯ yarım taslak                    │", 18, false),
            ("> 1. Yes, run command", 21, false),
            ("some output", 0, false),
        ] {
            assert_eq!(screen(&[row], (0, column)).has_empty_box(), empty, "{row}");
        }
        assert!(!screen(&[], (3, 2)).has_empty_box());
    }

    #[test]
    fn a_pane_that_shows_another_conversation_is_told_apart() {
        let last = |prompt: &str, answer: &str| LastTexts {
            prompt: Some(prompt.into()),
            answer: Some(answer.into()),
        };
        let shown = screen(
            &["  > evet", "  ✦ Eski dosyaları buldum:", "    │ a.rs │ b.rs │", "  Hepsini **siler", "  miyim**, onaylıyor musun?", "", "> "],
            (6, 2),
        );
        let answer = "Uzun cevap.\n\nEski dosyaları buldum:\n\n[bak](http://x.y/z)\n\nHepsini siler miyim, onaylıyor musun?";
        // Parts that are drawn differently do not matter while enough of it is there.
        assert!(!shown.shows(&last("evet", answer)));
        let long = screen(&["Dün başlattığım temizlikte üç eski dosya daha buldum.", "Hepsini siler miyim, onaylıyor musun?", "> "], (2, 2));
        assert!(long.shows(&last("x", "[bak](http://x.y/z)\nDün başlattığım **temizlikte** üç eski dosya daha buldum.\n\nHepsini siler miyim, onaylıyor musun?")));
        // The same closing words in another conversation of this window prove nothing.
        let other = screen(&["> devam", "I will drop the production database.", "Files changed:", "Would you like me to proceed?", "> "], (4, 2));
        assert!(!other.shows(&last("devam", "I will rename the helper function.\n\nFiles changed:\n\nWould you like me to proceed?")));
        let time = ["> when does it run?", "  The next backup is scheduled for 14:30", "> "];
        assert!(screen(&time, (2, 2)).shows(&last("when does it run?", "The next backup is scheduled for 14:30")));
        assert!(!shown.shows(&last("evet", "Veritabanını taşıdım, devam edeyim mi?")));
        assert!(!shown.shows(&last("evet", "Tamam.")));
        assert!(screen(&["> evet", "Tamam.", "> "], (2, 2)).shows(&last("evet", "Tamam.")));
        assert!(!screen(&["> evet", "> "], (1, 2)).shows(&last("evet", "")));
        assert!(!shown.shows(&LastTexts::default()));
        let grok = ["     Hepsini sileyim mi, yoksa yalnız eski        6:28 AM │", "     olanları mı?", "  ❯ "];
        assert!(screen(&grok, (2, 4)).shows(&last("x", "Hepsini sileyim mi, yoksa yalnız eski olanları mı?")));
    }

    /// A pane whose agent shows `rows` and an empty box, and takes every paste.
    struct Fake {
        rows: Vec<String>,
        pasted: std::cell::RefCell<String>,
        entered: std::cell::Cell<bool>,
    }

    impl Terminal for Fake {
        fn is_in_front(&self, _: u32) -> Result<bool> {
            Ok(true)
        }
        fn screen(&self) -> Result<Screen> {
            let mut rows = self.rows.clone();
            rows.push(format!("> {}", self.pasted.borrow()));
            let row = rows.len() - 1;
            let column = rows[row].chars().count();
            Ok(Screen { rows, cursor_row: row, cursor_column: column })
        }
        fn paste(&self, text: &str) -> Result<()> {
            self.pasted.replace(text.into());
            Ok(())
        }
        fn press_enter(&self) -> Result<()> {
            self.entered.set(true);
            Ok(())
        }
    }

    #[test]
    fn nothing_is_typed_into_another_conversation_or_after_the_time_is_over() {
        let pid = std::process::id();
        let me = ProcessIdentity { pid, start_time_usec: crate::emit::process_start_time(pid).unwrap() };
        let last = LastTexts { prompt: None, answer: Some("Bu üç dosyanın hepsini şimdi siler miyim?".into()) };
        let soon = SystemTime::now() + Duration::from_secs(60);
        let past = SystemTime::now() - Duration::from_secs(1);
        for (row, deadline, is_sent) in [
            ("Bu üç dosyanın hepsini şimdi siler miyim?", soon, true),
            ("Yeni konuşma", soon, false),
            ("Bu üç dosyanın hepsini şimdi siler miyim?", past, false),
        ] {
            let pane = Fake { rows: vec![row.into()], pasted: Default::default(), entered: Default::default() };
            let result = paste_into(&pane, me, &last, "Onaylıyorum", deadline);
            assert_eq!((result.is_ok(), pane.entered.get()), (is_sent, is_sent), "{row}");
            assert_eq!(pane.pasted.borrow().is_empty(), !is_sent, "{row}");
        }
    }

    #[test]
    fn enter_is_pressed_only_when_the_message_stands_alone_in_the_box() {
        let short = "Onaylıyorum\n\nikinci \"q\" 🎉";
        let boxed = ["  │ ❯ Onaylıyorum      │", "  │                    │", "  │   ikinci \"q\" 🎉   │"];
        assert!(screen(&boxed, (2, 17)).box_ends_with(short));
        // A draft before or behind it, a question instead of a box, or only a part of it.
        assert!(!screen(&["> taslak Onaylıyorum"], (0, 20)).box_ends_with("Onaylıyorum"));
        assert!(!screen(&["> Onaylıyorumtaslak"], (0, 13)).box_ends_with("Onaylıyorum"));
        assert!(!screen(&["> 1. Yes, run command", "  2. No"], (0, 2)).box_ends_with("Onaylıyorum"));
        assert!(!screen(&["> Onaylı"], (0, 8)).box_ends_with("Onaylıyorum"));

        let long = format!("{}Son cümle burada bitiyor, tamam mı?", "Uzun bir metin. ".repeat(80));
        let scrolled = ["  │   metin. Uzun bir metin. Son cümle █ │", "  │   burada bitiyor, tamam mı?        █ │"];
        assert!(screen(&scrolled, (1, 33)).box_ends_with(&long));
        for label in ["> [Pasted Text: 30 lines]", "> [Pasted text #1 +30 lines]", "  │ ❯ [Pasted: 30 lines]   │"] {
            assert!(screen(&[label], (0, 26)).box_ends_with(&long), "{label}");
        }
        assert!(!screen(&["> - son sat[Pasted Text: 30 lines]"], (0, 34)).box_ends_with(&long));
    }

    #[test]
    fn rex_drawings_become_rows_and_a_cursor() {
        let drawn = "old\x1b[0m\r\n\x1b[2mold 2\r\n\x1b[38;2;1;2;3m >\x1b[0m\x1b[3CType your message\r\n\r\n\x1b[1;4H";
        let s = rex_screen(drawn, 3).unwrap();
        assert_eq!(s.rows, [" >   Type your message", "", ""]);
        assert!(s.has_empty_box());
        assert!(rex_screen("no cursor", 1).is_none());
    }

    #[test]
    fn a_pane_needs_a_real_address() {
        let tmux = |socket: &str, pane: &str| SessionHost {
            tmux_socket: Some(socket.into()),
            tmux_pane: Some(pane.into()),
            rex_block: Some("block:01a2b034-b63b-739d-b994-71614a8c7466".into()),
            ..Default::default()
        };
        assert!(matches!(Pane::of(&tmux("/tmp/s", "%3")), Some(Pane::Tmux { .. })));
        assert_eq!(Pane::of(&tmux("/tmp/s", "-t %3")), None);
        let rex = SessionHost { tmux_pane: None, ..tmux("/tmp/s", "") };
        assert!(matches!(Pane::of(&rex), Some(Pane::Rex { .. })));
        assert_eq!(Pane::of(&SessionHost { rex_block: Some("logs".into()), ..Default::default() }), None);
    }

    #[test]
    fn a_terminal_program_that_hangs_is_given_up() {
        let mut slow = Command::new("/bin/sleep");
        slow.arg("30");
        let begun = std::time::Instant::now();
        assert!(output(slow, None).is_err());
        assert!(begun.elapsed() < Duration::from_secs(10));
        let mut echo = Command::new("/bin/cat");
        echo.arg("-");
        let long = "ğ".repeat(100_000);
        assert_eq!(output(echo, Some(&long)).unwrap(), long);
    }
}
