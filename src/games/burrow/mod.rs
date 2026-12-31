//! Burrow: dig tunnels through layered earth, harpoon the critters and pump them
//! until they pop, or drop rocks on them. Grubs crawl the tunnels, embers spit flame.
use crate::common::*;

pub const INFO: Info = Info {
    id: "burrow",
    name: "Burrow",
    logo,
    tagline: "dig deep, pump up the grubs Oo and embers *^ till they pop",
    help: "arrows dig   space harpoon, space again to pump",
    keys: &[("arrows", "dig"), ("space", "harpoon; again to pump")],
    make: |w, h, seed| Box::new(Burrow::new(w, h, seed)),
};

const GW: i32 = 28; // playfield cells; each cell is 2 columns wide
const GH: i32 = 19; // row 0 is sky, the rest earth: fits under the HUD on a 60x20 screen
const BONUS_EVERY: u32 = 10_000;
const REACH: i32 = 4; // harpoon length in cells
const POPS_AT: u8 = 5; // hooking blows it up to 1, then 4 pumps
const LAYER_COL: [u8; 4] = [C_EARTH[4], C_EARTH[3], C_EARTH[2], C_EARTH[1]];
const LAYER_PAT: [&str; 4] = ["░░", "▒░", "▒▒", "▓▒"];
const CRUSH_PTS: [u32; 5] = [0, 1000, 2500, 4000, 8000];
const BALLOON: [&[&str]; 4] = [
    &["(oo)"],
    &[".--.", "(°°)", "'--'"],
    &[" .----. ", "(  °°  )", " '----' "],
    &["  .----.  ", " /      \\ ", "(  °  °  )", " \\      / ", "  '----'  "],
];

/// The same balloons one size up, for the 2x view.
const BALLOON2: [&[&str]; 4] = [
    BALLOON[1], BALLOON[2], BALLOON[3],
    &["    .------.    ", "  /          \\  ", " /            \\ ", "(   °      °   )", " \\            / ", "  \\          /  ", "    '------'    "],
];

fn logo() -> Vec<String> {
    let b = [" ___ ", "| _ )", "| _ \\", "|___/"];
    let u = [" _   _ ", "| | | |", "| |_| |", " \\___/ "];
    let w = ["__      __", "\\ \\    / /", " \\ \\/\\/ / ", "  \\_/\\_/  "];
    let (r, o) = (big_text("R"), big_text("O"));
    (0..4).map(|i| [b[i], u[i], &r[i], &r[i], &o[i], w[i]].join(" ")).collect()
}

/// Earth layer 0..4 (deeper = darker and worth more).
fn layer(y: i32) -> usize { ((y - 1).max(0) * 4 / (GH - 1)).min(3) as usize }
fn inb(x: i32, y: i32) -> bool { (0..GW).contains(&x) && (0..GH).contains(&y) }
fn idx(x: i32, y: i32) -> usize { (y * GW + x) as usize }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Grub, Ember }

#[derive(Clone)]
struct Critter {
    id: u32, kind: Kind, x: i32, y: i32, home: (i32, i32), dir: (i32, i32),
    ghost: bool, ghost_steps: u32, ghost_cd: u32,
    inflate: u8, deflate_t: u32,
    charge: u32, flame: u32, fdir: i32, // embers: wind up, then a short flame along the row
    move_t: u32, escaping: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Rk { Still, Wobble(u32), Fall(u32), Crumble(u32) }

struct Rock { x: i32, y: i32, state: Rk, kills: usize }

struct Text { x: i32, y: i32, s: String, life: u32, col: u8 }

pub struct Burrow {
    dug: Vec<bool>, rocks: Vec<Rock>, critters: Vec<Critter>, texts: Vec<Text>,
    px: i32, py: i32, face: (i32, i32), want: Option<(i32, i32)>, move_cd: u32,
    hook: Option<u32>, shot: Option<(i32, u32)>, pump_cd: u32,
    score: u32, next_bonus: u32, lives: u32, level: u32,
    dead: u32, over: bool, intro: u32, clear: u32,
    sfx: Vec<Sfx>, tick: u64, rng: Rng, next_id: u32,
}

impl Burrow {
    fn new(_w: usize, _h: usize, seed: u64) -> Burrow {
        let mut g = Burrow {
            dug: vec![], rocks: vec![], critters: vec![], texts: vec![],
            px: 0, py: 0, face: (0, 1), want: None, move_cd: 0, hook: None, shot: None, pump_cd: 0,
            score: 0, next_bonus: BONUS_EVERY, lives: 3, level: 0, dead: 0, over: false, intro: 0, clear: 0,
            sfx: vec![], tick: 0, rng: Rng::new(seed), next_id: 0,
        };
        g.start_level();
        g
    }

