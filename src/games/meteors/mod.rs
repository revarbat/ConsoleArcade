//! Meteors: a ship in a wrap-around field. Turn, thrust, and shoot the drifting
//! rocks; big ones crack into smaller ones. Watch for the saucer that shoots back.
use crate::common::*;
use std::f32::consts::TAU;

pub const INFO: Info = Info {
    id: "meteors",
    name: "Meteors",
    logo,
    tagline: "crack the rocks before they crack you",
    help: "arrows turn/thrust   space fire   down hyperspace",
    keys: &[("left right", "turn"), ("up", "thrust"), ("space", "fire"), ("down", "hyperspace")],
    make: |w, h, seed| Box::new(Meteors::new(w, h, seed)),
};

fn logo() -> Vec<String> {
    const M: [&str; 4] = [" __  __ ", "|  \\/  |", "| |\\/| |", "|_|  |_|"];
    big_text("ETEORS").into_iter().zip(M).map(|(r, m)| format!("{} {}", m, r)).collect()
}

const THRUST: f32 = 0.18;
const MAX_V: f32 = 1.3; // in "visual" units: vertical speed counts double
const DRAG: f32 = 0.985;
const SHOT_V: f32 = 1.6;
const MAX_SHOTS: usize = 10;
const SHOT_RANGE: f32 = 0.9; // part of a full wrap a shot flies
const BONUS_EVERY: u32 = 10_000;
const SAFE: i32 = 90; // frames of blinking safety after a respawn

/// 16 headings, clockwise from up. Each ship is 5x3, centred on the '#';
/// spaces are see-through. NOSE is where the tip sits (and shots start).
const TURNS: usize = 16;
const SHIP: [[&str; 3]; TURNS] = [
    ["  ^  ", " /#\\ ", "     "], ["   ^ ", " /#| ", "     "], ["  __/", " /#/ ", "     "], ["     ", " -#> ", " /   "],
    [" \\   ", "  #> ", " /   "], [" \\   ", " -#> ", "     "], ["     ", " \\#\\ ", "  --\\"], ["     ", " \\#| ", "   v "],
    ["     ", " \\#/ ", "  v  "], ["     ", " |#/ ", " v   "], ["     ", " /#/ ", "/--  "], ["   / ", " <#- ", "     "],
    ["   / ", " <#  ", "   \\ "], ["     ", " <#- ", "   \\ "], ["\\__  ", " \\#\\ ", "     "], [" ^   ", " |#\\ ", "     "],
];
const NOSE: [(i32, i32); TURNS] = [
    (0, -1), (1, -1), (2, -1), (1, 0), (1, 0), (1, 0), (2, 1), (1, 1),
    (0, 1), (-1, 1), (-2, 1), (-1, 0), (-1, 0), (-1, 0), (-2, -1), (-1, -1),
];

// rock art by size (index 1 small, 2 medium, 3 large); spaces are see-through
const SMALL: [&[&str]; 3] = [&["@"], &["*"], &["o"]];
const MEDIUM: [&[&str]; 3] = [&["/^\\", "\\_/"], &["(o)", "`-'"], &[".-.", "'-'"]];
const LARGE: [&[&str]; 3] = [&[" ,-. ", "( o )", " `-' "], &["_/^\\_", "\\.  /", " \\_/ "], &[" .--.", "{ * }", " '--'"]];

#[derive(Clone, Copy)]
struct Obj { x: f32, y: f32, vx: f32, vy: f32, life: i32 }

#[derive(Clone, Copy)]
struct Rock { o: Obj, size: u8, look: usize }

impl Rock {
    fn art(&self) -> &'static [&'static str] {
        match self.size { 3 => LARGE[self.look % 3], 2 => MEDIUM[self.look % 3], _ => SMALL[self.look % 3] }
    }
}

struct Saucer { o: Obj, fire: i32 }

pub struct Meteors {
    w: f32, fh: f32, // field is w x fh; field row y is screen row y + 1
    ship: Obj, heading: usize, thrust: i32,
    shots: Vec<Obj>, rocks: Vec<Rock>, bullets: Vec<Obj>, sparks: Vec<Obj>,
    saucer: Option<Saucer>, saucer_in: i32,
    score: u32, next_bonus: u32, lives: u32, wave: u32,
    dead: i32, safe: i32, hyper_cd: i32, clear: i32, banner: i32,
    over: bool, sfx: Vec<Sfx>, tick: u64, rng: Rng,
}

