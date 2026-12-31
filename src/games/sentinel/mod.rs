//! Sentinel: side-scrolling shooter. Fly over a looping world, shoot the landers
//! before they carry the humanoids away, catch the ones that fall.
use crate::common::*;
use std::f32::consts::TAU;

pub const INFO: Info = Info {
    id: "sentinel",
    name: "Sentinel",
    logo: || big_text("SENTINEL"),
    tagline: "save the humanoids Y from the landers <o>",
    help: "arrows fly   space fire   b smart bomb",
    keys: &[("arrows", "fly"), ("space", "fire"), ("b", "smart bomb")],
    make: |w, h, seed| Box::new(Sentinel::new(w, h, seed)),
};

const ACCEL: f32 = 0.7;
const MAX_V: f32 = 2.5;
const FRICTION: f32 = 0.95;
const HUMANS: usize = 10;
const BONUS_EVERY: u32 = 10_000;
const WORLD: usize = 480; // columns before the world wraps around; fixed so a window resize keeps the game going

const C_LANDER: u8 = C_GREEN;
const C_MUTANT: u8 = C_MAGENTA;
const C_MUTANT2: u8 = C_PURPLE;
const C_BULLET: u8 = C_PINK;
const C_HUMAN: u8 = C_LIGHT_CYAN;

/// Row a humanoid stands on at world column x.
fn ground_y(terrain: &[usize], sh: usize, x: f32) -> f32 {
    (sh - 2 - terrain[x as usize % terrain.len()]) as f32
}

#[derive(Clone, Copy)]
struct Obj { x: f32, y: f32, vx: f32, vy: f32, life: i32 }

/// Landers hunt humanoids. One that carries a humanoid to the top turns into a mutant that chases you.
struct Enemy { o: Obj, mutant: bool, prey: Option<usize> }

#[derive(Clone, Copy, PartialEq, Debug)]
enum H { Walk, Grabbed, Falling(f32), Caught, Dead } // Falling holds the row it started falling from

struct Human { x: f32, y: f32, state: H }

pub struct Sentinel {
    w: f32, sw: usize, sh: usize, top: f32, bot: f32,
    terrain: Vec<usize>,
    ship: Obj, dir: f32, cam: f32,
    lasers: Vec<Obj>, enemies: Vec<Enemy>, bullets: Vec<Obj>, sparks: Vec<Obj>, humans: Vec<Human>,
    score: u32, next_bonus: u32, lives: u32, bombs: u32, wave: u32,
    dead: i32, flash: i32, sfx: Vec<Sfx>, over: bool,
    tick: u64, rng: Rng,
}

impl Sentinel {
    fn new(sw: usize, sh: usize, seed: u64) -> Sentinel {
        let w = WORLD as f32;
        let (top, bot) = (3.0, (sh - 6) as f32);
        let terrain = (0..WORLD).map(|x| {
            let t = x as f32 / w * TAU;
            (2.0 + 1.2 * (3.0 * t).sin() + 0.8 * (7.0 * t).sin() + 0.5 * (17.0 * t).sin()).round().clamp(0.0, 4.0) as usize
        }).collect();
        let ship = Obj { x: 0.0, y: ((top + bot) / 2.0).round(), vx: 0.0, vy: 0.0, life: 0 };
        let mut g = Sentinel {
            w, sw, sh, top, bot, terrain, ship, dir: 1.0, cam: w - sw as f32 * 0.3,
            lasers: vec![], enemies: vec![], bullets: vec![], sparks: vec![], humans: vec![],
            score: 0, next_bonus: BONUS_EVERY, lives: 3, bombs: 3, wave: 0,
            dead: 0, flash: 0, sfx: vec![], over: false, tick: 0, rng: Rng::new(seed),
        };
        g.spawn_wave();
        g
    }

    fn alive(&self) -> bool { self.dead == 0 && !self.over }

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
}