    fn is_dug(&self, x: i32, y: i32) -> bool { inb(x, y) && self.dug[idx(x, y)] }
    fn rock_at(&self, x: i32, y: i32) -> bool { self.rocks.iter().any(|r| r.x == x && r.y == y && !matches!(r.state, Rk::Crumble(_))) }
    fn open(&self, x: i32, y: i32) -> bool { self.is_dug(x, y) && !self.rock_at(x, y) }
    fn alive(&self) -> bool { self.dead == 0 && !self.over }

    fn critter(&mut self, kind: Kind, x: i32, y: i32) -> Critter {
        self.next_id += 1;
        Critter {
            id: self.next_id, kind, x, y, home: (x, y), dir: (1, 0), ghost: false, ghost_steps: 0, ghost_cd: 200,
            inflate: 0, deflate_t: 0, charge: 0, flame: 0, fdir: 0, move_t: 0, escaping: false,
        }
    }

    fn start_level(&mut self) {
        self.level += 1;
        self.dug = (0..GW * GH).map(|i| i < GW).collect(); // sky row open
        for y in 1..=5 { self.dug[idx(GW / 2, y)] = true; } // starting shaft
        self.critters.clear();
        let n = (2 + self.level).min(10) as usize;
        for i in 0..n {
            let mut cells = vec![];
            for _ in 0..200 {
                let horiz = self.rng.below(2) == 0;
                let x = 1 + self.rng.below((GW - 5) as usize) as i32;
                let y = 4 + self.rng.below((GH - 6) as usize) as i32;
                cells = (0..3).map(|k| if horiz { (x + k, y) } else { (x, y + k) }).collect();
                // keep pockets apart from each other and from the shaft
                let clear = cells.iter().all(|&(cx, cy)| (cx - GW / 2).abs() > 2
                    && (-1..=1).all(|dy| (-1..=1).all(|dx| !self.is_dug(cx + dx, cy + dy))));
                if clear { break; }
            }
            for &(x, y) in &cells { self.dug[idx(x, y)] = true; }
            let kind = if i < n / 3 { Kind::Ember } else { Kind::Grub };
            let c = self.critter(kind, cells[1].0, cells[1].1);
            self.critters.push(c);
        }
        self.rocks.clear();
        for _ in 0..(3 + self.level / 2).min(7) {
            for _ in 0..50 {
                let (x, y) = (self.rng.below(GW as usize) as i32, 2 + self.rng.below((GH - 4) as usize) as i32);
                if !self.is_dug(x, y) && !self.is_dug(x, y + 1) && !self.rock_at(x, y) {
                    self.rocks.push(Rock { x, y, state: Rk::Still, kills: 0 });
                    break;
                }
            }
        }
        self.respawn();
    }

    fn respawn(&mut self) {
        (self.px, self.py, self.face, self.want, self.hook, self.shot) = (GW / 2, 0, (0, 1), None, None, None);
        for c in &mut self.critters {
            (c.x, c.y) = c.home;
            (c.ghost, c.ghost_cd, c.inflate, c.charge, c.flame, c.escaping) = (false, 200, 0, 0, 0, false);
        }
        self.intro = 60;
    }

