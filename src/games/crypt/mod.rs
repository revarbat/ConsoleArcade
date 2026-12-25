//! Crypt: crawl a dungeon seen over your shoulder, drawn in text as a 3D corridor.
//! Real-time: monsters move on their own clock. Find the stairs down on each floor.
mod map;
mod view;

use crate::common::*;
use map::{Cell, Map};
use view::{draw_view, Dir, Sprite};

pub const INFO: Info = Info {
    id: "crypt",
    name: "Crypt",
    logo,
    tagline: "crawl the crypt, slay what lurks, find the stairs down",
    help: "arrows move  A D strafe  space sword  f fireball  m map",
    make: |w, h, seed| Box::new(Crypt::new(w, h, seed)),
};

fn logo() -> Vec<String> {
    let (c, r, t) = (big_text("C"), big_text("R"), big_text("T"));
    let y = ["__   __", "\\ \\ / /", " \\ V / ", "  |_|  "];
    let p = [" ___ ", "| _ \\", "|  _/", "|_|  "];
    (0..4).map(|i| [&c[i][..], &r[i], y[i], p[i], &t[i]].join(" ")).collect()
}

const TURN_FRAMES: u32 = 6;
const MAX_HP: i32 = 20;
const MAX_MP: i32 = 10;
const SWORD_CD: u32 = 8;
const SWORD_DMG: i32 = 3;
const FIRE_COST: i32 = 3;
const FIRE_DMG: i32 = 6;
const MP_EVERY: u64 = 45; // frames per point of mana
const MISSILE_FRAMES: u32 = 2; // frames per square

type Art = [&'static [&'static str]; 4];
// Text art for depth 0-1, 2, 3 and 4. Spaces are see-through.
static RAT: Art = [&["  (\\_/) ", " (=o.o=)", " (\")(\")~"], &["(o.o)", "(\")~"], &["o.o"], &["r"]];
static SKELETON: Art = [&["  .-.  ", " (o.o) ", "  |=|  ", " /|=|\\ ", "  / \\  "], &[" (o) ", "/|=|\\", " / \\ "], &["(o)", "/|\\"], &["s"]];
static ARCHER: Art = [&["  ,^,  ", " (>_<) ", " /|#|) ", "  / \\  "], &["(>_<)", "/|#|)"], &["(>)", "/|)"], &["g"]];
static GHOST: Art = [&["  .--.  ", " ( oo ) ", " |    | ", " \\/\\/\\/ "], &[".--.", "(oo)", "\\/\\/"], &["(oo)"], &["~"]];
static TROLL: Art = [&["   ___   ", "  (o o)  ", " /|===|\\ ", " \\|   |/ ", "  |_|_|  "], &["(o o)", "|===|", "|_|_|"], &["(oo)", "|==|"], &["T"]];
static MAGE: Art = [&["   /\\   ", "  /**\\  ", " (o_o)* ", " /|~~|\\ ", "  /__\\  "], &[" /\\ ", "(o_o)*", "/__\\"], &["/\\", "(o)"], &["m"]];
static DRAGON: Art = [
    &[" /\\   _/\\_/\\_   /\\ ", "/  \\ ( o   o ) /  \\", "\\/\\ \\ \\ vvv / / /\\/", "   \\_\\/|~~~|\\/_/   ", "      /|   |\\      ", "      ^^   ^^      "],
    &["/\\ _/\\_ /\\", "\\ (o  o) /", " \\( vv )/ ", "  /|~~|\\  ", "  ^^  ^^  "],
    &["/\\(oo)/\\", " \\(vv)/ "], &["D"],
];
static ARROW: Art = [&["-=>"], &["->"], &["-"], &["."]];
static FIRE: Art = [&[" .*. ", "*(@)*", " '*' "], &["(@)"], &["@"], &["*"]];
static GOLD: Art = [&[" _$_ ", "[$$$]"], &["[$$]"], &["$"], &["."]];
static POTION: Art = [&[" _ ", "(!)"], &["(!)"], &["!"], &["."]];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Rat, Skeleton, Archer, Ghost, Troll, Mage, Dragon }
/// In the order they start to show up, one more kind each floor. The dragon is not
/// in this list: it comes alone, one per floor from DRAGON_FLOOR.
const KINDS: [Kind; 6] = [Kind::Rat, Kind::Skeleton, Kind::Archer, Kind::Ghost, Kind::Troll, Kind::Mage];
const DRAGON_FLOOR: u32 = 7;
const BREATH: i32 = 3; // flames in one breath, one square apart

