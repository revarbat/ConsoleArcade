//! Vortex: a tube shooter. Ride the rim of a vortex and blast what climbs out of it.
use crate::common::*;
use std::f32::consts::{PI, TAU};

pub const INFO: Info = Info {
    id: "vortex",
    name: "Vortex",
    logo,
    tagline: "hold the rim - nothing climbs out of the vortex",
    help: "left/right move   space fire   b zapper (once a level)",
    keys: &[("left right", "move round the rim"), ("space", "fire"), ("b", "zapper, once a level")],
    make: |w, h, seed| Box::new(Vortex::new(w, h, seed)),
};

fn logo() -> Vec<String> {
    let v = ["__   __", "\\ \\ / /", " \\ V / ", "  \\_/  "];
    let x = ["__  __", "\\ \\/ /", " >  < ", "/_/\\_\\"];
    let orte = big_text("ORTE");
    (0..4).map(|r| format!("{} {} {}", v[r], orte[r], x[r])).collect()
}

const BONUS_EVERY: u32 = 10_000;
const SHOT_SPEED: f32 = 0.07;
const MAX_SHOTS: usize = 6;
const WARP_FRAMES: f32 = 60.0;
const SHIP_DEPTH: f32 = 1.07; // just outside the rim
const GRAB_FRAMES: u32 = 12; // a climber on the rim in your lane gets you after this long
/// (rim, lanes) colours, one pair per level.
const COLORS: [(u8, u8); 8] = [
    (C_CYAN, C_BLUE), (C_GREEN, C_DARK_GREEN), (C_MAGENTA, C_PURPLE), (C_ORANGE, C_BROWN),
    (C_YELLOW, C_GOLD), (C_PINK, C_PURPLE), (C_RED, C_BROWN), (C_LIGHT_CYAN, C_BLUE),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Drone, Hopper, Seeder, Splitter, Dart, Spore }
use Kind::*;

impl Kind {
    /// (small glyph deep in the tube, big glyph near the rim, colour)
    fn look(self) -> (&'static str, &'static str, u8) {
        match self {
            Drone => ("o", "(o)", C_GREEN),
            Hopper => ("z", "/z\\", C_MAGENTA),
            Seeder => ("s", "{s}", C_ORANGE),
            Splitter => ("%", "[%]", C_RED),
            Dart => ("x", ">x<", C_LIGHT_CYAN),
            Spore => ("+", "+", C_PINK),
        }
    }
    fn points(self) -> u32 {
        match self { Drone => 150, Hopper => 200, Seeder => 250, Splitter => 300, Dart => 100, Spore => 25 }
    }
    /// Depth per frame at level 1.
    fn speed(self) -> f32 {
        match self { Drone => 0.006, Hopper => 0.007, Seeder => 0.004, Splitter => 0.005, Dart => 0.011, Spore => 0.0 }
    }
}

/// depth 0 = the centre of the tube, 1 = the rim. Spores sit still and block shots.
struct Enemy { kind: Kind, lane: usize, depth: f32, hp: u8, timer: u32, grab: u32 }

#[derive(Clone, Copy)]
struct Shot { lane: usize, depth: f32 }

/// Explosion bits, in tube units so a resize keeps them in place.
struct Spark { x: f32, y: f32, vx: f32, vy: f32, life: i32, col: u8 }