    fn add(&mut self, pts: u32) {
        self.score += pts;
        while self.score >= self.next_bonus {
            self.next_bonus += BONUS_EVERY;
            self.lives += 1;
            self.sfx.push(Sfx::Rescue);
            self.say(self.px, self.py - 1, "1UP".into(), C_GREEN);
        }
    }

    fn say(&mut self, x: i32, y: i32, s: String, col: u8) { self.texts.push(Text { x, y, s, life: 40, col }); }

    fn die(&mut self) {
        if !self.alive() { return; }
        self.dead = 60;
        self.lives -= 1;
        (self.hook, self.shot) = (None, None);
        self.sfx.push(Sfx::Die);
    }

    /// Space: pump the hooked critter, or throw the harpoon.
    fn fire(&mut self) {
        if let Some(i) = self.hook.and_then(|id| self.critters.iter().position(|c| c.id == id)) {
            if self.pump_cd > 0 { return; }
            self.pump_cd = 4;
            let c = &mut self.critters[i];
            (c.inflate, c.deflate_t) = (c.inflate + 1, 0);
            if c.inflate < POPS_AT { self.sfx.push(Sfx::Pump); return; }
            let c = self.critters.remove(i);
            let pts = (layer(c.y) as u32 + 2) * 100 * if c.kind == Kind::Ember { 2 } else { 1 };
            self.add(pts);
            self.say(c.x, c.y, format!("POP {}", pts), C_YELLOW);
            self.sfx.push(Sfx::Pop);
            self.hook = None;
            return;
        }
        self.hook = None;
        let mut len = 0;
        for k in 1..=REACH {
            let (x, y) = (self.px + self.face.0 * k, self.py + self.face.1 * k);
            if !self.open(x, y) { break; }
            len = k;
            if let Some(c) = self.critters.iter_mut().find(|c| c.x == x && c.y == y && !c.ghost) {
                (c.inflate, c.deflate_t, c.charge, c.flame) = (c.inflate.max(1), 0, 0, 0);
                self.hook = Some(c.id);
                self.sfx.push(Sfx::Pump);
                return;
            }
        }
        self.shot = Some((len, 8));
        self.sfx.push(Sfx::Thrust);
    }

    fn move_player(&mut self) {
        self.move_cd = self.move_cd.saturating_sub(1);
        if !self.alive() || self.move_cd > 0 { return; }
        let Some(d) = self.want.take() else { return };
        (self.face, self.hook, self.shot) = (d, None, None);
        let (x, y) = (self.px + d.0, self.py + d.1);
        if !inb(x, y) || self.rock_at(x, y) { return; } // just turn
        self.move_cd = 2;
        if !self.dug[idx(x, y)] {
            self.dug[idx(x, y)] = true;
            self.add(10 * (layer(y) as u32 + 1));
            self.move_cd = 4; // digging is slower than walking a tunnel
        }
        (self.px, self.py) = (x, y);
    }

    fn update_rocks(&mut self) {
        let mut i = 0;
        while i < self.rocks.len() {
            let (x, y) = (self.rocks[i].x, self.rocks[i].y);
            let below = self.open(x, y + 1);
            self.rocks[i].state = match self.rocks[i].state {
                // a miner standing right under a rock holds it up; it falls once they leave
                Rk::Still if below && !(self.dead == 0 && (self.px, self.py) == (x, y + 1)) => Rk::Wobble(30),
                Rk::Still => Rk::Still,
                Rk::Wobble(t) => if t > 1 { Rk::Wobble(t - 1) } else { Rk::Fall(0) },
                Rk::Fall(t) if t < 2 => Rk::Fall(t + 1),
                Rk::Fall(_) if below => {
                    self.dug[idx(x, y)] = true;
                    self.rocks[i].y += 1;
                    self.crush(i);
                    Rk::Fall(0)
                }
                Rk::Fall(_) => {
                    let k = self.rocks[i].kills;
                    if k > 0 {
                        let pts = CRUSH_PTS[k.min(4)];
                        self.add(pts);
                        self.say(x, y, format!("{} SQUASHED {}", k, pts), C_MAGENTA);
                    }
                    self.sfx.push(if k > 0 { Sfx::Boom } else { Sfx::Hit });
                    Rk::Crumble(20)
                }
                Rk::Crumble(t) if t > 1 => Rk::Crumble(t - 1),
                Rk::Crumble(_) => { self.rocks.remove(i); continue; }
            };
            i += 1;
        }
    }

