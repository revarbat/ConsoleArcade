//! Swarm: an alien hive flies in along looping paths, lines up in formation,
//! then peels off and dives at your fighter.
use crate::common::*;
use crate::common::shell::MIN_H;
use std::f32::consts::TAU;

pub const INFO: Info = Info {
    id: "swarm",
    name: "Swarm",
    logo,
    tagline: "the hive lines up... then it dives",
    help: "left/right move   space fire",
    keys: &[("left right", "move"), ("space", "fire")],
    make: |w, h, seed| Box::new(Swarm::new(w, h, seed)),
};

fn logo() -> Vec<String> {
    // big_text has no W or M, so those two are drawn here in the same style
    let w = ["__      __", "\\ \\    / /", " \\ \\/\\/ / ", "  \\_/\\_/  "].map(String::from).to_vec();
    let m = [" __  __ ", "|  \\/  |", "| |\\/| |", "|_|  |_|"].map(String::from).to_vec();
    let parts = [big_text("S"), w, big_text("A"), big_text("R"), m];
    (0..4).map(|r| parts.iter().map(|p| p[r].as_str()).collect::<Vec<_>>().join(" ")).collect()
}

const FW: f32 = 60.0; // playfield width; fixed (and centred) so a resize keeps the game going
const BONUS_EVERY: u32 = 20_000;
const ROWS: [usize; 4] = [4, 8, 10, 10]; // formation: commanders, spinners, mites, drones
const CHALLENGE_N: u32 = 40;
const GAP: u32 = 10; // frames between enemies in one fly-in stream; less and they bunch up in the turns

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Commander, Spinner, Mite, Drone }

impl Kind {
    fn frames(self) -> [&'static str; 2] {
        match self {
            Kind::Commander => ["<#>", "(#)"],
            Kind::Spinner => ["[+]", "[x]"],
            Kind::Mite => [">x<", "<x>"],
            Kind::Drone => ["/o\\", "\\o/"],
        }
    }
    fn color(self) -> u8 {
        match self { Kind::Commander => C_GOLD, Kind::Spinner => C_MAGENTA, Kind::Mite => C_CYAN, Kind::Drone => C_GREEN }
    }
    /// Points in formation; diving ones are worth more.
    fn points(self, diving: bool) -> u32 {
        let p = match self { Kind::Commander => 200, Kind::Spinner => 100, Kind::Mite => 80, Kind::Drone => 50 };
        if diving { p * 2 } else { p }
    }
}

type P = (f32, f32);
/// A cubic bezier: start, two control points, end.
type Seg = [P; 4];

fn bez(s: &Seg, t: f32) -> P {
    let u = 1.0 - t;
    let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    (k.iter().zip(s).map(|(k, p)| k * p.0).sum(), k.iter().zip(s).map(|(k, p)| k * p.1).sum())
}

/// On-screen speed of the curve at t (rows count double: cells are twice as tall as wide).
fn bez_speed(s: &Seg, t: f32) -> f32 {
    let u = 1.0 - t;
    let k = [3.0 * u * u, 6.0 * u * t, 3.0 * t * t];
    let dx: f32 = (0..3).map(|i| k[i] * (s[i + 1].0 - s[i].0)).sum();
    let dy: f32 = (0..3).map(|i| k[i] * (s[i + 1].1 - s[i].1)).sum();
    (dx * dx + 4.0 * dy * dy).sqrt()
}

/// Rough on-screen length. Rows count double: cells are twice as tall as wide.
fn seg_len(s: &Seg) -> f32 {
    let d = |a: P, b: P| ((a.0 - b.0).powi(2) + (2.0 * (a.1 - b.1)).powi(2)).sqrt();
    ((d(s[0], s[1]) + d(s[1], s[2]) + d(s[2], s[3]) + d(s[0], s[3])) / 2.0).max(1.0)
}

/// Adds a segment that carries on smoothly from the end of the last one.
fn then(path: &mut Vec<Seg>, c2: P, end: P) {
    let l = path[path.len() - 1];
    path.push([l[3], (2.0 * l[3].0 - l[2].0, 2.0 * l[3].1 - l[2].1), c2, end]);
}