/// Rim points of the level's shape in -1..1 (y down), and whether it closes into a loop.
fn shape(level: u32) -> (Vec<(f32, f32)>, bool) {
    let polar = |n: usize, r: &dyn Fn(f32) -> f32| -> Vec<(f32, f32)> {
        // starts at the bottom and goes right along the bottom, so Right = +1 lane there
        (0..n).map(|i| { let a = PI / 2.0 - i as f32 * TAU / n as f32; let r = r(a); (r * a.cos(), r * a.sin()) }).collect()
    };
    let open = |f: &dyn Fn(f32) -> f32| -> Vec<(f32, f32)> {
        (0..15).map(|i| { let x = i as f32 / 7.0 - 1.0; (x, f(x)) }).collect()
    };
    match (level - 1) % 8 {
        0 => (polar(16, &|_| 1.0), true),
        1 => (polar(16, &|a| 1.0 / a.cos().abs().max(a.sin().abs())), true), // square
        2 => (open(&|_| 0.85), false),                                         // flat
        3 => {
            let mut p = polar(16, &|_| 1.0); // star: every other point pulled in
            for (i, q) in p.iter_mut().enumerate() { if i % 2 == 1 { q.0 *= 0.55; q.1 *= 0.55; } }
            (p, true)
        }
        4 => (open(&|x| 0.95 - 1.1 * x.abs()), false),                            // V
        5 => (polar(16, &|a| 0.55 + 0.45 * (2.0 * a).cos().abs()), true),         // clover
        6 => (polar(15, &|a| 0.5 / ((a + PI / 2.0).rem_euclid(TAU / 3.0) - PI / 3.0).cos()), true), // triangle
        _ => (open(&|x| 0.7 + 0.2 * (x * TAU).sin()), false),                      // wave
    }
}

/// One lane over (dir = -1 or +1): wraps on closed shapes, stops at the ends of open ones.
fn step(lane: usize, dir: i32, lanes: usize, closed: bool) -> usize {
    if closed { (lane as i32 + dir).rem_euclid(lanes as i32) as usize } else { (lane as i32 + dir).clamp(0, lanes as i32 - 1) as usize }
}

/// Maps tube units to screen cells. Row 0 is the HUD, so the tube lives in rows 1..h.
struct View { cx: f32, cy: f32, rx: f32, ry: f32 }

impl View {
    fn new(w: usize, h: usize, zoom: f32) -> View {
        let rx = ((h as f32 - 2.0) / 1.12).min(w as f32 / 2.0 - 4.0); // cells are ~2x taller than wide: rx = 2 ry
        View { cx: w as f32 / 2.0, cy: h as f32 / 2.0, rx: rx * zoom, ry: rx / 2.0 * zoom }
    }
    fn at(&self, (x, y): (f32, f32)) -> (i32, i32) {
        ((self.cx + x * self.rx).round() as i32, (self.cy + y * self.ry).round() as i32)
    }
}

/// put that never touches the HUD row.
fn plot(scr: &mut Screen, x: i32, y: i32, s: &str, col: u8) { if y >= 1 { scr.put(x, y, s, col); } }

/// A straight line of slope characters from a to b.
fn line(scr: &mut Screen, a: (i32, i32), b: (i32, i32), col: u8) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let ch = if dy.abs() > dx.abs() { "|" } else if dy.abs() * 4 <= dx.abs() { "-" } else if (dx > 0) == (dy > 0) { "\\" } else { "/" };
    let n = dx.abs().max(dy.abs()).max(1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        plot(scr, (a.0 as f32 + dx as f32 * t).round() as i32, (a.1 as f32 + dy as f32 * t).round() as i32, ch, col);
    }
}

pub struct Vortex {
    w: usize, h: usize,
    rim: Vec<(f32, f32)>, inner: Vec<(f32, f32)>, closed: bool,
    lane: usize, shots: Vec<Shot>, enemies: Vec<Enemy>, sparks: Vec<Spark>,
    score: u32, next_bonus: u32, lives: u32, level: u32, zap: bool,
    to_spawn: u32, spawn_in: u32, banner: u32,
    dead: u32, flash: u32, warp: Option<f32>, over: bool,
    sfx: Vec<Sfx>, tick: u64, rng: Rng,
}

impl Vortex {
    fn new(w: usize, h: usize, seed: u64) -> Vortex {
        let mut g = Vortex {
            w, h, rim: vec![], inner: vec![], closed: true,
            lane: 0, shots: vec![], enemies: vec![], sparks: vec![],
            score: 0, next_bonus: BONUS_EVERY, lives: 3, level: 0, zap: true,
            to_spawn: 0, spawn_in: 0, banner: 0, dead: 0, flash: 0, warp: None, over: false,
            sfx: vec![], tick: 0, rng: Rng::new(seed),
        };
        g.next_level();
        g
    }