    fn crush(&mut self, i: usize) {
        let (x, y) = (self.rocks[i].x, self.rocks[i].y);
        let before = self.critters.len();
        if self.critters.iter().any(|c| (c.x, c.y) == (x, y) && Some(c.id) == self.hook) { self.hook = None; }
        self.critters.retain(|c| (c.x, c.y) != (x, y));
        let k = before - self.critters.len();
        self.rocks[i].kills += k;
        if k > 0 { self.sfx.push(Sfx::Splat); }
        if (self.px, self.py) == (x, y) { self.die(); }
    }

    fn move_critters(&mut self) {
        let step = (10 - self.level as i32).max(4) as u32;
        for i in 0..self.critters.len() {
            let mut c = self.critters[i].clone();
            self.think(&mut c, step);
            self.critters[i] = c;
        }
        if let Some(i) = self.critters.iter().position(|c| c.escaping && (c.x, c.y) == (0, 0) && c.inflate == 0) {
            self.critters.remove(i);
            self.say(0, 0, "GOT AWAY".into(), C_DIM);
        }
    }

    fn think(&mut self, c: &mut Critter, step: u32) {
        c.ghost_cd = c.ghost_cd.saturating_sub(1);
        if c.inflate > 0 {
            c.deflate_t += 1;
            if c.deflate_t >= 40 {
                (c.deflate_t, c.inflate) = (0, c.inflate - 1);
                if c.inflate == 0 && self.hook == Some(c.id) { self.hook = None; }
            }
            return;
        }
        if c.charge > 0 {
            c.charge -= 1;
            if c.charge == 0 { c.flame = 24; self.sfx.push(Sfx::Dive); }
            return;
        }
        if c.flame > 0 { c.flame -= 1; return; }
        c.move_t += 1;
        if c.move_t < if c.ghost { step * 2 } else { step } { return; }
        c.move_t = 0;
        let (tx, ty) = if c.escaping { (0, 0) } else { (self.px, self.py) };
        let sky_ok = |ny: i32| ny > 0 || c.escaping;
        if c.ghost {
            // drift straight through the earth toward the target, then turn solid in a tunnel
            let (dx, dy) = ((tx - c.x).signum(), (ty - c.y).signum());
            let tries = if (tx - c.x).abs() >= (ty - c.y).abs() { [(dx, 0), (0, dy)] } else { [(0, dy), (dx, 0)] };
            if let Some(d) = tries.into_iter().find(|&(dx, dy)| (dx, dy) != (0, 0)
                && inb(c.x + dx, c.y + dy) && !self.rock_at(c.x + dx, c.y + dy) && sky_ok(c.y + dy)) {
                (c.x, c.y) = (c.x + d.0, c.y + d.1);
            }
            c.ghost_steps += 1;
            if c.ghost_steps >= 3 && self.open(c.x, c.y) && sky_ok(c.y) {
                (c.ghost, c.ghost_cd) = (false, 150 + self.rng.below(150) as u32);
            }
            return;
        }
        if c.kind == Kind::Ember && !c.escaping && self.alive() && c.y == self.py && c.x != self.px
            && (self.px - c.x).abs() <= 4 && self.rng.below(3) == 0 {
            (c.fdir, c.charge) = ((self.px - c.x).signum(), 20);
            return;
        }
        let ok: Vec<(i32, i32)> = [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter()
            .filter(|&(dx, dy)| self.open(c.x + dx, c.y + dy) && sky_ok(c.y + dy)).collect();
        let fwd: Vec<(i32, i32)> = ok.iter().copied().filter(|&d| d != (-c.dir.0, -c.dir.1)).collect();
        let choices = if fwd.is_empty() { ok } else { fwd };
        if c.ghost_cd == 0 && (choices.is_empty() || self.rng.f() < 0.03 + 0.01 * self.level as f32) {
            (c.ghost, c.ghost_steps) = (true, 0);
            return;
        }
        if choices.is_empty() { return; }
        let d = if self.rng.f() < 0.75 {
            *choices.iter().min_by_key(|d| (tx - c.x - d.0).abs() + (ty - c.y - d.1).abs()).unwrap()
        } else {
            choices[self.rng.below(choices.len())]
        };
        (c.dir, c.x, c.y) = (d, c.x + d.0, c.y + d.1);
    }

    fn flame_cells(&self, c: &Critter) -> Vec<(i32, i32)> {
        if c.flame == 0 || c.fdir == 0 { return vec![]; }
        (1..=3).map(|k| (c.x + c.fdir * k, c.y)).take_while(|&(x, y)| self.open(x, y)).collect()
    }
}

impl Game for Burrow {
    fn key(&mut self, k: Key) {
        if !self.alive() || self.clear > 0 { return; }
        match k {
            Key::Up => self.want = Some((0, -1)),
            Key::Down => self.want = Some((0, 1)),
            Key::Left => self.want = Some((-1, 0)),
            Key::Right => self.want = Some((1, 0)),
            Key::Char(b' ') => self.fire(),
            _ => {}
        }
    }

