//! Runs one game: its title screen, play, pause, game over, high score initials.
//! Games only implement the `Game` trait; everything around play lives here.
use super::audio::{self, Audio, Sfx};
use super::scores::{self, Table};
use super::screen::*;
use super::term::{self, Key};
use std::io::Write;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

pub const MIN_W: usize = 60;
pub const MIN_H: usize = 20;
const FRAME: Duration = Duration::from_millis(33); // ~30 frames a second

/// One game. The shell calls key() for each key press (never p, q or Ctrl-C: the shell
/// owns those), then update() and draw() once per frame, ~30 times a second.
pub trait Game {
    /// A key press during play. Arrows (and W A S D) are Key::Up..Right; space is Key::Char(b' ').
    fn key(&mut self, k: Key);
    /// Advance one frame. Push sounds to `sfx`. Keep animating (explosions) after over().
    fn update(&mut self, sfx: &mut Vec<Sfx>);
    /// Draw the whole frame. Row 0 is the game's HUD (show score and `hi`).
    fn draw(&self, scr: &mut Screen, hi: u32);
    /// The window changed size (never below MIN_W x MIN_H). Keep the game going.
    fn resize(&mut self, w: usize, h: usize);
    fn score(&self) -> u32;
    /// True once the last life is gone.
    fn over(&self) -> bool;
}

/// What the arcade menu and the title screen need to know about a game.
pub struct Info {
    /// Short lowercase name; also the high score file name.
    pub id: &'static str,
    pub name: &'static str,
    /// Big title letters (all rows the same width, at most MIN_W - 4 wide). See screen::big_text.
    pub logo: fn() -> Vec<String>,
    /// One line under the logo, e.g. "save the humanoids from the landers".
    pub tagline: &'static str,
    /// The game's keys on one line (at most MIN_W wide), e.g. "arrows move   space fire".
    pub help: &'static str,
    /// Each key and what it does, for the pause screen: at most 11.
    pub keys: &'static [(&'static str, &'static str)],
    /// Starts a new game for a w x h screen.
    pub make: fn(w: usize, h: usize, seed: u64) -> Box<dyn Game>,
}

/// The terminal, keyboard, sound and frame clock, shared by the menu and every game.
pub struct Ctx {
    rx: Receiver<Key>,
    audio: Option<Audio>,
    colors: u16,
    size: fn() -> (usize, usize),
    win: (usize, usize), // the window, as last seen
    out: Box<dyn Write + Send>,
    start: Instant,
    pub tick: u64,
    pub scr: Screen,
}

impl Ctx {
    pub fn new(rx: Receiver<Key>, audio: Option<Audio>, colors: u16) -> Ctx {
        let (w, h) = term::size();
        Ctx { rx, audio, colors, size: term::size, win: (w, h), out: Box::new(std::io::stdout()), start: Instant::now(), tick: 0, scr: Screen::new(w.max(MIN_W), h.max(MIN_H)) }
    }

    /// Starts a frame: follows window resizes, and returns this frame's keys.
    /// None = Ctrl-C (or q while the window is too small): leave the program.
    pub fn frame(&mut self) -> Option<Vec<Key>> {
        self.start = Instant::now();
        self.tick += 1;
        loop {
            // ponytail: polls `stty size` 3 times a second instead of catching SIGWINCH (std has no signal API)
            if self.tick % 10 == 1 { self.win = (self.size)(); }
            let (w, h) = self.win;
            if w >= MIN_W && h >= MIN_H {
                if (w, h) != (self.scr.w, self.scr.h) {
                    self.scr = Screen::new(w, h);
                    let _ = self.out.write_all(b"\x1b[0m\x1b[2J");
                }
                break;
            }
            // too small to play: say so, and wait
            let _ = write!(self.out, "\x1b[H\x1b[0m\x1b[2JWindow too small.\r\nMake it at least {}x{} (now {}x{}).\r\nq = quit", MIN_W, MIN_H, w, h);
            let _ = self.out.flush();
            if self.rx.try_iter().any(|k| matches!(k, Key::Char(b'q' | b'Q' | 3))) { return None; }
            std::thread::sleep(FRAME);
            self.tick += 1;
        }
        let keys: Vec<Key> = self.rx.try_iter().collect();
        if keys.contains(&Key::Char(3)) { return None; } // Ctrl-C (raw mode eats SIGINT)
        Some(keys)
    }

