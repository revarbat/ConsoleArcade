// ASCII Defender. Arrows move, space fires, b smart bomb, q quits.
// Raw mode via `stty`, drawing via ANSI escapes. macOS/Linux only.
// Sound via rodio (feature "sound", on by default); terminal bell when there is no sound.
use std::f32::consts::TAU;
use std::io::{IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

const ACCEL: f32 = 0.7;
const MAX_V: f32 = 2.5;
const FRICTION: f32 = 0.95;
const HUMANS: usize = 10;
const BONUS_EVERY: u32 = 10_000;

// xterm 256-colour palette numbers
const C_TEXT: u8 = 252;
const C_DIM: u8 = 242;
const C_WHITE: u8 = 231;
const C_HUD: u8 = 51; // cyan
const C_FRAME: u8 = 27; // blue
const C_RED: u8 = 196;
const C_ORANGE: u8 = 208;
const C_YELLOW: u8 = 226;
const C_GOLD: u8 = 220;
const C_LANDER: u8 = 46; // green
const C_MUTANT: u8 = 201; // magenta
const C_MUTANT2: u8 = 129; // purple
const C_BULLET: u8 = 213; // pink
const C_HUMAN: u8 = 87; // light cyan
const C_HILLS: [u8; 5] = [94, 130, 166, 172, 214]; // brown valleys to orange peaks
const C_RAINBOW: [u8; 6] = [196, 208, 226, 46, 51, 201];

/// Big title letters, built from glyphs so every row lines up.
fn logo() -> Vec<String> {
    let glyph = |c: char| -> [&str; 4] {
        match c {
            'S' => [" ___ ", "/ __|", "\\__ \\", "|___/"],
            'E' => [" ___ ", "| __|", "| _| ", "|___|"],
            'N' => [" _  _ ", "| \\| |", "| .` |", "|_|\\_|"],
            'T' => [" _____ ", "|_   _|", "  | |  ", "  |_|  "],
            'I' => [" ___ ", "|_ _|", " | | ", "|___|"],
            _ => [" _    ", "| |   ", "| |__ ", "|____|"], // L
        }
    };
    (0..4).map(|row| "SENTINEL".chars().map(|c| glyph(c)[row]).collect::<Vec<_>>().join(" ")).collect()
}
const WORLD: usize = 480; // columns before the world wraps around; fixed so a window resize keeps the game going
const MIN_W: usize = 60;
const MIN_H: usize = 16;

enum Key { Up, Down, Left, Right, Fire, Bomb, Quit, Char(u8) }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sfx { Laser, Boom, Die, Bomb, Rescue, Splat, Grab }
#[cfg_attr(not(feature = "sound"), allow(dead_code))]
const SFX_ALL: [Sfx; 7] = [Sfx::Laser, Sfx::Boom, Sfx::Die, Sfx::Bomb, Sfx::Rescue, Sfx::Splat, Sfx::Grab];

/// Makes a retro sound effect from code: mono samples in -1..=1 at `rate` Hz.
#[cfg_attr(not(feature = "sound"), allow(dead_code))]
fn synth(s: Sfx, rate: f32) -> Vec<f32> {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    };
    // pitch slides from f0 to f1 Hz and fades out; square wave for that arcade buzz
    let tone = |f0: f32, f1: f32, secs: f32, square: bool| -> Vec<f32> {
        let n = (secs * rate) as usize;
        let mut ph = 0.0f32;
        (0..n).map(|i| {
            let t = i as f32 / n as f32;
            ph += (f0 + (f1 - f0) * t) / rate;
            let v = if square { if ph.fract() < 0.5 { 1.0 } else { -1.0 } } else { (ph * TAU).sin() };
            v * (1.0 - t)
        }).collect()
    };
    // filtered noise; smaller `smooth` = deeper rumble
    let mut boom = |secs: f32, smooth: f32| -> Vec<f32> {
        let n = (secs * rate) as usize;
        let mut lp = 0.0f32;
        (0..n).map(|i| {
            let t = i as f32 / n as f32;
            lp += (noise() - lp) * smooth;
            lp * (1.0 - t) * (1.0 - t)
        }).collect()
    };
    let (v, vol): (Vec<f32>, f32) = match s {
        Sfx::Laser => (tone(1800.0, 300.0, 0.12, true), 0.12),
        Sfx::Boom => (boom(0.35, 0.5), 0.5),
        Sfx::Die => (boom(1.2, 0.12), 0.8),
        Sfx::Bomb => (boom(0.9, 0.06), 0.9),
        Sfx::Rescue => ([523.0, 659.0, 784.0, 1047.0].iter().flat_map(|&f| tone(f, f, 0.07, true)).collect(), 0.15),
        Sfx::Splat => (tone(600.0, 80.0, 0.3, false), 0.5),
        Sfx::Grab => ((0..6).flat_map(|k| if k % 2 == 0 { tone(900.0, 900.0, 0.05, true) } else { tone(650.0, 650.0, 0.05, true) }).collect(), 0.12),
    };
    let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    v.into_iter().map(|x| x / peak * vol).collect()
}

#[cfg(feature = "sound")]
mod audio {
    use super::{synth, Sfx, SFX_ALL};
    use rodio::{buffer::SamplesBuffer, DeviceSinkBuilder, MixerDeviceSink};
    use std::num::NonZero;

    const RATE: u32 = 22_050;