struct Stats { hp: i32, dmg: i32, speed: u32, pts: u32, col: u8, art: &'static Art }

impl Kind {
    fn stats(self) -> Stats {
        let (hp, dmg, speed, pts, col, art) = match self {
            Kind::Rat => (2, 1, 8, 10, C_BROWN, &RAT),
            Kind::Skeleton => (5, 2, 14, 25, C_WHITE, &SKELETON),
            Kind::Archer => (4, 1, 14, 40, C_GREEN, &ARCHER),
            Kind::Ghost => (4, 2, 18, 50, C_LIGHT_CYAN, &GHOST),
            Kind::Troll => (14, 4, 24, 80, C_DARK_GREEN, &TROLL),
            Kind::Mage => (5, 1, 16, 60, C_PURPLE, &MAGE),
            Kind::Dragon => (30, 5, 22, 300, C_RED, &DRAGON),
        };
        Stats { hp, dmg, speed, pts, col, art }
    }
}

struct Monster { kind: Kind, x: i32, y: i32, hp: i32, max_hp: i32, dmg: i32, cd: u32, hurt: u32 }

impl Monster {
    /// Deeper floors make every kind a little tougher.
    fn new(kind: Kind, x: i32, y: i32, floor: u32) -> Monster {
        let st = kind.stats();
        let hp = st.hp + (floor as i32 - 1) / 2;
        Monster { kind, x, y, hp, max_hp: hp, dmg: st.dmg + (floor as i32 - 1) / 3, cd: st.speed, hurt: 0 }
    }
}

struct Missile { x: i32, y: i32, d: (i32, i32), dmg: i32, mine: bool, fire: bool, cd: u32 }

enum Loot { Gold(u32), Potion }
struct Item { x: i32, y: i32, loot: Loot }

/// Where an unseen attacker is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Side { Left, Right, Behind }
const STEP_FRAMES: u32 = 5; // fastest walking pace, so a held key doesn't race
// You, seen from behind. The last row repeats to make the body as tall as needed.
const HERO_S: [&str; 6] = [
    "    ,--.",
    "   /    \\",
    "   \\____/",
    " .-'    '-.",
    "/  :    :  \\",
    "|  :    :  |",
];
const HERO_M: [&str; 8] = [
    "      ,---.",
    "     /     \\",
    "     |     |",
    "     \\_____/",
    "   .--'   '--.",
    "  /  :     :  \\",
    " /   :     :   \\",
    "|    :     :    |",
];
const HERO_L: [&str; 12] = [
    "          ,-----.",
    "        ,'       `.",
    "       /           \\",
    "       |           |",
    "       |           |",
    "        \\         /",
    "         `-.___.-'",
    "    _.--'         `--._",
    "  ,'   :           :   `.",
    " /     :           :     \\",
    "/      :           :      \\",
    "|      :           :      |",
];

/// Your figure for a screen h rows high: its rows, and the column and row of the sword hand.
fn hero_art(h: usize) -> (Vec<&'static str>, i32, i32) {
    let (mut art, hand) = match h {
        0..=29 => (HERO_S.to_vec(), (12, 4)),
        30..=41 => (HERO_M.to_vec(), (15, 5)),
        _ => (HERO_L.to_vec(), (25, 8)),
    };
    let want = ((h - 2) as f32 * 0.3).ceil() as usize; // about 3/10 of the view
    while art.len() < want { art.push(art[art.len() - 1]); }
    (art, hand.0, hand.1)
}

pub struct Crypt {
    map: Map,
    pos: (i32, i32),
    dir: Dir,
    /// The facing before a turn, frames of the turn left, and +1 right / -1 left.
    turn: Option<(Dir, u32, i32)>,
    step_cd: u32,
    show_map: bool,
    hp: i32,
    mp: i32,
    gold: u32,
    floor: u32,
    score: u32,
    monsters: Vec<Monster>,
    missiles: Vec<Missile>,
    items: Vec<Item>,
    /// Frames until the sword can swing again.
    swing: u32,
    /// Frames of the screen flash after you are hit.
    hurt: u32,
    warn: Option<(Side, u32)>,
    msg: (String, u32),
    sfx: Vec<Sfx>,
    tick: u64,
    rng: Rng,
}

impl Crypt {
    fn new(_w: usize, _h: usize, seed: u64) -> Crypt {
        let mut rng = Rng::new(seed);
        let (map, pos) = map::generate(&mut rng);
        let mut g = Crypt { map, pos, dir: Dir::N, turn: None, step_cd: 0, show_map: false, hp: MAX_HP, mp: MAX_MP, gold: 0, floor: 1, score: 0,
            monsters: vec![], missiles: vec![], items: vec![], swing: 0, hurt: 0, warn: None,
            msg: (String::new(), 0), sfx: vec![], tick: 0, rng };
        g.populate();
        g.look();
        g
    }