    /// Ends a frame: shows the screen, plays sounds, waits for the next frame.
    pub fn present(&mut self, sfx: &[Sfx]) {
        let mut out = self.scr.render(self.colors);
        if audio::play(&self.audio, sfx) { out.push('\x07'); }
        let _ = self.out.write_all(out.as_bytes());
        let _ = self.out.flush();
        std::thread::sleep(FRAME.saturating_sub(self.start.elapsed()));
    }
}

pub enum Exit { Menu, Quit }

/// A game's title screen and plays, until the player goes back to the menu or quits.
pub fn run(info: &Info, ctx: &mut Ctx) -> Exit {
    let mut table = scores::load(info.id);
    loop {
        match title(info, ctx, &table) {
            Some(true) => {}
            Some(false) => return Exit::Menu,
            None => return Exit::Quit,
        }
        if play(info, ctx, &mut table).is_none() { return Exit::Quit; }
    }
}

/// The high scores, with row `mark` in gold.
fn draw_scores(scr: &mut Screen, table: &Table, y: i32, rows: usize, mark: usize) {
    scr.put_center(y, "HIGH SCORES", C_CYAN);
    if table.is_empty() { scr.put_center(y + 1, "none yet", C_DIM); }
    for (i, (score, name)) in table.iter().take(rows).enumerate() {
        let line = format!("{:>2}. {:<3} {:>7}", i + 1, name, score);
        scr.put_center(y + 1 + i as i32, &line, if i == mark { C_GOLD } else { C_TEXT });
    }
}

/// Some(true) = start, Some(false) = back to menu, None = quit.
fn title(info: &Info, ctx: &mut Ctx, table: &Table) -> Option<bool> {
    loop {
        for k in ctx.frame()? {
            match k {
                Key::Char(b' ' | b'\r') => return Some(true),
                Key::Char(b'q' | b'Q') => return Some(false),
                _ => {}
            }
        }
        let (tick, scr) = (ctx.tick, &mut ctx.scr);
        scr.clear();
        scr.stars(tick);
        for (i, line) in (info.logo)().iter().enumerate() {
            scr.put_center(2 + i as i32, line, C_RAINBOW[(i + tick as usize / 4) % C_RAINBOW.len()]);
        }
        scr.put_center(7, info.tagline, C_LIGHT_CYAN);
        draw_scores(scr, table, 9, scr.h.saturating_sub(14), 0);
        let h = scr.h as i32;
        scr.put_center(h - 3, info.help, C_TEXT);
        scr.put_center(h - 2, "wasd = arrows   p pause   q back", C_DIM);
        scr.put_center(h - 1, "press SPACE to start", if tick / 8 % 2 == 0 { C_YELLOW } else { C_ORANGE });
        ctx.present(&[]);
    }
}

/// One key while typing initials. Returns true when Enter saved them.
fn type_name(name: &mut String, c: u8) -> bool {
    match c {
        b'\r' | b'\n' => return !name.is_empty(),
        127 | 8 => { name.pop(); } // backspace
        c if c.is_ascii_alphanumeric() && name.len() < 3 => name.push(c.to_ascii_uppercase() as char),
        _ => {}
    }
    false
}

/// The pause panel, with the game's keys.
pub fn draw_pause(scr: &mut Screen, info: &Info, blink: bool) {
    let keys = info.keys.iter().chain(&[("w a s d", "same as the arrows")]);
    let (w, h) = (keys.clone().map(|k| k.1.len()).max().unwrap_or(0) as i32 + 16, info.keys.len() as i32 + 8);
    let (x, y) = ((scr.w as i32 - w) / 2, (scr.h as i32 - h + 1) / 2);
    scr.fill(x, y, w as usize, h as usize);
    scr.put_center(y + 1, "P A U S E D", if blink { C_YELLOW } else { C_ORANGE });
    for (i, (key, what)) in keys.enumerate() {
        scr.put(x + 2, y + 3 + i as i32, key, C_CYAN);
        scr.put(x + 14, y + 3 + i as i32, what, C_TEXT);
    }
    scr.put_center(y + h - 2, "p = resume    q = title", C_YELLOW);
}