/// Velocity for heading `h` at `speed`, vertical halved for tall cells.
fn dir(h: usize, speed: f32) -> (f32, f32) {
    let a = h as f32 * TAU / TURNS as f32;
    (a.sin() * speed, -a.cos() * speed * 0.5)
}

/// Where the thrust flame goes for heading `h`: just behind the ship.
fn tail(h: usize) -> (i32, i32) {
    let a = h as f32 * TAU / TURNS as f32;
    (-(a.sin() * 2.5).round() as i32, (a.cos() * 1.25).round() as i32)
}

impl Meteors {
    fn new(w: usize, h: usize, seed: u64) -> Meteors {
        let (w, fh) = (w as f32, (h - 1) as f32);
        let mut g = Meteors {
            w, fh,
            ship: Obj { x: w / 2.0, y: fh / 2.0, vx: 0.0, vy: 0.0, life: 0 }, heading: 0, thrust: 0,
            shots: vec![], rocks: vec![], bullets: vec![], sparks: vec![],
            saucer: None, saucer_in: 600,
            score: 0, next_bonus: BONUS_EVERY, lives: 3, wave: 0,
            dead: 0, safe: SAFE, hyper_cd: 0, clear: 0, banner: 0,
            over: false, sfx: vec![], tick: 0, rng: Rng::new(seed),
        };
        g.spawn_wave();
        g
    }

    fn alive(&self) -> bool { self.dead == 0 && !self.over }

    fn spawn_wave(&mut self) {
        self.wave += 1;
        self.banner = 60;
        let speed = 0.12 + 0.02 * self.wave.min(10) as f32;
        for _ in 0..(3 + self.wave).min(12) {
            // keep new rocks away from the ship
            let (mut x, mut y) = (0.0, 0.0);
            for _ in 0..20 {
                x = self.rng.range(0.0, self.w);
                y = self.rng.range(0.0, self.fh);
                let (dx, dy) = (delta(x, self.ship.x, self.w), 2.0 * delta(y, self.ship.y, self.fh));
                if dx * dx + dy * dy > 15.0 * 15.0 { break; }
            }
            let a = self.rng.range(0.0, TAU);
            let s = self.rng.range(speed, speed * 1.8);
            let look = self.rng.below(15);
            self.rocks.push(Rock { o: Obj { x, y, vx: a.cos() * s, vy: a.sin() * s * 0.5, life: 0 }, size: 3, look });
        }
    }

    fn explode(&mut self, x: f32, y: f32, n: usize) {
        for _ in 0..n {
            let a = self.rng.range(0.0, TAU);
            let s = self.rng.range(0.2, 1.2);
            let life = self.rng.range(10.0, 25.0) as i32;
            self.sparks.push(Obj { x, y, vx: a.cos() * s, vy: a.sin() * s * 0.5, life });
        }
    }

    /// Breaks rock i: large -> 2 medium, medium -> 2 small, small -> gone.
    fn split(&mut self, i: usize) {
        let r = self.rocks.swap_remove(i);
        self.score += match r.size { 3 => 20, 2 => 50, _ => 100 };
        self.explode(r.o.x, r.o.y, 6 * r.size as usize);
        self.sfx.push(if r.size == 1 { Sfx::Pop } else { Sfx::Boom });
        if r.size > 1 {
            for _ in 0..2 {
                let a = self.rng.range(0.0, TAU);
                let s = self.rng.range(0.15, 0.35) * (4 - r.size) as f32;
                let o = Obj { vx: r.o.vx * 0.6 + a.cos() * s, vy: r.o.vy * 0.6 + a.sin() * s * 0.5, ..r.o };
                self.rocks.push(Rock { o, size: r.size - 1, look: self.rng.below(15) });
            }
        }
    }

    fn kill_ship(&mut self) {
        self.sfx.push(Sfx::Die);
        self.explode(self.ship.x, self.ship.y, 50);
        self.lives -= 1;
        self.dead = 75;
        self.thrust = 0;
    }

    /// Does point (x, y) touch rock r? `pad` widens the rock.
    fn touches(&self, r: &Rock, x: f32, y: f32, pad: f32) -> bool {
        let art = r.art();
        let (wd, ht) = (art[0].len() as f32, art.len() as f32);
        let (dx, dy) = (delta(x, r.o.x, self.w), delta(y, r.o.y, self.fh));
        // art's top-left is at (x - wd/2, y - ht/2) rounded, like draw
        let top = -(ht / 2.0).floor() - 0.5 - pad;
        dx.abs() < wd / 2.0 + pad && dy > top && dy < top + ht + 2.0 * pad
    }