    fn update(&mut self, sfx: &mut Vec<Sfx>) {
        self.tick += 1;
        self.pump_cd = self.pump_cd.saturating_sub(1);
        for t in &mut self.texts { t.life -= 1; }
        self.texts.retain(|t| t.life > 0);
        self.shot = self.shot.and_then(|(l, t)| if t > 1 { Some((l, t - 1)) } else { None });
        if self.dead > 0 {
            self.dead -= 1;
            if self.dead == 0 { if self.lives == 0 { self.over = true } else { self.respawn() } }
        }
        if self.clear > 0 {
            self.clear -= 1;
            if self.clear == 0 { self.start_level(); }
        } else {
            self.move_player();
            self.update_rocks();
            if self.intro > 0 { self.intro -= 1; } else if self.dead == 0 { self.move_critters(); }
            // ponytail: a critter and the miner stepping through each other on the same frame both live
            if self.alive() && self.intro == 0 {
                let p = (self.px, self.py);
                if self.critters.iter().any(|c| (c.x, c.y) == p && !c.ghost && c.inflate == 0)
                    || self.critters.iter().any(|c| self.flame_cells(c).contains(&p)) { self.die(); }
            }
            if !self.over {
                if let [c] = &mut self.critters[..] {
                    if !c.escaping { c.escaping = true; self.sfx.push(Sfx::Grab); }
                }
                if self.critters.is_empty() && self.dead == 0 {
                    self.clear = 75;
                    self.sfx.push(Sfx::Warp);
                }
            }
        }
        sfx.append(&mut self.sfx);
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        // 2x (each cell 4 columns by 2 rows) when the window has room, else 1x (2 by 1)
        let big = scr.w as i32 >= GW * 4 + 2 && scr.h as i32 > GH * 2;
        let (cw, ch) = if big { (4, 2) } else { (2, 1) };
        let ox = (scr.w as i32 - GW * cw) / 2;
        let oy = 1 + (scr.h as i32 - 1 - GH * ch) / 2;
        let at = |x: i32, y: i32| (ox + cw * x, oy + ch * y);
        let blink = self.tick / 4 % 2 == 0;
        // a cell's sprite: `small` at 1x, the two rows of `large` at 2x
        let sprite = |scr: &mut Screen, x: i32, y: i32, small: &str, large: [&str; 2], col: u8| {
            if big { scr.put(x, y, large[0], col); scr.put(x, y + 1, large[1], col); } else { scr.put(x, y, small, col); }
        };

        for y in 0..GH {
            for x in 0..GW {
                let (sx, sy) = at(x, y);
                if y == 0 {
                    if !self.is_dug(x, 1) {
                        let (a, b) = if x % 3 == 0 { (",'", ".,',") } else { (".,", ",.,.") };
                        sprite(scr, sx, sy, a, ["    ", b], C_DARK_GREEN);
                    }
                } else if !self.is_dug(x, y) {
                    let (l, p) = (layer(y), LAYER_PAT[layer(y)]);
                    let pp = format!("{p}{p}");
                    sprite(scr, sx, sy, p, [&pp, &pp], LAYER_COL[l]);
                }
            }
        }

        for r in &self.rocks {
            let (sx, sy) = at(r.x, r.y);
            match r.state {
                Rk::Crumble(_) => sprite(scr, sx, sy, ".:", [". :.", ":.:."], C_DIM),
                Rk::Wobble(_) => sprite(scr, sx + blink as i32, sy, "▟▙", ["▗▟▙▖", "▟██▙"], C_WHITE),
                _ => sprite(scr, sx, sy, "▟▙", ["▗▟▙▖", "▟██▙"], C_TEXT),
            }
        }

        // harpoon line: to the hooked critter, or a shot that missed
        let line = match self.hook.and_then(|id| self.critters.iter().find(|c| c.id == id)) {
            Some(c) => (c.x - self.px).abs().max((c.y - self.py).abs()) - 1,
            None => self.shot.map_or(0, |s| s.0),
        };
        for k in 1..=line {
            let (sx, sy) = at(self.px + self.face.0 * k, self.py + self.face.1 * k);
            let tip = k == line && self.hook.is_none();
            match self.face {
                (0, _) => sprite(scr, sx, sy, "│", [" │", " │"], C_WHITE),
                (1, _) if tip => sprite(scr, sx, sy, "─>", ["───>", ""], C_WHITE),
                (-1, _) if tip => sprite(scr, sx, sy, "<─", ["<───", ""], C_WHITE),
                _ => sprite(scr, sx, sy, "──", ["────", ""], C_WHITE),
            }
        }

        for c in &self.critters {
            let (sx, sy) = at(c.x, c.y);
            let col = match c.kind { Kind::Grub => if c.escaping && blink { C_MAGENTA } else { C_PINK }, Kind::Ember => C_ORANGE };
            if c.inflate > 0 {
                let rows = (if big { BALLOON2 } else { BALLOON })[(c.inflate as usize).min(4) - 1];
                let col = if c.inflate >= 4 && blink { C_RED } else if c.inflate >= 3 { C_WHITE } else { col };
                let (x0, y0) = (sx + cw / 2 - rows[0].chars().count() as i32 / 2, sy + ch / 2 - rows.len() as i32 / 2);
                for (j, row) in rows.iter().enumerate() {
                    let y = y0 + j as i32;
                    if y < oy { continue; }
                    for (k, ch) in row.chars().enumerate() {
                        if ch != ' ' { scr.put(x0 + k as i32, y, &ch.to_string(), col); }
                    }
                }
            } else if c.ghost {
                sprite(scr, sx, sy, "°°", [" °° ", "    "], if blink { C_WHITE } else { C_DIM });
            } else if c.kind == Kind::Ember && c.charge > 0 {
                sprite(scr, sx, sy, "^^", ["^^^^", "(°°)"], if blink { C_YELLOW } else { C_RED });
            } else {
                let (a, b) = match c.kind {
                    Kind::Grub => if self.tick / 6 % 2 == 0 { ("Oo", ["(Oo)", " ww "]) } else { ("oO", ["(oO)", " vv "]) },
                    Kind::Ember => if blink { ("*^", ["*^*^", "(°°)"]) } else { ("^*", ["^*^*", "(°°)"]) },
                };
                sprite(scr, sx, sy, a, b, col);
            }
            for (k, (x, y)) in self.flame_cells(c).into_iter().enumerate() {
                let (sx, sy) = at(x, y);
                sprite(scr, sx, sy, "≈≈", ["≈≈≈≈", "≈≈≈≈"], [C_RED, C_ORANGE, C_YELLOW][(self.tick as usize / 2 + k) % 3]);
            }
        }

        let (sx, sy) = at(self.px, self.py);
        if self.dead > 0 {
            if blink { sprite(scr, sx, sy, "><", ["><><", "<><>"], C_RED) } else { sprite(scr, sx, sy, "**", ["****", "****"], C_RED) }
        } else if !self.over {
            let (lamp, lx) = match self.face { (1, _) => (">", 1), (-1, _) => ("<", 0), (_, -1) => ("^", 1), _ => ("v", 1) };
            if big {
                // head and legs, then the lamp at (column, row) in the cell
                let (head, legs, lc, lr) = match self.face { (1, _) => (" Θ", " ╨", 2, 0), (-1, _) => ("  Θ", "  ╨", 1, 0), (_, -1) => (" Θ", " ╨", 2, 0), _ => (" Θ", " ╨", 2, 1) };
                scr.put(sx, sy, head, C_LIGHT_CYAN);
                scr.put(sx, sy + 1, legs, C_LIGHT_CYAN);
                scr.put(sx + lc, sy + lr, lamp, C_YELLOW);
            } else {
                scr.put(sx + 1 - lx, sy, "Θ", C_LIGHT_CYAN);
                scr.put(sx + lx, sy, lamp, C_YELLOW);
            }
        }

        // the border and HUD go last, so wide balloons never cover them
        for y in oy..oy + GH * ch {
            scr.put(ox - 1, y, "│", C_DIM);
            scr.put(ox + GW * cw, y, "│", C_DIM);
        }
        scr.fill(0, 0, scr.w, 1);
        scr.put(ox, 0, &format!("SCORE {:06}", self.score), C_YELLOW);
        scr.put(ox + 15, 0, &format!("HI {:06}", hi), C_GOLD);
        scr.put(ox + 28, 0, &format!("LEVEL {}", self.level), C_LIGHT_CYAN);
        for i in 0..self.lives.min(5) as i32 { scr.put(ox + GW * cw - 2 - 3 * i, 0, "Θ>", C_LIGHT_CYAN); }

        for t in &self.texts {
            let (sx, sy) = at(t.x, t.y);
            scr.put(sx, (sy - (40 - t.life as i32) / 15).max(oy), &t.s, t.col);
        }

        let msg = if self.clear > 0 { Some(("BURROW CLEARED!".to_string(), C_RAINBOW[self.tick as usize / 3 % 6])) }
            else if self.intro > 0 && !self.over { Some((format!("LEVEL {}   GET READY", self.level), C_YELLOW)) }
            else { None };
        if let Some((m, col)) = msg {
            let y = oy + GH * ch / 2;
            scr.fill(scr.center(&m) - 2, y - 1, m.chars().count() + 4, 3);
            scr.put_center(y, &m, col);
        }
    }