impl Game for Sentinel {
    fn key(&mut self, k: Key) {
        if !self.alive() { return; }
        let s = &mut self.ship;
        match k {
            Key::Up => s.y = (s.y - 1.0).max(self.top),
            Key::Down => s.y = (s.y + 1.0).min(self.bot),
            Key::Left => { self.dir = -1.0; s.vx = (s.vx - ACCEL).max(-MAX_V) }
            Key::Right => { self.dir = 1.0; s.vx = (s.vx + ACCEL).min(MAX_V) }
            Key::Char(b' ') => if self.lasers.len() < 5 {
                let x = wrap(s.x + if self.dir > 0.0 { 4.0 } else { -1.0 }, self.w);
                self.lasers.push(Obj { x, y: s.y, vx: self.dir * 4.0 + s.vx, vy: 0.0, life: 20 });
                self.sfx.push(Sfx::Laser);
            },
            Key::Char(b'b' | b'B' | b'\r') => self.smart_bomb(),
            Key::Char(_) => {}
        }
    }

    /// New window size: only the view and the floor of the sky move; the world stays the same.
    fn resize(&mut self, sw: usize, sh: usize) {
        self.sw = sw;
        self.sh = sh;
        self.bot = (sh - 6) as f32;
        self.ship.y = self.ship.y.min(self.bot);
        for e in &mut self.enemies { if e.prey.is_none() { e.o.y = e.o.y.min(self.bot); } }
    }

    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.over }

    fn update(&mut self, sfx: &mut Vec<Sfx>) {
        let w = self.w;
        self.tick += 1;
        self.flash = (self.flash - 1).max(0);

        for s in &mut self.sparks { s.x = wrap(s.x + s.vx, w); s.y += s.vy; s.vx *= 0.93; s.life -= 1; }
        self.sparks.retain(|s| s.life > 0);

        if self.dead > 0 {
            self.dead -= 1;
            if self.dead == 0 && self.lives == 0 { self.over = true; }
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
                    let i = self.rng.below(self.humans.len());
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
        sfx.append(&mut self.sfx);
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        let (sw, sh, w) = (self.sw, self.sh, self.w);
        let scrx = |x: f32| (x - self.cam).rem_euclid(w).floor() as i32;
        let blink = self.tick / 4 % 2 == 0;
        let humans: Vec<&Human> = self.humans.iter().filter(|h| h.state != H::Dead).collect();
        scr.invert = self.flash % 2 == 1; // smart bomb flash

        // terrain
        let ground = sh as i32 - 1;
        let cam = self.cam.floor() as usize;
        for c in 0..sw {
            let x = (cam + c) % self.terrain.len();
            let (h, hn) = (self.terrain[x] as i32, self.terrain[(x + 1) % self.terrain.len()] as i32);
            let (row, ch) = if hn > h { (ground - h, "/") } else if hn < h { (ground - hn, "\\") } else { (ground - h, "_") };
            scr.put(c as i32, row, ch, C_EARTH[h.max(hn) as usize]); // darker low, brighter on peaks
        }

        for h in &humans {
            let col = if h.state == H::Grabbed && blink { C_RED } else { C_HUMAN };
            scr.put(scrx(h.x), h.y.round() as i32, "Y", col);
        }
        for e in &self.enemies {
            let (x, y) = (scrx(e.o.x), e.o.y.round() as i32);
            if e.mutant {
                scr.put(x, y, if blink { "}X{" } else { "]X[" }, if blink { C_MUTANT } else { C_MUTANT2 });
            } else {
                scr.put(x, y, "< >", C_LANDER);
                scr.put(x + 1, y, if blink { "o" } else { "O" }, C_YELLOW); // yellow eye
            }
        }
        for b in &self.bullets { scr.put(scrx(b.x), b.y.round() as i32, if blink { "*" } else { "+" }, if blink { C_BULLET } else { C_WHITE }); }
        for l in &self.lasers {
            // rainbow beam that ripples
            let back = -l.vx.signum();
            for k in (0..5).rev() {
                let col = if k == 0 { C_WHITE } else { C_RAINBOW[(k + self.tick as usize) % C_RAINBOW.len()] };
                scr.put(scrx(l.x + back * k as f32), l.y as i32, if k == 0 { "=" } else { "-" }, col);
            }
        }
        for s in &self.sparks {
            // white hot, then yellow, orange, red as it cools
            let col = match s.life { 19.. => C_WHITE, 13..=18 => C_YELLOW, 7..=12 => C_ORANGE, _ => C_RED };
            scr.put(scrx(s.x), s.y.round() as i32, if s.life > 10 { "*" } else { "." }, col);
        }

        if self.alive() {
            let (x, y) = (scrx(self.ship.x), self.ship.y as i32);
            // red tail, white body, cyan nose
            let (tail, nose) = if self.dir > 0.0 { (x, x + 3) } else { (x + 3, x) };
            scr.put(x + 1, y, "==", C_WHITE);
            scr.put(tail, y, "-", C_RED);
            scr.put(nose, y, if self.dir > 0.0 { ">" } else { "<" }, C_CYAN);
            if self.ship.vx.abs() > 0.5 { scr.put(if self.dir > 0.0 { x - 1 } else { x + 4 }, y, "~", if blink { C_ORANGE } else { C_YELLOW }); }
        }

        // HUD, scanner (whole world squeezed into one row), divider: last, so sparks never cover them
        scr.fill(0, 0, sw, 3);
        let hud = format!("SCORE {:06}  HI {:06}  SHIPS {}  BOMBS {}  HUMANS {}  WAVE {}",
            self.score, hi, self.lives, self.bombs, humans.len(), self.wave);
        scr.put(0, 0, &hud, C_CYAN);
        let map = |x: f32| (x / w * sw as f32) as i32;
        scr.put(map(self.cam), 1, "[", C_DIM);
        scr.put(map(wrap(self.cam + sw as f32, w)), 1, "]", C_DIM);
        for h in &humans { scr.put(map(h.x), 1, ".", C_HUMAN); }
        for e in &self.enemies { scr.put(map(e.o.x), 1, "x", if e.mutant { C_MUTANT } else { C_LANDER }); }
        if self.alive() { scr.put(map(self.ship.x), 1, "@", C_WHITE); }
        scr.put(0, 2, &"=".repeat(sw), C_BLUE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enemy(x: f32, y: f32) -> Enemy { Enemy { o: Obj { x, y, vx: 0.0, vy: 0.0, life: 0 }, mutant: false, prey: None } }

    #[test]
    fn laser_kills_enemy_and_scores() {
        let mut g = Sentinel::new(80, 24, 42);
        g.enemies = vec![enemy(10.0, g.ship.y)];
        g.humans.clear(); // no end-of-wave humanoid bonus in the score
        g.key(Key::Char(b' '));
        for _ in 0..3 { g.update(&mut vec![]); }
        assert_eq!(g.score, 150);
    }

    #[test]
    fn smart_bomb_kills_only_on_screen_enemies() {
        let mut g = Sentinel::new(80, 24, 42);
        g.cam = 0.0;
        g.enemies = vec![enemy(10.0, 5.0), enemy(50.0, 8.0), enemy(200.0, 5.0)];
        g.key(Key::Char(b'b'));
        assert_eq!(g.enemies.len(), 1);
        assert_eq!(g.enemies[0].o.x, 200.0);
        assert_eq!(g.bombs, 2);
    }

    #[test]
    fn lander_abducts_and_shot_drops_humanoid_for_rescue() {
        let mut g = Sentinel::new(80, 24, 42);
        g.ship.x = 160.0; // far away, so nothing shoots or rams the ship
        let x = 20.0;
        let y = ground_y(&g.terrain, g.sh, x);
        g.humans = vec![Human { x, y, state: H::Walk }];
        g.enemies = vec![Enemy { prey: Some(0), ..enemy(x - 1.0, g.top) }];
        for _ in 0..200 { g.update(&mut vec![]); if g.humans[0].state == H::Grabbed { break; } }
        assert_eq!(g.humans[0].state, H::Grabbed);
        for _ in 0..10 { g.update(&mut vec![]); }
        g.kill_enemy(0);
        assert!(matches!(g.humans[0].state, H::Falling(_)));
        // catch it with the ship
        g.ship.x = g.humans[0].x - 1.0;
        g.ship.y = g.humans[0].y.round();
        g.update(&mut vec![]);
        assert_eq!(g.humans[0].state, H::Caught);
    }

    #[test]
    fn resize_keeps_playing_at_the_new_size() {
        let mut g = Sentinel::new(120, 40, 42);
        g.ship.y = g.bot;
        g.resize(70, 20);
        assert_eq!(g.ship.y, 14.0);
        for _ in 0..100 { g.update(&mut vec![]); }
        let mut scr = Screen::new(70, 20);
        g.draw(&mut scr, 0);
        assert!(scr.text().contains("SCORE"));
    }

    /// One humanoid at x = 20 in this state, and one far lander, so no new wave starts. The ship is far off.
    fn one_human(up: f32, state: impl Fn(f32) -> H) -> Sentinel {
        let mut g = Sentinel::new(80, 24, 42);
        let y = ground_y(&g.terrain, g.sh, 20.0) - up;
        g.humans = vec![Human { x: 20.0, y, state: state(y) }];
        g.enemies = vec![enemy(300.0, 5.0)];
        g.ship.x = 160.0;
        g
    }

    #[test]
    fn a_short_fall_is_safe_and_a_long_one_is_not() {
        for (up, end, score) in [(3.0, H::Walk, 250), (9.0, H::Dead, 0)] {
            let mut g = one_human(up, H::Falling);
            for _ in 0..80 { g.update(&mut vec![]); }
            assert_eq!((g.humans[0].state, g.score), (end, score), "fell {up}");
        }
    }

    #[test]
    fn a_caught_humanoid_is_set_down_low_or_dropped_when_you_die() {
        let mut g = one_human(9.0, |_| H::Caught);
        g.update(&mut vec![]);
        assert_eq!((g.humans[0].state, g.humans[0].x, g.humans[0].y), (H::Caught, 161.5, g.ship.y + 1.0));
        g.ship.y = g.bot;
        g.update(&mut vec![]);
        assert_eq!((g.humans[0].state, g.score), (H::Walk, 500));
        g.humans[0].state = H::Caught;
        g.kill_ship();
        g.update(&mut vec![]);
        assert!(matches!(g.humans[0].state, H::Falling(_)));
    }

    #[test]
    fn a_lander_gives_up_prey_that_is_gone() {
        let mut g = one_human(0.0, |_| H::Dead);
        g.enemies[0].prey = Some(0);
        g.update(&mut vec![]);
        assert_eq!(g.enemies[0].prey, None);
    }

    #[test]
    fn a_bullet_kills_the_ship() {
        let mut g = one_human(0.0, |_| H::Walk);
        g.bullets = vec![Obj { x: g.ship.x + 1.0, y: g.ship.y, vx: 0.0, vy: 0.0, life: 9 }];
        g.update(&mut vec![]);
        assert_eq!((g.lives, g.alive()), (2, false));
    }

    #[test]
    fn sparks_never_cover_the_score() {
        let mut g = Sentinel::new(80, 24, 42);
        g.sparks = (0..80).map(|x| Obj { x: g.cam + x as f32, y: 0.0, vx: 0.0, vy: 0.0, life: 20 }).collect();
        let mut scr = Screen::new(80, 24);
        g.draw(&mut scr, 0);
        assert!(!scr.text().lines().next().unwrap().contains('*'));
    }
}