    fn hyperspace(&mut self) {
        if self.hyper_cd > 0 { return; }
        self.hyper_cd = 30;
        self.explode(self.ship.x, self.ship.y, 8);
        self.ship = Obj { x: self.rng.range(0.0, self.w), y: self.rng.range(0.0, self.fh), vx: 0.0, vy: 0.0, life: 0 };
        self.sfx.push(Sfx::Pump);
        if self.rng.below(12) == 0 { self.kill_ship(); } // the engine sometimes doesn't make it
    }
}

impl Game for Meteors {
    fn key(&mut self, k: Key) {
        if !self.alive() { return; }
        match k {
            Key::Left => self.heading = (self.heading + TURNS - 1) % TURNS,
            Key::Right => self.heading = (self.heading + 1) % TURNS,
            Key::Up => {
                let (dx, dy) = dir(self.heading, THRUST);
                let s = &mut self.ship;
                s.vx += dx;
                s.vy += dy;
                let v = (s.vx * s.vx + 4.0 * s.vy * s.vy).sqrt();
                if v > MAX_V { s.vx *= MAX_V / v; s.vy *= MAX_V / v; }
                self.thrust = 6;
                self.sfx.push(Sfx::Thrust);
            }
            Key::Down => self.hyperspace(),
            Key::Char(b' ') => if self.shots.len() < MAX_SHOTS {
                let (dx, dy) = dir(self.heading, SHOT_V);
                let (nx, ny) = NOSE[self.heading];
                let s = self.ship;
                let (vx, vy) = (dx + s.vx, dy + s.vy);
                // range: 90% of the way round the field, so a shot never wraps back to where it started
                let life = (SHOT_RANGE * (self.w / vx.abs()).min(self.fh / vy.abs())) as i32;
                self.shots.push(Obj { x: wrap(s.x + nx as f32, self.w), y: wrap(s.y + ny as f32, self.fh), vx, vy, life });
                self.sfx.push(Sfx::Laser);
            },
            Key::Char(_) => {}
        }
    }