    fn resize(&mut self, _w: usize, _h: usize) {} // the playfield is fixed; draw() centres it on any screen
    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.over }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quiet game: no rocks, critters frozen (intro), one critter parked far away in the corner.
    fn quiet() -> Burrow {
        let mut g = Burrow::new(60, 20, 7);
        g.rocks.clear();
        let far = g.critter(Kind::Grub, GW - 1, GH - 1);
        g.critters = vec![far];
        g.intro = 10_000;
        g
    }

    fn run(g: &mut Burrow, n: usize) -> Vec<Sfx> {
        let mut sfx = vec![];
        for _ in 0..n { g.update(&mut sfx); }
        sfx
    }

    #[test]
    fn walking_digs_a_tunnel_and_scores() {
        let mut g = quiet();
        (g.px, g.py) = (3, 0);
        assert!(!g.is_dug(3, 1) && !g.is_dug(3, 2));
        for _ in 0..2 { g.key(Key::Down); run(&mut g, 5); }
        assert_eq!((g.px, g.py), (3, 2));
        assert!(g.is_dug(3, 1) && g.is_dug(3, 2));
        assert_eq!(g.score, 20);
    }

    #[test]
    fn pumping_pops_a_critter_and_scores() {
        let mut g = quiet();
        (g.px, g.py, g.face) = (GW / 2, 2, (0, 1));
        let c = g.critter(Kind::Grub, GW / 2, 5); // in the starting shaft
        g.critters.push(c);
        let mut sfx = vec![];
        for _ in 0..4 {
            g.key(Key::Char(b' '));
            sfx.extend(run(&mut g, 5));
            assert_eq!(g.critters.len(), 2, "popped too early");
        }
        g.key(Key::Char(b' '));
        sfx.extend(run(&mut g, 1));
        assert_eq!(g.critters.len(), 1);
        assert!(sfx.contains(&Sfx::Pop));
        assert_eq!(g.score, 200); // top-layer grub
    }