    pub struct Audio { sink: MixerDeviceSink, sounds: Vec<SamplesBuffer> }

    impl Audio {
        /// None when there is no sound device (the game then uses the terminal bell).
        pub fn new() -> Option<Audio> {
            let mut sink = DeviceSinkBuilder::open_default_sink().ok()?;
            sink.log_on_drop(false); // it would print over the game screen on quit
            let (one, rate) = (NonZero::new(1).unwrap(), NonZero::new(RATE).unwrap());
            let sounds = SFX_ALL.iter().map(|&s| SamplesBuffer::new(one, rate, synth(s, RATE as f32))).collect();
            Some(Audio { sink, sounds })
        }

        pub fn play(&self, s: Sfx) { self.sink.mixer().add(self.sounds[s as usize].clone()); }
    }
}

/// Built with `--no-default-features` (e.g. Linux without ALSA dev files): terminal bell only.
#[cfg(not(feature = "sound"))]
mod audio {
    pub struct Audio;
    impl Audio {
        pub fn new() -> Option<Audio> { None }
        pub fn play(&self, _: super::Sfx) {}
    }
}

fn stty(args: &[&str]) -> String {
    let out = Command::new("stty").args(args).stdin(Stdio::inherit()).output().expect("stty failed");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

// High scores: top 10 as "SCORE NAME" lines in ~/.defender_scores.
const TABLE_LEN: usize = 10;

fn scores_path() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".defender_scores"))
}

fn parse_scores(s: &str) -> Vec<(u32, String)> {
    let mut t = vec![];
    for line in s.lines() {
        if let Some((score, name)) = line.trim().split_once(' ') {
            if let Ok(score) = score.parse() { add_score(&mut t, score, name.trim().chars().take(3).collect()); }
        }
    }
    t
}

fn load_scores() -> Vec<(u32, String)> {
    scores_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|s| parse_scores(&s)).unwrap_or_default()
}

fn save_scores(t: &[(u32, String)]) {
    let Some(path) = scores_path() else { return };
    let text: String = t.iter().map(|(s, n)| format!("{} {}\n", s, n)).collect();
    // write a temp file, then rename: a crash mid-write can never wipe the old table
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, text).is_ok() { let _ = std::fs::rename(&tmp, &path); }
    // ponytail: a failed save is silent; the game must not crash over a score file
}

fn qualifies(t: &[(u32, String)], score: u32) -> bool {
    score > 0 && (t.len() < TABLE_LEN || score > t[TABLE_LEN - 1].0)
}

/// Sorted high to low; on a tie the older score stays above.
fn add_score(t: &mut Vec<(u32, String)>, score: u32, name: String) {
    t.push((score, name));
    t.sort_by(|a, b| b.0.cmp(&a.0)); // stable sort keeps tie order
    t.truncate(TABLE_LEN);
}

/// (columns, rows); 0 or unreadable falls back to 80x24.
fn term_size() -> (usize, usize) {
    let size = stty(&["size"]);
    let mut it = size.split_whitespace().filter_map(|n| n.parse::<usize>().ok()).filter(|&n| n > 0);
    let (rows, cols) = (it.next().unwrap_or(24), it.next().unwrap_or(80));
    (cols, rows)
}

/// Restores the terminal when dropped (also on panic unwind).
struct Term(String);
impl Drop for Term {
    fn drop(&mut self) {
        stty(&[self.0.as_str()]);
        print!("\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = std::io::stdout().flush();
    }
}

fn wrap(x: f32, w: f32) -> f32 { x.rem_euclid(w) }

/// Shortest signed distance from b to a on a world that wraps at w.
fn delta(a: f32, b: f32, w: f32) -> f32 {
    let d = (a - b).rem_euclid(w);
    if d > w / 2.0 { d - w } else { d }
}

/// Row a humanoid stands on at world column x.
fn ground_y(terrain: &[usize], sh: usize, x: f32) -> f32 {
    (sh - 2 - terrain[x as usize % terrain.len()]) as f32
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn f(&mut self) -> f32 { (self.next() >> 40) as f32 / (1u64 << 24) as f32 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.f() }
}

#[derive(Clone, Copy)]
struct Obj { x: f32, y: f32, vx: f32, vy: f32, life: i32 }

/// Landers hunt humanoids. One that carries a humanoid to the top turns into a mutant that chases you.
struct Enemy { o: Obj, mutant: bool, prey: Option<usize> }

#[derive(Clone, Copy, PartialEq, Debug)]
enum H { Walk, Grabbed, Falling(f32), Caught, Dead } // Falling holds the row it started falling from

struct Human { x: f32, y: f32, state: H }

struct Game {
    w: f32, sw: usize, sh: usize, top: f32, bot: f32,
    terrain: Vec<usize>,
    ship: Obj, dir: f32, cam: f32,
    lasers: Vec<Obj>, enemies: Vec<Enemy>, bullets: Vec<Obj>, sparks: Vec<Obj>, humans: Vec<Human>,
    score: u32, next_bonus: u32, lives: u32, bombs: u32, wave: u32,
    dead: i32, flash: i32, sfx: Vec<Sfx>, over: bool,
    table: Vec<(u32, String)>, name: Option<String>, // high scores; name = initials being typed after game over
    paused: bool,
    title: bool, // title screen before the first game
    colors: u16, // 256, 16 or 0: what the terminal can show (see check_tty)
    tick: u64, rng: Rng,
}

impl Game {
    fn new(sw: usize, sh: usize, seed: u64) -> Game {
        let w = WORLD as f32;
        let (top, bot) = (3.0, (sh - 6) as f32);
        let terrain = (0..WORLD).map(|x| {
            let t = x as f32 / w * TAU;
            (2.0 + 1.2 * (3.0 * t).sin() + 0.8 * (7.0 * t).sin() + 0.5 * (17.0 * t).sin()).round().clamp(0.0, 4.0) as usize
        }).collect();
        let ship = Obj { x: 0.0, y: ((top + bot) / 2.0).round(), vx: 0.0, vy: 0.0, life: 0 };
        let mut g = Game {
            w, sw, sh, top, bot, terrain, ship, dir: 1.0, cam: w - sw as f32 * 0.3,
            lasers: vec![], enemies: vec![], bullets: vec![], sparks: vec![], humans: vec![],
            score: 0, next_bonus: BONUS_EVERY, lives: 3, bombs: 3, wave: 0,
            dead: 0, flash: 0, sfx: vec![], over: false, table: vec![], name: None,
            paused: false, title: false, colors: 256, tick: 0, rng: Rng(seed | 1),
        };
        g.spawn_wave();
        g
    }