    /// The field becomes the new window; everything wraps into it.
    fn resize(&mut self, w: usize, h: usize) {
        self.w = w as f32;
        self.fh = (h - 1) as f32;
        let (w, fh) = (self.w, self.fh);
        let fit = |o: &mut Obj| { o.x = wrap(o.x, w); o.y = wrap(o.y, fh); };
        fit(&mut self.ship);
        for o in self.shots.iter_mut().chain(&mut self.bullets).chain(&mut self.sparks) { fit(o); }
        for r in &mut self.rocks { fit(&mut r.o); }
        if let Some(u) = &mut self.saucer { u.o.y = wrap(u.o.y, fh); }
    }

    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.over }

    fn update(&mut self, sfx: &mut Vec<Sfx>) {
        let (w, fh) = (self.w, self.fh);
        self.tick += 1;
        for c in [&mut self.thrust, &mut self.safe, &mut self.hyper_cd, &mut self.banner] { *c = (*c - 1).max(0); }

        for s in &mut self.sparks { s.x = wrap(s.x + s.vx, w); s.y = wrap(s.y + s.vy, fh); s.vx *= 0.93; s.vy *= 0.93; s.life -= 1; }
        self.sparks.retain(|s| s.life > 0);

        if self.dead > 0 {
            self.dead -= 1;
            if self.dead == 0 {
                if self.lives == 0 { self.over = true; } else {
                    self.ship = Obj { x: w / 2.0, y: fh / 2.0, vx: 0.0, vy: 0.0, life: 0 };
                    self.heading = 0;
                    self.safe = SAFE;
                }
            }
        }
        if self.alive() {
            let s = &mut self.ship;
            s.x = wrap(s.x + s.vx, w);
            s.y = wrap(s.y + s.vy, fh);
            s.vx *= DRAG;
            s.vy *= DRAG;
        }

        for r in &mut self.rocks { r.o.x = wrap(r.o.x + r.o.vx, w); r.o.y = wrap(r.o.y + r.o.vy, fh); }

        // shots: 2 sub-steps per frame so they can't skip over a small rock
        let mut i = 0;
        while i < self.shots.len() {
            for _ in 0..2 {
                let o = &mut self.shots[i];
                o.x = wrap(o.x + o.vx / 2.0, w);
                o.y = wrap(o.y + o.vy / 2.0, fh);
                let (x, y) = (o.x, o.y);
                if let Some(j) = (0..self.rocks.len()).find(|&j| self.touches(&self.rocks[j], x, y, 0.0)) {
                    self.split(j);
                    self.shots[i].life = 0;
                    break;
                }
                if self.saucer.as_ref().is_some_and(|u| delta(x, u.o.x, w).abs() < 2.5 && delta(y, u.o.y, fh).abs() < 0.7) {
                    let u = self.saucer.take().unwrap();
                    self.score += if self.wave >= 4 { 1000 } else { 500 };
                    self.explode(u.o.x, u.o.y, 30);
                    self.sfx.push(Sfx::Bomb);
                    self.shots[i].life = 0;
                    break;
                }
            }
            self.shots[i].life -= 1;
            if self.shots[i].life <= 0 { self.shots.swap_remove(i); } else { i += 1; }
        }

        // the saucer: crosses the field now and then, shooting at the ship; better aim each wave
        self.saucer_in -= 1;
        if self.saucer.is_none() && self.saucer_in <= 0 && !self.over {
            let left = self.rng.f() < 0.5;
            let x = if left { -3.0 } else { w + 3.0 };
            let vx = if left { 0.35 } else { -0.35 } * (1.0 + 0.05 * self.wave as f32);
            self.saucer = Some(Saucer { o: Obj { x, y: self.rng.range(1.0, fh - 1.0), vx, vy: 0.0, life: 0 }, fire: 40 });
            self.saucer_in = (self.rng.range(500.0, 900.0) / (1.0 + 0.1 * self.wave as f32)) as i32;
            self.sfx.push(Sfx::Dive);
        }
        let alive = self.alive();
        let mut shot = None;
        if let Some(u) = &mut self.saucer {
            u.o.x += u.o.vx;
            u.o.y = wrap(u.o.y + (self.tick as f32 * 0.07).sin() * 0.12, fh);
            u.fire -= 1;
            if u.fire <= 0 {
                u.fire = (60 - 4 * self.wave as i32).max(25);
                if alive { shot = Some((u.o.x, u.o.y)); }
            }
            if u.o.x < -4.0 || u.o.x > w + 4.0 { self.saucer = None; }
        }
        if let Some((x, y)) = shot {
            let (dx, dy) = (delta(self.ship.x, x, w), 2.0 * delta(self.ship.y, y, fh));
            let err = (0.6 - 0.06 * self.wave as f32).max(0.08);
            let a = dy.atan2(dx) + self.rng.range(-err, err);
            self.bullets.push(Obj { x: wrap(x, w), y, vx: a.cos() * 0.9, vy: a.sin() * 0.45, life: 70 });
            self.sfx.push(Sfx::Hit);
        }
        for b in &mut self.bullets { b.x = wrap(b.x + b.vx, w); b.y = wrap(b.y + b.vy, fh); b.life -= 1; }
        self.bullets.retain(|b| b.life > 0);

        if self.alive() && self.safe == 0 {
            let (sx, sy) = (self.ship.x, self.ship.y);
            if let Some(j) = (0..self.rocks.len()).find(|&j| self.touches(&self.rocks[j], sx, sy, 0.0)) {
                self.split(j);
                self.kill_ship();
            } else if self.saucer.as_ref().is_some_and(|u| delta(sx, u.o.x, w).abs() < 3.0 && delta(sy, u.o.y, fh).abs() < 1.0) {
                let u = self.saucer.take().unwrap();
                self.explode(u.o.x, u.o.y, 30);
                self.kill_ship();
            } else if let Some(k) = self.bullets.iter().position(|b| delta(b.x, sx, w).abs() < 0.8 && delta(b.y, sy, fh).abs() < 0.6) {
                self.bullets.swap_remove(k);
                self.kill_ship();
            }
        }

        while self.score >= self.next_bonus { self.lives += 1; self.next_bonus += BONUS_EVERY; self.sfx.push(Sfx::Rescue); }

        if self.rocks.is_empty() && !self.over {
            self.clear += 1;
            if self.clear == 1 { self.sfx.push(Sfx::Warp); }
            if self.clear >= 60 { self.clear = 0; self.spawn_wave(); }
        }
        sfx.append(&mut self.sfx);
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        let (w, fh) = (self.w, self.fh);
        let blink = self.tick / 4 % 2 == 0;
        let at = |x: f32, y: f32| (x.round() as i32, y.round() as i32 + 1);

        // a still star field, seeded so it doesn't swim about
        let mut r = Rng::new(7);
        for _ in 0..(w * fh / 60.0) as usize {
            let (x, y) = (r.range(0.0, w) as i32, r.range(0.0, fh) as i32 + 1);
            scr.put(x, y, ".", if (self.tick / 16 + x as u64) % 11 == 0 { C_WHITE } else { C_DIM });
        }

        for rock in &self.rocks {
            let art = rock.art();
            let col = if rock.size == 3 { C_EARTH[rock.look % 3] } else { C_EARTH[2 + rock.look % 3] };
            let (wd, ht) = (art[0].len() as i32, art.len() as i32);
            let (cx, cy) = at(rock.o.x, rock.o.y);
            // also draw the copies just past each edge, so rocks slide smoothly across the wrap
            for ox in [-(w as i32), 0, w as i32] {
                for oy in [-(fh as i32), 0, fh as i32] {
                    for (k, line) in art.iter().enumerate() {
                        let y = cy - ht / 2 + k as i32 + oy;
                        if y < 1 { continue; }
                        for (c, ch) in line.chars().enumerate() {
                            if ch != ' ' { scr.put(cx - wd / 2 + c as i32 + ox, y, &ch.to_string(), col); }
                        }
                    }
                }
            }
        }

        if let Some(u) = &self.saucer {
            let (x, y) = at(u.o.x, u.o.y);
            scr.put(x - 2, y, "<( )>", if blink { C_MAGENTA } else { C_PURPLE });
            scr.put(x, y, if blink { "O" } else { "o" }, C_GREEN);
        }
        for b in &self.bullets { let (x, y) = at(b.x, b.y); scr.put(x, y, if blink { "*" } else { "x" }, if blink { C_PINK } else { C_RED }); }
        for s in &self.shots { let (x, y) = at(s.x, s.y); scr.put(x, y, "+", if blink { C_WHITE } else { C_LIGHT_CYAN }); }
        for s in &self.sparks {
            let col = match s.life { 19.. => C_WHITE, 13..=18 => C_YELLOW, 7..=12 => C_ORANGE, _ => C_RED };
            let (x, y) = at(s.x, s.y);
            scr.put(x, y, if s.life > 10 { "*" } else { "." }, col);
        }

        if self.alive() && (self.safe == 0 || blink) {
            let (x, y) = at(self.ship.x, self.ship.y);
            let (tx, ty) = tail(self.heading);
            if self.thrust > 0 { scr.put(x + tx, y + ty, if blink { "*" } else { "~" }, if blink { C_ORANGE } else { C_YELLOW }); }
            for (k, line) in SHIP[self.heading].iter().enumerate() {
                for (c, ch) in line.chars().enumerate() {
                    if ch != ' ' { scr.put(x + c as i32 - 2, y + k as i32 - 1, &ch.to_string(), if ch == '#' { C_WHITE } else { C_CYAN }); }
                }
            }
        }

        if self.banner > 0 && !self.over {
            scr.put_center(fh as i32 / 2 - 2, &format!("W A V E   {}", self.wave), C_RAINBOW[(self.tick / 3) as usize % C_RAINBOW.len()]);
        } else if self.clear > 0 {
            scr.put_center(fh as i32 / 2 - 2, "FIELD CLEAR", if blink { C_GREEN } else { C_YELLOW });
        }

        // HUD last, so wrapped rocks never cover it
        scr.fill(0, 0, scr.w, 1);
        scr.put(0, 0, &format!("SCORE {:06}", self.score), C_CYAN);
        scr.put(14, 0, &format!("HI {:06}", hi), C_GOLD);
        scr.put(25, 0, "SHIPS", C_TEXT);
        scr.put(31, 0, &"^".repeat(self.lives.min(8) as usize), C_LIGHT_CYAN);
        scr.put(40, 0, &format!("WAVE {}", self.wave), C_GREEN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rock(x: f32, y: f32, size: u8) -> Rock { Rock { o: Obj { x, y, vx: 0.0, vy: 0.0, life: 0 }, size, look: 0 } }

    fn quiet(w: usize, h: usize) -> Meteors {
        let mut g = Meteors::new(w, h, 42);
        g.saucer_in = i32::MAX;
        g
    }

    #[test]
    fn shot_splits_large_rock_into_two_medium() {
        let mut g = quiet(80, 24);
        let (sx, sy) = (g.ship.x, g.ship.y);
        g.rocks = vec![rock(sx + 10.0, sy, 3), rock(1.0, 1.0, 1)]; // second rock keeps the wave going
        g.heading = 4; // facing right
        g.key(Key::Char(b' '));
        for _ in 0..8 { g.update(&mut vec![]); }
        assert_eq!(g.score, 20);
        assert_eq!(g.rocks.iter().filter(|r| r.size == 2).count(), 2);
        assert!(g.shots.is_empty());
    }

    #[test]
    fn shots_fly_most_of_the_way_round_but_not_all() {
        for (w, h, heading) in [(80, 24, 4), (200, 50, 4), (200, 50, 0), (80, 24, 2)] {
            let mut g = quiet(w, h);
            g.rocks = vec![];
            g.heading = heading;
            g.key(Key::Char(b' '));
            let o = g.shots[0];
            let (fx, fy) = (o.vx.abs() * o.life as f32 / g.w, o.vy.abs() * o.life as f32 / g.fh);
            assert!(fx.max(fy) > 0.85 && fx.max(fy) < 1.0, "{w}x{h} heading {heading}: {fx} {fy}");
        }
    }

    #[test]
    fn small_rock_is_destroyed_and_wave_ends() {
        let mut g = quiet(80, 24);
        g.rocks = vec![rock(5.0, 5.0, 1)];
        g.split(0);
        assert!(g.rocks.is_empty());
        assert_eq!(g.score, 100);
        for _ in 0..60 { g.update(&mut vec![]); }
        assert_eq!(g.wave, 2);
        assert_eq!(g.rocks.len(), 5);
    }

    #[test]
    fn ship_wraps_around_the_edge() {
        let mut g = quiet(80, 24);
        g.rocks = vec![rock(40.0, 2.0, 1)];
        g.ship.x = 79.5;
        g.ship.vx = 1.0;
        g.update(&mut vec![]);
        assert!(g.ship.x < 2.0, "{}", g.ship.x);
    }

    #[test]
    fn ship_dies_on_rock_and_game_ends() {
        let mut g = quiet(80, 24);
        g.lives = 1;
        g.safe = 0;
        g.rocks = vec![rock(g.ship.x, g.ship.y, 3), rock(1.0, 1.0, 1)];
        g.update(&mut vec![]);
        assert!(!g.alive());
        for _ in 0..80 { g.update(&mut vec![]); }
        assert!(g.over());
    }

    #[test]
    fn resize_keeps_everything_in_the_field() {
        let mut g = Meteors::new(200, 50, 42);
        g.ship.x = 190.0;
        g.ship.y = 45.0;
        g.rocks.push(rock(150.0, 40.0, 3));
        g.resize(60, 20);
        assert!(g.ship.x < 60.0 && g.ship.y < 19.0);
        assert!(g.rocks.iter().all(|r| r.o.x < 60.0 && r.o.y < 19.0));
        for _ in 0..300 { g.update(&mut vec![]); }
        let mut scr = Screen::new(60, 20);
        g.draw(&mut scr, 0);
        assert!(scr.text().starts_with("SCORE"));
    }

    #[test]
    fn every_heading_has_a_nose_and_a_clear_tail() {
        for h in 0..TURNS {
            let cell = |(x, y): (i32, i32)| SHIP[h].get((y + 1) as usize).and_then(|r| r.chars().nth((x + 2) as usize)).unwrap_or(' ');
            assert!(SHIP[h].iter().all(|r| r.len() == 5) && cell((0, 0)) == '#', "heading {h}");
            assert_ne!(cell(NOSE[h]), ' ', "heading {h} nose");
            assert_eq!(cell(tail(h)), ' ', "heading {h} tail");
        }
    }

    #[test]
    fn logo_rows_line_up() {
        let l = logo();
        assert!(l.iter().all(|r| r.chars().count() == l[0].chars().count() && r.len() <= 56));
    }

    #[test]
    fn flying_into_the_saucer_costs_both() {
        let mut g = quiet(80, 24);
        g.safe = 0;
        g.rocks = vec![rock(1.0, 1.0, 1)];
        g.saucer = Some(Saucer { o: Obj { x: g.ship.x, y: g.ship.y, vx: 0.0, vy: 0.0, life: 0 }, fire: 99 });
        g.update(&mut vec![]);
        assert!(g.saucer.is_none() && !g.alive() && g.lives == 2);
    }
}