    fn say(&mut self, s: &str) { self.msg = (s.to_string(), 90); }

    /// Marks what the view shows as seen, for the map: each row ahead, out to the first wall on each side.
    fn look(&mut self) {
        let (f, r) = (self.dir.step(), self.dir.right().step());
        for d in 0..=view::DEPTH {
            let (cx, cy) = (self.pos.0 + f.0 * d, self.pos.1 + f.1 * d);
            for side in [-1, 1] {
                for k in 0..=d + 2 {
                    let (x, y) = (cx + r.0 * k * side, cy + r.1 * k * side);
                    if self.map.inside(x, y) { self.map.seen[(y * self.map.w + x) as usize] = true; }
                    if !self.map.open(x, y) { break; }
                }
            }
            if !self.map.open(cx, cy) { break; }
        }
    }

    fn monster_at(&self, x: i32, y: i32) -> Option<usize> { self.monsters.iter().position(|m| (m.x, m.y) == (x, y)) }

    /// Monsters and loot for this floor, away from the start. Gives up on squares it can't
    /// find, except for the dragon, which gets one dug out if need be.
    fn populate(&mut self) {
        let kinds = (1 + self.floor as usize).min(KINDS.len());
        let n = (3 + self.floor * 2).min(20);
        for k in 0..n + 4 {
            let far = if k < n { 5 } else { 1 };
            let free = |g: &Crypt, x: i32, y: i32| g.map.get(x, y) == Cell::Floor && (x - g.pos.0).abs() + (y - g.pos.1).abs() >= far
                && g.monster_at(x, y).is_none() && !g.items.iter().any(|it| (it.x, it.y) == (x, y));
            let spot = (0..100).map(|_| (self.rng.below(self.map.w as usize) as i32, self.rng.below(self.map.h as usize) as i32))
                .collect::<Vec<_>>().into_iter().find(|&(x, y)| free(self, x, y));
            let dragon = k == 0 && self.floor >= DRAGON_FLOOR;
            let spot = if spot.is_none() && dragon { self.dragon_room(far) } else { spot };
            let Some((x, y)) = spot else { continue };
            if k < n {
                let kind = if dragon { Kind::Dragon } else { KINDS[self.rng.below(kinds)] };
                self.monsters.push(Monster::new(kind, x, y, self.floor));
            } else {
                let loot = if k == n { Loot::Potion } else { Loot::Gold(10 * (1 + self.rng.below(5) as u32) * self.floor) };
                self.items.push(Item { x, y, loot });
            }
        }
    }

    /// A square for the dragon when the random tries found none: the farthest free floor
    /// square at least `far` from you, or else the farthest wall beside one, dug out.
    fn dragon_room(&mut self, far: i32) -> Option<(i32, i32)> {
        let (px, py) = self.pos;
        let dist = |&(x, y): &(i32, i32)| (x - px).abs() + (y - py).abs();
        let inner: Vec<(i32, i32)> = (1..self.map.h - 1).flat_map(|y| (1..self.map.w - 1).map(move |x| (x, y))).filter(|p| dist(p) >= far).collect();
        let floor = |x: i32, y: i32| self.map.get(x, y) == Cell::Floor;
        if let Some(&p) = inner.iter().filter(|&&(x, y)| floor(x, y) && self.monster_at(x, y).is_none()).max_by_key(|p| dist(p)) { return Some(p); }
        let &(x, y) = inner.iter().filter(|&&(x, y)| self.map.get(x, y) == Cell::Wall
            && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| floor(x + d.0, y + d.1))).max_by_key(|p| dist(p))?;
        self.map.set(x, y, Cell::Floor);
        Some((x, y))
    }

    fn hit_monster(&mut self, i: usize, dmg: i32) {
        let m = &mut self.monsters[i];
        m.hp -= dmg;
        m.hurt = 6;
        if m.hp > 0 { self.sfx.push(Sfx::Hit); return; }
        let m = self.monsters.remove(i);
        self.score += m.kind.stats().pts * self.floor;
        self.sfx.push(Sfx::Boom);
        if self.rng.below(5) < 2 { self.items.push(Item { x: m.x, y: m.y, loot: Loot::Gold(5 * self.floor) }); }
    }