    fn next_level(&mut self) {
        self.level += 1;
        let (rim, closed) = shape(self.level);
        // open shapes recede to a vanishing point up the screen, like a plane seen at an angle
        let van = if closed { (0.0, 0.0) } else { (0.0, -0.55) };
        self.inner = rim.iter().map(|p| (p.0 * 0.15 + van.0, p.1 * 0.15 + van.1)).collect();
        self.rim = rim;
        self.closed = closed;
        self.lane = if closed { 0 } else { self.lanes() / 2 };
        self.enemies.clear();
        self.shots.clear();
        self.to_spawn = 10 + 4 * self.level;
        self.spawn_in = 0;
        self.zap = true;
        self.banner = 60;
        self.warp = None;
    }

    fn lanes(&self) -> usize { if self.closed { self.rim.len() } else { self.rim.len() - 1 } }
    fn alive(&self) -> bool { self.dead == 0 && !self.over }

    /// Middle of a lane at a depth, in tube units. Squaring-ish the depth fakes perspective.
    fn tube_pos(&self, lane: usize, depth: f32) -> (f32, f32) {
        let j = (lane + 1) % self.rim.len();
        let a = ((self.inner[lane].0 + self.inner[j].0) / 2.0, (self.inner[lane].1 + self.inner[j].1) / 2.0);
        let b = ((self.rim[lane].0 + self.rim[j].0) / 2.0, (self.rim[lane].1 + self.rim[j].1) / 2.0);
        let t = depth.max(0.0).powf(1.5);
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }

    fn add(&mut self, points: u32) {
        self.score += points;
        while self.score >= self.next_bonus {
            self.lives += 1;
            self.next_bonus += BONUS_EVERY;
            self.sfx.push(Sfx::Rescue);
        }
    }

    fn burst(&mut self, (x, y): (f32, f32), col: u8, n: usize) {
        for i in 0..n {
            let (a, sp) = (self.rng.range(0.0, TAU), self.rng.range(0.01, 0.06));
            let col = [col, col, C_YELLOW, C_WHITE][i % 4];
            self.sparks.push(Spark { x, y, vx: a.cos() * sp, vy: a.sin() * sp, life: 10 + self.rng.below(16) as i32, col });
        }
    }

    fn kill(&mut self, j: usize) {
        let e = self.enemies.remove(j);
        self.add(e.kind.points());
        self.burst(self.tube_pos(e.lane, e.depth), e.kind.look().2, if e.kind == Spore { 5 } else { 14 });
        self.sfx.push(if e.kind == Spore { Sfx::Pop } else { Sfx::Boom });
        if e.kind == Splitter {
            for d in [-1, 1] {
                let lane = step(e.lane, d, self.lanes(), self.closed);
                self.enemies.push(Enemy { kind: Dart, lane, depth: e.depth, hp: 1, timer: 0, grab: 0 });
            }
        }
    }

    fn die(&mut self) {
        if !self.alive() { return; }
        self.burst(self.tube_pos(self.lane, SHIP_DEPTH), C_YELLOW, 30);
        self.sfx.push(Sfx::Die);
        self.lives -= 1;
        self.over = self.lives == 0;
        self.dead = 60;
        // climbers go back into the level's queue; spores stay put
        let back = self.enemies.iter().filter(|e| e.kind != Spore).count() as u32;
        self.to_spawn += back;
        self.enemies.retain(|e| e.kind == Spore);
        self.shots.clear();
        if self.warp.is_some() { self.next_level(); }
    }

