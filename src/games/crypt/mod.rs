//! Crypt: crawl a dungeon seen over your shoulder, drawn in text as a 3D corridor.
//! Real-time: monsters move on their own clock. Find the stairs down on each floor.
mod map;
mod view;

use crate::common::*;
use map::{Cell, Map};
use view::{draw_view, Dir};

pub const INFO: Info = Info {
    id: "crypt",
    name: "Crypt",
    logo,
    tagline: "crawl the crypt, slay what lurks, find the stairs down",
    help: "arrows move  space sword  f fireball  m map  > stairs",
    make: |w, h, seed| Box::new(Crypt::new(w, h, seed)),
};

fn logo() -> Vec<String> {
    let (c, r, t) = (big_text("C"), big_text("R"), big_text("T"));
    let y = ["__   __", "\\ \\ / /", " \\ V / ", "  |_|  "];
    let p = [" ___ ", "| _ \\", "|  _/", "|_|  "];
    (0..4).map(|i| [&c[i][..], &r[i], y[i], p[i], &t[i]].join(" ")).collect()
}

const TURN_FRAMES: u32 = 6;
const STEP_FRAMES: u32 = 5; // fastest walking pace, so a held key doesn't race
const PLAYER: [&str; 3] = ["  (@)  ", " /[#]\\ ", "  / \\  "];

pub struct Crypt {
    map: Map,
    pos: (i32, i32),
    dir: Dir,
    /// The facing before a turn, frames of the turn left, and +1 right / -1 left.
    turn: Option<(Dir, u32, i32)>,
    step_cd: u32,
    show_map: bool,
    hp: i32,
    floor: u32,
    score: u32,
    msg: (String, u32),
    tick: u64,
    rng: Rng,
}

impl Crypt {
    fn new(_w: usize, _h: usize, seed: u64) -> Crypt {
        let mut rng = Rng::new(seed);
        let (map, pos) = map::generate(&mut rng);
        let mut g = Crypt { map, pos, dir: Dir::N, turn: None, step_cd: 0, show_map: false, hp: 20, floor: 1, score: 0, msg: (String::new(), 0), tick: 0, rng };
        g.look();
        g
    }

    fn say(&mut self, s: &str) { self.msg = (s.to_string(), 90); }

    /// Marks what the view shows as seen, for the map.
    fn look(&mut self) {
        let (f, r) = (self.dir.step(), self.dir.right().step());
        for d in -1..=5 {
            for lat in -1..=1 {
                let (x, y) = (self.pos.0 + f.0 * d + r.0 * lat, self.pos.1 + f.1 * d + r.1 * lat);
                if self.map.inside(x, y) { self.map.seen[(y * self.map.w + x) as usize] = true; }
            }
            if d > 0 && !self.map.open(self.pos.0 + f.0 * d, self.pos.1 + f.1 * d) { break; }
        }
    }

    /// One step forward (1) or back (-1), unless a wall is in the way.
    fn walk(&mut self, by: i32) {
        if self.step_cd > 0 { return; }
        let f = self.dir.step();
        let to = (self.pos.0 + f.0 * by, self.pos.1 + f.1 * by);
        if !self.map.open(to.0, to.1) { return; }
        self.pos = to;
        self.step_cd = STEP_FRAMES;
        if self.map.get(to.0, to.1) == Cell::Stairs { self.say("stairs down here: press >"); }
        self.look();
    }

    fn turn_to(&mut self, right: bool) {
        if self.turn.is_some() { return; } // ponytail: a turn key pressed mid-turn is dropped
        let old = self.dir;
        self.dir = if right { old.right() } else { old.left() };
        self.turn = Some((old, TURN_FRAMES, if right { 1 } else { -1 }));
        self.look();
    }

    fn descend(&mut self) {
        self.floor += 1;
        self.score += 100 * self.floor;
        let (map, pos) = map::generate(&mut self.rng);
        (self.map, self.pos, self.turn) = (map, pos, None);
        self.say(&format!("floor {}", self.floor));
        self.look();
    }