    fn hit_player(&mut self, dmg: i32, from: (i32, i32)) {
        if self.hp <= 0 { return; }
        self.hp -= dmg;
        self.hurt = 2;
        self.sfx.push(if self.hp <= 0 { Sfx::Die } else { Sfx::Hit });
        if let Some(side) = self.side_of(from) {
            self.warn = Some((side, 30));
            if side == Side::Behind { self.sfx.push(Sfx::Grab); }
        }
    }

    /// Where a square is, if it is beside or behind you (None = in front).
    fn side_of(&self, p: (i32, i32)) -> Option<Side> {
        let (f, r) = (self.dir.step(), self.dir.right().step());
        let rel = (p.0 - self.pos.0, p.1 - self.pos.1);
        let (d, lat) = (rel.0 * f.0 + rel.1 * f.1, rel.0 * r.0 + rel.1 * r.1);
        if d < 0 { Some(Side::Behind) } else if d > 0 { None } else if lat < 0 { Some(Side::Left) } else { Some(Side::Right) }
    }

    /// True when p is in a straight line with you and no wall is between.
    fn clear_line(&self, p: (i32, i32)) -> bool {
        let (dx, dy) = (self.pos.0 - p.0, self.pos.1 - p.1);
        if dx != 0 && dy != 0 { return false; }
        let (sx, sy, n) = (dx.signum(), dy.signum(), dx.abs().max(dy.abs()));
        (1..n).all(|k| self.map.open(p.0 + sx * k, p.1 + sy * k))
    }

    fn can_enter(&self, ghost: bool, x: i32, y: i32) -> bool {
        // ghosts pass through walls, but not the map's outer wall
        let inside = x > 0 && y > 0 && x < self.map.w - 1 && y < self.map.h - 1;
        inside && (ghost || self.map.open(x, y)) && (x, y) != self.pos && self.monster_at(x, y).is_none()
    }

    /// Monster i's turn: hit you, shoot, chase, back off or wander.
    fn act(&mut self, i: usize) {
        let (kind, x, y, dmg) = { let m = &self.monsters[i]; (m.kind, m.x, m.y, m.dmg) };
        let st = kind.stats();
        let m = &mut self.monsters[i];
        m.cd = st.speed;
        if kind == Kind::Troll { m.hp = (m.hp + 1).min(m.max_hp); }
        let (dx, dy) = (self.pos.0 - x, self.pos.1 - y);
        let dist = dx.abs() + dy.abs();
        if dist == 1 {
            self.monsters[i].cd = (st.speed * 2).max(30); // a blow takes longer than a step
            self.hit_player(dmg, (x, y));
            return;
        }
        let ranged = matches!(kind, Kind::Archer | Kind::Mage);
        if ranged && dist <= 8 && self.clear_line((x, y)) && self.rng.below(2) == 0 {
            let fire = kind == Kind::Mage;
            self.missiles.push(Missile { x, y, d: (dx.signum(), dy.signum()), dmg: if fire { 4 } else { 2 }, mine: false, fire, cd: MISSILE_FRAMES });
            self.sfx.push(if fire { Sfx::Thrust } else { Sfx::Laser });
            self.monsters[i].cd = 40;
            return;
        }
        // the dragon breathes a line of flames down a clear corridor: step aside after the first
        if kind == Kind::Dragon && dist <= 6 && self.clear_line((x, y)) && self.rng.below(2) == 0 {
            for k in 0..BREATH as u32 {
                self.missiles.push(Missile { x, y, d: (dx.signum(), dy.signum()), dmg: 2, mine: false, fire: true, cd: MISSILE_FRAMES * (1 + k) });
            }
            self.sfx.push(Sfx::Dive);
            self.monsters[i].cd = 60;
            return;
        }
        let ghost = kind == Kind::Ghost;
        let steps: Vec<(i32, i32)> = if dist <= 7 {
            // archers keep their distance; everyone else closes in, along the longer gap first
            let sign = if kind == Kind::Archer && dist < 3 { -1 } else { 1 };
            let (ax, ay) = ((dx.signum() * sign, 0), (0, dy.signum() * sign));
            let mut v = if dx.abs() >= dy.abs() { vec![ax, ay] } else { vec![ay, ax] };
            v.retain(|&s| s != (0, 0));
            v
        } else {
            vec![[(1, 0), (-1, 0), (0, 1), (0, -1)][self.rng.below(4)]]
        };
        if let Some(&(sx, sy)) = steps.iter().find(|&&(sx, sy)| self.can_enter(ghost, x + sx, y + sy)) {
            (self.monsters[i].x, self.monsters[i].y) = (x + sx, y + sy);
        }
    }