    #[test]
    fn rock_falls_when_dug_under_and_squashes() {
        let mut g = quiet();
        (g.px, g.py) = (0, 0);
        for y in 9..=11 { g.dug[idx(5, y)] = true; }
        g.rocks = vec![Rock { x: 5, y: 8, state: Rk::Still, kills: 0 }];
        let c = g.critter(Kind::Grub, 5, 11);
        g.critters.push(c);
        run(&mut g, 100);
        assert_eq!(g.critters.len(), 1, "critter under the rock was squashed");
        assert_eq!(g.score, 1000);
        assert!(g.is_dug(5, 8), "the rock left a hole behind");
    }

    #[test]
    fn plays_and_draws_at_any_size() {
        let mut g = Burrow::new(60, 20, 3);
        for (i, (w, h)) in [(60, 20), (200, 50), (61, 21)].into_iter().enumerate() {
            g.resize(w, h);
            for f in 0..300 {
                if f % 7 == 0 { g.key([Key::Down, Key::Left, Key::Right, Key::Char(b' ')][(f / 7 + i) % 4]); }
                g.update(&mut vec![]);
            }
            let mut scr = Screen::new(w, h);
            g.draw(&mut scr, 0);
            let t = scr.text();
            assert!(t.contains("SCORE") && t.contains("▒"));
            // 200x50 has room for 2x: the border then runs 2 rows per cell
            let border = t.lines().filter(|l| l.contains('│')).count() as i32;
            assert!(if w == 200 { border >= GH * 2 } else { border < GH * 2 }, "{w}x{h}: {border}");
        }
    }

