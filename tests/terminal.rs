//! Runs the real program in a pretend terminal (made by `script`), and types at it.
#![cfg(unix)]
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

const ARCADE: &str = env!("CARGO_BIN_EXE_console-arcade");

/// A home folder of its own for each test, so your high scores are safe.
fn home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("console-arcade-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs a shell command in a w x h terminal. Once the first frame is on the screen, types one piece of `keys` every 0.2 seconds.
/// What came out on the screen, with "exit N" as the last line.
fn terminal(name: &str, (w, h): (u32, u32), env: &[(&str, &str)], cmd: &str, keys: &[&str]) -> String {
    let cmd = format!("stty cols {w} rows {h}; {cmd}; echo \"exit $?\"");
    let mut script = Command::new("script");
    if cfg!(target_os = "macos") { script.args(["-q", "/dev/null", "/bin/sh", "-c", &cmd]); } else { script.args(["-qc", &cmd, "/dev/null"]); }
    let home = home(name);
    script.env("HOME", &home).env("NO_SOUND", "1").env("TERM", "xterm-256color").env("ARCADE", ARCADE).env_remove("NO_COLOR").env_remove("COLORTERM");
    for (k, v) in env { script.env(k, v); }
    let mut child = script.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the script command");
    let mut stdin = child.stdin.take().unwrap();
    let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
    let (on_screen, ready) = std::sync::mpsc::channel();
    let typist = std::thread::spawn(move || {
        let _ = ready.recv(); // earlier, the terminal itself would take a Ctrl-C
        for k in keys {
            if stdin.write_all(k.as_bytes()).and_then(|_| stdin.flush()).is_err() { return; } // it has quit
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    let (mut stdout, mut out, mut buf) = (child.stdout.take().unwrap(), vec![], [0; 4096]);
    while let Ok(n @ 1..) = stdout.read(&mut buf) {
        out.extend(&buf[..n]);
        if String::from_utf8_lossy(&out[..out.len().min(9999)]).contains("\x1b[H") { let _ = on_screen.send(()); }
    }
    drop(on_screen);
    child.wait().unwrap();
    typist.join().unwrap();
    let _ = std::fs::remove_dir_all(home);
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn menu_to_game_and_back() {
    let out = terminal("menu", (80, 24), &[], "$ARCADE", &["x", "\x1b[A", "s", "w", "\x1b[B", " ", "x", " ", "\x1b[C", " ", "p", "p", "q", "y", "q", "q"]);
    for want in ["METEORS", "CRYPT", "HIGH SCORES", "none yet", "press SPACE to start", "P A U S E D", "QUIT THIS GAME?"] { assert!(out.contains(want), "no {want:?}"); }
    assert!(out.contains("\x1b[38;5;"), "256 colours");
    assert!(out.contains("\x1b[?1049h") && out.contains("\x1b[?1049l") && out.contains("\x1b[?25h"), "the screen is put back as it was");
    assert!(out.trim_end().ends_with("exit 0"));
}

#[test]
fn the_most_played_game_is_on_top() {
    let out = terminal("plays", (80, 24), &[], "$ARCADE", &["s", "s", " ", " ", "q", "y", "q", "q"]);
    let menus: Vec<&str> = out.split("\x1b[H").filter(|f| f.contains("SENTINEL") && f.contains("BURROW")).collect();
    let above = |f: &str| f.find("BURROW") < f.find("SENTINEL");
    let last = menus[menus.len() - 1];
    assert!(!above(menus[0]) && above(last) && last.contains("> BURROW"), "{last}");
}

#[test]
fn ctrl_c_quits_from_anywhere() {
    for keys in [&["\x03"][..], &[" ", "\x03"], &[" ", " ", "\x03"]] {
        assert!(terminal("ctrl_c", (80, 24), &[], "$ARCADE", keys).trim_end().ends_with("exit 0"), "{keys:?}");
    }
}

#[test]
fn follows_the_window_size() {
    let small = terminal("small", (40, 10), &[], "$ARCADE", &["x", "q"]);
    assert!(small.contains("Window too small") && small.contains("now 40x10") && small.trim_end().ends_with("exit 0"));
    // it grows while a game is on
    let grow = terminal("grow", (80, 24), &[], "(sleep 1.5; stty cols 100 rows 30 < /dev/tty) & $ARCADE", &[" ", " ", " ", " ", " ", " ", " ", " ", " ", " ", " ", " ", " ", " ", "\x03"]);
    let rows = |s: &str| s.split("\x1b[H").map(|frame| frame.matches("\r\n").count()).max().unwrap();
    assert!(rows(&grow) >= 29, "frames of 30 rows: {}", rows(&grow));
}

#[test]
fn picks_the_colours_the_terminal_has() {
    // tput gone, but stty still there
    let bin = home("bin");
    let stty = String::from_utf8(Command::new("sh").args(["-c", "command -v stty"]).output().unwrap().stdout).unwrap();
    std::os::unix::fs::symlink(stty.trim(), bin.join("stty")).unwrap();
    let no_tput = format!("PATH={} $ARCADE", bin.display());
    let (c256, c16) = ("\x1b[38;5;", "\x1b[90m");
    for (name, env, cmd, has, has_not) in [
        ("no_color", ("NO_COLOR", "1"), "$ARCADE", "CRYPT", "\x1b[38;5;"),
        ("truecolor", ("COLORTERM", "truecolor"), "$ARCADE", c256, c16),
        ("16", ("TERM", "xterm-16color"), "$ARCADE", c16, c256),
        ("mono", ("TERM", "vt100"), "$ARCADE", "CRYPT", "\x1b[90m"),
        ("guess256", ("TERM", "xterm-256color"), &no_tput, c256, c16),
        ("guess16", ("TERM", "xterm"), &no_tput, c16, c256),
    ] {
        let out = terminal(name, (80, 24), &[env], cmd, &["q"]);
        assert!(out.contains(has) && !out.contains(has_not) && out.trim_end().ends_with("exit 0"), "{name}");
    }
    for cmd in ["$ARCADE", &no_tput] {
        let out = terminal("dumb", (80, 24), &[("TERM", "dumb")], cmd, &[]);
        assert!(out.contains("can't move the cursor") && out.trim_end().ends_with("exit 1"), "{out}");
    }
    let _ = std::fs::remove_dir_all(bin);
}

#[test]
fn needs_a_terminal() {
    let Output { status, stderr, .. } = Command::new(ARCADE).stdin(Stdio::null()).output().unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(String::from_utf8_lossy(&stderr).contains("needs a terminal"));
}