    fn sword(&mut self) {
        if self.swing > 0 { return; }
        self.swing = SWORD_CD;
        let f = self.dir.step();
        match self.monster_at(self.pos.0 + f.0, self.pos.1 + f.1) {
            Some(i) => self.hit_monster(i, SWORD_DMG),
            None => self.sfx.push(Sfx::Thrust),
        }
    }

    fn fireball(&mut self) {
        if self.mp < FIRE_COST { self.say("not enough mana"); return; }
        self.mp -= FIRE_COST;
        self.missiles.push(Missile { x: self.pos.0, y: self.pos.1, d: self.dir.step(), dmg: FIRE_DMG, mine: true, fire: true, cd: 0 });
        self.sfx.push(Sfx::Thrust);
    }

    /// Moves every missile whose time has come; removes the ones that hit something.
    fn fly(&mut self) {
        let mut i = 0;
        while i < self.missiles.len() {
            if self.strike(i) { continue; } // something walked into it
            let ms = &mut self.missiles[i];
            if ms.cd > 0 { ms.cd -= 1; i += 1; continue; }
            ms.cd = MISSILE_FRAMES;
            (ms.x, ms.y) = (ms.x + ms.d.0, ms.y + ms.d.1);
            if !self.map.open(ms.x, ms.y) { self.missiles.remove(i); continue; }
            if !self.strike(i) { i += 1; }
        }
    }

    /// Missile i hits whatever shares its square. True if it was used up.
    fn strike(&mut self, i: usize) -> bool {
        let ms = &self.missiles[i];
        let (x, y, d, dmg) = (ms.x, ms.y, ms.d, ms.dmg);
        if ms.mine {
            let Some(t) = self.monster_at(x, y) else { return false };
            self.missiles.remove(i);
            self.hit_monster(t, dmg);
        } else {
            if (x, y) != self.pos { return false; }
            self.missiles.remove(i);
            self.hit_player(dmg, (x - d.0, y - d.1)); // it came from the square behind it
        }
        true
    }

    fn pick_up(&mut self) {
        while let Some(k) = self.items.iter().position(|it| (it.x, it.y) == self.pos) {
            match self.items.remove(k).loot {
                Loot::Gold(n) => { self.gold += n; self.score += n; self.sfx.push(Sfx::Pop); self.say(&format!("+{} gold", n)); }
                Loot::Potion => { self.hp = (self.hp + 8).min(MAX_HP); self.sfx.push(Sfx::Pump); self.say("a healing potion"); }
            }
        }
    }

    fn sprites(&self) -> Vec<Sprite> {
        let mut v = vec![];
        for it in &self.items {
            let (art, col) = match it.loot { Loot::Gold(_) => (&GOLD, C_GOLD), Loot::Potion => (&POTION, C_MAGENTA) };
            v.push(Sprite { x: it.x, y: it.y, art, col, lift: 0.0 });
        }
        for m in &self.monsters {
            if m.kind == Kind::Ghost && self.tick % 16 < 3 { continue; } // ghosts flicker
            let st = m.kind.stats();
            v.push(Sprite { x: m.x, y: m.y, art: st.art, col: if m.hurt > 0 { C_RED } else { st.col }, lift: 0.0 });
        }
        for ms in &self.missiles {
            let (art, col) = if ms.fire { (&FIRE, C_ORANGE) } else { (&ARROW, C_TEXT) };
            v.push(Sprite { x: ms.x, y: ms.y, art, col, lift: 0.35 });
        }
        v
    }

    /// One step along `d` (a unit vector), unless a wall is in the way.
    fn walk(&mut self, d: (i32, i32)) {
        if self.step_cd > 0 { return; }
        let to = (self.pos.0 + d.0, self.pos.1 + d.1);
        if !self.map.open(to.0, to.1) || self.monster_at(to.0, to.1).is_some() { return; }
        self.pos = to;
        self.step_cd = STEP_FRAMES;
        self.pick_up();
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
        (self.monsters, self.missiles, self.items) = (vec![], vec![], vec![]);
        self.populate();
        self.sfx.push(Sfx::Warp);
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
                let (s, col) = match self.map.get(x, y) { Cell::Wall => ("##", 244), Cell::Floor => (". ", C_DIM), Cell::Stairs => ("= ", C_GOLD) };
                scr.put(ox + x * 2, sy, s, col);
            }
        }
        let (you, facing) = match self.dir { Dir::N => ("^", "north"), Dir::E => (">", "east"), Dir::S => ("V", "south"), Dir::W => ("<", "west") };
        scr.put(ox + self.pos.0 * 2, oy + self.pos.1, you, C_YELLOW);
        scr.put_center(scr.h as i32 - 1, &format!("MAP   you {} face {}   = stairs   m back", you, facing), C_CYAN);
    }
}