/// Asks before a game in progress is thrown away.
fn draw_quit(scr: &mut Screen, blink: bool) {
    let y = (scr.h as i32 - 7) / 2;
    scr.fill((scr.w as i32 - 40) / 2, y, 40, 7);
    scr.put_center(y + 1, "QUIT THIS GAME?", if blink { C_YELLOW } else { C_ORANGE });
    scr.put_center(y + 3, "Your score will not be saved.", C_TEXT);
    scr.put_center(y + 5, "Y = quit    N = keep playing", C_YELLOW);
}

/// Plays until the player goes back to the title (Some) or quits (None).
fn play(info: &Info, ctx: &mut Ctx, table: &mut Table) -> Option<()> {
    let mut g = (info.make)(ctx.scr.w, ctx.scr.h, super::seed());
    scores::count_play(info.id);
    let mut size = (ctx.scr.w, ctx.scr.h);
    let mut sfx = vec![Sfx::Start];
    let (mut paused, mut quitting, mut over_for, mut name): (bool, bool, u32, Option<String>) = (false, false, 0, None);
    let mut mark = 0; // the gold row: this game's score if it is in the table, else the best
    loop {
        let keys = ctx.frame()?;
        if (ctx.scr.w, ctx.scr.h) != size {
            size = (ctx.scr.w, ctx.scr.h);
            g.resize(size.0, size.1);
        }
        for k in keys {
            if let (Some(n), Key::Char(c)) = (&mut name, k) {
                if type_name(n, c) {
                    mark = scores::add(table, g.score(), std::mem::take(n));
                    scores::save(info.id, table);
                    name = None;
                }
                continue;
            }
            match k {
                Key::Char(b'y' | b'Y') if quitting => return Some(()),
                Key::Char(b'n' | b'N') if quitting => quitting = false,
                _ if quitting => {}
                Key::Char(b'q' | b'Q') if over_for > 0 => return Some(()),
                Key::Char(b'q' | b'Q') => quitting = true,
                Key::Char(b'p' | b'P') if over_for == 0 => paused = !paused,
                // a short wait, so fire held down at the end doesn't skip the game over screen
                Key::Char(b' ') if over_for > 45 && name.is_none() => {
                    g = (info.make)(size.0, size.1, super::seed());
                    scores::count_play(info.id);
                    (over_for, paused, mark) = (0, false, 0);
                    sfx.push(Sfx::Start);
                }
                k if !paused && over_for == 0 => g.key(k.wasd()),
                _ => {}
            }
        }
        if !paused && !quitting { g.update(&mut sfx); }
        if g.over() {
            if over_for == 0 && scores::qualifies(table, g.score()) {
                name = Some(String::new());
                mark = usize::MAX; // none, until it is in the table
            }
            over_for += 1;
            quitting = false; // it ended in the same frame as the q
        }

        let hi = scores::best(table).max(g.score());
        let tick = ctx.tick;
        let scr = &mut ctx.scr;
        scr.clear();
        g.draw(scr, hi);
        let blink = tick / 8 % 2 == 0;
        if quitting {
            draw_quit(scr, blink);
        } else if paused {
            draw_pause(scr, info, blink);
        } else if over_for > 0 {
            // a panel over the last frame of the game
            let rows = table.len().clamp(1, scores::LEN).min(scr.h.saturating_sub(10));
            let (pw, ph) = (56, rows + 7);
            let y = ((scr.h - ph) / 2) as i32;
            scr.fill((scr.w as i32 - pw as i32) / 2, y, pw, ph);
            scr.put_center(y + 1, "G A M E   O V E R", C_RED);
            match &name {
                Some(n) => scr.put_center(y + 3, &format!("NEW HIGH SCORE!  Your initials: {:_<3}  (Enter)", n), if blink { C_YELLOW } else { C_ORANGE }),
                None => scr.put_center(y + 3, "space = play again    q = title", C_TEXT),
            }
            draw_scores(scr, table, y + 5, rows, mark);
        }
        ctx.present(&sfx);
        sfx.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::{mpsc, Arc, Mutex};

    static LOG: Mutex<Vec<String>> = Mutex::new(vec![]);
    static SIZE: Mutex<(usize, usize)> = Mutex::new((80, 24));

    /// A game worth 70 points that goes on until you press x. It notes what the shell does to it.
    struct Stub { over: bool }
    impl Game for Stub {
        fn key(&mut self, k: Key) { LOG.lock().unwrap().push(format!("{k:?}")); self.over = k == Key::Char(b'x'); }
        fn update(&mut self, sfx: &mut Vec<Sfx>) { sfx.push(Sfx::Boom); }
        fn draw(&self, scr: &mut Screen, hi: u32) { scr.put(0, 0, &format!("stub hi {hi}."), C_TEXT); }
        fn resize(&mut self, w: usize, h: usize) { LOG.lock().unwrap().push(format!("{w}x{h}")); }
        fn score(&self) -> u32 { 70 }
        fn over(&self) -> bool { self.over }
    }
    const STUB: Info = Info { id: "shell-test", name: "Stub", logo: || big_text("ACE"), tagline: "a tagline", help: "some help", keys: &[("x", "ends it")], make: |_, _, _| Box::new(Stub { over: false }) };

    /// Takes what the shell draws, for the test to read.
    #[derive(Clone, Default)]
    struct Paper(Arc<Mutex<Vec<u8>>>);
    impl Write for Paper {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.lock().unwrap().extend(b); Ok(b.len()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    #[test]
    fn title_play_pause_game_over_and_high_scores() {
        scores::save(STUB.id, &vec![(50, "OLD".into())]);
        let (tx, rx) = mpsc::channel();
        let paper = Paper::default();
        let mut ctx = Ctx::new(rx, None, 0); // no colour codes in the way of the text
        (ctx.size, ctx.out, ctx.scr) = (|| *SIZE.lock().unwrap(), Box::new(paper.clone()), Screen::new(80, 24));
        let shell = std::thread::spawn(move || (0..3).map(|_| matches!(run(&STUB, &mut ctx), Exit::Menu)).collect::<Vec<_>>());
        // waits until a new frame shows this
        let see = |what: &str| {
            paper.0.lock().unwrap().clear();
            let seen = (0..300).any(|_| {
                std::thread::sleep(FRAME / 3);
                String::from_utf8_lossy(&paper.0.lock().unwrap()).contains(what)
            });
            assert!(seen, "never saw {what:?}");
        };
        let press = |keys: &[u8]| for &k in keys { tx.send(Key::Char(k)).unwrap(); };
        see("1. OLD      50");
        see("some help");
        press(b"z ");
        see("stub hi 70.");
        press(b"w");
        press(b"p");
        see("P A U S E D");
        see("x           ends it");
        press(b"x"); // not for the game now
        press(b"p");
        // the window grows, then gets too small for a while
        *SIZE.lock().unwrap() = (100, 30);
        see(&" ".repeat(100));
        *SIZE.lock().unwrap() = (30, 9);
        see("now 30x9");
        paper.0.lock().unwrap().clear();
        std::thread::sleep(FRAME * 15);
        assert!(!String::from_utf8_lossy(&paper.0.lock().unwrap()).contains("stub"), "no game in a window this small");
        *SIZE.lock().unwrap() = (80, 24);
        see("stub hi 70.");
        assert_eq!(*LOG.lock().unwrap(), ["Up", "100x30", "80x24"]);
        press(b"x");
        see("NEW HIGH SCORE!  Your initials: ___");
        tx.send(Key::Up).unwrap();
        press(b" ab");
        see("Your initials: AB_");
        press(b"\r");
        see("1. AB       70");
        assert_eq!(scores::load(STUB.id), [(70, "AB".to_string()), (50, "OLD".into())]);
        // play again: space works after a short wait
        let again = (0..60).any(|_| {
            press(b" ");
            paper.0.lock().unwrap().clear();
            std::thread::sleep(FRAME * 5);
            let out = paper.0.lock().unwrap();
            let out = String::from_utf8_lossy(&out);
            out.contains("stub") && !out.contains("G A M E")
        });
        assert!(again);
        // q asks first; no other key gets through to the game
        LOG.lock().unwrap().clear();
        press(b"q");
        see("QUIT THIS GAME?");
        press(b"xpq n");
        see("stub hi 70.");
        paper.0.lock().unwrap().clear();
        std::thread::sleep(FRAME * 5);
        assert!(!String::from_utf8_lossy(&paper.0.lock().unwrap()).contains("QUIT"), "n plays on");
        // from the pause screen, n goes back to the pause screen
        press(b"pq");
        see("QUIT THIS GAME?");
        press(b"n");
        see("P A U S E D");
        assert!(LOG.lock().unwrap().is_empty());
        // once the game is over there is nothing to lose: q leaves at once
        press(b"px");
        see("NEW HIGH SCORE!");
        press(b"me\r");
        see("space = play again");
        press(b"q");
        see("press SPACE to start");
        press(b" ");
        see("stub hi 70.");
        press(b"qy");
        see("press SPACE to start");
        press(b"q"); // to the menu, and into the game again
        see("press SPACE to start");
        press(b"\x03"); // quits from the title
        see("press SPACE to start");
        press(b" ");
        see("stub hi 70.");
        press(b"\x03"); // and from a game
        assert_eq!(shell.join().unwrap(), [true, false, false]);
    }

    #[test]
    fn your_new_high_score_is_the_gold_one() {
        const OVER: Info = Info { id: "gold-test", make: |_, _, _| Box::new(Stub { over: true }), ..STUB };
        scores::save(OVER.id, &vec![(90, "TOP".into()), (50, "LOW".into())]);
        let (tx, rx) = mpsc::channel();
        let paper = Paper::default();
        let mut ctx = Ctx::new(rx, None, 256);
        (ctx.size, ctx.out, ctx.scr) = (|| (80, 24), Box::new(paper.clone()), Screen::new(80, 24));
        let shell = std::thread::spawn(move || { run(&OVER, &mut ctx); });
        // presses the keys, then waits until a frame shows this row in gold
        let gold = |keys: &[u8], row: &str| {
            for &k in keys { tx.send(Key::Char(k)).unwrap(); }
            let want = format!("\x1b[38;5;{C_GOLD}m{row}");
            assert!((0..300).any(|_| {
                std::thread::sleep(FRAME / 3);
                String::from_utf8_lossy(&paper.0.lock().unwrap()).contains(&want)
            }), "no gold {row:?}");
            paper.0.lock().unwrap().clear();
        };
        gold(b"", " 1. TOP      90");
        tx.send(Key::Char(b' ')).unwrap();
        std::thread::sleep(FRAME * 10); // the game is over at once, and asks for initials
        gold(b"me\r", " 2. ME       70");
        gold(b"q", " 1. TOP      90"); // the title shows the best again
        tx.send(Key::Char(3)).unwrap();
        shell.join().unwrap();
    }

    #[test]
    fn q_quits_when_the_window_is_too_small() {
        let (tx, rx) = mpsc::channel();
        let mut ctx = Ctx::new(rx, None, 256);
        (ctx.size, ctx.out) = (|| (10, 5), Box::new(std::io::sink()));
        tx.send(Key::Char(b'q')).unwrap();
        assert!(ctx.frame().is_none());
    }

    #[test]
    fn typing_initials() {
        let mut n = String::new();
        let done: Vec<bool> = b"ab\x7fcd!e\r".iter().map(|&c| type_name(&mut n, c)).collect();
        assert_eq!(n, "ACD");
        assert_eq!(done.last(), Some(&true));
        assert!(!type_name(&mut String::new(), b'\r')); // empty initials can't be saved
    }
}