    /// New window size: only the view and the floor of the sky move; the world stays the same.
    fn resize(&mut self, sw: usize, sh: usize) {
        self.sw = sw;
        self.sh = sh;
        self.bot = (sh - 6) as f32;
        self.ship.y = self.ship.y.min(self.bot);
        for e in &mut self.enemies { if e.prey.is_none() { e.o.y = e.o.y.min(self.bot); } }
    }

    fn alive(&self) -> bool { self.dead == 0 && !self.over && !self.title }

    fn spawn_wave(&mut self) {
        // bonus for every humanoid that lived through the wave; fresh humanoids every 5 waves
        self.score += 100 * self.wave * self.humans.iter().filter(|h| h.state != H::Dead).count() as u32;
        if self.wave % 5 == 0 {
            self.humans = (0..HUMANS).map(|_| {
                let x = self.rng.range(0.0, self.w);
                Human { x, y: ground_y(&self.terrain, self.sh, x), state: H::Walk }
            }).collect();
        }
        self.wave += 1;
        for _ in 0..4 + 2 * self.wave {
            // spawn off-screen so nothing pops in on top of the player
            let x = wrap(self.ship.x + self.rng.range(self.sw as f32, self.w - self.sw as f32), self.w);
            let y = self.rng.range(self.top, self.bot);
            let (vx, vy) = (self.rng.range(-0.4, 0.4), self.rng.range(-0.2, 0.2));
            self.enemies.push(Enemy { o: Obj { x, y, vx, vy, life: 0 }, mutant: false, prey: None });
        }
    }

    fn explode(&mut self, x: f32, y: f32, n: usize) {
        for _ in 0..n {
            let a = self.rng.range(0.0, TAU);
            let s = self.rng.range(0.2, 1.2);
            let life = self.rng.range(10.0, 25.0) as i32;
            self.sparks.push(Obj { x, y, vx: a.cos() * s * 2.0, vy: a.sin() * s * 0.5, life });
        }
    }

    fn kill_enemy(&mut self, j: usize) {
        let e = self.enemies.swap_remove(j);
        if let Some(i) = e.prey {
            let h = &mut self.humans[i];
            if h.state == H::Grabbed { h.state = H::Falling(h.y); }
        }
        self.explode(e.o.x + 1.0, e.o.y, 25);
        self.score += 150;
        self.sfx.push(Sfx::Boom);
    }

    fn kill_ship(&mut self) {
        self.sfx.push(Sfx::Die);
        self.explode(self.ship.x + 2.0, self.ship.y, 60);
        self.lives -= 1;
        self.dead = 60;
        self.ship.vx = 0.0;
        self.bullets.clear();
    }

    fn on_screen(&self, x: f32) -> bool { (x - self.cam).rem_euclid(self.w) < self.sw as f32 }

    fn smart_bomb(&mut self) {
        if self.bombs == 0 { return; }
        self.bombs -= 1;
        self.flash = 6;
        self.sfx.push(Sfx::Bomb);
        // highest index first, so swap_remove never moves an enemy we still have to kill
        let hits: Vec<usize> = (0..self.enemies.len()).filter(|&j| self.on_screen(self.enemies[j].o.x)).collect();
        for j in hits.into_iter().rev() { self.kill_enemy(j); }
        self.bullets.clear();
    }

    fn key(&mut self, k: Key) {
        if !self.alive() || self.paused { return; }
        let s = &mut self.ship;
        match k {
            Key::Up => s.y = (s.y - 1.0).max(self.top),
            Key::Down => s.y = (s.y + 1.0).min(self.bot),
            Key::Left => { self.dir = -1.0; s.vx = (s.vx - ACCEL).max(-MAX_V) }
            Key::Right => { self.dir = 1.0; s.vx = (s.vx + ACCEL).min(MAX_V) }
            Key::Fire => if self.lasers.len() < 5 {
                let x = wrap(s.x + if self.dir > 0.0 { 4.0 } else { -1.0 }, self.w);
                self.lasers.push(Obj { x, y: s.y, vx: self.dir * 4.0 + s.vx, vy: 0.0, life: 20 });
                self.sfx.push(Sfx::Laser);
            },
            Key::Bomb => self.smart_bomb(),
            Key::Quit | Key::Char(_) => {}
        }
    }