impl Game for Crypt {
    fn key(&mut self, k: Key) {
        if self.show_map {
            if k == Key::Char(b'm') { self.show_map = false; }
            return;
        }
        match k {
            Key::Up => self.walk(self.dir.step()),
            Key::Down => self.walk(self.dir.right().right().step()),
            Key::Char(b'A') => self.walk(self.dir.left().step()), // strafe; Shift+Left sends this too
            Key::Char(b'D') => self.walk(self.dir.right().step()),
            Key::Left => self.turn_to(false),
            Key::Right => self.turn_to(true),
            Key::Char(b'm') => self.show_map = true,
            Key::Char(b' ') => self.sword(),
            Key::Char(b'f' | b'F') => self.fireball(),
            Key::Char(b'>' | b'\r') if self.map.get(self.pos.0, self.pos.1) == Cell::Stairs => self.descend(),
            _ => {}
        }
    }

    fn update(&mut self, sfx: &mut Vec<Sfx>) {
        sfx.append(&mut self.sfx); // sounds from key presses
        if self.show_map || self.hp <= 0 { return; } // the world stops while you read the map
        self.tick += 1;
        self.step_cd = self.step_cd.saturating_sub(1);
        self.swing = self.swing.saturating_sub(1);
        self.hurt = self.hurt.saturating_sub(1);
        self.msg.1 = self.msg.1.saturating_sub(1);
        self.warn = self.warn.filter(|w| w.1 > 1).map(|(s, n)| (s, n - 1));
        if let Some((old, n, side)) = self.turn { self.turn = if n > 1 { Some((old, n - 1, side)) } else { None }; }
        if self.tick % MP_EVERY == 0 { self.mp = (self.mp + 1).min(MAX_MP); }
        self.fly();
        let mut i = 0;
        while i < self.monsters.len() {
            let m = &mut self.monsters[i];
            m.hurt = m.hurt.saturating_sub(1);
            m.cd = m.cd.saturating_sub(1);
            if m.cd == 0 { self.act(i); }
            i += 1;
        }
        // something next to you that you can't see well: keep the arrow up
        if self.warn.is_none() {
            let near: Vec<(i32, i32)> = self.monsters.iter().map(|m| (m.x, m.y)).filter(|p| (p.0 - self.pos.0).abs() + (p.1 - self.pos.1).abs() == 1).collect();
            self.warn = near.into_iter().find_map(|p| self.side_of(p)).map(|s| (s, 2));
        }
        sfx.append(&mut self.sfx);
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        let (w, h) = (scr.w as i32, scr.h as i32);
        let sprites = self.sprites();
        match self.turn {
            // the old view slides out one side while the new one slides in from the other
            Some((old, n, side)) => {
                let shift = (w as f32 * n as f32 / TURN_FRAMES as f32) as i32 * side;
                draw_view(scr, &self.map, self.pos, old, &sprites, shift - w * side);
                draw_view(scr, &self.map, self.pos, self.dir, &sprites, shift);
            }
            None => draw_view(scr, &self.map, self.pos, self.dir, &sprites, 0),
        }
        let swinging = self.swing > SWORD_CD - 3;
        if swinging {
            // a slash across the square in front
            for k in -3..=3 { scr.put(w / 2 + 2 * k, h * 2 / 5 + k, "/", C_WHITE); }
        }
        // you: low and a little left of centre, cut off by the bottom of the view
        let (art, hx, hy) = hero_art(scr.h);
        let x0 = w * 2 / 5 - art[art.len() - 1].len() as i32 / 2;
        let top = h - 1 - art.len() as i32;
        for (i, line) in art.iter().enumerate() {
            // solid inside the outline, see-through around it
            let lead = line.len() - line.trim_start().len();
            scr.put(x0 + lead as i32, top + i as i32, line.trim(), C_LIGHT_CYAN);
        }
        let (sx, sy) = (x0 + hx + 2, top + hy);
        if swinging {
            for k in 0..6 { scr.put(sx - k, sy - k, "\\", C_WHITE); }
        } else {
            for k in 1..6 { scr.put(sx, sy - k, "|", C_WHITE); }
            scr.put(sx - 1, sy, "-+-", C_GOLD);
        }
        let blink = self.tick / 4 % 2 == 0;
        match self.warn {
            Some((Side::Left, _)) => scr.put(1, h / 2, "<<", if blink { C_RED } else { C_ORANGE }),
            Some((Side::Right, _)) => scr.put(w - 3, h / 2, ">>", if blink { C_RED } else { C_ORANGE }),
            _ => {}
        }
        scr.invert = self.hurt > 0;
        if self.show_map { self.draw_map(scr); }
        let hp_col = if self.hp * 3 <= MAX_HP { C_RED } else { C_TEXT };
        scr.put(0, 0, &format!("HP {:>2}/{}", self.hp.max(0), MAX_HP), hp_col);
        scr.put(9, 0, &format!("MP {:>2}  ${:<5} FLOOR {}", self.mp, self.gold, self.floor), C_TEXT);
        let right = format!("SCORE {:06}  HI {:06}", self.score, hi);
        scr.put(w - right.len() as i32, 0, &right, C_TEXT);
        if self.msg.1 > 0 && !self.show_map { scr.put_center(h - 1, &self.msg.0, C_YELLOW); }
        if let Some((Side::Behind, _)) = self.warn {
            let blink = self.tick / 4 % 2 == 0;
            scr.put_center(h - 1, "  vv BEHIND YOU vv  ", if blink { C_RED } else { C_ORANGE });
        }
    }
    fn resize(&mut self, _w: usize, _h: usize) {}
    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.hp <= 0 }
}