/// A swoop in from the top or from the side. s = +1 flies on the right half, -1 on the left.
/// Every control point stays on its own half, so the curve does too (a bezier stays inside its
/// control points): the two mirrored streams never cross.
fn fly_in(side: bool, s: f32, fh: f32) -> Vec<Seg> {
    let cx = FW / 2.0;
    // No loops: a path that crosses itself makes enemies of one stream meet at the crossing.
    // Top entries drop outside the formation (it is about 40 wide), so they never cut through
    // enemies climbing to their slots. Both swoops end below the formation, climbing, then a
    // short last curve goes up into the slot.
    if side {
        vec![[(cx + s * 34.0, fh * 0.7), (cx + s * 24.0, fh * 0.7), (cx + s * 4.0, fh * 0.9), (cx + s * 11.0, fh * 0.6)]]
    } else {
        vec![[(cx + s * 26.0, -2.0), (cx + s * 26.0, fh * 0.5), (cx + s * 20.0, fh * 0.9), (cx + s * 10.0, fh * 0.6)]]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum St { Wait(u32), Fly, Home, Dive, Return }

struct Enemy {
    kind: Kind, hp: u8, row: usize, col: usize,
    x: f32, y: f32, st: St,
    path: Vec<Seg>, t: f32,
    /// The path's last point is the (moving) formation slot.
    to_slot: bool,
    /// Escorting this commander on a dive.
    lead: Option<usize>,
    alive: bool,
}

impl Enemy {
    /// Moves along the path. True when it has reached the end.
    fn follow(&mut self, slot: P, speed: f32) -> bool {
        let n = self.path.len();
        let seg = |i: usize| { let mut s = self.path[i]; if self.to_slot && i == n - 1 { s[3] = slot; } s };
        let i = (self.t as usize).min(n - 1);
        // step by the curve's local speed, so motion is steady along the whole curve
        // (a fixed step per frame crawls where control points bunch up, and followers catch up)
        let local = bez_speed(&seg(i), self.t.fract()).max(seg_len(&seg(i)) * 0.25);
        self.t += (speed / local).min(0.25);
        if self.t as usize >= n {
            (self.x, self.y) = seg(n - 1)[3];
            return true;
        }
        (self.x, self.y) = bez(&seg(self.t as usize), self.t.fract());
        false
    }
}

struct Spark { x: f32, y: f32, vx: f32, vy: f32, life: i32 }

pub struct Swarm {
    fh: f32, ox: i32,
    px: f32, shots: Vec<P>, bullets: Vec<(f32, f32, f32)>,
    enemies: Vec<Enemy>, sparks: Vec<Spark>, stars: Vec<(f32, f32, f32)>, pops: Vec<(f32, f32, u32, i32)>,
    score: u32, next_bonus: u32, lives: u32, stage: u32, stage_t: u32,
    clear: i32, hits: u32, bonus: u32, dead: i32, over: bool, dive_cd: i32,
    tick: u64, rng: Rng, sfx: Vec<Sfx>,
}

impl Swarm {
    fn new(w: usize, h: usize, seed: u64) -> Swarm {
        let mut rng = Rng::new(seed);
        let fh = (h - 1) as f32;
        let stars = (0..40).map(|_| (rng.range(0.0, FW), rng.range(0.0, fh), rng.range(0.05, 0.5))).collect();
        let mut g = Swarm {
            fh, ox: 0, px: FW / 2.0, shots: vec![], bullets: vec![], enemies: vec![], sparks: vec![], stars, pops: vec![],
            score: 0, next_bonus: BONUS_EVERY, lives: 3, stage: 0, stage_t: 0,
            clear: 0, hits: 0, bonus: 0, dead: 0, over: false, dive_cd: 60, tick: 0, rng, sfx: vec![],
        };
        g.resize(w, h);
        g.start_stage();
        g
    }

    fn alive(&self) -> bool { self.dead == 0 && !self.over }
    fn py(&self) -> f32 { self.fh - 1.0 }
    fn challenge(&self) -> bool { self.stage % 4 == 3 }

    /// Where formation slot (row, col) is now: the swarm sways and breathes.
    fn slot(&self, row: usize, col: usize) -> P {
        let t = self.tick as f32;
        let b = 1.0 + 0.08 * (t * 0.06).sin();
        let n = ROWS[row] as f32;
        (FW / 2.0 + (col as f32 - (n - 1.0) / 2.0) * 4.0 * b + 2.0 * (t * 0.023).sin(), 2.0 + row as f32 * 2.0)
    }

    fn start_stage(&mut self) {
        self.stage += 1;
        (self.stage_t, self.hits, self.bonus, self.dive_cd) = (0, 0, 0, 60);
        self.bullets.clear();
        let (ch, fh, cx) = (self.challenge(), self.fh, FW / 2.0);
        let n = if ch { CHALLENGE_N as usize } else { ROWS.iter().sum() };
        let row_col = |i: usize| {
            let (mut row, mut col) = (0, i);
            while row < 3 && col >= ROWS[row] { col -= ROWS[row]; row += 1; }
            (row, col)
        };
        // groups of 8 fly in one after another, as two mirrored streams, one on each half.
        // Formation: fly in on the half where your slot is, so no one crosses the other stream,
        // and inner slots first, so a follower never catches a leader still on its way out.
        let stream: Vec<(usize, f32, f32)> = (0..n).map(|i| {
            let k = (i % 8) as f32;
            if ch { return (i / 8, if i % 2 == 0 { 1.0 } else { -1.0 }, k); }
            let (row, col) = row_col(i);
            let dx = self.slot(row, col).0 - cx;
            (i / 8, if dx >= 0.0 { 1.0 } else { -1.0 }, dx.abs())
        }).collect();
        self.enemies = (0..n).map(|i| {
            let (g, s, d) = stream[i];
            let order = (0..n).filter(|&j| stream[j].0 == g && stream[j].1 == s && (stream[j].2, j) < (d, i)).count() as u32;
            let (row, col) = row_col(i);
            let kind = if ch { [Kind::Drone, Kind::Mite, Kind::Spinner, Kind::Mite, Kind::Drone][g % 5] }
                else { [Kind::Commander, Kind::Spinner, Kind::Mite, Kind::Drone][row] };
            let mut path = fly_in(g % 2 == 1, s, fh);
            if ch {
                then(&mut path, (cx + s * 20.0, fh * 0.1), (cx + s * 40.0, -4.0)); // out on its own side
            } else {
                // a short, direct last curve up into the slot: a wide swing would cross the neighbours' curves
                let (sx, sy) = self.slot(row, col);
                let l = path[path.len() - 1];
                path.push([l[3], (l[3].0 + 0.3 * (l[3].0 - l[2].0), l[3].1 + 0.3 * (l[3].1 - l[2].1)), (sx, sy + 2.0), (sx, sy)]);
            }
            let (x, y) = path[0][0];
            let hp = if kind == Kind::Commander { 2 } else { 1 };
            Enemy { kind, hp, row, col, x, y, st: St::Wait(if g == 0 { 40 } else { 15 } + order * GAP), path, t: 0.0, to_slot: !ch, lead: None, alive: true }
        }).collect();
    }

    fn explode(&mut self, x: f32, y: f32, n: usize) {
        for _ in 0..n {
            let a = self.rng.range(0.0, TAU);
            let s = self.rng.range(0.2, 1.0);
            let life = self.rng.range(10.0, 25.0) as i32;
            self.sparks.push(Spark { x, y, vx: a.cos() * s, vy: a.sin() * s * 0.5, life });
        }
    }

    fn hit(&mut self, j: usize) {
        let e = &mut self.enemies[j];
        e.hp = e.hp.saturating_sub(1);
        if e.hp > 0 { self.sfx.push(Sfx::Hit); return; }
        e.alive = false;
        let (x, y, kind, diving) = (e.x, e.y, e.kind, e.st == St::Dive);
        let mut pts = kind.points(diving);
        if kind == Kind::Commander && diving {
            // more for each escort still flying with it
            let escorts = self.enemies.iter().filter(|e| e.alive && e.lead == Some(j) && e.st == St::Dive).count() as u32;
            pts *= 1 + escorts;
            self.pops.push((x, y, pts, 40));
        }
        if self.challenge() { self.hits += 1; pts = 100; }
        self.score += pts;
        self.explode(x, y, if kind == Kind::Commander { 35 } else { 20 });
        self.sfx.push(Sfx::Boom);
    }

    /// An escort is shielded while its commander dives with it: shoot the commander first.
    fn shielded(&self, j: usize) -> bool {
        let e = &self.enemies[j];
        e.st == St::Dive && e.lead.is_some_and(|c| self.enemies[c].alive && self.enemies[c].st == St::Dive)
    }

    /// A player shot reached enemy j: the shield turns it away, or it hits.
    fn struck(&mut self, j: usize) {
        if self.shielded(j) {
            let (x, y) = (self.enemies[j].x, self.enemies[j].y);
            self.explode(x, y + 0.5, 4); // a few sparks off the bubble
            self.sfx.push(Sfx::Hit);
        } else {
            self.hit(j);
        }
    }

    fn kill_ship(&mut self) {
        let (x, y) = (self.px, self.py());
        self.explode(x, y, 60);
        self.sfx.push(Sfx::Die);
        self.lives -= 1;
        self.dead = 70;
        self.bullets.clear();
        self.shots.clear();
    }

    /// Sends enemy j on a dive: a loop out of formation, a swoop at column px, then off the bottom.
    fn dive(&mut self, j: usize, px: f32, s: f32, lead: Option<usize>) {
        let fh = self.fh;
        let e = &mut self.enemies[j];
        let p = (e.x, e.y);
        let mut path = vec![[p, (p.0, p.1 - 3.0), (p.0 + s * 6.0, p.1 - 3.0), (p.0 + s * 7.0, p.1 + 1.0)]];
        then(&mut path, (px + s * 8.0, fh - 8.0), (px, fh - 4.0));
        then(&mut path, (px - s * 6.0, fh + 1.0), (px - s * 8.0, fh + 3.0));
        (e.path, e.t, e.st, e.to_slot, e.lead) = (path, 0.0, St::Dive, false, lead);
    }

    fn launch(&mut self) {
        let max = (2 + self.stage as usize / 2).min(6);
        if self.enemies.iter().filter(|e| e.alive && e.st == St::Dive).count() >= max { return; }
        let home: Vec<usize> = (0..self.enemies.len()).filter(|&j| self.enemies[j].alive && self.enemies[j].st == St::Home).collect();
        if home.is_empty() { return; }
        let j = home[self.rng.below(home.len())];
        let px = (self.px + self.rng.range(-8.0, 8.0)).clamp(3.0, FW - 3.0);
        let lx = self.enemies[j].x;
        let s = if lx < FW / 2.0 { -1.0 } else { 1.0 }; // loop outwards
        self.dive(j, px, s, None);
        if self.enemies[j].kind == Kind::Commander {
            // up to two nearby spinners come along as escorts
            let mut esc: Vec<usize> = home.into_iter().filter(|&k| self.enemies[k].kind == Kind::Spinner).collect();
            esc.sort_by(|&a, &b| (self.enemies[a].x - lx).abs().total_cmp(&(self.enemies[b].x - lx).abs()));
            for k in esc.into_iter().take(2) {
                let dx = self.enemies[k].x - lx;
                self.dive(k, px + dx, s, Some(j));
            }
        }
        self.sfx.push(Sfx::Dive);
    }
}

impl Game for Swarm {
    fn key(&mut self, k: Key) {
        if !self.alive() { return; }
        match k {
            Key::Left => self.px = (self.px - 1.5).max(2.0),
            Key::Right => self.px = (self.px + 1.5).min(FW - 3.0),
            Key::Char(b' ') => if self.shots.len() < 2 {
                self.shots.push((self.px.round(), self.py() - 1.0));
                self.sfx.push(Sfx::Laser);
            },
            _ => {}
        }
    }

    fn resize(&mut self, w: usize, h: usize) {
        self.fh = (h.max(MIN_H) - 1) as f32;
        self.ox = ((w as i32 - FW as i32) / 2).max(0);
        let fh = self.fh;
        for s in &mut self.stars { s.1 = s.1.rem_euclid(fh); }
    }

    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.over }

    fn update(&mut self, sfx: &mut Vec<Sfx>) {
        self.tick += 1;
        self.stage_t += 1;
        let (fh, py, ch) = (self.fh, self.py(), self.challenge());

        for s in &mut self.stars {
            s.1 += s.2;
            if s.1 >= fh { s.1 -= fh; s.0 = self.rng.range(0.0, FW); }
        }
        for s in &mut self.sparks { s.x += s.vx; s.y += s.vy; s.vx *= 0.92; s.vy *= 0.92; s.life -= 1; }
        self.sparks.retain(|s| s.life > 0);
        for p in &mut self.pops { p.3 -= 1; }
        self.pops.retain(|p| p.3 > 0);

        if self.dead > 0 {
            self.dead -= 1;
            if self.dead == 0 && self.lives == 0 { self.over = true; }
        }
        let alive = self.alive();

        // player shots: two half steps a frame so they can't skip over anything
        let mut i = 0;
        while i < self.shots.len() {
            let mut gone = false;
            for _ in 0..2 {
                self.shots[i].1 -= 0.6;
                let (sx, sy) = self.shots[i];
                let hit = self.enemies.iter().position(|e| e.alive && !matches!(e.st, St::Wait(_)) && (e.x - sx).abs() < 1.6 && (e.y - sy).abs() < 0.7);
                if let Some(j) = hit { self.struck(j); gone = true; break; }
            }
            if gone || self.shots[i].1 < 0.0 { self.shots.swap_remove(i); } else { i += 1; }
        }

        // enemies
        let slots: Vec<P> = self.enemies.iter().map(|e| self.slot(e.row, e.col)).collect();
        let speed = (0.9 + 0.05 * self.stage as f32).min(1.5);
        let fire = if ch { 0.0 } else { 0.015 + 0.004 * self.stage as f32 };
        // A fly-in group (8 enemies) starts its countdown only once every enemy of the group before
        // is on its last curve up into the formation (challenge stage: has left), so groups never
        // meet, whatever the window height or speed.
        let groups = self.enemies.len().div_ceil(8);
        let mut released = vec![true; groups];
        for g in 1..groups {
            released[g] = released[g - 1] && self.enemies[(g - 1) * 8..(g * 8).min(self.enemies.len())].iter()
                .all(|e| !e.alive || !matches!(e.st, St::Wait(_) | St::Fly) || (!ch && e.t >= (e.path.len() - 1) as f32));
        }
        for (j, &slot) in slots.iter().enumerate() {
            let e = &mut self.enemies[j];
            if !e.alive { continue; }
            match e.st {
                St::Wait(n) if released[j / 8] => e.st = if n <= 1 { St::Fly } else { St::Wait(n - 1) },
                St::Wait(_) => {}
                St::Fly | St::Dive => {
                    if e.follow(slot, speed) {
                        if e.st == St::Dive { (e.x, e.y, e.st, e.lead) = (slot.0, -2.0, St::Return, None); } // back in from the top
                        else if e.to_slot { e.st = St::Home; }
                        else { e.alive = false; } // a challenge flyer that got away
                    } else if e.st == St::Dive && alive && e.y > 9.0 && e.y < fh - 5.0 && self.bullets.len() < 8 && self.rng.f() < fire {
                        let vx = ((self.px - e.x) / 20.0).clamp(-0.4, 0.4);
                        self.bullets.push((e.x, e.y + 1.0, vx));
                    }
                }
                St::Return => {
                    let (dx, dy) = (slot.0 - e.x, slot.1 - e.y);
                    let d = (dx * dx + 4.0 * dy * dy).sqrt();
                    if d <= speed { (e.x, e.y, e.st) = (slot.0, slot.1, St::Home); }
                    else { e.x += dx / d * speed; e.y += dy / d * speed; }
                }
                St::Home => (e.x, e.y) = slot,
            }
        }

        // dives start once the whole swarm is in
        if !ch && alive && self.enemies.iter().all(|e| !e.alive || matches!(e.st, St::Home | St::Dive | St::Return)) {
            self.dive_cd -= 1;
            if self.dive_cd <= 0 {
                self.dive_cd = (100 - 8 * self.stage as i32).max(25) + self.rng.below(30) as i32;
                self.launch();
            }
        }

        for b in &mut self.bullets { b.0 += b.2; b.1 += 0.5; }
        self.bullets.retain(|b| b.1 < fh);

        if alive {
            let px = self.px;
            let ram = self.enemies.iter().position(|e| e.alive && matches!(e.st, St::Fly | St::Dive | St::Return) && (e.x - px).abs() < 2.2 && (e.y - py).abs() < 0.8);
            if let Some(j) = ram {
                self.enemies[j].hp = 1;
                self.hit(j);
                self.kill_ship();
            } else if self.bullets.iter().any(|b| (b.0 - px).abs() < 1.5 && (b.1 - py).abs() < 0.6) {
                self.kill_ship();
            }
        }

        while self.score >= self.next_bonus { self.lives += 1; self.next_bonus += BONUS_EVERY; self.sfx.push(Sfx::Rescue); }

        if self.clear > 0 {
            self.clear -= 1;
            if self.clear == 0 { self.start_stage(); }
        }
        if !self.over && self.clear == 0 && self.enemies.iter().all(|e| !e.alive) {
            self.clear = 90;
            self.sfx.push(Sfx::Warp);
            if ch {
                self.bonus = if self.hits == CHALLENGE_N { 10_000 } else { self.hits * 100 };
                self.score += self.bonus;
            }
        }
        sfx.append(&mut self.sfx);
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        let ox = self.ox;
        let sx = |x: f32| ox + x.round() as i32;
        let sy = |y: f32| 1 + y.round() as i32; // field row 0 is screen row 1, under the HUD
        let blink = self.tick / 4 % 2 == 0;

        if ox > 0 {
            for r in 1..scr.h as i32 { scr.put(ox - 1, r, "|", C_BLUE); scr.put(ox + FW as i32, r, "|", C_BLUE); }
        }
        for &(x, y, v) in &self.stars {
            let col = if v > 0.35 { C_WHITE } else if v > 0.2 { C_BLUE } else { C_DIM };
            scr.put(sx(x), sy(y), if v > 0.35 { "|" } else { "." }, col);
        }

        // shield bubbles first, so sprites win where they meet; two bubbles that touch share a '|'
        let mut bubbles: Vec<(i32, i32, char)> = vec![];
        for j in (0..self.enemies.len()).filter(|&j| self.enemies[j].alive && self.shielded(j)) {
            let (x, y) = (sx(self.enemies[j].x), sy(self.enemies[j].y));
            for (bx, ch) in [(x - 2, '('), (x + 2, ')')] {
                match bubbles.iter_mut().find(|b| b.0 == bx && b.1 == y) {
                    Some(b) => b.2 = '|',
                    None => bubbles.push((bx, y, ch)),
                }
            }
        }
        let bubble = if blink { C_LIGHT_CYAN } else { C_CYAN };
        for &(x, y, ch) in &bubbles { scr.put(x, y, &ch.to_string(), bubble); }
        // the formation first, then everything flying, so a diver is never hidden behind the formation
        for home in [true, false] {
            for (j, e) in self.enemies.iter().enumerate() {
                if !e.alive || matches!(e.st, St::Wait(_)) || (e.st == St::Home) != home { continue; }
                let f = (self.tick as usize / 8 + j) % 2;
                let col = if e.kind == Kind::Commander && e.hp == 1 { if blink { C_RED } else { C_ORANGE } } else { e.kind.color() };
                scr.put(sx(e.x) - 1, sy(e.y), e.kind.frames()[f], col);
            }
        }
        for &(x, y) in &self.shots { scr.put(sx(x), sy(y), "|", C_YELLOW); }
        for &(x, y, _) in &self.bullets { scr.put(sx(x), sy(y), if blink { "*" } else { "+" }, if blink { C_PINK } else { C_WHITE }); }
        for s in &self.sparks {
            // white hot, then yellow, orange, red as it cools
            let col = match s.life { 19.. => C_WHITE, 13..=18 => C_YELLOW, 7..=12 => C_ORANGE, _ => C_RED };
            scr.put(sx(s.x), sy(s.y), if s.life > 10 { "*" } else { "." }, col);
        }
        for &(x, y, pts, _) in &self.pops { scr.put(sx(x) - 1, sy(y), &pts.to_string(), C_LIGHT_CYAN); }

        if self.alive() {
            let (x, y) = (sx(self.px), sy(self.py()));
            scr.put(x - 1, y, "/A\\", C_WHITE);
            scr.put(x, y, "A", C_RED);
        }

        // the HUD goes last, so sparks and flyers never cover it
        scr.fill(0, 0, scr.w, 1);
        let hud = format!("SCORE {:06}  HI {:06}  SHIPS {}  STAGE {}", self.score, hi, self.lives, self.stage);
        scr.put(ox, 0, &hud, C_CYAN);

        let mid = scr.h as i32 / 2 + 1;
        if self.stage_t < 70 && self.clear == 0 {
            let t = if self.challenge() { "CHALLENGE STAGE".to_string() } else { format!("STAGE {}", self.stage) };
            scr.put_center(mid, &t, if blink { C_YELLOW } else { C_ORANGE });
        } else if self.clear > 0 && self.challenge() {
            scr.put_center(mid, &format!("HITS {}   BONUS {}", self.hits, self.bonus), C_YELLOW);
            if self.hits == CHALLENGE_N { scr.put_center(mid + 1, "PERFECT!", if blink { C_MAGENTA } else { C_CYAN }); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_rows_line_up() {
        let rows = logo();
        assert!(rows.iter().all(|r| r.chars().count() == rows[0].chars().count()));
        assert!(rows[0].chars().count() <= crate::common::shell::MIN_W - 4);
    }

    #[test]
    fn at_most_two_shots() {
        let mut g = Swarm::new(80, 24, 1);
        for _ in 0..5 { g.key(Key::Char(b' ')); }
        assert_eq!(g.shots.len(), 2);
    }

    #[test]
    fn enemy_flies_in_to_its_slot() {
        let mut g = Swarm::new(80, 24, 1);
        g.lives = 99; // whatever happens to the ship, keep the game going
        for _ in 0..2000 { g.update(&mut vec![]); if g.enemies[0].st == St::Home { break; } }
        let e = &g.enemies[0];
        assert_eq!(e.st, St::Home);
        assert_eq!((e.x, e.y), g.slot(e.row, e.col));
    }

    /// Most enemy sprites that overlap (same row, less than 3 columns apart) at once while flying in.
    fn worst_fly_in_overlap(g: &mut Swarm) -> usize {
        let (mut worst, stage) = (0, g.stage);
        for _ in 0..1500 {
            g.update(&mut vec![]);
            if g.stage != stage { break; } // only this stage's fly-in
            let fly: Vec<(i32, i32)> = g.enemies.iter().filter(|e| e.alive && e.st == St::Fly)
                .map(|e| (e.x.round() as i32, e.y.round() as i32)).collect();
            let n = (0..fly.len()).flat_map(|i| (i + 1..fly.len()).map(move |j| (i, j)))
                .filter(|&(i, j)| fly[i].1 == fly[j].1 && (fly[i].0 - fly[j].0).abs() < 3).count();
            worst = worst.max(n);
            if g.enemies.iter().all(|e| e.st == St::Home) { break; }
        }
        worst
    }

    #[test]
    fn fly_in_streams_never_overlap() {
        // early, mid and top-speed stages, the first challenge stage, at small, normal and tall windows
        for h in [20, 24, 50] {
            for stage in [1, 3, 5, 9, 14] {
                let mut g = Swarm::new(80, h, 1);
                g.lives = 99;
                g.stage = stage - 1;
                g.start_stage();
                g.dive_cd = i32::MAX; // nobody dives, so only fly-in is measured
                assert_eq!(worst_fly_in_overlap(&mut g), 0, "window height {}, stage {}", h, stage);
            }
        }
    }

    #[test]
    fn commander_shields_its_escorts() {
        let mut g = Swarm::new(80, 24, 1);
        let (c, e) = (0, 4); // a commander and a spinner from the row below
        assert_eq!((g.enemies[c].kind, g.enemies[e].kind), (Kind::Commander, Kind::Spinner));
        for j in [c, e] { g.enemies[j].st = St::Home; }
        g.dive(c, 30.0, 1.0, None);
        g.dive(e, 30.0, 1.0, Some(c));
        g.struck(e);
        assert!(g.enemies[e].alive, "the shield stops the shot");
        assert_eq!(g.score, 0);
        g.struck(c);
        g.struck(c); // commanders take 2 hits
        assert!(!g.enemies[c].alive);
        assert!(!g.shielded(e), "the shield goes with the commander");
        g.struck(e);
        assert!(!g.enemies[e].alive);
        for (frames, left) in [(39, 1), (1, 0)] { // the points of a diving commander show for 40 frames
            for _ in 0..frames { g.update(&mut vec![]); }
            assert_eq!(g.pops.len(), left);
        }
    }

    #[test]
    fn commander_takes_two_hits() {
        let mut g = Swarm::new(80, 24, 1);
        assert_eq!(g.enemies[0].kind, Kind::Commander);
        g.hit(0);
        assert!(g.enemies[0].alive);
        g.hit(0);
        assert!(!g.enemies[0].alive);
        assert_eq!(g.score, 200);
    }

    #[test]
    fn resize_keeps_playing() {
        let mut g = Swarm::new(200, 50, 1);
        for _ in 0..300 { g.update(&mut vec![]); }
        g.resize(60, 20);
        for _ in 0..600 { g.update(&mut vec![]); g.key(Key::Char(b' ')); }
        let mut scr = Screen::new(60, 20);
        g.draw(&mut scr, 0);
        assert!(scr.text().contains("SCORE"));
        assert_eq!(g.py(), 18.0);
    }

    /// What the screen shows now.
    fn view(g: &Swarm) -> String {
        let mut scr = Screen::new(80, 24);
        g.draw(&mut scr, 0);
        scr.text()
    }

    #[test]
    fn challenge_stage_counts_hits_and_pays_a_bonus() {
        for (hits, bonus) in [(CHALLENGE_N, 10_000), (7, 700)] {
            let mut g = Swarm::new(80, 24, 1);
            g.stage = 2;
            g.start_stage();
            assert!(view(&g).contains("CHALLENGE STAGE"));
            g.enemies.clear();
            g.hits = hits;
            g.update(&mut vec![]);
            assert_eq!(g.score, bonus);
            assert!(view(&g).contains(&format!("HITS {hits}   BONUS {bonus}")));
            assert_eq!(view(&g).contains("PERFECT!"), hits == CHALLENGE_N);
        }
    }

    #[test]
    fn a_normal_stage_pays_no_bonus_and_the_next_one_starts() {
        let mut g = Swarm::new(80, 24, 1);
        g.enemies.clear();
        for _ in 0..91 { g.update(&mut vec![]); }
        assert_eq!((g.score, g.stage, g.enemies.is_empty()), (0, 2, false));
    }

    #[test]
    fn a_ram_costs_the_ship_and_the_enemy() {
        let mut g = Swarm::new(80, 24, 1);
        g.dive(0, 30.0, 1.0, None); // a commander: a ram kills it in one go
        let end = (g.px, g.py());
        g.enemies[0].path = vec![[end; 4], [end; 4]];
        g.enemies[0].t = 0.0;
        g.update(&mut vec![]);
        assert_eq!((g.lives, g.alive(), g.enemies[0].alive), (2, false, false));
    }

    #[test]
    fn bubbles_show_and_share_a_side_and_nothing_covers_the_score() {
        let mut g = Swarm::new(80, 24, 1);
        g.stage_t = 100; // no banner
        for (j, x, y) in [(0, 10.0, 5.0), (4, 30.0, 10.0), (5, 34.0, 10.0), (6, 40.0, -1.0)] {
            g.dive(j, 30.0, 1.0, (j > 0).then_some(0));
            (g.enemies[j].x, g.enemies[j].y) = (x, y);
        }
        assert!(g.shielded(4));
        g.stars.clear();
        g.sparks = (0..FW as i32).map(|x| Spark { x: x as f32, y: -1.0, vx: 0.0, vy: 0.0, life: 20 }).collect();
        let v = view(&g);
        let row: Vec<char> = v.lines().nth(11).unwrap().chars().filter(|c| "(|)".contains(*c)).collect();
        assert_eq!(row.iter().collect::<String>().trim_matches('|'), "(|)", "{v}");
        assert!(!v.lines().next().unwrap().contains(['*', '[', ']']), "{v}");
    }
}