    fn draw_map(&self, scr: &mut Screen) {
        // centred on the player; parts that don't fit are cut off
        let (ox, oy) = (scr.w as i32 / 2 - self.pos.0 * 2, scr.h as i32 / 2 - self.pos.1);
        scr.fill(0, 1, scr.w, scr.h - 2);
        for y in 0..self.map.h {
            for x in 0..self.map.w {
                if !self.map.seen[(y * self.map.w + x) as usize] { continue; }
                let sy = oy + y;
                if sy < 1 || sy > scr.h as i32 - 2 { continue; }
                let (s, col) = match self.map.get(x, y) { Cell::Wall => ("##", 244), Cell::Floor => (". ", C_DIM), Cell::Stairs => ("> ", C_GOLD) };
                scr.put(ox + x * 2, sy, s, col);
            }
        }
        scr.put(ox + self.pos.0 * 2, oy + self.pos.1, "@", C_YELLOW);
        let facing = match self.dir { Dir::N => "north", Dir::E => "east", Dir::S => "south", Dir::W => "west" };
        scr.put_center(scr.h as i32 - 1, &format!("MAP   you @ face {}   > stairs   m = back", facing), C_CYAN);
    }
}

impl Game for Crypt {
    fn key(&mut self, k: Key) {
        if self.show_map {
            if k == Key::Char(b'm') { self.show_map = false; }
            return;
        }
        match k {
            Key::Up => self.walk(1),
            Key::Down => self.walk(-1),
            Key::Left => self.turn_to(false),
            Key::Right => self.turn_to(true),
            Key::Char(b'm') => self.show_map = true,
            Key::Char(b'>' | b'\r') if self.map.get(self.pos.0, self.pos.1) == Cell::Stairs => self.descend(),
            _ => {}
        }
    }

    fn update(&mut self, _sfx: &mut Vec<Sfx>) {
        if self.show_map { return; } // the world stops while you read the map
        self.tick += 1;
        self.step_cd = self.step_cd.saturating_sub(1);
        self.msg.1 = self.msg.1.saturating_sub(1);
        if let Some((old, n, side)) = self.turn { self.turn = if n > 1 { Some((old, n - 1, side)) } else { None }; }
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        let w = scr.w as i32;
        match self.turn {
            // the old view slides out one side while the new one slides in from the other
            Some((old, n, side)) => {
                let shift = (w as f32 * n as f32 / TURN_FRAMES as f32) as i32 * side;
                draw_view(scr, &self.map, self.pos, old, &[], shift - w * side);
                draw_view(scr, &self.map, self.pos, self.dir, &[], shift);
            }
            None => draw_view(scr, &self.map, self.pos, self.dir, &[], 0),
        }
        let h = scr.h as i32;
        for (i, line) in PLAYER.iter().enumerate() { scr.put_center(h - 1 - PLAYER.len() as i32 + i as i32, line, C_LIGHT_CYAN); }
        if self.show_map { self.draw_map(scr); }
        scr.put(0, 0, &format!("HP {:>2}  FLOOR {}", self.hp.max(0), self.floor), C_TEXT);
        let right = format!("SCORE {:06}  HI {:06}", self.score, hi);
        scr.put(w - right.len() as i32, 0, &right, C_TEXT);
        if self.msg.1 > 0 && !self.show_map { scr.put_center(h - 1, &self.msg.0, C_YELLOW); }
    }
    fn resize(&mut self, _w: usize, _h: usize) {}
    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.hp <= 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game on a hand-drawn map: # wall, . floor, > stairs. Starts at (x, y) facing north.
    pub fn on(rows: &[&str], x: i32, y: i32) -> Crypt {
        let mut g = Crypt::new(60, 20, 1);
        g.map = Map::new(rows[0].len() as i32, rows.len() as i32);
        for (yy, r) in rows.iter().enumerate() {
            for (xx, c) in r.chars().enumerate() {
                g.map.set(xx as i32, yy as i32, match c { '#' => Cell::Wall, '>' => Cell::Stairs, _ => Cell::Floor });
            }
        }
        (g.pos, g.dir) = ((x, y), Dir::N);
        g
    }

    #[test]
    fn wall_blocks_step() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        g.key(Key::Up);
        assert_eq!(g.pos, (1, 1), "open square ahead: step");
        g.step_cd = 0;
        g.key(Key::Up);
        assert_eq!(g.pos, (1, 1), "wall ahead: stay");
    }
}