/// The README screenshot: deep in the crypt, the dragon breathing fire down the hall at you.
#[cfg(test)]
pub fn screenshot() -> Box<dyn Game> {
    let mut g = tests::on(&["###########", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "###########"], 5, 6);
    (g.floor, g.score, g.gold, g.hp, g.mp, g.msg) = (7, 18450, 1230, 14, 7, ("a dragon!".into(), 90));
    g.monsters.push(Monster::new(Kind::Dragon, 5, 5, 7));
    g.monsters.push(Monster::new(Kind::Skeleton, 3, 2, 7));
    g.items.push(Item { x: 7, y: 3, loot: Loot::Gold(50) });
    g.look();
    Box::new(g)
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
        (g.monsters, g.missiles, g.items) = (vec![], vec![], vec![]);
        g
    }

    fn put(g: &mut Crypt, kind: Kind, x: i32, y: i32) {
        g.monsters.push(Monster::new(kind, x, y, 1));
        g.monsters.last_mut().unwrap().cd = 1; // acts on the next update
    }

    #[test]
    fn dragon_comes_from_floor_7_and_breathes_fire() {
        for floor in 1..=8 {
            let mut g = Crypt::new(60, 20, floor as u64);
            while g.floor < floor { g.descend(); }
            let dragons = g.monsters.iter().filter(|m| m.kind == Kind::Dragon).count();
            assert_eq!(dragons, if floor >= DRAGON_FLOOR { 1 } else { 0 }, "floor {floor}");
        }
        let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "###"], 1, 4);
        put(&mut g, Kind::Dragon, 1, 1);
        for _ in 0..200 { g.update(&mut vec![]); if !g.missiles.is_empty() { break; } }
        assert_eq!(g.missiles.iter().filter(|m| m.fire && !m.mine).count(), BREATH as usize, "one breath, down the corridor");
        let hp = g.hp;
        for _ in 0..20 { g.update(&mut vec![]); }
        assert!(g.hp < hp, "the flames reached us");
    }

    #[test]
    fn dragon_gets_a_square_dug_out_when_the_floor_has_no_room() {
        // every floor square is closer than 5 to the start: the wall at the corridor's end is dug out
        let mut g = on(&["########", "#.....##", "########"], 1, 1);
        g.floor = DRAGON_FLOOR;
        g.populate();
        let d = g.monsters.iter().find(|m| m.kind == Kind::Dragon).expect("a dragon");
        assert_eq!((d.x, d.y), (6, 1));
        assert_eq!(g.map.get(6, 1), Cell::Floor);
    }

    #[test]
    fn map_shows_stairs_as_equals_and_an_arrow_for_facing() {
        let mut g = on(&["#####", "#.>.#", "#####"], 1, 1);
        g.map.seen.iter_mut().for_each(|s| *s = true);
        for (dir, arrow) in [(Dir::N, "^"), (Dir::E, ">"), (Dir::S, "V"), (Dir::W, "<")] {
            g.dir = dir;
            let mut scr = Screen::new(60, 20);
            g.draw_map(&mut scr);
            let row = scr.text().lines().nth(10).unwrap().to_string();
            assert!(row.contains(&format!("{arrow} = . ")), "{row:?}");
        }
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

    #[test]
    fn strafe_keeps_facing() {
        let mut g = on(&["#####", "#...#", "#####"], 2, 1);
        g.key(Key::Char(b'A'));
        assert_eq!((g.pos, g.dir), ((1, 1), Dir::N), "facing north, strafe left = west");
        g.step_cd = 0;
        g.key(Key::Char(b'D'));
        assert_eq!(g.pos, (2, 1));
    }

    #[test]
    fn sword_kills_rat() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        put(&mut g, Kind::Rat, 1, 1);
        g.key(Key::Char(b' '));
        assert!(g.monsters.is_empty(), "one hit kills a rat");
        assert!(g.score > 0);
    }

    #[test]
    fn ghost_walks_through_wall() {
        let mut g = on(&["#####", "#.#.#", "#####"], 3, 1);
        put(&mut g, Kind::Ghost, 1, 1);
        g.update(&mut vec![]);
        assert_eq!((g.monsters[0].x, g.monsters[0].y), (2, 1), "a ghost steps into the wall");
        let mut g = on(&["#####", "#.#.#", "#####"], 3, 1);
        put(&mut g, Kind::Skeleton, 1, 1);
        g.update(&mut vec![]);
        assert_eq!((g.monsters[0].x, g.monsters[0].y), (1, 1), "a skeleton can't");
    }

    #[test]
    fn hit_from_behind_warns() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 1);
        put(&mut g, Kind::Skeleton, 1, 2); // south of us; we face north
        g.update(&mut vec![]);
        assert!(g.hp < 20, "it hits us");
        assert_eq!(g.warn.map(|w| w.0), Some(Side::Behind));
    }

    #[test]
    fn walking_into_an_arrow_hurts() {
        let mut g = on(&["###", "#.#", "#.#", "#.#", "###"], 1, 3);
        g.missiles.push(Missile { x: 1, y: 2, d: (0, 1), dmg: 2, mine: false, fire: false, cd: 1 });
        g.key(Key::Up); // onto the arrow's square
        for _ in 0..4 { g.update(&mut vec![]); }
        assert_eq!(g.hp, 18);
        assert!(g.missiles.is_empty());
    }

    #[test]
    fn hero_is_big() {
        // about 3/10 of the view's height, at any window size
        for h in [20, 32, 45, 60] {
            let n = hero_art(h).0.len() as f32 / (h - 2) as f32;
            assert!((0.27..0.36).contains(&n), "height {}: {}", h, n);
        }
    }

    #[test]
    fn map_stops_the_world() {
        let mut g = on(&["#####", "#...#", "#####"], 3, 1);
        put(&mut g, Kind::Rat, 1, 1);
        g.key(Key::Char(b'm'));
        for _ in 0..100 { g.update(&mut vec![]); }
        assert_eq!((g.monsters[0].x, g.monsters[0].y), (1, 1));
        assert_eq!(g.hp, 20);
    }

    #[test]
    fn full_floor_does_not_hang() {
        let mut g = on(&["###", "#.#", "###"], 1, 1);
        g.floor = 9;
        g.populate(); // no free square anywhere: it must give up, not loop
        assert!(g.monsters.is_empty() && g.items.is_empty());
    }

    #[test]
    fn random_play_does_not_panic() {
        // mashing keys at odd window sizes, including resizes mid-turn and with the map open
        let keys = [Key::Up, Key::Down, Key::Left, Key::Right, Key::Char(b'A'), Key::Char(b'D'), Key::Char(b' '), Key::Char(b'f'), Key::Char(b'm'), Key::Char(b'>')];
        for seed in 1..6 {
            let mut g = Crypt::new(60, 20, seed);
            let mut rng = Rng::new(seed);
            for t in 0..2000 {
                g.key(keys[rng.below(keys.len())]);
                if g.map.get(g.pos.0, g.pos.1) == Cell::Stairs { g.key(Key::Char(b'>')); }
                g.update(&mut vec![]);
                let (w, h) = [(60, 20), (61, 21), (200, 60), (97, 33)][t / 7 % 4];
                g.resize(w, h);
                let mut scr = Screen::new(w, h);
                g.draw(&mut scr, 0);
            }
        }
    }
}