    #[test]
    fn the_last_critter_runs_away_and_the_next_level_starts() {
        let mut g = quiet();
        g.intro = 0;
        (g.px, g.py) = (GW - 1, 0);
        (g.critters[0].x, g.critters[0].y) = (0, 0);
        run(&mut g, 1);
        assert!(g.critters[0].escaping);
        run(&mut g, 1);
        assert!(g.critters.is_empty() && g.texts.iter().any(|t| t.s == "GOT AWAY"));
        let mut scr = Screen::new(60, 20);
        g.draw(&mut scr, 0);
        assert!(scr.text().contains("GOT AWAY") && scr.text().contains("BURROW CLEARED!"));
        g.key(Key::Down); // no digging now
        assert_eq!(g.want, None);
        run(&mut g, 75);
        assert_eq!((g.level, g.clear), (2, 0));
    }

    #[test]
    fn an_ember_breathes_fire_along_its_tunnel() {
        let mut g = quiet();
        for x in 2..=9 { g.dug[idx(x, 6)] = true; }
        (g.px, g.py) = (8, 6);
        let mut c = g.critter(Kind::Ember, 5, 6);
        (c.fdir, c.flame) = (1, 24);
        g.critters.push(c);
        let mut scr = Screen::new(60, 20);
        g.draw(&mut scr, 0);
        assert!(scr.text().contains("≈≈≈≈"));
        g.intro = 0;
        run(&mut g, 1);
        assert_eq!((g.lives, g.alive()), (2, false));
    }

    #[test]
    fn a_bonus_miner_at_each_step_of_the_score() {
        let mut g = quiet();
        g.add(2 * BONUS_EVERY);
        assert_eq!((g.lives, g.texts.len()), (5, 2));
    }
}