    /// One key while typing initials. Returns true when the score went into the table.
    fn type_name(&mut self, c: u8) -> bool {
        let Some(name) = &mut self.name else { return false };
        match c {
            b'\r' | b'\n' if !name.is_empty() => {
                let name = std::mem::take(name);
                add_score(&mut self.table, self.score, name);
                self.name = None;
                return true;
            }
            127 | 8 => { name.pop(); } // backspace
            c if c.is_ascii_alphanumeric() && name.len() < 3 => name.push(c.to_ascii_uppercase() as char),
            _ => {}
        }
        false
    }

    fn update(&mut self) {
        let w = self.w;
        self.tick += 1;
        self.flash = (self.flash - 1).max(0);

        for s in &mut self.sparks { s.x = wrap(s.x + s.vx, w); s.y += s.vy; s.vx *= 0.93; s.life -= 1; }
        self.sparks.retain(|s| s.life > 0);

        if self.dead > 0 {
            self.dead -= 1;
            if self.dead == 0 && self.lives == 0 {
                self.over = true;
                if qualifies(&self.table, self.score) { self.name = Some(String::new()); }
            }
        }

        if self.alive() {
            self.ship.x = wrap(self.ship.x + self.ship.vx, w);
            self.ship.vx *= FRICTION;
        }
        // camera keeps the ship near one side, with room to see ahead
        let target = self.ship.x - if self.dir > 0.0 { self.sw as f32 * 0.3 } else { self.sw as f32 * 0.7 - 4.0 };
        self.cam = wrap(self.cam + delta(target, self.cam, w) * 0.1, w);

        // lasers: 4 sub-steps per frame so fast shots can't skip over an enemy
        let mut i = 0;
        while i < self.lasers.len() {
            let mut hit = None;
            for _ in 0..4 {
                let l = &mut self.lasers[i];
                l.x = wrap(l.x + l.vx / 4.0, w);
                let (lx, ly) = (l.x, l.y);
                hit = self.enemies.iter().position(|e| e.o.y.round() == ly && (-0.5..3.5).contains(&delta(lx, e.o.x, w)));
                if hit.is_some() { break; }
            }
            self.lasers[i].life -= 1;
            if let Some(j) = hit {
                self.kill_enemy(j);
                self.lasers[i].life = 0;
            }
            if self.lasers[i].life <= 0 { self.lasers.swap_remove(i); } else { i += 1; }
        }

        let alive = self.alive();
        let (sx, sy, top, bot) = (self.ship.x, self.ship.y, self.top, self.bot);
        let fire_chance = 0.004 + 0.001 * self.wave as f32;
        let mut taken = vec![false; self.humans.len()];
        for e in &self.enemies { if let Some(i) = e.prey { taken[i] = true; } }
        for j in 0..self.enemies.len() {
            let e = &mut self.enemies[j];
            let o = &mut e.o;
            let prey = e.prey;
            if e.mutant {
                o.vx = delta(sx, o.x, w).signum() * 0.9 + self.rng.range(-0.3, 0.3);
                o.vy = (sy - o.y).signum() * 0.15 + self.rng.range(-0.15, 0.15);
            } else if let Some(i) = prey {
                let h = &mut self.humans[i];
                match h.state {
                    H::Walk => {
                        // fly over the humanoid, then drop down onto it
                        let dx = delta(h.x, o.x + 1.0, w);
                        if dx.abs() < 1.0 {
                            o.vx = 0.0;
                            o.vy = 0.25;
                            if o.y >= h.y - 1.0 { h.state = H::Grabbed; self.sfx.push(Sfx::Grab); }
                        } else {
                            o.vx = dx.clamp(-0.6, 0.6);
                            o.vy = 0.0;
                        }
                    }
                    H::Grabbed => {
                        o.vx = 0.0;
                        o.vy = -0.15;
                        h.x = wrap(o.x + 1.0, w);
                        h.y = o.y + 1.0;
                        if o.y <= top { h.state = H::Dead; e.mutant = true; e.prey = None; self.sfx.push(Sfx::Splat); }
                    }
                    _ => e.prey = None, // someone else got it first
                }
            } else {
                if self.rng.f() < 0.01 { o.vx = self.rng.range(-0.5, 0.5); o.vy = self.rng.range(-0.2, 0.2); }
                if !self.humans.is_empty() && self.rng.f() < 0.004 {
                    let i = self.rng.next() as usize % self.humans.len();
                    if self.humans[i].state == H::Walk && !taken[i] { taken[i] = true; e.prey = Some(i); }
                }
            }
            o.x = wrap(o.x + o.vx, w);
            o.y += o.vy;
            // only a lander going down for a humanoid may leave the sky band
            if e.prey.is_none() && (o.y < top || o.y > bot) { o.vy = -o.vy; o.y = o.y.clamp(top, bot); }
            o.y = o.y.max(top);

            let (ex, ey) = (o.x, o.y);
            let chance = if e.mutant { fire_chance * 2.0 } else { fire_chance };
            if alive && (ex - self.cam).rem_euclid(w) < self.sw as f32 && self.rng.f() < chance {
                let (dx, dy) = (delta(sx + 2.0, ex + 1.0, w), sy - ey);
                let len = (dx * dx + dy * dy).sqrt().max(0.01);
                let speed = 0.7;
                self.bullets.push(Obj { x: ex + 1.0, y: ey, vx: dx / len * speed, vy: dy / len * speed * 0.5, life: 120 });
            }
        }

        let mut splats = vec![];
        for (i, h) in self.humans.iter_mut().enumerate() {
            let gy = ground_y(&self.terrain, self.sh, h.x);
            match h.state {
                H::Walk => {
                    h.x = wrap(h.x + if i % 2 == 0 { 0.02 } else { -0.02 }, w);
                    h.y = ground_y(&self.terrain, self.sh, h.x);
                }
                H::Falling(start) => {
                    h.y += 0.15;
                    if alive && (h.y.round() - sy).abs() <= 1.0 && (-1.0..4.5).contains(&delta(h.x, sx, w)) {
                        h.state = H::Caught;
                        self.sfx.push(Sfx::Rescue);
                        self.score += 500;
                    } else if h.y >= gy {
                        h.y = gy;
                        if gy - start > 6.0 { h.state = H::Dead; splats.push((h.x, h.y)); self.sfx.push(Sfx::Splat); }
                        else { h.state = H::Walk; self.score += 250; self.sfx.push(Sfx::Rescue); }
                    }
                }
                H::Caught => {
                    if !alive { h.state = H::Falling(h.y); }
                    else if sy >= bot { h.x = wrap(sx + 1.5, w); h.y = gy; h.state = H::Walk; self.score += 500; self.sfx.push(Sfx::Rescue); } // fly low to set it down
                    else { h.x = wrap(sx + 1.5, w); h.y = sy + 1.0; }
                }
                H::Grabbed | H::Dead => {}
            }
        }
        for (x, y) in splats { self.explode(x, y, 10); }

        for b in &mut self.bullets { b.x = wrap(b.x + b.vx, w); b.y += b.vy; b.life -= 1; }
        self.bullets.retain(|b| b.life > 0 && b.y >= top - 1.0 && b.y <= bot + 1.0);

        if alive {
            if let Some(j) = self.enemies.iter().position(|e| (e.o.y - sy).abs() < 1.0 && (-2.5..3.5).contains(&delta(e.o.x, sx, w))) {
                self.kill_enemy(j);
                self.kill_ship();
            } else if self.bullets.iter().any(|b| b.y.round() == sy && (-0.5..4.0).contains(&delta(b.x, sx, w))) {
                self.kill_ship();
            }
        }

        while self.score >= self.next_bonus { self.lives += 1; self.bombs += 1; self.next_bonus += BONUS_EVERY; }
        if self.enemies.is_empty() && !self.over { self.spawn_wave(); }
    }

