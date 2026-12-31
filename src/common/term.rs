//! Terminal setup: capability check, raw mode, window size, keyboard thread.
//! Raw mode via `stty`, capabilities via `tput`. macOS/Linux only.
use std::io::{IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};

/// A key press. Terminals send no key-release events, so games see presses
/// (and the keyboard's auto-repeat while a key is held).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key { Up, Down, Left, Right, Char(u8) }

impl Key {
    /// W A S D as the arrows. Not done in parse_keys: typing initials needs the letters.
    /// Capital A and D stay letters: Crypt strafes with them (and with Shift+arrows).
    pub fn wasd(self) -> Key {
        match self {
            Key::Char(b'w' | b'W') => Key::Up,
            Key::Char(b'a') => Key::Left,
            Key::Char(b's' | b'S') => Key::Down,
            Key::Char(b'd') => Key::Right,
            k => k,
        }
    }
}

pub fn stty(args: &[&str]) -> String {
    let out = Command::new("stty").args(args).stdin(Stdio::inherit()).output().expect("stty failed");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Raw mode + alternate screen while alive; restores the terminal when dropped (also on panic).
pub struct Term(String);

impl Term {
    pub fn enter() -> Term {
        let t = Term(stty(&["-g"]));
        stty(&["raw", "-echo"]);
        print!("\x1b[?1049h\x1b[?25l\x1b[2J");
        let _ = std::io::stdout().flush();
        t
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        stty(&[self.0.as_str()]);
        print!("\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = std::io::stdout().flush();
    }
}

/// (columns, rows); 0 or unreadable falls back to 80x24.
pub fn size() -> (usize, usize) {
    let size = stty(&["size"]);
    let mut it = size.split_whitespace().filter_map(|n| n.parse::<usize>().ok()).filter(|&n| n > 0);
    let (rows, cols) = (it.next().unwrap_or(24), it.next().unwrap_or(80));
    (cols, rows)
}

/// Checks the terminal can run the games. Ok = how many colours to use (256, 16 or 0).
pub fn check() -> Result<u16, String> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err("Console Arcade needs a terminal. Run it directly, without a pipe or a redirect.".into());
    }
    let term = std::env::var("TERM").unwrap_or_default();
    // terminfo knows what TERM can do; `tput` reads it (ncurses, on macOS and Linux)
    let tput = |args: &[&str]| Command::new("tput").args(args).output().ok();
    let can_move_cursor = match tput(&["cup", "0", "0"]) {
        Some(out) => out.status.success(),
        None => !term.is_empty() && term != "dumb", // no tput: best guess from TERM
    };
    if !can_move_cursor {
        return Err(format!("Your terminal type (TERM={:?}) can't move the cursor, so the games can't draw.\nTry: TERM=xterm-256color cargo run --release", term));
    }
    if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) { return Ok(0); } // no-color.org
    if matches!(std::env::var("COLORTERM").as_deref(), Ok("truecolor" | "24bit")) { return Ok(256); }
    let n = tput(&["colors"]).and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<i32>().ok());
    Ok(match n {
        Some(n) if n >= 256 => 256,
        Some(n) if n >= 8 => 16,
        Some(_) => 0,
        None => if term.contains("256") { 256 } else { 16 },
    })
}

/// Reads the keyboard on its own thread. Arrows become Key::Up..Right, every other byte Key::Char.
pub fn spawn_input() -> Receiver<Key> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin();
        let mut buf = [0u8; 64];
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 { break; }
            for k in parse_keys(&buf[..n]) {
                if tx.send(k).is_err() { return; }
            }
        }
    });
    rx
}

fn parse_keys(buf: &[u8]) -> Vec<Key> {
    let mut keys = vec![];
    let mut i = 0;
    while i < buf.len() {
        if buf[i] == 0x1b && i + 2 < buf.len() && (buf[i + 1] == b'[' || buf[i + 1] == b'O') {
            // ESC [ params final: params like "1;2" carry the modifier (2 = Shift)
            let start = i + 2;
            i = start;
            while i + 1 < buf.len() && (buf[i].is_ascii_digit() || buf[i] == b';') { i += 1; }
            let shift = buf[start..i].ends_with(b";2");
            match (buf[i], shift) {
                (b'A', _) => keys.push(Key::Up),
                (b'B', _) => keys.push(Key::Down),
                (b'C', false) => keys.push(Key::Right),
                (b'D', false) => keys.push(Key::Left),
                // ponytail: Shift+Left/Right come in as the letters A/D, so they strafe like Crypt's capital A/D
                (b'C', true) => keys.push(Key::Char(b'D')),
                (b'D', true) => keys.push(Key::Char(b'A')),
                _ => {}
            }
        } else if buf[i] != 0x1b {
            keys.push(Key::Char(buf[i]));
        }
        i += 1;
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_and_letters() {
        assert_eq!(parse_keys(b"\x1b[A \x1bOCq"), vec![Key::Up, Key::Char(b' '), Key::Right, Key::Char(b'q')]);
    }

    #[test]
    fn wasd_is_arrows() {
        let keys: Vec<Key> = parse_keys(b"wasdWSADx").into_iter().map(Key::wasd).collect();
        assert_eq!(keys, vec![Key::Up, Key::Left, Key::Down, Key::Right, Key::Up, Key::Down,
            Key::Char(b'A'), Key::Char(b'D'), Key::Char(b'x')]);
    }

    #[test]
    fn shift_arrows() {
        assert_eq!(parse_keys(b"\x1b[1;2D\x1b[1;2C\x1b[1;2Aq"),
            vec![Key::Char(b'A'), Key::Char(b'D'), Key::Up, Key::Char(b'q')]);
    }

    #[test]
    fn other_arrows_and_keys_we_do_not_use() {
        assert_eq!(parse_keys(b"\x1b[D\x1b[B\x1b[H\x1bx"), vec![Key::Left, Key::Down, Key::Char(b'x')]);
    }
}