    fn move_shots(&mut self) {
        let mut i = 0;
        while i < self.shots.len() {
            let s = self.shots[i];
            let d1 = s.depth - SHOT_SPEED;
            let hit = self.enemies.iter().enumerate()
                .filter(|(_, e)| e.lane == s.lane && e.depth >= d1 - 0.03 && e.depth <= s.depth + 0.03)
                .max_by(|a, b| a.1.depth.total_cmp(&b.1.depth)).map(|(j, _)| j);
            if let Some(j) = hit {
                self.shots.remove(i);
                self.enemies[j].hp -= 1;
                if self.enemies[j].hp == 0 { self.kill(j); } else { self.sfx.push(Sfx::Hit); }
            } else if d1 < 0.0 {
                self.shots.remove(i);
            } else {
                self.shots[i].depth = d1;
                i += 1;
            }
        }
    }

    fn move_enemies(&mut self) {
        let (lanes, closed, player, alive) = (self.lanes(), self.closed, self.lane, self.alive());
        let speed = (1.0 + 0.12 * (self.level - 1) as f32).min(2.2);
        let walk_every = 22u32.saturating_sub(2 * self.level).max(6);
        let (mut seeds, mut caught) = (vec![], false);
        for e in &mut self.enemies {
            if e.kind == Spore { continue; }
            e.timer += 1;
            if e.depth < 1.0 {
                e.depth = (e.depth + e.kind.speed() * speed).min(1.0);
                if e.kind == Hopper && e.timer % 40 == 0 { e.lane = step(e.lane, if self.rng.below(2) == 0 { -1 } else { 1 }, lanes, closed); }
                if e.kind == Seeder && e.timer % 45 == 0 && e.depth > 0.15 && e.depth < 0.9 { seeds.push((e.lane, e.depth)); }
                if e.depth >= 1.0 { self.sfx.push(Sfx::Dive); }
            } else if e.timer % walk_every == 0 && e.lane != player {
                // on the rim: walk the short way round toward the player
                let dir = if closed { if (player + lanes - e.lane) % lanes <= lanes / 2 { 1 } else { -1 } } else if player > e.lane { 1 } else { -1 };
                e.lane = step(e.lane, dir, lanes, closed);
            }
            e.grab = if alive && e.depth >= 1.0 && e.lane == player { e.grab + 1 } else { 0 };
            caught |= e.grab > GRAB_FRAMES;
        }
        for (lane, depth) in seeds {
            if self.enemies.iter().filter(|e| e.kind == Spore).count() < 12 {
                self.enemies.push(Enemy { kind: Spore, lane, depth, hp: 1, timer: 0, grab: 0 });
            }
        }
        if caught { self.die(); }
    }

    fn spawn(&mut self) {
        let climbers = self.enemies.iter().filter(|e| e.kind != Spore).count();
        if self.spawn_in > 0 { self.spawn_in -= 1; return; }
        if self.to_spawn == 0 || climbers >= 3 + self.level as usize || self.banner > 0 { return; }
        self.to_spawn -= 1;
        self.spawn_in = 50u32.saturating_sub(3 * self.level).max(12);
        let pool = [Drone, Drone, Hopper, Seeder, Splitter, Dart]; // a new kind joins each level
        let kind = pool[self.rng.below(pool.len().min(2 + self.level as usize))];
        let lane = self.rng.below(self.lanes());
        self.enemies.push(Enemy { kind, lane, depth: 0.0, hp: if kind == Seeder { 2 } else { 1 }, timer: self.rng.below(30) as u32, grab: 0 });
    }
}

impl Game for Vortex {
    fn key(&mut self, k: Key) {
        if !self.alive() { return; }
        match k {
            Key::Left => self.lane = step(self.lane, -1, self.lanes(), self.closed),
            Key::Right => self.lane = step(self.lane, 1, self.lanes(), self.closed),
            Key::Char(b' ') if self.shots.len() < MAX_SHOTS => {
                self.shots.push(Shot { lane: self.lane, depth: 1.0 });
                self.sfx.push(Sfx::Laser);
            }
            Key::Char(b'b' | b'B' | b'\r') if self.zap && self.warp.is_none() => {
                self.zap = false;
                self.flash = 8;
                self.sfx.push(Sfx::Bomb);
                while !self.enemies.is_empty() { self.kill(0); } // splitters' darts get caught too
            }
            _ => {}
        }
    }