    fn draw(&self) -> String {
        let (sw, sh, w) = (self.sw, self.sh, self.w);
        // colours are xterm 256-colour numbers (see the C_* consts)
        let mut buf = vec![(' ', C_TEXT); sw * sh];
        let mut put = |c: i32, r: i32, s: &str, col: u8| {
            for (k, ch) in s.chars().enumerate() {
                let c = c + k as i32;
                if c >= 0 && r >= 0 && (c as usize) < sw && (r as usize) < sh { buf[r as usize * sw + c as usize] = (ch, col); }
            }
        };
        let scr = |x: f32| (x - self.cam).rem_euclid(w).floor() as i32;
        let blink = self.tick / 4 % 2 == 0;
        let humans: Vec<&Human> = self.humans.iter().filter(|h| h.state != H::Dead).collect();

        // HUD, scanner (whole world squeezed into one row), divider
        let hi = self.table.first().map_or(0, |t| t.0).max(self.score);
        let hud = format!("SCORE {:06}  HI {:06}  SHIPS {}  BOMBS {}  HUMANS {}  WAVE {}",
            self.score, hi, self.lives, self.bombs, humans.len(), self.wave);
        put(0, 0, &hud, C_HUD);
        let map = |x: f32| (x / w * sw as f32) as i32;
        put(map(self.cam), 1, "[", C_DIM);
        put(map(wrap(self.cam + sw as f32, w)), 1, "]", C_DIM);
        for h in &humans { put(map(h.x), 1, ".", C_HUMAN); }
        for e in &self.enemies { put(map(e.o.x), 1, "x", if e.mutant { C_MUTANT } else { C_LANDER }); }
        if self.alive() { put(map(self.ship.x), 1, "@", C_WHITE); }
        put(0, 2, &"=".repeat(sw), C_FRAME);

        // terrain
        let ground = sh as i32 - 1;
        let cam = self.cam.floor() as usize;
        for c in 0..sw {
            let x = (cam + c) % self.terrain.len();
            let (h, hn) = (self.terrain[x] as i32, self.terrain[(x + 1) % self.terrain.len()] as i32);
            let (row, ch) = if hn > h { (ground - h, "/") } else if hn < h { (ground - hn, "\\") } else { (ground - h, "_") };
            put(c as i32, row, ch, C_HILLS[h.max(hn) as usize]); // darker low, brighter on peaks
        }

        if !self.title { // title screen: only hills scroll by
            for h in &humans {
                let col = if h.state == H::Grabbed && blink { C_RED } else { C_HUMAN };
                put(scr(h.x), h.y.round() as i32, "Y", col);
            }
            for e in &self.enemies {
                let (x, y) = (scr(e.o.x), e.o.y.round() as i32);
                if e.mutant {
                    put(x, y, if blink { "}X{" } else { "]X[" }, if blink { C_MUTANT } else { C_MUTANT2 });
                } else {
                    put(x, y, "< >", C_LANDER);
                    put(x + 1, y, if blink { "o" } else { "O" }, C_YELLOW); // yellow eye
                }
            }
            for b in &self.bullets { put(scr(b.x), b.y.round() as i32, if blink { "*" } else { "+" }, if blink { C_BULLET } else { C_WHITE }); }
            for l in &self.lasers {
                // rainbow beam that ripples, like the arcade original
                let back = -l.vx.signum();
                for k in (0..5).rev() {
                    let col = if k == 0 { C_WHITE } else { C_RAINBOW[(k + self.tick as usize) % C_RAINBOW.len()] };
                    put(scr(l.x + back * k as f32), l.y as i32, if k == 0 { "=" } else { "-" }, col);
                }
            }
            for s in &self.sparks {
                // white hot, then yellow, orange, red as it cools
                let col = match s.life { 19.. => C_WHITE, 13..=18 => C_YELLOW, 7..=12 => C_ORANGE, _ => C_RED };
                put(scr(s.x), s.y.round() as i32, if s.life > 10 { "*" } else { "." }, col);
            }
        }

        if self.alive() {
            let (x, y) = (scr(self.ship.x), self.ship.y as i32);
            // red tail, white body, cyan nose
            let (tail, nose) = if self.dir > 0.0 { (x, x + 3) } else { (x + 3, x) };
            put(x + 1, y, "==", C_WHITE);
            put(tail, y, "-", C_RED);
            put(nose, y, if self.dir > 0.0 { ">" } else { "<" }, C_HUD);
            if self.ship.vx.abs() > 0.5 { put(if self.dir > 0.0 { x - 1 } else { x + 4 }, y, "~", if blink { C_ORANGE } else { C_YELLOW }); }
        }
        let center = |s: &str| (sw as i32 - s.chars().count() as i32) / 2;
        if self.title {
            for (i, line) in logo().iter().enumerate() {
                put(center(line), 4 + i as i32, line, C_RAINBOW[(i + self.tick as usize / 4) % C_RAINBOW.len()]);
            }
            let sub = "save the humanoids Y from the landers <o>";
            put(center(sub), 9, sub, C_HUMAN);
            put(center("HIGH SCORES"), 11, "HIGH SCORES", C_HUD);
            if self.table.is_empty() { put(center("none yet"), 12, "none yet", C_DIM); }
            // as many rows as fit above the help lines
            for (i, (score, name)) in self.table.iter().take(sh.saturating_sub(17)).enumerate() {
                let line = format!("{:>2}. {:<3} {:>7}", i + 1, name, score);
                put(center(&line), 12 + i as i32, &line, if i == 0 { C_GOLD } else { C_TEXT });
            }
            let (a, b) = ("arrows move   space fire   b smart bomb   p pause   q quit", "press SPACE to start");
            put(center(a), sh as i32 - 4, a, C_TEXT);
            put(center(b), sh as i32 - 3, b, if blink { C_YELLOW } else { C_ORANGE });
        } else if self.over {
            let a = "G A M E   O V E R";
            put(center(a), 4, a, C_RED);
            let (b, col) = match &self.name {
                Some(n) => (format!("NEW HIGH SCORE!  Your initials: {:_<3}  (Enter = save)", n), if blink { C_YELLOW } else { C_ORANGE }),
                None => ("space = play again    q = quit".to_string(), C_TEXT),
            };
            put(center(&b), 6, &b, col);
            put(center("HIGH SCORES"), 8, "HIGH SCORES", C_HUD);
            // as many rows as fit above the ground (6 on the smallest window)
            for (i, (score, name)) in self.table.iter().take(sh.saturating_sub(10)).enumerate() {
                let line = format!("{:>2}. {:<3} {:>7}", i + 1, name, score);
                put(center(&line), 9 + i as i32, &line, if i == 0 { C_GOLD } else { C_TEXT });
            }
        } else if self.paused {
            let (a, b) = ("P A U S E D", "p = resume    q = quit");
            put(center(a), sh as i32 / 2 - 1, a, if blink { C_YELLOW } else { C_ORANGE });
            put(center(b), sh as i32 / 2 + 1, b, C_TEXT);
        } else if self.tick < 150 {
            let (a, b) = ("arrows move   space fire   b smart bomb   p pause   q quit", "save the humanoids Y from the landers <o>");
            put(center(a), sh as i32 / 2 - 1, a, C_TEXT);
            put(center(b), sh as i32 / 2 + 1, b, C_HUMAN);
        }

        // buffer -> one string; only emit a colour code when it changes. Smart bomb = inverted screen.
        let mut out = String::from(if self.flash % 2 == 1 { "\x1b[H\x1b[7m" } else { "\x1b[H\x1b[27m" });
        let mut cur = None;
        for (r, row) in buf.chunks(sw).enumerate() {
            if r > 0 { out.push_str("\r\n"); }
            for &(ch, col) in row {
                if self.colors > 0 && cur != Some(col) {
                    if self.colors >= 256 { out.push_str(&format!("\x1b[38;5;{}m", col)); } else { out.push_str(&format!("\x1b[{}m", basic_color(col))); }
                    cur = Some(col);
                }
                out.push(ch);
            }
        }
        out
    }
}

/// Nearest of the 16 basic ANSI colours for each palette colour, for terminals without 256 colours.
fn basic_color(c: u8) -> u8 {
    match c {
        C_RED => 91,
        C_ORANGE | C_GOLD | 94 | 130 | 166 => 33, // yellow-brown
        C_YELLOW | 172 | 214 => 93,
        C_LANDER => 92,
        C_MUTANT | C_BULLET => 95,
        C_MUTANT2 => 35,
        C_HUD | C_HUMAN => 96,
        C_FRAME => 94,
        C_WHITE => 97,
        C_DIM => 90,
        _ => 37,
    }
}

/// Checks the terminal can run the game. Ok = how many colours to use (256, 16 or 0).
fn check_tty() -> Result<u16, String> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err("Defender needs a terminal. Run it directly, without a pipe or a redirect.".into());
    }
    let term = std::env::var("TERM").unwrap_or_default();
    // terminfo knows what TERM can do; `tput` reads it (ncurses, on macOS and Linux)
    let tput = |args: &[&str]| Command::new("tput").args(args).output().ok();
    let can_move_cursor = match tput(&["cup", "0", "0"]) {
        Some(out) => out.status.success(),
        None => !term.is_empty() && term != "dumb", // no tput: best guess from TERM
    };
    if !can_move_cursor {
        return Err(format!("Your terminal type (TERM={:?}) can't move the cursor, so the game can't draw.\nTry: TERM=xterm-256color cargo run --release", term));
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

fn main() {
    let colors = match check_tty() {
        Ok(c) => c,
        Err(msg) => { eprintln!("{}", msg); std::process::exit(1); }
    };
    // open audio before raw mode, so any ALSA warnings print as normal lines
    let audio = audio::Audio::new();
    let _term = Term(stty(&["-g"]));
    stty(&["raw", "-echo"]);
    print!("\x1b[?1049h\x1b[?25l\x1b[2J");

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin();
        let mut buf = [0u8; 64];
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 { break; }
            let mut i = 0;
            while i < n {
                let k = match buf[i] {
                    0x1b if i + 2 < n && (buf[i + 1] == b'[' || buf[i + 1] == b'O') => {
                        i += 2;
                        match buf[i] { b'A' => Some(Key::Up), b'B' => Some(Key::Down), b'C' => Some(Key::Right), b'D' => Some(Key::Left), _ => None }
                    }
                    0x1b => None,
                    c => Some(Key::Char(c)), // main decides: game key or a letter of your initials
                };
                if let Some(k) = k { if tx.send(k).is_err() { return; } }
                i += 1;
            }
        }
    });

    let (mut sw, mut sh) = term_size();
    let seed = || SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let mut g = Game::new(sw.max(MIN_W), sh.max(MIN_H), seed());
    g.table = load_scores();
    g.colors = colors;
    g.title = true;
    let frame = Duration::from_millis(33);
    let mut stdout = std::io::stdout();
    loop {
        let start = Instant::now();
        // ponytail: polls `stty size` 3 times a second instead of catching SIGWINCH (std has no signal API)
        if g.tick % 10 == 0 {
            let size = term_size();
            if size != (sw, sh) {
                (sw, sh) = size;
                g.resize(sw.max(MIN_W), sh.max(MIN_H));
                let _ = stdout.write_all(b"\x1b[0m\x1b[2J");
            }
        }
        if sw < MIN_W || sh < MIN_H {
            // too small to play: pause and say so
            let _ = write!(stdout, "\x1b[H\x1b[0m\x1b[2JWindow too small.\r\nMake it at least {}x{} (now {}x{}).\r\nq = quit", MIN_W, MIN_H, sw, sh);
            let _ = stdout.flush();
            g.tick += 1; // keeps the size check above running while paused
            if rx.try_iter().any(|k| matches!(k, Key::Char(b'q' | b'Q' | 3))) { return; }
            std::thread::sleep(frame);
            continue;
        }
        while let Ok(k) = rx.try_recv() {
            let k = match k {
                Key::Char(3) => return, // Ctrl-C (raw mode eats SIGINT)
                Key::Char(b' ') if g.title => { g.title = false; g.tick = 0; continue; } // tick 0 shows the help once more
                Key::Char(b'q' | b'Q') if g.title => return,
                Key::Char(_) if g.title => continue,
                Key::Char(c) if g.name.is_some() => {
                    if g.type_name(c) { save_scores(&g.table); }
                    continue;
                }
                Key::Char(b' ') => Key::Fire,
                Key::Char(b'b' | b'B' | b'\r') => Key::Bomb,
                Key::Char(b'q' | b'Q') => Key::Quit,
                Key::Char(b'p' | b'P') => {
                    if !g.over { g.paused = !g.paused; }
                    continue;
                }
                k => k,
            };
            match k {
                Key::Quit => return,
                Key::Fire if g.over && g.name.is_none() => {
                    let table = std::mem::take(&mut g.table);
                    g = Game::new(sw.max(MIN_W), sh.max(MIN_H), seed());
                    g.table = table;
                    g.colors = colors;
                }
                k => g.key(k),
            }
        }
        // tick keeps the resize check and blinking going
        if g.title { g.tick += 1; g.cam = wrap(g.cam + 0.5, g.w); } else if g.paused { g.tick += 1; } else { g.update(); }
        let mut frame_out = g.draw();
        let mut bell = false;
        for (i, &s) in g.sfx.iter().enumerate() {
            if g.sfx[..i].contains(&s) { continue; } // each sound once per frame
            match &audio {
                Some(a) => a.play(s),
                None => bell |= s != Sfx::Laser, // a bell on every shot is too much
            }
        }
        if bell { frame_out.push('\x07'); }
        g.sfx.clear();
        let _ = stdout.write_all(frame_out.as_bytes());
        let _ = stdout.flush();
        std::thread::sleep(frame.saturating_sub(start.elapsed()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enemy(x: f32, y: f32) -> Enemy { Enemy { o: Obj { x, y, vx: 0.0, vy: 0.0, life: 0 }, mutant: false, prey: None } }

    #[test]
    fn every_sound_is_audible_and_never_clips() {
        for s in SFX_ALL {
            let v = synth(s, 22_050.0);
            let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(v.len() > 1000 && peak > 0.05 && peak <= 1.0, "{:?}", s);
        }
        assert!(SFX_ALL.iter().enumerate().all(|(i, &s)| s as usize == i)); // play() indexes by variant
    }

    #[test]
    fn resize_keeps_playing_at_the_new_size() {
        let mut g = Game::new(120, 40, 42);
        g.ship.y = g.bot;
        g.resize(70, 20);
        assert_eq!(g.ship.y, 14.0);
        for _ in 0..100 { g.update(); }
        assert_eq!(g.draw().split("\r\n").count(), 20);
    }

    #[test]
    fn high_score_table() {
        let mut t = parse_scores("500 AAA\n900 BBB\njunk line\n500 CCC\n");
        assert_eq!(t, vec![(900, "BBB".into()), (500, "AAA".into()), (500, "CCC".into())]);
        for i in 0..20 { add_score(&mut t, 1000 + i, "ZZZ".into()); }
        assert_eq!(t.len(), 10);
        assert!(!qualifies(&t, 1010) && qualifies(&t, 1011) && !qualifies(&[], 0));
        // typing initials after game over
        let mut g = Game::new(80, 24, 42);
        g.score = 1234;
        g.name = Some(String::new());
        for c in *b"ab\x7fcd!e\r" { g.type_name(c); }
        assert_eq!(g.name, None);
        assert_eq!(g.table, vec![(1234, "ACD".into())]);
    }

    #[test]
    fn every_palette_colour_has_a_basic_fallback() {
        let all = [C_DIM, C_WHITE, C_HUD, C_FRAME, C_RED, C_ORANGE, C_YELLOW, C_GOLD, C_LANDER, C_MUTANT, C_MUTANT2, C_BULLET, C_HUMAN];
        for c in all.iter().chain(&C_HILLS).chain(&C_RAINBOW) { assert_ne!(basic_color(*c), 37, "colour {} falls back to plain white", c); }
    }

    #[test]
    fn title_screen_shows_logo_and_scores() {
        let rows = logo();
        assert!(rows.iter().all(|r| r.len() == rows[0].len()), "logo rows differ in width");
        assert!(rows[0].len() <= MIN_W);
        let mut g = Game::new(80, 30, 42);
        g.title = true;
        g.table = vec![(9999, "ACE".into())];
        let screen = g.draw();
        assert!(screen.contains(&rows[3]) && screen.contains(" 1. ACE    9999") && !screen.contains("<\x1b[38;5;226m")); // no lander (green < then yellow eye)
    }

    #[test]
    fn wraparound_distance() {
        assert_eq!(delta(1.0, 99.0, 100.0), 2.0);
        assert_eq!(delta(99.0, 1.0, 100.0), -2.0);
        assert_eq!(wrap(-1.0, 100.0), 99.0);
    }

    #[test]
    fn laser_kills_enemy_and_scores() {
        let mut g = Game::new(80, 24, 42);
        g.enemies = vec![enemy(10.0, g.ship.y)];
        g.humans.clear(); // no end-of-wave humanoid bonus in the score
        g.key(Key::Fire);
        for _ in 0..3 { g.update(); }
        assert_eq!(g.score, 150);
    }

    #[test]
    fn smart_bomb_kills_only_on_screen_enemies() {
        let mut g = Game::new(80, 24, 42);
        g.cam = 0.0;
        g.enemies = vec![enemy(10.0, 5.0), enemy(50.0, 8.0), enemy(200.0, 5.0)];
        g.key(Key::Bomb);
        assert_eq!(g.enemies.len(), 1);
        assert_eq!(g.enemies[0].o.x, 200.0);
        assert_eq!(g.bombs, 2);
    }

    #[test]
    fn lander_abducts_and_shot_drops_humanoid_for_rescue() {
        let mut g = Game::new(80, 24, 42);
        g.ship.x = 160.0; // far away, so nothing shoots or rams the ship
        let x = 20.0;
        let y = ground_y(&g.terrain, g.sh, x);
        g.humans = vec![Human { x, y, state: H::Walk }];
        g.enemies = vec![Enemy { prey: Some(0), ..enemy(x - 1.0, g.top) }];
        for _ in 0..200 { g.update(); if g.humans[0].state == H::Grabbed { break; } }
        assert_eq!(g.humans[0].state, H::Grabbed);
        for _ in 0..10 { g.update(); }
        g.kill_enemy(0);
        assert!(matches!(g.humans[0].state, H::Falling(_)));
        // catch it with the ship
        g.ship.x = g.humans[0].x - 1.0;
        g.ship.y = g.humans[0].y.round();
        g.update();
        assert_eq!(g.humans[0].state, H::Caught);
    }
}