    fn update(&mut self, sfx: &mut Vec<Sfx>) {
        self.tick += 1;
        self.flash = self.flash.saturating_sub(1);
        self.banner = self.banner.saturating_sub(1);
        for s in &mut self.sparks { s.x += s.vx; s.y += s.vy; s.vx *= 0.93; s.vy *= 0.93; s.life -= 1; }
        self.sparks.retain(|s| s.life > 0);
        if self.dead > 0 && !self.over { self.dead -= 1; }
        if self.alive() {
            self.move_shots();
            if let Some(w) = self.warp {
                // diving down the tube: dodge or shoot the spores left in your lane
                let w = w - 1.0 / WARP_FRAMES;
                self.warp = Some(w);
                if self.enemies.iter().any(|e| e.lane == self.lane && (e.depth - w).abs() < 0.05) { self.die(); }
                else if w <= 0.0 { self.next_level(); }
            } else {
                self.spawn();
                self.move_enemies();
                if self.alive() && self.to_spawn == 0 && self.enemies.iter().all(|e| e.kind == Spore) {
                    self.add(500 * self.level);
                    self.warp = Some(1.0);
                    self.sfx.push(Sfx::Warp);
                }
            }
        }
        sfx.append(&mut self.sfx);
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        scr.invert = self.flash % 2 == 1;
        let zoom = self.warp.map_or(1.0, |w| 1.0 + 3.0 * (1.0 - w).powi(2));
        let v = View::new(self.w, self.h, zoom);
        let (rc, lc) = COLORS[(self.level as usize - 1) % COLORS.len()];
        let n = self.rim.len();

        // the tube: lane edges, the inner shape, the rim, then the player's lane lit up
        for i in 0..n { line(scr, v.at(self.inner[i]), v.at(self.rim[i]), lc); }
        let segs = if self.closed { n } else { n - 1 };
        for i in 0..segs {
            line(scr, v.at(self.inner[i]), v.at(self.inner[(i + 1) % n]), lc);
            line(scr, v.at(self.rim[i]), v.at(self.rim[(i + 1) % n]), rc);
        }
        if self.alive() {
            for i in [self.lane, (self.lane + 1) % n] { line(scr, v.at(self.inner[i]), v.at(self.rim[i]), C_YELLOW); }
        }

        let blink = self.tick / 3 % 2 == 0;
        for e in &self.enemies {
            let (x, y) = v.at(self.tube_pos(e.lane, e.depth));
            let (small, big, col) = e.kind.look();
            let col = if e.depth >= 1.0 && blink { C_WHITE } else { col }; // on the rim: flashing danger
            if e.depth > 0.55 { plot(scr, x - 1, y, big, col); } else { plot(scr, x, y, small, col); }
        }
        for s in &self.shots {
            let (x, y) = v.at(self.tube_pos(s.lane, s.depth));
            plot(scr, x, y, "*", C_WHITE);
        }
        if self.alive() {
            let d = self.warp.unwrap_or(1.0) * SHIP_DEPTH;
            let (x, y) = v.at(self.tube_pos(self.lane, d));
            let (ix, iy) = v.at(self.tube_pos(self.lane, 0.0)); // ship points down the lane
            let (dx, dy) = (ix - x, iy - y);
            let ship = if dy.abs() * 2 >= dx.abs() { if dy < 0 { "/^\\" } else { "\\v/" } } else if dx > 0 { "=>" } else { "<=" };
            let col = if self.warp.is_some() { C_RAINBOW[self.tick as usize % C_RAINBOW.len()] } else { C_YELLOW };
            plot(scr, x - 1, y, ship, col);
        }
        for s in &self.sparks {
            let (x, y) = v.at((s.x, s.y));
            plot(scr, x, y, if s.life > 10 { "*" } else { "." }, s.col);
        }

        let hud = format!("SCORE {:06}  HI {:06}  SHIPS {}  LEVEL {}  {}", self.score, hi, self.lives, self.level,
            if self.zap { "ZAP" } else { "" });
        scr.put(0, 0, &hud, C_CYAN);
        if self.banner > 0 && self.alive() {
            scr.put_center(v.cy as i32 - 1, &format!("LEVEL {}", self.level), rc);
        }
    }

    fn resize(&mut self, w: usize, h: usize) { self.w = w; self.h = h; }
    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.over }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enemy(kind: Kind, lane: usize, depth: f32) -> Enemy { Enemy { kind, lane, depth, hp: 1, timer: 1, grab: 0 } }

    fn quiet(level: u32) -> Vortex {
        let mut g = Vortex::new(80, 24, 7);
        while g.level < level { g.next_level(); }
        g.to_spawn = 0;
        g
    }

    #[test]
    fn lanes_wrap_on_closed_shapes_and_stop_on_open_ones() {
        let mut g = quiet(1);
        assert!(g.closed);
        g.lane = 0;
        g.key(Key::Left);
        assert_eq!(g.lane, g.lanes() - 1);
        g.key(Key::Right);
        assert_eq!(g.lane, 0);

        let mut g = quiet(3);
        assert!(!g.closed);
        g.lane = 0;
        g.key(Key::Left);
        assert_eq!(g.lane, 0);
        g.lane = g.lanes() - 1;
        g.key(Key::Right);
        assert_eq!(g.lane, g.lanes() - 1);
    }

    #[test]
    fn shot_hits_only_the_enemy_in_its_lane() {
        let mut g = quiet(1);
        g.lane = 2;
        g.enemies = vec![enemy(Drone, 2, 0.5), enemy(Drone, 6, 0.1)];
        g.key(Key::Char(b' '));
        for _ in 0..12 { g.update(&mut vec![]); }
        assert_eq!(g.enemies.len(), 1);
        assert_eq!(g.enemies[0].lane, 6);
        assert_eq!(g.score, 150);
    }

    #[test]
    fn splitter_splits_into_two_darts() {
        let mut g = quiet(5);
        g.enemies = vec![enemy(Splitter, 3, 0.5)];
        g.kill(0);
        assert_eq!(g.enemies.iter().filter(|e| e.kind == Dart).count(), 2);
    }

    #[test]
    fn rim_walker_catches_the_player() {
        let mut g = quiet(1);
        g.lane = 0;
        g.enemies = vec![enemy(Drone, 2, 1.0)];
        for _ in 0..80 { g.update(&mut vec![]); }
        assert_eq!(g.lives, 2);
    }

    #[test]
    fn zapper_clears_the_tube_once_a_level() {
        let mut g = quiet(1);
        g.enemies = vec![enemy(Drone, 1, 0.3), enemy(Splitter, 4, 0.6)];
        g.key(Key::Char(b'b'));
        assert!(g.enemies.is_empty());
        g.enemies = vec![enemy(Drone, 1, 0.3)];
        g.key(Key::Char(b'b'));
        assert_eq!(g.enemies.len(), 1);
    }

    #[test]
    fn every_shape_fits_the_screen() {
        for (w, h) in [(60, 20), (200, 50), (200, 20), (60, 50)] {
            for level in 1..=8 {
                let mut g = quiet(level);
                g.resize(w, h);
                let v = View::new(w, h, 1.0);
                for lane in 0..g.lanes() {
                    for d in [0.0, 0.5, 1.0, SHIP_DEPTH] {
                        let (x, y) = v.at(g.tube_pos(lane, d));
                        assert!(x >= 1 && x + 1 < w as i32 && y >= 1 && y < h as i32, "level {} lane {} at {}x{}: ({}, {})", level, lane, w, h, x, y);
                    }
                }
                let mut scr = Screen::new(w, h);
                g.draw(&mut scr, 0); // must not panic
            }
        }
    }

    #[test]
    fn logo_rows_line_up() {
        let l = logo();
        assert!(l.iter().all(|r| r.chars().count() == l[0].chars().count() && r.chars().count() <= 56));
    }
}
