//! Crypt: crawl a dungeon seen over your shoulder, drawn in text as a 3D corridor.
//! Real-time: monsters move on their own clock. Find the stairs down on each floor.
mod art;
mod gear;
mod magic;
mod map;
mod view;

use crate::common::*;
use art::*;
use gear::*;
use magic::{Element, Harm, Spell, Zone};
use map::{Cell, Map, Trap};
use view::{draw_view, project, Dir, Eye, Glow, Scene, Ramp, Sprite, BRIGHT, COLD, PINK, WARM};

pub const INFO: Info = Info {
    id: "crypt",
    name: "Crypt",
    logo,
    tagline: "crawl the crypt, slay what lurks, find the stairs down",
    help: "arrows move  space hit  tab shoot  r pack  c door  m map",
    keys: &[
        ("up down", "step ahead or back"),
        ("left right", "turn"),
        ("A D", "step sideways (or shift+left, shift+right)"),
        ("space", "hit with your melee weapon"),
        ("tab enter", "shoot, or throw a potion"),
        ("c", "open or shut a door, disarm a trap"),
        (">", "stairs, shrine, take from the floor"),
        ("r", "pack: armor, weapons, potions, scrolls"),
        ("m", "map"),
    ],
    make: |w, h, seed| Box::new(Crypt::new(w, h, seed)),
};

fn logo() -> Vec<String> {
    let (c, r, t) = (big_text("C"), big_text("R"), big_text("T"));
    let y = ["__   __", "\\ \\ / /", " \\ V / ", "  |_|  "];
    let p = [" ___ ", "| _ \\", "|  _/", "|_|  "];
    (0..4).map(|i| [&c[i][..], &r[i], y[i], p[i], &t[i]].join(" ")).collect()
}

const MAX_HP: i32 = 20; // at the start
const WARD_FRAMES: u32 = 360;
const SLOW_FRAMES: u32 = 120; // cold legs: everything takes twice as long
/// Lightning stuns for the first frames of this, then keeps a foe from magic, and then it is safe from the next for a while.
const SHOCKED: u32 = 150;
const NO_FREEZE: &str = "won't freeze yet";
const THAW_FRAMES: u32 = 120; // after a freeze, the next one doesn't hold
const CHILL_FRAMES: u32 = 75;
const SHOCK_FRAMES: u32 = 60;
const WEB_FRAMES: u32 = 75;
const HEARS: u32 = 5; // steps off, through a shut door, at which a monster with hands comes for you
const HUNT_AFTER: u32 = 2700; // frames on one floor before hunters come, a minute and a half
const REGROW_FRAMES: u32 = 70; // the time you have to burn a hydra's stump
const DYING_FRAMES: u32 = 14;
const END_FRAMES: u32 = 50;
const FADE_FRAMES: u32 = 16;
const HUNT_EVERY: u32 = 900;
const MISSILE_FRAMES: u32 = 2; // frames per square

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Rat, Bat, Skeleton, Slime, Slimelet, Archer, Spider, Ghost, Troll, Mage, Minotaur, Knight, Wraith, Necromancer, Mimic, Dragon, Lich, Hydra }
/// In the order they start to show up, three on floor 1 and then two more each floor. Not in
/// this list: the dragon, which comes alone, one per floor from DRAGON_FLOOR, slimelets, and
/// the mimic, which waits among the gold.
const KINDS: [Kind; 14] = [Kind::Rat, Kind::Bat, Kind::Skeleton, Kind::Slime, Kind::Archer, Kind::Spider, Kind::Ghost, Kind::Troll, Kind::Knight, Kind::Mage, Kind::Minotaur, Kind::Hydra, Kind::Wraith, Kind::Necromancer];
/// Who goes about with whom.
const SQUADS: [&[Kind]; 17] = {
    use Kind::*;
    [&[Rat, Rat, Rat], &[Bat, Bat], &[Skeleton], &[Skeleton, Rat, Rat], &[Slime], &[Skeleton, Skeleton, Archer], &[Archer, Rat, Rat], &[Spider, Bat], &[Slime, Slime],
        &[Ghost, Ghost], &[Troll, Archer], &[Knight, Archer], &[Knight, Mage], &[Minotaur], &[Hydra], &[Wraith, Ghost], &[Necromancer, Skeleton, Skeleton]]
};
/// How many monsters each floor has, and how much health and damage they gain over floor 1.
/// Past the last column they go on from there.
const CROWD: [usize; 10] = [5, 8, 12, 14, 14, 13, 15, 16, 19, 20];
const TOUGHER: [i32; 10] = [0, 2, 4, 5, 5, 6, 8, 8, 10, 11];
const STRONGER: [i32; 10] = [0, 1, 2, 2, 2, 2, 3, 3, 4, 4];
/// The lich, lord of the crypt, waits here. Its seal holds the stairs shut until it falls.
const LICH_FLOOR: u32 = 10;
const DRAGON_FLOOR: u32 = 7;
const BREATH: i32 = 3; // flames in one breath, one square apart

/// Frames from raising a blow to landing it: the time you have to step away.
fn wind_up(k: Kind) -> u32 { match k { Kind::Rat | Kind::Bat | Kind::Slimelet => 9, Kind::Troll => 24, Kind::Dragon => 20, _ => 14 } }
const INHALE_FRAMES: u32 = 18; // a dragon's jaws open before the fire comes
const CHANT_FRAMES: u32 = 60;
const LUNGE_FRAMES: u32 = 6;
const CHARGE_FRAMES: u32 = 3; // a square, for a charging minotaur

struct Stats { hp: i32, dmg: i32, speed: u32, pts: u32, art: &'static Art }

impl Kind {
    fn stats(self) -> Stats {
        let (hp, dmg, speed, pts, art) = match self {
            Kind::Rat => (2, 1, 8, 10, &RAT),
            Kind::Bat => (3, 1, 6, 20, &BAT[0]),
            Kind::Slime => (7, 2, 20, 30, &SLIME),
            Kind::Slimelet => (3, 1, 13, 10, &SLIMELET),
            Kind::Spider => (7, 2, 11, 45, &SPIDER),
            Kind::Skeleton => (5, 2, 14, 25, &SKELETON),
            Kind::Archer => (4, 1, 14, 40, &ARCHER),
            Kind::Ghost => (4, 2, 18, 50, &GHOST),
            Kind::Troll => (14, 4, 24, 80, &TROLL),
            Kind::Mage => (5, 1, 16, 60, &MAGE),
            Kind::Minotaur => (16, 5, 16, 100, &MINOTAUR),
            Kind::Hydra => (4, 3, 20, 200, hydra(3, false)), // the health is that of one head
            Kind::Knight => (10, 3, 18, 90, &KNIGHT),
            Kind::Wraith => (9, 1, 15, 100, &WRAITH),
            Kind::Necromancer => (10, 2, 20, 150, &NECROMANCER),
            Kind::Mimic => (12, 4, 9, 120, &MIMIC),
            Kind::Dragon => (30, 5, 22, 300, &DRAGON),
            Kind::Lich => (50, 3, 18, 500, &LICH),
        };
        Stats { hp, dmg, speed, pts, art }
    }

    /// Has the hands to open a door.
    fn has_hands(self) -> bool {
        matches!(self, Kind::Skeleton | Kind::Archer | Kind::Troll | Kind::Mage | Kind::Minotaur | Kind::Knight | Kind::Necromancer | Kind::Lich)
    }

    /// Drifts through a shut door. It can't strike while it is in one.
    fn phases(self) -> bool { matches!(self, Kind::Ghost | Kind::Wraith) }
}

/// A row for each monster, a mark for each sort of harm.
const WEAKNESS: &str = include_str!("weakness.txt");

struct Monster { kind: Kind, x: i32, y: i32, hp: i32, max_hp: i32, dmg: i32, cd: u32, hurt: u32,
    /// Frames of a step left, out of how many, and the way it goes (only for show).
    glide: (u32, u32, (i32, i32)),
    /// Frames left frozen, and on fire.
    frozen: u32, burn: u32,
    /// Frames left slow, and of SHOCKED.
    slow: u32, shock: u32,
    /// Frames in which it can't be frozen again.
    thawed: u32,
    /// Its blow is raised and falls on its next turn; and frames left of the lunge that follows.
    raised: bool, lunge: u32,
    /// The way it charges, if it does; and frames left dazed after running into something.
    charge: Option<(i32, i32)>, dazed: u32,
    /// A mimic that still plays the chest.
    hiding: bool,
    /// Comes for you from any distance.
    hunts: bool,
    /// Raised by a necromancer, or a hunter: worth nothing, leaves nothing.
    undead: bool,
    /// The bones a necromancer is chanting over.
    chant: Option<(i32, i32)>,
    /// The way it turned when it last acted; None = it has not acted yet.
    faces: Option<(i32, i32)>,
    /// Frames a dragon's jaws stay open; and that it is about to breathe, and which way.
    breath: u32, inhale: Option<(i32, i32)>,
    /// A hydra's heads, its open stumps, and frames until two heads grow from each of those.
    /// `hp` is the health of the head you are fighting.
    heads: i32, stumps: i32, regrow: u32,
    /// What a dragon breathes: fire, frost or storm.
    element: Element }

/// The way from (x, y) to p, along the longer gap.
fn facing(x: i32, y: i32, p: (i32, i32)) -> (i32, i32) {
    let (dx, dy) = (p.0 - x, p.1 - y);
    if dx.abs() >= dy.abs() { (dx.signum(), 0) } else { (0, dy.signum()) }
}

impl Monster {
    /// Deeper floors make every kind a little tougher.
    fn new(kind: Kind, x: i32, y: i32, floor: u32) -> Monster {
        let st = kind.stats();
        let k = (floor as usize - 1).min(9);
        let past = floor as i32 - 1 - k as i32;
        let hp = st.hp + TOUGHER[k] + past;
        Monster { kind, x, y, hp, max_hp: hp, dmg: st.dmg + STRONGER[k] + past / 2, cd: st.speed, hurt: 0, glide: (0, 1, (0, 0)), frozen: 0, burn: 0, slow: 0, shock: 0, thawed: 0, raised: false, lunge: 0, charge: None, dazed: 0, hiding: kind == Kind::Mimic, hunts: false, undead: false, chant: None, faces: None, breath: 0, inhale: None, heads: 3, stumps: 0, regrow: 0, element: Element::Fire }
    }

    fn stunned(&self) -> bool { self.shock > SHOCKED - 20 }
    /// It can work no magic: no bolts, chants, leaps or breath.
    fn silent(&self) -> bool { self.shock > SHOCKED - 90 }

    /// How much a blow of this sort hurts it, from weakness.txt: 0 = not at all, 1 = normal, 2 = double.
    fn takes(&self, by: Harm) -> f32 {
        let who = match (self.kind, self.element) {
            (Kind::Dragon, Element::Fire) => "Fire dragon".into(),
            (Kind::Dragon, Element::Frost) => "Ice dragon".into(),
            (Kind::Dragon, _) => "Storm dragon".into(),
            (k, _) => format!("{k:?}"),
        };
        let col = match by { Harm::Cut => 0, Harm::Crush => 1, Harm::Pierce => 2, Harm::Magic(e) => 3 + e as usize };
        let marks = WEAKNESS.lines().find_map(|l| l.split_at_checked(13).filter(|(name, _)| name.trim_end() == who)).expect("a row for each monster").1;
        match marks.as_bytes().get(col) { Some(b'+') => 2.0, Some(b'-') => 0.5, Some(b'0') => 0.0, _ => 1.0 }
    }
}

/// `burst`: it blows up all around. `range`: squares it still flies.
/// `brand`: the elements that the bow adds: fire, frost, storm.
/// `web`: it does no harm, but holds you where you stand.
struct Missile { x: i32, y: i32, d: (i32, i32), dmg: i32, mine: bool, harm: Harm, brand: [bool; 3], burst: bool, web: bool, cd: u32, range: u32 }
const FAR: u32 = 99;

impl Missile {
    /// Where to draw it: it glides from square to square.
    fn at(&self) -> (f32, f32) {
        let g = self.cd.min(MISSILE_FRAMES) as f32 / (MISSILE_FRAMES + 1) as f32;
        (self.x as f32 - self.d.0 as f32 * g, self.y as f32 - self.d.1 as f32 * g)
    }
}

/// A short flash of magic on a square, only for show.
struct Fx { x: i32, y: i32, rune: Element, t: u32 }
const FX_FRAMES: u32 = 12;

/// Lightning along a line of squares, only for show.
struct Bolt { path: Vec<(i32, i32)>, t: u32 }

/// A word or number that floats up from a square, such as the damage of a blow.
struct Pop { x: i32, y: i32, text: String, col: u8, t: u32 }
const POP_FRAMES: u32 = 24;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Loot { Gold(u32), Heart, Ammo(Ammo, u32), Potion(Potion), Scroll(Scroll), Gear(Gear) }
struct Item { x: i32, y: i32, loot: Loot }

/// Where an unseen attacker is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Side { Left, Right, Behind }
const MOVE_FRAMES: u32 = 7; // a monster's glide from square to square
const STEP_FRAMES: u32 = 5; // fastest walking pace, so a held key doesn't race

/// One leg of a lightning bolt between two spots on the screen.
fn zigzag(scr: &mut Screen, a: (f32, f32), b: (f32, f32), seed: u64, t: u32) {
    let mut rng = Rng::new(seed);
    let n = ((a.0 - b.0).abs().max((a.1 - b.1).abs() * 2.0) / 3.0).ceil().max(2.0) as i32;
    let amp = 1.0 + (a.0 - b.0).hypot(a.1 - b.1) / 14.0;
    let mut p = a;
    for i in 1..=n {
        let k = i as f32 / n as f32;
        let j = if i == n { (0.0, 0.0) } else { (rng.range(-amp, amp) * 1.6, rng.range(-amp, amp) * 0.6) };
        let q = (a.0 + (b.0 - a.0) * k + j.0, a.1 + (b.1 - a.1) * k + j.1);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
        let ch = if dy.abs() < dx.abs() * 0.3 { "=" } else if dx.abs() < dy.abs() * 0.5 { "|" } else if dx * dy > 0.0 { "\\" } else { "/" };
        let col = if t > FX_FRAMES / 2 { C_WHITE } else if t > 3 { C_YELLOW } else { 101 };
        for s in 0..steps {
            let (x, y) = (p.0 + dx * s as f32 / steps as f32, p.1 + dy * s as f32 / steps as f32);
            if y >= 1.0 && (y as usize) < scr.h - 1 { scr.put(x as i32, y as i32, ch, col); }
        }
        p = q;
    }
}

fn glow_of(r: Element) -> Ramp { match r { Element::Fire => WARM, Element::Frost => COLD, Element::Storm => BRIGHT, Element::Spirit => PINK } }

/// Your figure for a screen h rows high, about 3/10 of the view.
fn hero_art(h: usize) -> Drawing {
    let want = ((h - 2) as f32 * 0.3).ceil();
    let mut art = HERO.fit(want);
    while (art.len() as f32) < want { art.push(art[art.len() - 1].clone()); }
    art
}

pub struct Crypt {
    map: Map,
    pos: (i32, i32),
    dir: Dir,
    /// How much of a turn the camera still has to do, in quarter turns to the right.
    turn: f32,
    /// Frames of a step left, and the way it goes.
    glide: (u32, (i32, i32)),
    step_cd: u32,
    show_map: bool,
    show_pack: bool,
    /// The tab and slot picked in the pack, and that you are picking what to upgrade.
    tab: usize,
    row: usize,
    upgrading: Option<Loot>,
    /// Your armor, melee and ranged weapons: the first of each is the one you use.
    gear: [Vec<Gear>; 3],
    potions: Vec<Potion>,
    scrolls: Vec<Scroll>,
    /// Arrows, bolts and stones.
    ammo: [u32; 3],
    /// Slots of each sort that scrolls of strength gave you.
    extra: usize,
    /// The sort of potion you throw in place of shooting.
    throwing: Option<Potion>,
    /// Frames left of double blows; until you can shoot again; and of the bow or wand held up.
    might: u32,
    shoot_cd: u32,
    aim: u32,
    /// Frames left of seeing foes through walls, and of the bubble that nothing gets through.
    sight: u32,
    bubble: u32,
    /// Traps you have disarmed: each makes you better at it.
    disarmed: u32,
    /// Frames left of the view opening up after the stairs.
    fade: u32,
    hp: i32,
    max_hp: i32,
    gold: u32,
    floor: u32,
    score: u32,
    monsters: Vec<Monster>,
    missiles: Vec<Missile>,
    items: Vec<Item>,
    /// Squares where a foe fell, newest last.
    bones: Vec<(i32, i32)>,
    /// Damage the ward still soaks up, and frames left of the flame cloak.
    ward: i32,
    ward_left: u32,
    cloak: u32,
    cloak_dmg: i32,
    /// Frames left chilled by ice: you walk at half speed.
    chill: u32,
    /// Frames left stuck in a web.
    stuck: u32,
    /// Frames in which no new web holds you.
    slippery: u32,
    /// Squares under a spell: where, what, for how many frames, and how hard it hits.
    zones: Vec<((i32, i32), Zone, u32, i32)>,
    /// Steps to you from every square, and the square you were on when they were counted.
    paths: (Vec<u32>, (i32, i32)),
    /// The same, through shut doors too, for those who can open them.
    door_paths: Vec<u32>,
    /// Frames on this floor.
    stay: u32,
    stairs: Option<(i32, i32)>,
    /// The shrine.
    altar: Option<(i32, i32)>,
    /// The lich is dead; and its page is up.
    won: bool,
    show_end: bool,
    /// Frames until that page comes up, while the lich falls to dust. Nothing hurts you then.
    end_in: u32,
    fx: Vec<Fx>,
    /// Bodies that fall to dust: looks, place, frames left.
    dying: Vec<(&'static Art, (f32, f32, f32), u32)>,
    bolts: Vec<Bolt>,
    pops: Vec<Pop>,
    /// Frames of rising sparks around you after a healing or a ward.
    blessed: u32,
    /// A move or turn key pressed a little early: it waits for the present one to end.
    early: Option<Key>,
    /// Frames until the sword can swing again.
    swing: u32,
    /// Frames of the screen flash after you are hit.
    hurt: u32,
    /// Frames left of the claw marks after a blow at close quarters, and where it came from.
    slash: (u32, Option<Side>),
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
        let mut g = Crypt { map, pos, dir: Dir::N, turn: 0.0, glide: (0, (0, 0)), step_cd: 0, show_map: false, show_pack: false, tab: MELEE, row: 0, upgrading: None, gear: [0, 1, 2].map(|sort| vec![Gear::plain(sort, 0)]), potions: vec![Potion::Healing], scrolls: vec![], ammo: [20, 0, 0], extra: 0, throwing: None, might: 0, shoot_cd: 0, aim: 0, sight: 0, bubble: 0, disarmed: 0, fade: 0, hp: MAX_HP, max_hp: MAX_HP, gold: 0, floor: 1, score: 0,
            monsters: vec![], missiles: vec![], items: vec![], bones: vec![], ward: 0, ward_left: 0, cloak: 0, cloak_dmg: 0, chill: 0, stuck: 0, slippery: 0, zones: vec![], paths: (vec![], (-1, -1)), door_paths: vec![], stay: 0, stairs: None, altar: None, won: false, show_end: false, end_in: 0, fx: vec![], dying: vec![], bolts: vec![], pops: vec![], blessed: 0, early: None, swing: 0, hurt: 0, slash: (0, None), warn: None,
            msg: (String::new(), 0), sfx: vec![], tick: 0, rng };
        g.populate();
        g.look();
        g.greet();
        g
    }

    /// What there is to find on this floor.
    fn greet(&mut self) {
        if self.floor == LICH_FLOOR { self.say("floor 10: the lich king waits here"); return; }
        self.say(&format!("floor {}: {} lies hidden here", self.floor, if self.floor == 1 { "a magic wand" } else if self.floor % 2 == 1 { "a fine weapon or armor" } else { "a heart stone" }));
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

    fn zone_at(&self, p: (i32, i32), z: Zone) -> bool { self.zones.iter().any(|q| q.0 == p && q.1 == z) }

    fn monster_at(&self, x: i32, y: i32) -> Option<usize> { self.monsters.iter().position(|m| (m.x, m.y) == (x, y)) }

    /// Monsters in squads, and loot, for this floor. Gives up on squares it can't find,
    /// except for the dragon, which gets one dug out if need be.
    fn populate(&mut self) {
        let n = CROWD[(self.floor as usize - 1).min(9)];
        if self.floor >= DRAGON_FLOOR {
            let lord = if self.floor == LICH_FLOOR { Kind::Lich } else { Kind::Dragon };
            if let Some((x, y)) = self.free_spot(5).or_else(|| self.dragon_room(5)) {
                let element = [Element::Fire, Element::Frost, Element::Storm][self.rng.below(3)];
                self.monsters.push(Monster { element, ..Monster::new(lord, x, y, self.floor) });
            }
        }
        // the newest kinds are the likeliest to turn up, and the oldest stop coming
        let kinds = (1 + 2 * self.floor as usize).min(KINDS.len());
        let known = |k: &Kind| KINDS[(kinds.saturating_sub(9)).min(2)..kinds].contains(k);
        let squads: Vec<&'static [Kind]> = SQUADS.into_iter().filter(|q| q.iter().all(known)).collect();
        for _ in 0..n {
            let left = n.saturating_sub(self.monsters.len());
            if left == 0 { break; }
            let squad = squads[self.rng.below(squads.len()).max(self.rng.below(squads.len()))];
            let Some(at) = self.free_spot(5) else { break };
            self.gather(&squad[..squad.len().min(left)], at);
        }
        for k in 0..5 {
            let Some((x, y)) = self.free_spot(1) else { break };
            let loot = if k == 0 { Loot::Potion(Potion::Healing) } else if k == 1 { Loot::Potion(Potion::random(&mut self.rng)) } else { Loot::Gold(10 * (1 + self.rng.below(5) as u32) * self.floor) };
            self.items.push(Item { x, y, loot });
        }
        // one chest in four bites, from floor 3
        if self.floor >= 3 {
            for k in (0..self.items.len()).rev() {
                let Item { x, y, loot: Loot::Gold(_) } = self.items[k] else { continue };
                if self.rng.below(4) == 0 { self.items.remove(k); self.monsters.push(Monster::new(Kind::Mimic, x, y, self.floor)); }
            }
        }
        self.stairs = (0..self.map.h).flat_map(|y| (0..self.map.w).map(move |x| (x, y))).find(|p| self.map.get(p.0, p.1) == Cell::Stairs);
        // the floor's treasure, under guard at the far end: the longest walk from both you and the stairs
        let all = || (0..self.map.h).flat_map(|y| (0..self.map.w).map(move |x| (x, y)));
        if let Some(stairs) = self.stairs {
            let (a, b) = (self.map.steps_to(self.pos, true), self.map.steps_to(stairs, true));
            let far = |p: &(i32, i32)| { let i = (p.1 * self.map.w + p.0) as usize; a[i].min(b[i]) };
            if let Some((x, y)) = all().filter(|&p| self.vacant(p, 5) && !self.items.iter().any(|it| (it.x, it.y) == p)).max_by_key(far) {
                let loot = if self.floor % 2 == 1 { Loot::Gear(Gear::fine(&mut self.rng, self.floor)) } else { Loot::Heart };
                self.items.push(Item { x, y, loot });
                let guard = squads[squads.len() - 1 - self.rng.below(4.min(squads.len() / 2))];
                self.gather(guard, (x, y));
            }
        }
        self.altar = if self.floor > 1 { self.free_spot(3) } else { None };
        for _ in 0..(2 + self.floor / 3).min(5) {
            let Some(p) = self.free_spot(3) else { break };
            if self.altar == Some(p) || self.map.traps.iter().any(|t| t.0 == p) { continue; }
            self.rig(p);
        }
        // and one door in three
        let doors: Vec<(i32, i32)> = (0..self.map.h).flat_map(|y| (0..self.map.w).map(move |x| (x, y))).filter(|p| self.map.get(p.0, p.1) == Cell::Door).collect();
        for p in doors { if self.rng.below(3) == 0 { self.rig(p); } }
        self.strew();
    }

    fn rig(&mut self, p: (i32, i32)) { self.map.traps.push((p, [Trap::Spikes, Trap::Flames, Trap::Alarm][self.rng.below(3)])); }

    /// A random floor square with nothing on it, at least `far` steps from you, if one turns up.
    fn free_spot(&mut self, far: i32) -> Option<(i32, i32)> {
        (0..100).find_map(|_| {
            let p = (self.rng.below(self.map.w as usize) as i32, self.rng.below(self.map.h as usize) as i32);
            (self.vacant(p, far) && !self.items.iter().any(|it| (it.x, it.y) == p)).then_some(p)
        })
    }

    /// You stayed too long: a pair comes for you from out of sight, and knows the way.
    fn send_hunters(&mut self) {
        if self.monsters.len() > 25 { return; }
        let near = |p: &(i32, i32)| self.door_paths.get((p.1 * self.map.w + p.0) as usize).copied().unwrap_or(0);
        let from = (0..self.map.h).flat_map(|y| (0..self.map.w).map(move |x| (x, y)))
            .filter(|p| self.vacant(*p, 9) && (10..60).contains(&near(p))).min_by_key(|p| near(p).abs_diff(16));
        let Some(p) = from else { return };
        let n = self.monsters.len();
        let lead = [Kind::Rat, Kind::Skeleton, Kind::Troll, Kind::Wraith][(self.floor as usize / 2).min(3)];
        self.gather(&[lead, Kind::Skeleton], p);
        for m in &mut self.monsters[n..] { (m.hunts, m.undead) = (true, true); } // worth nothing
        self.sfx.push(Sfx::Grab);
        self.say("you stayed too long: something hunts you");
    }

    fn vacant(&self, p: (i32, i32), far: i32) -> bool {
        self.map.get(p.0, p.1) == Cell::Floor && (p.0 - self.pos.0).abs() + (p.1 - self.pos.1).abs() >= far && self.monster_at(p.0, p.1).is_none()
    }

    /// Puts a squad on the free squares around p.
    fn gather(&mut self, squad: &[Kind], p: (i32, i32)) {
        for &kind in squad {
            let near = (-2..=2).flat_map(|y| (-2..=2).map(move |x| (x, y))).map(|(x, y): (i32, i32)| (p.0 + x, p.1 + y));
            let Some((x, y)) = near.filter(|&q| self.vacant(q, 5)).min_by_key(|q| (q.0 - p.0).abs() + (q.1 - p.1).abs()) else { return };
            self.monsters.push(Monster::new(kind, x, y, self.floor));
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

    /// You stand at its side or back: it only turns to you when it next acts.
    fn flanked(&self, m: &Monster) -> bool { m.faces.is_some_and(|f| f != facing(m.x, m.y, self.pos)) }

    /// A knight's shield stops swords and bolts, except while it strikes itself.
    fn blocks(&mut self, i: usize) -> bool {
        let m = &self.monsters[i];
        if m.kind != Kind::Knight || m.raised || m.lunge > 0 || m.frozen > 0 || self.flanked(m) { return false; }
        self.pops.push(Pop { x: m.x, y: m.y, text: "blocked".into(), col: C_DIM, t: POP_FRAMES });
        self.sfx.push(Sfx::Hit);
        true
    }

    /// Your weapon hits what stands on p: with its steel, and with the elements that potions put on it.
    fn blow(&mut self, p: (i32, i32), dmg: i32, by: Harm, brand: [bool; 3]) {
        let old = self.pops.len();
        let mut hits = vec![(dmg, by)];
        for e in ELEMENTS.into_iter().filter(|&e| brand[e as usize]) { hits.push((brand_dmg(e), Harm::Magic(e))); self.flash(p, e); }
        // fire comes first, to seal what the steel cuts; but the steel is what should shatter ice
        if brand[0] && self.monster_at(p.0, p.1).is_some_and(|i| self.monsters[i].frozen == 0) { hits.swap(0, 1); }
        for (dmg, by) in hits {
            let Some(i) = self.monster_at(p.0, p.1) else { break };
            if brand[1] { self.monsters[i].thawed = self.monsters[i].thawed.max(1); } // a cold blade slows, but only a spell freezes hard
            self.hit_monster(i, dmg, by);
        }
        if let Some(e) = ELEMENTS.into_iter().find(|&e| brand[e as usize]) {
            // one pop for all
            let text: Vec<String> = self.pops.drain(old..).map(|q| q.text).filter(|t| t != NO_FREEZE).collect();
            self.pops.push(Pop { x: p.0, y: p.1, text: text.join(" + "), col: e.look().1, t: POP_FRAMES });
        }
    }

    /// Monster i takes a blow.
    fn hit_monster(&mut self, i: usize, dmg: i32, by: Harm) {
        let m = &mut self.monsters[i];
        m.hiding = false;
        let mut k = m.takes(by);
        if m.frozen > 0 && by != Harm::Magic(Element::Frost) { (k, m.frozen, m.thawed) = (k * 2.0, 0, THAW_FRAMES); } // the ice shatters
        if m.dazed > 0 { k *= 2.0; }
        if by == Harm::Magic(Element::Fire) && k > 0.0 && dmg > 0 { m.burn = if m.kind == Kind::Hydra { 150 } else { 60 }; } // long enough to cut off a few heads
        if by == Harm::Magic(Element::Frost) && k > 0.0 {
            m.burn = 0;
            if m.thawed > 0 { self.pops.push(Pop { x: m.x + 1, y: m.y, text: NO_FREEZE.into(), col: C_LIGHT_CYAN, t: POP_FRAMES }); }
            if m.frozen == 0 && m.thawed == 0 { (m.frozen, m.raised) = (if matches!(m.kind, Kind::Dragon | Kind::Lich) { 25 } else { 75 }, false); (m.charge, m.inhale) = (None, None); }
            m.slow = m.frozen + SLOW_FRAMES;
        }
        if by == Harm::Magic(Element::Storm) && k > 0.0 && m.shock == 0 { (m.shock, m.raised, m.charge, m.inhale, m.chant) = (SHOCKED, false, None, None, None); }
        let dmg = (dmg as f32 * k).ceil() as i32;
        m.hp -= dmg;
        m.hurt = if dmg > 0 { 6 } else { 0 };
        if dmg > 0 && m.chant.take().is_some() { m.cd = 60; }
        let (text, col) = if k == 0.0 { ("immune".into(), C_DIM) } else if k < 1.0 { (format!("{dmg} resists"), C_DIM) } else if k > 1.0 { (format!("{dmg}!!"), C_YELLOW) } else { (dmg.to_string(), C_WHITE) };
        self.pops.push(Pop { x: m.x, y: m.y, text, col, t: POP_FRAMES });
        if self.monsters[i].kind == Kind::Hydra { self.behead(i, by); }
        if self.monsters[i].hp > 0 { self.sfx.push(Sfx::Hit); return; }
        let art = self.pose(&self.monsters[i]);
        let at = self.stands(&self.monsters[i]);
        let m = self.monsters.remove(i);
        self.dying.push((art, at, if m.kind == Kind::Lich { END_FRAMES } else { DYING_FRAMES }));
        self.sfx.push(Sfx::Boom);
        if m.undead { return; }
        if m.kind == Kind::Lich {
            // the seal breaks, and its dead fall with it
            (self.won, self.end_in) = (true, END_FRAMES);
            self.score += 5000;
            self.monsters.retain(|m| !m.undead);
            self.missiles.clear();
            self.sfx.push(Sfx::Rescue);
        }
        self.score += m.kind.stats().pts * self.floor;
        if !matches!(m.kind, Kind::Slime | Kind::Slimelet | Kind::Ghost | Kind::Wraith) && self.map.get(m.x, m.y) == Cell::Floor {
            self.bones.push((m.x, m.y));
            if self.bones.len() > 12 { self.bones.remove(0); }
        }
        if m.kind == Kind::Slime && by != Harm::Magic(Element::Fire) && m.burn == 0 {
            // it falls in two, unless it was burnt
            let near = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].map(|d| (m.x + d.0, m.y + d.1));
            for (x, y) in near.into_iter().filter(|p| self.can_enter(Kind::Skeleton, p.0, p.1)).take(2).collect::<Vec<_>>() {
                let mut half = Monster::new(Kind::Slimelet, x, y, self.floor);
                (half.cd, half.glide) = (25, (MOVE_FRAMES, MOVE_FRAMES, (x - m.x, y - m.y)));
                self.monsters.push(half);
            }
        }
        if let Some(loot) = self.body(m.kind) { self.items.push(Item { x: m.x, y: m.y, loot }); }
    }

    /// Lightning all the way down the corridor at once. It numbs your hands: you can't shoot for a moment.
    fn storm_breath(&mut self, from: (i32, i32), d: (i32, i32)) {
        let mut path = vec![from];
        loop {
            let p = path[path.len() - 1];
            let p = (p.0 + d.0, p.1 + d.1);
            if !self.map.open(p.0, p.1) || self.zone_at(p, Zone::Ice) { break; }
            path.push(p);
            if p == self.pos { break; }
        }
        self.sfx.push(Sfx::Laser);
        if path.contains(&self.pos) && self.hit_player(4, from, Some(Element::Storm)) {
            self.shoot_cd = (SHOCK_FRAMES as f32 * self.let_in(Some(Element::Storm))) as u32;
            self.say("shocked! you can't shoot for a moment");
        }
        path.reverse(); // drawn from low down at your end up to its jaws
        self.bolts.push(Bolt { path, t: FX_FRAMES });
    }

    /// A hydra took a blow. A head without health comes off, and two grow from the stump unless
    /// fire seals it. With no head and no open stump left it has no health either: it is dead.
    fn behead(&mut self, i: usize, by: Harm) {
        let m = &mut self.monsters[i];
        let fire = by == Harm::Magic(Element::Fire) || m.burn > 0;
        let sealed = fire && m.stumps > 0;
        if fire { m.stumps = 0; }
        let off = m.hp <= 0 && m.heads > 0;
        if off {
            m.heads -= 1;
            m.raised = false;
            if !fire { (m.stumps, m.regrow) = (m.stumps + 1, REGROW_FRAMES); }
        }
        if m.heads == 0 { m.hp = if m.stumps > 0 { m.max_hp } else { 0 }; } else if off { m.hp = m.max_hp; }
        if off && !fire { self.say("a head comes off! burn the stump, quick"); } else if off || sealed { self.say("the fire seals the stump"); }
    }

    /// Two heads grow from each stump of a hydra that you did not burn in time.
    fn regrow(&mut self, i: usize) {
        let m = &mut self.monsters[i];
        if m.stumps == 0 || m.frozen > 0 { return; }
        m.regrow = m.regrow.saturating_sub(1);
        if m.regrow > 0 { return; }
        (m.heads, m.stumps, m.hp) = ((m.heads + 2 * m.stumps).min(MOST_HEADS as i32), 0, m.max_hp);
        self.pops.push(Pop { x: m.x, y: m.y, text: "two more heads!".into(), col: C_GREEN, t: POP_FRAMES });
        self.sfx.push(Sfx::Splat);
    }

    /// You take a blow. False if a ward soaked up all of it.
    fn hit_player(&mut self, dmg: i32, from: (i32, i32), by: Option<Element>) -> bool {
        if self.hp <= 0 || self.end_in > 0 { return false; }
        if self.bubble > 0 { self.sfx.push(Sfx::Pump); return false; }
        let dmg = self.armored(dmg, by);
        let soaked = dmg.min(self.ward);
        self.ward -= soaked;
        if soaked == dmg { self.sfx.push(Sfx::Pump); return false; }
        self.hp -= dmg - soaked;
        self.hurt = 2;
        self.sfx.push(if self.hp <= 0 { Sfx::Die } else { Sfx::Hit });
        if let Some(side) = self.side_of(from) {
            self.warn = Some((side, 30));
            if side == Side::Behind { self.sfx.push(Sfx::Grab); }
        }
        true
    }

    /// Where a square is, if it is beside or behind you (None = in front).
    fn side_of(&self, p: (i32, i32)) -> Option<Side> {
        if p == self.pos { return None; } // from under your feet
        let (f, r) = (self.dir.step(), self.dir.right().step());
        let rel = (p.0 - self.pos.0, p.1 - self.pos.1);
        let (d, lat) = (rel.0 * f.0 + rel.1 * f.1, rel.0 * r.0 + rel.1 * r.1);
        if d < 0 { Some(Side::Behind) } else if d > 0 { None } else if lat < 0 { Some(Side::Left) } else { Some(Side::Right) }
    }

    /// True when p is in a straight line with you and no wall, ice or steam is between.
    fn clear_line(&self, p: (i32, i32)) -> bool {
        let (dx, dy) = (self.pos.0 - p.0, self.pos.1 - p.1);
        if dx != 0 && dy != 0 { return false; }
        let (sx, sy, n) = (dx.signum(), dy.signum(), dx.abs().max(dy.abs()));
        (0..n).all(|k| { let q = (p.0 + sx * k, p.1 + sy * k); self.map.open(q.0, q.1) && !self.zone_at(q, Zone::Steam) && !self.zone_at(q, Zone::Ice) })
    }

    fn can_enter(&self, kind: Kind, x: i32, y: i32) -> bool {
        // ghosts pass through walls, but not the map's outer wall
        let inside = x > 0 && y > 0 && x < self.map.w - 1 && y < self.map.h - 1;
        inside && (self.map.open(x, y) || kind == Kind::Ghost || kind.phases() && self.map.get(x, y) == Cell::Door) && (x, y) != self.pos && self.monster_at(x, y).is_none() && !self.zone_at((x, y), Zone::Ice)
    }

    /// Monster i's turn: hit you, shoot, chase, back off or wander.
    fn act(&mut self, i: usize) {
        let (kind, x, y, mut dmg) = { let m = &self.monsters[i]; (m.kind, m.x, m.y, m.dmg) };
        let st = kind.stats();
        self.monsters[i].cd = st.speed;
        if self.monsters[i].frozen > 0 { return; }
        self.monsters[i].faces = Some(facing(x, y, self.pos));
        if self.monsters[i].hiding {
            if (self.pos.0 - x).abs() + (self.pos.1 - y).abs() > 1 { return; }
            self.monsters[i].hiding = false;
            self.sfx.push(Sfx::Grab);
            self.say("the chest has teeth!");
        }
        if kind == Kind::Hydra {
            if self.monsters[i].heads == 0 { return; } // nothing to see or bite with
            dmg += (self.monsters[i].heads - 3).max(0) / 2;
        }
        let blind = self.zone_at((x, y), Zone::Steam);
        let m = &mut self.monsters[i];
        if matches!(kind, Kind::Troll | Kind::Hydra) && m.burn == 0 { m.hp = (m.hp + 1).min(m.max_hp); }
        let (dx, dy) = (self.pos.0 - x, self.pos.1 - y);
        let dist = dx.abs() + dy.abs();
        if let Some(d) = self.monsters[i].charge {
            // runs straight on until it hits you or something else
            let to = (x + d.0, y + d.1);
            self.monsters[i].raised = false;
            if to == self.pos {
                self.monsters[i].charge = None;
                (self.monsters[i].lunge, self.monsters[i].cd) = (LUNGE_FRAMES, 45);
                if self.hit_player(dmg, (x, y), None) { self.slash = (8, self.side_of((x, y))); }
            } else if self.can_enter(Kind::Skeleton, to.0, to.1) {
                let m = &mut self.monsters[i];
                (m.x, m.y, m.cd, m.glide) = (to.0, to.1, CHARGE_FRAMES, (CHARGE_FRAMES, CHARGE_FRAMES, d));
            } else {
                let m = &mut self.monsters[i];
                (m.charge, m.dazed, m.cd) = (None, 60, 60);
                self.sfx.push(Sfx::Boom);
            }
            return;
        }
        if kind == Kind::Minotaur && !blind && (2..=7).contains(&dist) && self.clear_line((x, y)) {
            let m = &mut self.monsters[i];
            (m.charge, m.raised, m.cd) = (Some((dx.signum(), dy.signum())), true, 20);
            self.sfx.push(Sfx::Grab);
            return;
        }
        // the dragon opens its jaws, then breathes flames, ice or lightning down the corridor: step aside
        if let Some(d) = self.monsters[i].inhale.take() {
            let element = self.monsters[i].element;
            if element == Element::Storm { self.storm_breath((x, y), d); } else {
            for k in 0..BREATH as u32 {
                self.missiles.push(Missile { x, y, d, dmg: 2, mine: false, harm: Harm::Magic(element), brand: [false; 3], burst: false, web: false, cd: MISSILE_FRAMES * (1 + k), range: FAR });
            }
            self.sfx.push(Sfx::Dive);
            }
            (self.monsters[i].cd, self.monsters[i].breath) = (60, 14);
            return;
        }
        let silent = self.monsters[i].silent();
        if kind == Kind::Lich && !silent && dist == 1 && self.rng.below(3) == 0 {
            // steps through the dark to another spot close by
            let near = (-4..=4).flat_map(|b| (-4..=4).map(move |a| (x + a, y + b)));
            let free: Vec<(i32, i32)> = near.filter(|&p| self.vacant(p, 3) && self.paths.0.get((p.1 * self.map.w + p.0) as usize).is_some_and(|&n| n < 9)).collect();
            if !free.is_empty() {
                let to = free[self.rng.below(free.len())];
                self.flash((x, y), Element::Spirit);
                self.flash(to, Element::Spirit);
                let m = &mut self.monsters[i];
                (m.x, m.y, m.raised, m.cd) = (to.0, to.1, false, 20);
                self.sfx.push(Sfx::Warp);
                return;
            }
        }
        if dist == 1 && !blind && self.map.get(x, y) != Cell::Door {
            let m = &mut self.monsters[i];
            if !m.raised { (m.raised, m.cd) = (true, wind_up(kind)); return; }
            (m.raised, m.lunge, m.cd) = (false, LUNGE_FRAMES, (st.speed * 2).max(30)); // a blow takes longer than a step
            let hurt = self.hit_player(dmg, (x, y), None);
            if hurt { self.slash = (8, self.side_of((x, y))); }
            if hurt && kind == Kind::Wraith {
                // it feeds on magic
                let m = &mut self.monsters[i];
                m.hp = (m.hp + 2).min(m.max_hp);
                let g = &mut self.gear[RANGED][0];
                if g.charge > 0 { g.charge /= 2; self.say("the wraith drinks from your magic"); }
            }
            if self.cloak > 0 { self.flash((x, y), Element::Fire); self.hit_monster(i, self.cloak_dmg, Harm::Magic(Element::Fire)); }
            return;
        }
        if std::mem::take(&mut self.monsters[i].raised) { self.monsters[i].lunge = LUNGE_FRAMES; return; } // you stepped away: it swings at nothing
        if let Some(b) = self.monsters[i].chant.take() {
            // the chant is done: up they get, if nothing stands on them
            if self.bones.contains(&b) && self.can_enter(Kind::Skeleton, b.0, b.1) {
                self.bones.retain(|&q| q != b);
                let mut up = Monster::new(Kind::Skeleton, b.0, b.1, self.floor);
                (up.cd, up.undead) = (30, true);
                self.monsters.push(up);
                self.flash(b, Element::Spirit);
                self.sfx.push(Sfx::Warp);
            }
            return;
        }
        if kind == Kind::Necromancer && !silent && dist <= 9 && self.monsters.iter().filter(|m| m.undead && !m.hunts).count() < 3 {
            // starts to chant over the nearest bones it can see; any blow breaks it off
            let c = |p: (i32, i32)| (p.0 as f32 + 0.5, p.1 as f32 + 0.5);
            let near = |b: &(i32, i32)| (b.0 - x).abs() + (b.1 - y).abs();
            let free = |b: &&(i32, i32)| near(b) <= 6 && self.can_enter(Kind::Skeleton, b.0, b.1) && self.map.sees(c((x, y)), c(**b));
            if let Some(&b) = self.bones.iter().filter(free).min_by_key(|b| near(b)) {
                (self.monsters[i].chant, self.monsters[i].cd) = (Some(b), CHANT_FRAMES);
                self.say("a chant for the dead: break it!");
                return;
            }
        }
        // near on foot, not just as the crow flies: it can't call through a shut door
        let on_foot = self.paths.0.get((y * self.map.w + x) as usize).copied().unwrap_or(u32::MAX);
        if kind == Kind::Lich && !silent && on_foot <= 9 && self.monsters.iter().filter(|m| m.undead && !m.hunts).count() < 3 && self.rng.below(4) == 0 {
            // calls one of the dead up out of the ground near you, with the necromancer's chant
            let near = (-2..=2).flat_map(|b| (-2..=2).map(move |a| (a, b))).map(|(a, b): (i32, i32)| (self.pos.0 + a, self.pos.1 + b));
            let free: Vec<(i32, i32)> = near.filter(|&p| self.vacant(p, 2)).collect();
            if !free.is_empty() {
                let b = free[self.rng.below(free.len())];
                if !self.bones.contains(&b) { self.bones.push(b); }
                (self.monsters[i].chant, self.monsters[i].cd) = (Some(b), CHANT_FRAMES / 2);
                self.say("the lich calls the dead: strike it!");
                return;
            }
        }
        let ranged = matches!(kind, Kind::Lich | Kind::Archer | Kind::Mage | Kind::Necromancer);
        if ranged && (kind == Kind::Archer || !silent) && dist <= 8 && self.clear_line((x, y)) && self.rng.below(2) == 0 {
            let fire = kind != Kind::Archer;
            self.missiles.push(Missile { x, y, d: (dx.signum(), dy.signum()), dmg: if matches!(kind, Kind::Mage | Kind::Lich) { 4 } else { 2 }, mine: false, harm: match kind { Kind::Mage => Harm::Magic(Element::Fire), Kind::Necromancer => Harm::Magic(Element::Spirit), Kind::Lich => Harm::Magic([Element::Fire, Element::Frost, Element::Spirit][self.rng.below(3)]), _ => Harm::Pierce }, brand: [false; 3], burst: false, web: false, cd: MISSILE_FRAMES, range: FAR });
            self.sfx.push(if fire { Sfx::Thrust } else { Sfx::Laser });
            self.monsters[i].cd = 40;
            return;
        }
        if kind == Kind::Spider && dist <= 5 && self.stuck == 0 && self.clear_line((x, y)) && self.rng.below(3) == 0 {
            self.missiles.push(Missile { x, y, d: (dx.signum(), dy.signum()), dmg: 0, mine: false, harm: Harm::Pierce, brand: [false; 3], burst: false, web: true, cd: MISSILE_FRAMES, range: FAR });
            self.sfx.push(Sfx::Dive);
            self.monsters[i].cd = 35;
            return;
        }
        if kind == Kind::Dragon && !silent && dist <= 8 && !blind && self.clear_line((x, y)) && self.rng.below(2) == 0 {
            let m = &mut self.monsters[i];
            (m.inhale, m.breath, m.cd) = (Some((dx.signum(), dy.signum())), 40, INHALE_FRAMES);
            self.sfx.push(Sfx::Pump);
            return;
        }
        let ghost = kind == Kind::Ghost;
        const WAYS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        // one with hands hears you through a door, and a hunter knows where you are
        let hunts = self.monsters[i].hunts;
        let opens = kind.has_hands() && !blind && self.door_paths.get((y * self.map.w + x) as usize).is_some_and(|&n| n <= HEARS || hunts);
        let paths = if opens || kind.phases() { &self.door_paths } else { &self.paths.0 };
        let steps_at = |p: (i32, i32)| if self.map.inside(p.0, p.1) { paths.get((p.1 * self.map.w + p.0) as usize).copied().unwrap_or(u32::MAX) } else { u32::MAX };
        let away = steps_at((x, y));
        let shy = on_foot < match kind { Kind::Archer => 3, Kind::Necromancer => 5, _ => 0 };
        let flutter = kind == Kind::Bat && self.rng.below(5) < 2;
        let steps: Vec<(i32, i32)> = if blind || flutter || (ghost && dist > 7) || (!ghost && away > if hunts { 999 } else { 9 }) {
            vec![WAYS[self.rng.below(4)]]
        } else if ghost {
            // straight at you, along the longer gap first
            let (ax, ay) = ((dx.signum(), 0), (0, dy.signum()));
            let mut v = if dx.abs() >= dy.abs() { vec![ax, ay] } else { vec![ay, ax] };
            v.retain(|&s| s != (0, 0));
            v
        } else {
            // along the shortest way round the walls, or back along it for those who keep their distance
            let side = self.rng.below(4); // so two equal ways are both taken
            (0..4).map(|k| WAYS[(k + side) % 4]).filter(|d| {
                let n = steps_at((x + d.0, y + d.1));
                n != u32::MAX && if shy { n > away } else { n < away }
            }).collect()
        };
        let door = |d: &(i32, i32)| opens && !shy && self.map.get(x + d.0, y + d.1) == Cell::Door;
        if let Some(&(sx, sy)) = steps.iter().find(|d| self.can_enter(kind, x + d.0, y + d.1) || door(d)) {
            if !kind.phases() && self.open_door((x + sx, y + sy)) { self.map.take_trap((x + sx, y + sy)); self.say("a door creaks open"); return; }
            let m = &mut self.monsters[i];
            (m.x, m.y, m.glide) = (x + sx, y + sy, (MOVE_FRAMES, MOVE_FRAMES, (sx, sy)));
        }
    }

    fn sword(&mut self) {
        if self.swing > 0 { return; }
        let b = &BLADES[self.worn(MELEE).kind];
        self.swing = b.speed;
        if self.stuck > 0 { self.stuck = self.stuck.saturating_sub(25).max(1); } // cuts at the web
        let f = self.dir.step();
        let p = (self.pos.0 + f.0, self.pos.1 + f.1);
        // a long one also reaches past an empty square
        let far = (p.0 + f.0, p.1 + f.1);
        let foe = self.monster_at(p.0, p.1).or_else(|| self.monster_at(far.0, far.1).filter(|_| b.reach > 1 && self.map.open(p.0, p.1) && self.map.open(far.0, far.1)));
        match foe {
            Some(i) => if !self.blocks(i) { self.blow((self.monsters[i].x, self.monsters[i].y), self.melee_dmg(), b.harm, self.worn(MELEE).coats.map(|t| t > 0)) },
            None => if self.map.open(p.0, p.1) { self.sfx.push(Sfx::Thrust); } else if self.open_door(p) { self.spring(p); } else if !self.break_door(p) { self.sfx.push(Sfx::Hit); }
        }
    }

    /// You stepped on the loose stone at `at`, opened the rigged door there, or fumbled: it goes off at you.
    /// Monsters know where the traps are, and don't set them off.
    fn spring(&mut self, at: (i32, i32)) {
        let Some(trap) = self.map.take_trap(at) else { return };
        let (p, door) = (self.pos, at != self.pos);
        match trap {
            Trap::Spikes => {
                self.dying.push((&SPIKES, (p.0 as f32, p.1 as f32, 0.0), DYING_FRAMES));
                self.hit_player(2 + self.floor as i32 / 4, p, None);
                self.say(if door { "spikes! c disarms a dull door ring" } else { "spikes! c disarms a loose stone" });
            }
            Trap::Flames => {
                self.zones.push((p, Zone::Fire, 90, 2));
                self.hit_player(2, p, Some(Element::Fire));
                self.say("a fire trap! get off it");
            }
            Trap::Alarm => {
                self.find_paths();
                for m in &mut self.monsters { if !m.hiding && self.door_paths[(m.y * self.map.w + m.x) as usize] <= 15 { m.hunts = true; } }
                self.sfx.push(Sfx::Grab);
                self.say("an alarm! they know where you are");
            }
        }
    }

    /// The ways to you, for the monsters.
    fn find_paths(&mut self) {
        self.paths = (self.map.steps_to(self.pos, false), self.pos);
        self.door_paths = self.map.steps_to(self.pos, true);
    }

    /// Your chance to disarm a trap, in percent: 25, then 30, then ever smaller steps up to 99.
    fn knack(&self) -> u32 { (99.0 - 74.0 * (69.0f32 / 74.0).powf(self.disarmed as f32)).round() as u32 }

    /// Tries to disarm the trap at p. If you fumble, it goes off. False if there is none.
    fn disarm(&mut self, p: (i32, i32)) -> bool {
        if self.monster_at(p.0, p.1).is_some() || !self.map.traps.iter().any(|t| t.0 == p) { return false; }
        if self.rng.below(100) as u32 >= self.knack() {
            self.spring(p);
            self.say("your hand slips: the trap goes off!");
            return true;
        }
        self.map.take_trap(p);
        self.disarmed += 1;
        self.sfx.push(Sfx::Pop);
        self.say(&format!("trap disarmed! your skill is {}% now", self.knack()));
        true
    }

    /// Opens the door at p, if there is a shut one.
    fn open_door(&mut self, p: (i32, i32)) -> bool {
        if !self.map.open_door(p) { return false; }
        self.find_paths(); // there are new ways to walk
        self.sfx.push(Sfx::Step1);
        self.look();
        true
    }

    /// Opens the door ahead, or else shuts an open one next to you: ahead, behind, then the sides.
    fn use_door(&mut self) {
        let next = |d: Dir| (self.pos.0 + d.step().0, self.pos.1 + d.step().1);
        let (r, l) = (self.dir.right(), self.dir.left());
        let round = [next(self.dir), next(r.right()), next(r), next(l)];
        if self.disarm(round[0]) || self.open_door(round[0]) { return; }
        let Some(p) = round.into_iter().find(|p| self.map.opened.contains(p)) else { self.say("no door or trap next to you"); return };
        if self.monster_at(p.0, p.1).is_some() || self.zone_at(p, Zone::Ice) { self.say("something is in the doorway"); return; }
        self.map.shut_door(p);
        self.find_paths();
        self.sfx.push(Sfx::Step2);
    }

    /// Breaks the secret door at p, if there is one. The prize lies at the far end, one time in three under guard.
    fn break_door(&mut self, p: (i32, i32)) -> bool {
        let Some(s) = self.map.break_door(p) else { return false };
        let far = |q: &&(i32, i32)| (q.0 - p.0).abs() + (q.1 - p.1).abs();
        if let Some(&(x, y)) = s.room.iter().max_by_key(far) {
            let loot = if self.rng.below(2) == 0 { Loot::Gear(Gear::fine(&mut self.rng, self.floor.max(2))) } else { Loot::Gold((60 + 10 * self.rng.below(5) as u32) * self.floor) };
            self.items.push(Item { x, y, loot });
            if self.rng.below(3) == 0 {
                let guard = [Kind::Skeleton, Kind::Slime, Kind::Troll, Kind::Wraith][(self.floor as usize / 2).min(3)];
                if let Some(&(x, y)) = s.room.iter().find(|&&q| q != (x, y) && self.monster_at(q.0, q.1).is_none()) { self.monsters.push(Monster::new(guard, x, y, self.floor)); }
            }
        }
        self.dying.push((&RUBBLE, (p.0 as f32, p.1 as f32, 0.0), DYING_FRAMES));
        self.find_paths(); // there are new ways to walk
        self.sfx.push(Sfx::Boom);
        self.say("a secret door crumbles!");
        self.look();
        true
    }

    fn flash(&mut self, p: (i32, i32), rune: Element) { self.fx.push(Fx { x: p.0, y: p.1, rune, t: FX_FRAMES }); }

    /// Hits whatever stands on p, if anything, and shows it.
    fn zap(&mut self, p: (i32, i32), dmg: i32, rune: Element) {
        self.flash(p, rune);
        if let Some(i) = self.monster_at(p.0, p.1) { self.hit_monster(i, dmg, Harm::Magic(rune)); }
    }

    /// A spell from a wand, a staff or a scroll, this strong. False if there is no use for it here.
    fn magic(&mut self, spell: Spell, n: i32) -> bool {
        let (pos, d) = (self.pos, self.dir.step());
        let ahead = |k: i32| (pos.0 + d.0 * k, pos.1 + d.1 * k);
        // the open squares straight ahead, up to the first wall or ice wall
        let line: Vec<(i32, i32)> = (1..=7).map(ahead).take_while(|&p| self.map.open(p.0, p.1) && !self.zone_at(p, Zone::Ice)).collect();
        let bolt = |e, burst| Missile { x: pos.0, y: pos.1, d, dmg: n, mine: true, harm: Harm::Magic(e), brand: [false; 3], burst, web: false, cd: 0, range: 7 };
        let mut sound = Sfx::Thrust;
        match spell {
            Spell::Firebolt => self.missiles.push(bolt(Element::Fire, false)),
            Spell::Fireburst => self.missiles.push(bolt(Element::Fire, true)),
            Spell::IceShard => self.missiles.push(bolt(Element::Frost, false)),
            Spell::Lightning => {
                for &p in &line { if self.monster_at(p.0, p.1).is_some() { self.zap(p, n, Element::Storm); } }
                self.bolts.push(Bolt { path: [pos].into_iter().chain(line.last().copied()).collect(), t: FX_FRAMES });
                sound = Sfx::Laser;
            }
            Spell::Ward => { (self.ward, self.ward_left) = (n, WARD_FRAMES); self.blessed = FX_FRAMES; sound = Sfx::Rescue; }
            Spell::FrostNova => {
                for y in -2..=2 { for x in -2..=2 {
                    let p = (pos.0 + x, pos.1 + y);
                    let c = |p: (i32, i32)| (p.0 as f32 + 0.5, p.1 as f32 + 0.5);
                    if (x, y) != (0, 0) && self.map.open(p.0, p.1) && self.map.sees(c(pos), c(p)) { self.zap(p, n, Element::Frost); }
                } }
                sound = Sfx::Dive;
            }
            Spell::ChainStorm => {
                // to the nearest foe it can reach, then on from there; never the same one twice
                let (mut from, mut hit) = (pos, vec![pos]);
                for _ in 0..5 {
                    let c = |p: (i32, i32)| (p.0 as f32 + 0.5, p.1 as f32 + 0.5);
                    let far = |p: (i32, i32)| (p.0 - from.0).abs() + (p.1 - from.1).abs();
                    let Some(p) = self.monsters.iter().filter(|m| !m.hiding).map(|m| (m.x, m.y)).filter(|&p| !hit.contains(&p) && far(p) <= 5 && self.map.sees(c(from), c(p))).min_by_key(|&p| far(p)) else { break };
                    hit.push(p);
                    from = p;
                    self.zap(p, n, Element::Storm);
                }
                if hit.len() == 1 { self.say("no foe in reach"); return false; }
                self.bolts.push(Bolt { path: hit, t: FX_FRAMES });
                sound = Sfx::Laser;
            }
            Spell::Hail => {
                let side = self.dir.right().step();
                for k in 1..=3 { for l in -1..=1 {
                    let p = (ahead(k).0 + side.0 * l, ahead(k).1 + side.1 * l);
                    if k as usize <= line.len() && self.map.open(p.0, p.1) { self.zap(p, n, Element::Frost); }
                } }
                sound = Sfx::Splat;
            }
            Spell::FireWall => self.lay(&line, Zone::Fire, 180, n),
            Spell::Steam => self.lay(&line, Zone::Steam, 180, n),
            Spell::IceWall => {
                let Some(&p) = line.first().filter(|p| self.monster_at(p.0, p.1).is_none()) else { self.say("no room for an ice wall"); return false };
                self.lay(&[p], Zone::Ice, n as u32, 0);
            }
            Spell::FlameCloak => (self.cloak, self.cloak_dmg) = (360, n),
            Spell::Blink => {
                let Some(k) = (0..line.len().min(n as usize)).rev().find(|&k| self.monster_at(line[k].0, line[k].1).is_none()) else { self.say("no room to blink"); return false };
                for &p in [pos].iter().chain(&line[..=k]) { self.flash(p, Element::Spirit); } // a trail where you went
                self.pos = line[k];
                self.glide = (STEP_FRAMES, (d.0 * (k as i32 + 1), d.1 * (k as i32 + 1)));
                self.arrive();
                sound = Sfx::Warp;
            }
        }
        if self.stuck > 0 && (spell.element() == Element::Fire || spell == Spell::Blink) { (self.stuck, self.slippery) = (0, 90); }
        self.sfx.push(sound);
        true
    }

    /// Puts up to 3 squares of a line under a spell, in place of what was there.
    fn lay(&mut self, line: &[(i32, i32)], zone: Zone, t: u32, dmg: i32) {
        let line = &line[..line.len().min(3)];
        self.zones.retain(|z| !line.contains(&z.0));
        self.zones.extend(line.iter().map(|&p| (p, zone, t, dmg)));
    }

    /// Zones burn down, and hurt who stands in them.
    fn smoulder(&mut self) {
        for z in &mut self.zones { z.2 -= 1; }
        self.zones.retain(|z| z.2 > 0);
        for k in 0..self.zones.len() {
            let (p, zone, t, dmg) = self.zones[k];
            if t % 20 != 0 || zone == Zone::Ice { continue; }
            if let Some(i) = self.monster_at(p.0, p.1) { self.hit_monster(i, dmg, Harm::Magic(Element::Fire)); }
            if p == self.pos && zone == Zone::Fire { self.hit_player(1, p, Some(Element::Fire)); self.say("you stand in the fire!"); }
        }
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
            let ms = &self.missiles[i];
            if !self.map.open(ms.x, ms.y) || self.zone_at((ms.x, ms.y), Zone::Ice) {
                let ms = self.missiles.remove(i);
                self.land(&ms, (ms.x - ms.d.0, ms.y - ms.d.1));
                continue;
            }
            if self.strike(i) { continue; }
            let ms = &mut self.missiles[i];
            ms.range -= 1;
            if ms.range == 0 { let ms = self.missiles.remove(i); self.land(&ms, (ms.x, ms.y)); } else { i += 1; }
        }
    }

    /// The end of a missile's flight, on square p. Half of your arrows are still good.
    fn land(&mut self, ms: &Missile, p: (i32, i32)) {
        self.burst(ms, p);
        if !ms.mine || ms.harm.element().is_some() { return; }
        // ponytail: it takes what you shoot now for what it is; you can't swap bows faster than it flies
        let Shot::Ammo(ammo, _) = BOWS[self.worn(RANGED).kind].shot else { return };
        if self.rng.below(2) == 0 { self.items.push(Item { x: p.0, y: p.1, loot: Loot::Ammo(ammo, 1) }); }
    }

    /// A bursting missile blows up on square p and hits all around it, except you.
    fn burst(&mut self, ms: &Missile, p: (i32, i32)) {
        let Some(rune) = ms.harm.element().filter(|_| ms.burst) else { return };
        for y in -1..=1 { for x in -1..=1 {
            let c = |p: (i32, i32)| (p.0 as f32 + 0.5, p.1 as f32 + 0.5);
            let q = (p.0 + x, p.1 + y);
            if self.map.open(q.0, q.1) && self.map.sees(c(p), c(q)) { self.zap((p.0 + x, p.1 + y), ms.dmg, rune); }
        } }
        self.sfx.push(Sfx::Bomb);
    }

    /// Missile i hits whatever shares its square. True if it was used up.
    fn strike(&mut self, i: usize) -> bool {
        let ms = &self.missiles[i];
        let (x, y, d, dmg) = (ms.x, ms.y, ms.d, ms.dmg);
        if ms.mine {
            let Some(t) = self.monster_at(x, y) else { return false };
            let ms = self.missiles.remove(i);
            if let Some(r) = ms.harm.element() { self.flash((x, y), r); }
            if !ms.burst && !self.blocks(t) { self.blow((x, y), dmg, ms.harm, ms.brand); }
            self.land(&ms, (x, y));
        } else {
            if (x, y) != self.pos { return false; }
            let ms = self.missiles.remove(i);
            if ms.web {
                if self.stuck + self.slippery > 0 { return true; }
                self.stuck = WEB_FRAMES;
                self.sfx.push(Sfx::Splat);
                self.say("stuck in a web! cut it or burn it");
                return true;
            }
            let hurt = self.hit_player(dmg, (x - d.0, y - d.1), ms.harm.element()); // it came from the square behind it
            if hurt && ms.harm == Harm::Magic(Element::Frost) { self.chill = (CHILL_FRAMES as f32 * self.let_in(Some(Element::Frost))) as u32; self.say("chilled! your legs are slow"); }
        }
        true
    }

    /// Takes what lies on your square, as far as you have room.
    fn pick_up(&mut self) {
        let (here, rest): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items).into_iter().partition(|it| (it.x, it.y) == self.pos);
        self.items = rest;
        for Item { x, y, loot } in here { if let Some(loot) = self.take(loot) { self.items.push(Item { x, y, loot }); } }
    }

    /// The drawing of a monster for what it is doing right now.
    fn pose(&self, m: &Monster) -> &'static Art {
        match m.kind {
            _ if m.hiding => &GOLD,
            Kind::Bat => &BAT[self.tick as usize / 4 % 2],
            Kind::Skeleton if m.raised => &SKELETON_UP,
            Kind::Troll if m.raised => &TROLL_UP,
            Kind::Rat if m.raised => &RAT_UP,
            Kind::Ghost if m.raised => &GHOST_UP,
            Kind::Spider if m.raised => &SPIDER_UP,
            Kind::Minotaur if m.raised || m.charge.is_some() => &MINOTAUR_UP,
            Kind::Knight if m.raised => &KNIGHT_UP,
            Kind::Dragon => match (m.element, m.raised || m.breath > 0) {
                (Element::Frost, up) => if up { &ICE_DRAGON_UP } else { &ICE_DRAGON },
                (Element::Storm, up) => if up { &STORM_DRAGON_UP } else { &STORM_DRAGON },
                (_, up) => if up { &DRAGON_UP } else { &DRAGON },
            },
            Kind::Hydra => hydra(m.heads, m.stumps > 0),
            k => k.stats().art,
        }
    }

    /// Where a monster shows right now, in between squares, and how far off the floor.
    fn stands(&self, m: &Monster) -> (f32, f32, f32) {
        let g = m.glide.0 as f32 / m.glide.1 as f32;
        // comes up close before a blow, then lunges at you
        let to = ((self.pos.0 - m.x).signum() as f32, (self.pos.1 - m.y).signum() as f32);
        let push = if m.raised { 0.05 } else { 0.35 * m.lunge as f32 / LUNGE_FRAMES as f32 };
        let lift = if m.raised && m.kind != Kind::Troll { 0.04 } else { 0.0 } + if m.kind == Kind::Bat { 0.32 } else { 0.0 } + 0.05 * (g * std::f32::consts::PI).sin();
        (m.x as f32 - m.glide.2 .0 as f32 * g + to.0 * push, m.y as f32 - m.glide.2 .1 as f32 * g + to.1 * push, lift)
    }

    fn sprites(&self) -> Vec<Sprite> {
        let mut v = vec![];
        if let Some((x, y)) = self.altar { v.push(Sprite { x: x as f32, y: y as f32, art: &ALTAR, flash: None, lift: 0.0, mark: None, gone: 0.0, through: false }); }
        for (i, (p, d)) in self.map.torches.iter().enumerate() {
            let at = |p: i32, d: i32| p as f32 + 0.42 * d as f32;
            v.push(Sprite { x: at(p.0, d.0), y: at(p.1, d.1), art: &TORCHES[(self.tick as usize / 5 + i) % 2], flash: None, lift: 0.42, mark: None, gone: 0.0, through: false });
        }
        if let Some((x, y)) = self.stairs.filter(|&p| p != self.pos) {
            let bob = [0.5, 0.54, 0.58, 0.54][self.tick as usize / 6 % 4];
            v.push(Sprite { x: x as f32, y: y as f32, art: &SIGN, flash: None, lift: bob, mark: None, gone: 0.0, through: false });
        }
        let called = |b: (i32, i32)| self.tick % 8 < 4 && self.monsters.iter().any(|m| m.chant == Some(b));
        for &(x, y) in &self.bones { v.push(Sprite { x: x as f32, y: y as f32, art: &BONES, flash: called((x, y)).then_some(C_GREEN), lift: 0.0, mark: None, gone: 0.0, through: false }); }
        for it in &self.items {
            let art = match it.loot { Loot::Gold(_) => &GOLD, Loot::Potion(p) => &POTIONS_ART[p as usize], Loot::Heart => &HEART, Loot::Ammo(Ammo::Stones, _) => &PEBBLES, Loot::Ammo(..) => &QUIVER, Loot::Scroll(_) => &SCROLL, Loot::Gear(g) => g.art() };
            v.push(Sprite { x: it.x as f32, y: it.y as f32, art, flash: None, lift: 0.0, mark: None, gone: 0.0, through: false });
        }
        for m in &self.monsters {
            if m.kind == Kind::Ghost && m.frozen == 0 && self.tick % 16 < 3 { continue; } // ghosts flicker
            let flash = if m.hurt > 0 { Some(C_RED) } else if m.frozen > 0 { Some(C_LIGHT_CYAN) } else if m.burn > 0 && self.tick % 8 < 4 { Some(C_ORANGE) }
                else if m.slow > 0 && self.tick % 8 >= 4 { Some(C_LIGHT_CYAN) } else if m.raised && self.tick % 6 < 3 { Some(C_WHITE) } else { None };
            let mark = if m.raised { Some(("/!\\", C_RED)) } else if m.stumps > 0 { Some(("burn it!", if self.tick % 8 < 4 { C_ORANGE } else { C_YELLOW })) } else if m.inhale.is_some() { Some((match m.element { Element::Frost => "~ ice ~", Element::Storm => "~ storm ~", _ => "~ fire ~" }, m.element.look().1)) } else if m.dazed > 0 { Some(("* . *", C_YELLOW)) } else if m.stunned() { Some(("* zap *", C_YELLOW)) } else if m.silent() { Some(("zzt", C_YELLOW)) } else if m.kind == Kind::Knight && self.flanked(m) { Some(("open!", C_YELLOW)) } else if m.chant.is_some() { Some((if self.tick % 16 < 8 { "~ o ~" } else { "o ~ o" }, C_GREEN)) } else { None };
            let (x, y, lift) = self.stands(m);
            v.push(Sprite { x, y, art: self.pose(m), flash, lift, mark, gone: 0.0, through: self.sight > 0 });
        }
        for d in &self.dying {
            let gone = (1.0 - d.2 as f32 / if std::ptr::eq(d.0, &LICH) { END_FRAMES } else { DYING_FRAMES } as f32).max(0.0);
            v.push(Sprite { x: d.1 .0, y: d.1 .1, art: d.0, flash: (gone < 0.25).then_some(C_WHITE), lift: d.1 .2 * (1.0 - gone), mark: None, gone, through: false });
        }
        for (k, &((x, y), zone, ..)) in self.zones.iter().enumerate() {
            let two = (self.tick as usize / 4 + k) % 2;
            let art = match zone { Zone::Fire => &FLAMES[two], Zone::Steam => &STEAM[(self.tick as usize / 12 + k) % 2], Zone::Ice => &ICE_WALL };
            v.push(Sprite { x: x as f32, y: y as f32, art, flash: None, lift: 0.0, mark: None, gone: 0.0, through: false });
        }
        for f in &self.fx {
            let stage = ((FX_FRAMES - f.t) * 3 / FX_FRAMES).min(2) as usize;
            v.push(Sprite { x: f.x as f32, y: f.y as f32, art: &BURSTS[f.rune as usize][stage], flash: None, lift: if stage == 0 && f.rune != Element::Frost { 0.25 } else { 0.0 }, mark: None, gone: 0.0, through: false });
        }
        for ms in &self.missiles {
            let art = match ms.harm { _ if ms.web => &WEB, Harm::Magic(Element::Frost) => &ICE_BOLT, Harm::Magic(Element::Spirit) => &BURSTS[3][0], Harm::Magic(Element::Storm) => &BURSTS[2][0], Harm::Magic(_) => &FIRE, Harm::Crush => &PEBBLES, _ => &ARROW };
            let (x, y) = ms.at();
            v.push(Sprite { x, y, art, flash: ELEMENTS.into_iter().filter(|&e| ms.brand[e as usize]).map(|e| e.look().1).nth(0), lift: 0.35, mark: None, gone: 0.0, through: false });
        }
        v
    }

    /// One step along `d` (a unit vector), unless a wall is in the way.
    fn walk(&mut self, d: (i32, i32)) {
        if self.stuck > 0 { return; }
        let to = (self.pos.0 + d.0, self.pos.1 + d.1);
        if self.open_door(to) { self.step_cd = STEP_FRAMES; self.say("c shuts the door again"); self.spring(to); return; } // a held key does not rush you through
        if !self.map.open(to.0, to.1) || self.monster_at(to.0, to.1).is_some() || self.zone_at(to, Zone::Ice) { return; }
        self.pos = to;
        self.step_cd = if self.chill > 0 { 2 * STEP_FRAMES } else { STEP_FRAMES };
        self.glide = (STEP_FRAMES, d);
        self.arrive();
    }

    fn price(&self) -> u32 { 25 * self.floor }

    fn at_altar(&mut self) {
        if self.altar == Some(self.pos) { self.say(&format!("shrine: > fills your ammo and magic for ${}", self.price())); }
    }

    /// Gold on the shrine fills your ammo, wands and staves.
    fn offer(&mut self) {
        if self.gold < self.price() { self.say(&format!("the shrine wants ${}", self.price())); return; }
        if !self.refill() { self.say("your ammo and magic are full"); return; }
        self.gold -= self.price();
        self.flash(self.pos, Element::Spirit);
        self.blessed = 40;
        self.sfx.push(Sfx::Rescue);
        self.say("the shrine fills your ammo and magic");
    }

    /// You are on a new square.
    fn arrive(&mut self) {
        self.pick_up();
        if self.msg.1 < 90 { self.at_altar(); } // not over what you just picked up
        if self.map.get(self.pos.0, self.pos.1) == Cell::Stairs { self.say("stairs down here: press >"); }
        self.spring(self.pos);
        self.look();
    }

    fn turn_to(&mut self, right: bool) {
        self.dir = if right { self.dir.right() } else { self.dir.left() };
        self.turn += if right { 1.0 } else { -1.0 };
        self.look();
    }

    /// The camera: it swings round in a turn and glides in a step.
    fn eye(&self) -> Eye {
        let g = self.glide.0 as f32 / STEP_FRAMES as f32;
        Eye {
            x: self.pos.0 as f32 - self.glide.1.0 as f32 * g,
            y: self.pos.1 as f32 - self.glide.1.1 as f32 * g,
            ang: self.dir.angle() - self.turn * std::f32::consts::FRAC_PI_2,
        }
    }

    fn descend(&mut self) {
        self.floor += 1;
        self.score += 100 * self.floor;
        let (map, pos) = map::generate(&mut self.rng);
        (self.map, self.pos, self.turn, self.glide) = (map, pos, 0.0, (0, (0, 0)));
        (self.monsters, self.missiles, self.items) = (vec![], vec![], vec![]);
        self.bones.clear();
        (self.paths, self.stay) = ((vec![], (-1, -1)), 0);
        self.dying.clear();
        (self.zones, self.fx, self.early) = (vec![], vec![], None);
        (self.bolts, self.pops, self.stuck) = (vec![], vec![], 0);
        self.chill = 0;
        self.populate();
        self.sfx.push(Sfx::Warp);
        self.fade = FADE_FRAMES;
        self.greet();
        self.look();
    }

    /// Spells on you, around your figure (its corner and width): first what is behind you, then `front`.
    fn draw_aura(&self, scr: &mut Screen, x0: i32, top: i32, wide: i32, front: bool) {
        let bot = scr.h as i32 - 2;
        let mut rng = Rng::new(self.tick / 3 * 7919 + 5);
        if self.cloak > 0 && (self.cloak > 60 || self.tick % 6 < 3) {
            // tongues of fire up both sides, and a few licking over you
            for y in top - 2..=bot {
                for x in x0 - 3..x0 + wide + 3 {
                    let edge = x < x0 + 1 || x >= x0 + wide - 1 || y < top;
                    if edge == front || rng.f() > if front { 0.07 } else { 0.55 } { continue; }
                    let hot = (y - top) as f32 / (bot - top) as f32 + rng.f() - 0.5;
                    scr.put(x, y, ["(", ")", "*", "'"][rng.below(4)], if hot > 0.6 { C_YELLOW } else if hot > 0.1 { C_ORANGE } else { C_RED });
                }
            }
        }
        if (self.ward > 0 || self.bubble > 60 || self.bubble % 8 > 3) && front {
            let col = if self.bubble > 0 { C_LIGHT_CYAN } else { C_PINK };
            // a shell that thins out as it soaks up blows
            let (cx, ry) = (x0 as f32 + wide as f32 / 2.0 - 0.5, (bot - top) as f32 + 2.0);
            let rx = wide as f32 / 2.0 + 3.0;
            for y in top - 2..=bot {
                let k = (bot - y) as f32 / ry;
                let dx = rx * (1.0 - k * k).max(0.0).sqrt();
                for (x, ch) in [(cx - dx, if k > 0.7 { "/" } else { "(" }), (cx + dx, if k > 0.7 { "\\" } else { ")" })] {
                    if self.bubble == 0 && self.ward < 5 && (y + self.tick as i32 / 4) % 2 == 0 { continue; }
                    scr.put(x.round() as i32, y, ch, if (y as u64 + self.tick / 2) % 7 == 0 { C_WHITE } else { col });
                }
            }
            let n = (rx * 0.6) as i32;
            for x in -n..=n { scr.put((cx + x as f32).round() as i32, top - 3, if x.abs() == n { "." } else { "-" }, col); }
        }
        if self.blessed > 0 && front {
            for i in 0..14 {
                let (x, y) = ((i * 37 + 11) % (wide + 8), (i * 23 + 60 - (30 - self.blessed as i32) / 2) % (bot - top + 5));
                scr.put(x0 - 4 + x, top - 4 + y, if i % 3 == 0 { "+" } else { "." }, if i % 2 == 0 { C_WHITE } else { C_PINK });
            }
        }
    }

    /// The end of the tale, once the lich falls. You may go on down for more points.
    fn draw_end(&self, scr: &mut Screen) {
        let h = scr.h as i32;
        scr.fill(0, 1, scr.w, scr.h - 1);
        let art = LICH.fit((h - 12) as f32);
        let x0 = (scr.w as i32 - art[0].len() as i32) / 2;
        for (y, row) in art.iter().enumerate() {
            for (x, cell) in row.iter().enumerate() {
                // it crumbles from the top left
                if let Some((ch, col)) = cell.filter(|_| (x * 7 + y * 13) % 11 < 2 + y) { scr.put(x0 + x as i32, 2 + y as i32, ch.encode_utf8(&mut [0; 4]), col); }
            }
        }
        let y = h - 8;
        scr.put_center(y, "THE LICH KING IS DUST", C_GOLD);
        scr.put_center(y + 1, "The seal is broken. The dead of the crypt may rest.", C_TEXT);
        scr.put_center(y + 3, &format!("score {}   gold {}   health {}", self.score, self.gold, self.max_hp), C_LIGHT_CYAN);
        scr.put_center(y + 5, "> goes on into the deep, for as long as you last", C_CYAN);
    }

    fn draw_map(&self, scr: &mut Screen) {
        // all of it in the middle if it fits, else as near to centred on you as shows the most
        let fit = |room: i32, size: i32, at: i32| if size <= room { (room - size) / 2 } else { (room / 2 - at).clamp(room - size, 0) };
        let (ox, oy) = (fit(scr.w as i32, self.map.w * 2, self.pos.0 * 2), 1 + fit(scr.h as i32 - 2, self.map.h, self.pos.1));
        scr.fill(0, 1, scr.w, scr.h - 2);
        for y in 0..self.map.h {
            for x in 0..self.map.w {
                if !self.map.seen[(y * self.map.w + x) as usize] { continue; }
                let sy = oy + y;
                if sy < 1 || sy > scr.h as i32 - 2 { continue; }
                let (s, col) = match self.map.get(x, y) { Cell::Wall => ("##", 244), Cell::Floor => (". ", C_DIM), Cell::Stairs => ("= ", C_GOLD), Cell::Door => ("[]", C_ORANGE) };
                scr.put(ox + x * 2, sy, s, col);
            }
        }
        let seen = |x: i32, y: i32| self.map.seen[(y * self.map.w + x) as usize];
        let mut mark = |x: i32, y: i32, s: &str, col: u8| { let sy = oy + y; if seen(x, y) && sy >= 1 && sy <= scr.h as i32 - 2 { scr.put(ox + x * 2, sy, s, col); } };
        for it in &self.items {
            let (s, col) = match it.loot { Loot::Gold(_) => ("$", C_GOLD), Loot::Potion(_) => ("!", C_MAGENTA), Loot::Heart => ("V", C_RED), Loot::Ammo(..) => ("/", C_ORANGE), Loot::Scroll(_) => ("?", C_WHITE), Loot::Gear(g) => (")", g.col()) };
            mark(it.x, it.y, s, col);
        }
        for &(x, y) in &self.map.opened { mark(x, y, "' ", C_ORANGE); }
        if let Some((x, y)) = self.altar { mark(x, y, "A", C_PINK); }
        for m in self.monsters.iter().filter(|m| m.hiding) { mark(m.x, m.y, "$", C_GOLD); }
        for (p, d) in &self.map.torches { mark(p.0 + d.0, p.1 + d.1, "**", C_ORANGE); }
        for m in self.monsters.iter().filter(|_| self.sight > 0) { scr.put(ox + m.x * 2, (oy + m.y).clamp(1, scr.h as i32 - 2), "M", C_RED); }
        let (you, facing) = match self.dir { Dir::N => ("^", "north"), Dir::E => (">", "east"), Dir::S => ("V", "south"), Dir::W => ("<", "west") };
        scr.put(ox + self.pos.0 * 2, oy + self.pos.1, you, C_YELLOW);
        scr.put_center(scr.h as i32 - 1, &format!("{you} you, {facing}  $!?)/V loot  A shrine  = stairs  m back"), C_CYAN);
    }
}

impl Game for Crypt {
    fn key(&mut self, k: Key) {
        if self.show_map {
            if k == Key::Char(b'm') { self.show_map = false; }
            return;
        }
        if self.show_end {
            if k == Key::Char(b'>') { self.show_end = false; } // not a key you were just fighting with
            return;
        }
        if self.show_pack { self.pack_key(k); return; }
        let walk = matches!(k, Key::Up | Key::Down | Key::Char(b'A' | b'D'));
        let turn = matches!(k, Key::Left | Key::Right);
        if (walk && self.step_cd > 0) || (turn && self.turn.abs() > 0.15) { self.early = Some(k); return; }
        match k {
            Key::Up => self.walk(self.dir.step()),
            Key::Down => self.walk(self.dir.right().right().step()),
            Key::Char(b'A') => self.walk(self.dir.left().step()), // strafe; Shift+Left sends this too
            Key::Char(b'D') => self.walk(self.dir.right().step()),
            Key::Left => self.turn_to(false),
            Key::Right => self.turn_to(true),
            Key::Char(b'm') => self.show_map = true,
            Key::Char(b'r' | b'R') => self.open_pack(),
            Key::Char(b'\t' | b'\r') => self.shoot(),
            Key::Char(b' ') => self.sword(),
            Key::Char(b'c' | b'C') => self.use_door(),
            Key::Char(b'>') if self.map.get(self.pos.0, self.pos.1) == Cell::Stairs => {
                if self.end_in > 0 { return; } // let the lich fall first
                if self.monsters.iter().any(|m| m.kind == Kind::Lich) { self.say("sealed! the lich must fall first"); } else { self.descend(); }
            }
            Key::Char(b'>') if self.altar == Some(self.pos) => self.offer(),
            Key::Char(b'>') => self.pick_up(),
            _ => {}
        }
    }

    fn update(&mut self, sfx: &mut Vec<Sfx>) {
        sfx.append(&mut self.sfx); // sounds from key presses
        if self.show_map || self.show_pack || self.show_end || self.hp <= 0 { return; } // the world stops while you read
        self.tick += 1;
        self.step_cd = self.step_cd.saturating_sub(1);
        self.swing = self.swing.saturating_sub(1);
        self.hurt = self.hurt.saturating_sub(1);
        self.slash.0 = self.slash.0.saturating_sub(1);
        self.msg.1 = self.msg.1.saturating_sub(1);
        self.warn = self.warn.filter(|w| w.1 > 1).map(|(s, n)| (s, n - 1));
        // a steady swing that slows down at the end
        self.turn -= self.turn.signum() * (self.turn.abs() * 0.4).clamp(0.03, 0.16).min(self.turn.abs());
        self.glide.0 = self.glide.0.saturating_sub(1);
        self.wear_off();
        for g in &mut self.gear[RANGED] { *g = Gear { charge: g.charge + 1, ..*g }.topped(); } // wands fill up slowly
        self.cloak = self.cloak.saturating_sub(1);
        (self.shoot_cd, self.aim, self.might) = (self.shoot_cd.saturating_sub(1), self.aim.saturating_sub(1), self.might.saturating_sub(1));
        self.chill = self.chill.saturating_sub(1);
        (self.sight, self.bubble) = (self.sight.saturating_sub(1), self.bubble.saturating_sub(1));
        if self.stuck == 1 { self.slippery = 90; }
        (self.stuck, self.slippery) = (self.stuck.saturating_sub(1), self.slippery.saturating_sub(1));
        self.ward_left = self.ward_left.saturating_sub(1);
        if self.ward_left == 0 { self.ward = 0; }
        for f in &mut self.fx { f.t -= 1; }
        self.fx.retain(|f| f.t > 0);
        self.dying.retain_mut(|d| { d.2 -= 1; d.2 > 0 });
        for b in &mut self.bolts { b.t -= 1; }
        self.bolts.retain(|b| b.t > 0);
        for p in &mut self.pops { p.t -= 1; }
        self.pops.retain(|p| p.t > 0);
        self.blessed = self.blessed.saturating_sub(1);
        if let Some(k) = self.early.take() { self.key(k); } // goes back to waiting if it is still too early
        self.fly();
        self.smoulder();
        if self.paths.1 != self.pos { self.find_paths(); }
        self.stay += 1;
        if self.end_in > 0 { self.end_in -= 1; self.show_end = self.end_in == 0; }
        self.fade = self.fade.saturating_sub(1);
        if self.stay >= HUNT_AFTER && self.stay % HUNT_EVERY == 0 { self.send_hunters(); }
        let mut i = 0;
        while i < self.monsters.len() {
            let m = &mut self.monsters[i];
            m.hurt = m.hurt.saturating_sub(1);
            m.glide.0 = m.glide.0.saturating_sub(1);
            if m.frozen == 1 { m.thawed = THAW_FRAMES; }
            m.frozen = m.frozen.saturating_sub(1);
            m.thawed = m.thawed.saturating_sub(1);
            m.lunge = m.lunge.saturating_sub(1);
            m.breath = m.breath.saturating_sub(1);
            m.dazed = m.dazed.saturating_sub(1);
            m.burn = m.burn.saturating_sub(1);
            m.slow = m.slow.saturating_sub(1);
            m.shock = m.shock.saturating_sub(1);
            if m.burn % 20 == 1 {
                // fire eats at it; not through hit_monster, which would light it again
                m.hp -= 1;
                m.hurt = 3;
                if m.hp <= 0 { self.hit_monster(i, 0, Harm::Magic(Element::Fire)); self.pops.pop(); continue; }
            }
            self.regrow(i);
            let m = &mut self.monsters[i];
            let waits = m.stunned() || m.slow > 0 && self.tick % 2 == 0;
            if !waits { m.cd = m.cd.saturating_sub(1); }
            let n = self.monsters.len();
            if !waits && self.monsters[i].cd == 0 { self.act(i); }
            if self.monsters.len() == n { i += 1; } // unless it died of its own blow
        }
        // something next to you that you can't see well: keep the arrow up
        if self.warn.is_none() {
            let near: Vec<(i32, i32)> = self.monsters.iter().filter(|m| !m.hiding).map(|m| (m.x, m.y)).filter(|p| (p.0 - self.pos.0).abs() + (p.1 - self.pos.1).abs() == 1).collect();
            let near = near.into_iter().chain(self.monsters.iter().filter(|m| m.charge.is_some()).map(|m| (m.x, m.y)));
            self.warn = { let mut near = near; near.find_map(|p| self.side_of(p)) }.map(|s| (s, 2));
        }
        sfx.append(&mut self.sfx);
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        let (w, h) = (scr.w as i32, scr.h as i32);
        // every bit of magic lights up the stone around it
        let glow = |x: f32, y: f32, r: Element| Glow { x: x + 0.5, y: y + 0.5, ramp: glow_of(r) };
        let glows = self.missiles.iter().filter_map(|m| Some(glow(m.at().0, m.at().1, m.harm.element()?)))
            .chain(self.fx.iter().map(|f| glow(f.x as f32, f.y as f32, f.rune)))
            .chain(self.monsters.iter().filter(|m| m.inhale.is_some()).map(|m| glow(m.x as f32, m.y as f32, m.element)))
            .chain(self.zones.iter().filter(|z| z.1 == Zone::Fire).map(|z| glow(z.0 .0 as f32, z.0 .1 as f32, Element::Fire))).collect();
        let flicker = [1.0, 0.95, 1.03, 0.92, 1.0, 0.97][self.tick as usize / 4 % 6];
        draw_view(scr, &Scene { map: &self.map, eye: self.eye(), sprites: self.sprites(), glows, level: self.floor, flicker });
        let (sw, sh) = (scr.w, scr.h);
        let spot = |x: i32, y: i32, up: f32| project(sw, sh, &self.eye(), x as f32, y as f32, up);
        for b in &self.bolts {
            let pts: Vec<(f32, f32)> = b.path.iter().enumerate().filter_map(|(i, p)| spot(p.0, p.1, if i == 0 { 0.3 } else { 0.45 })).map(|p| (p.0, p.1)).collect();
            for (i, w) in pts.windows(2).enumerate() { zigzag(scr, w[0], w[1], (self.tick * 31 + i as u64 * 7) ^ 0x5bd1, b.t); }
        }
        for p in &self.pops {
            let rise = 1.0 - p.t as f32 / POP_FRAMES as f32;
            let Some((x, y, _)) = spot(p.x, p.y, 0.75 + 0.3 * rise) else { continue };
            if y >= 1.0 { scr.put(x as i32 - p.text.len() as i32 / 2, y as i32, &p.text, p.col); }
        }
        if let (1.., from) = self.slash {
            // three claw marks where the blow came from, drawn out as they fade; none if it was from behind
            let (left, n) = (self.slash.0 as i32, h / 2);
            let mid = match from { None => Some(w / 2), Some(Side::Left) => Some(w / 9), Some(Side::Right) => Some(w * 8 / 9), Some(Side::Behind) => None };
            for (c, mid) in (-1..=1).filter_map(|c| Some((c, mid?))) {
                for k in 0..n * (9 - left).min(4) / 4 {
                    let (x, y) = (mid + c * w / 14 + n / 2 - k + c, h / 4 + k);
                    scr.put(x, y, if k == 0 || k == n - 1 { "'" } else { "//" }, if left > 4 { C_RED } else { 88 });
                }
            }
        }
        if self.fade > 0 {
            // out of the stairwell: the dark draws back from the middle
            let open = 1.0 - self.fade as f32 / FADE_FRAMES as f32;
            for y in 1..h - 1 { for x in 0..w {
                let far = ((x as f32 / w as f32 - 0.5).powi(2) + (y as f32 / h as f32 - 0.4).powi(2)).sqrt();
                if far > open * 0.8 { scr.put(x, y, " ", 0); }
            } }
        }
        // you: low and in the middle
        let art = hero_art(scr.h);
        let (x0, top) = (w / 2 - art[0].len() as i32 / 2, h - 1 - art.len() as i32);
        self.draw_aura(scr, x0, top, art[0].len() as i32, false);
        for (i, line) in art.iter().enumerate() {
            for (k, cell) in line.iter().enumerate() {
                if let Some((ch, col)) = cell { scr.put(x0 + k as i32, top + i as i32, ch.encode_utf8(&mut [0; 4]), *col); }
            }
        }
        self.draw_aura(scr, x0, top, art[0].len() as i32, true);
        // the sword: held low and pointing ahead, or sweeping across the square in front
        let (held, blade) = (self.worn(MELEE), &BLADES[self.worn(MELEE).kind]);
        let steel = |k: i32| held.sheen(k as usize).unwrap_or(held.col());
        let (sx, sy) = (x0 + art[0].len() as i32 + 1, h - 3);
        let swung = blade.speed.saturating_sub(self.swing) as usize; // frames into the swing
        let long = (2.0 + h as f32 / 12.0) * if blade.reach > 1 { 1.5 } else if blade.speed < 8 { 0.6 } else { 1.0 };
        let head = if blade.harm == Harm::Crush { "@" } else if blade.reach > 1 { "^" } else { "" }; // of a mace or a spear
        if self.swing > 0 && swung < 5 {
            // the arm lifts the blade up and across: where the hand is, and the blade's angle in degrees
            let hands = [(3, 2, 25.0), (5, 4, 60.0), (4, 5, 95.0), (1, 5, 130.0), (-1, 3, 165.0)];
            let up = 1.0 + h as f32 / 40.0;
            let at = |f: usize| (sx as f32 + hands[f].0 as f32 * up * 0.8, sy as f32 - hands[f].1 as f32 * up * 0.8, hands[f].2);
            let long = long * 1.6;
            let tip = |(x, y, deg): (f32, f32, f32), r: f32| { let a = deg.to_radians(); (x + 2.0 * r * a.cos(), y - r * a.sin()) };
            // the way the tip has come, thin and fading
            for f in 0..swung {
                let (a, b) = (at(f), at(f + 1));
                for k in 0..24 {
                    let t = k as f32 / 24.0;
                    let p = tip((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t), long);
                    let deg = a.2 + (b.2 - a.2) * t;
                    let ch = if deg < 50.0 { "/" } else if deg < 75.0 { "'" } else if deg < 105.0 { "-" } else if deg < 130.0 { "`" } else { "\\" };
                    if p.1 >= 1.0 { scr.put(p.0 as i32, p.1 as i32, ch, if f + 1 == swung { C_WHITE } else if f + 2 == swung { 247 } else { 241 }); }
                }
            }
            let hand = at(swung);
            let deg = hand.2;
            let ch = if deg < 20.0 || deg > 160.0 { "=" } else if deg < 75.0 { "/" } else if deg < 105.0 { "|" } else { "\\" };
            for k in 1..=(long * 2.0) as i32 {
                let p = tip(hand, k as f32 / 2.0);
                scr.put(p.0 as i32, p.1 as i32, ch, steel(k / 2));
            }
            let p = tip(hand, long + 0.5);
            scr.put(p.0 as i32, p.1 as i32, head, steel(0));
            // the arm, from the shoulder to the hilt
            let (ax, ay) = ((x0 + art[0].len() as i32 - 2) as f32, (h - 3) as f32);
            for k in 0..=24 {
                let t = k as f32 / 24.0;
                scr.put((ax + (hand.0 - ax) * t) as i32, (ay + (hand.1 - ay) * t) as i32, if h > 34 { "▓▓▓" } else { "▓▓" }, 31);
            }
            scr.put(hand.0 as i32 - 1, hand.1 as i32, "+X+", C_GOLD);
        } else {
            for k in 1..=long as i32 { scr.put(sx + k, sy - k, "/", steel(k)); }
            scr.put(sx + long as i32 + 1, sy - long as i32 - 1, head, steel(0));
            scr.put(sx - 1, sy, "\\X", C_GOLD);
            scr.put(sx - 2, sy + 1, "o", C_GOLD);
        }
        if self.aim > 0 {
            // the other hand holds up the bow or wand
            let (x, y, g) = (x0 - 3, h - 4, self.worn(RANGED));
            if self.throwing.is_none() && g.shots().is_none() {
                for (k, row) in [" /|", "( |-", "(-+==>", "( |-", " \\|"].iter().enumerate() { scr.put(x - 2, y - 4 + k as i32, row, if k == 2 { g.sheen(0).unwrap_or(C_WHITE) } else { 137 }); }
            } else {
                let (col, rows) = match (self.throwing.and_then(Potion::thrown), BOWS[g.kind].shot) { (None, Shot::Spell(s, ..)) => (s.element().look().1, ["\\|/", "-*-", "/|\\", " |", " |"]), (t, _) => (t.map_or(C_WHITE, |t| t.0.look().1), [" =", "/ \\", "(%)", "", ""]) };
                for (k, row) in rows.iter().enumerate() { scr.put(x - 1, y - 4 + k as i32, row, if k < 3 { col } else { 137 }); }
            }
        }
        if self.stuck > 0 && (self.stuck > 15 || self.tick % 4 < 2) {
            // a net of sagging threads over you
            let (x1, x2, y1) = (x0 - 5, x0 + art[0].len() as i32 + 6, top - 2);
            for y in y1..h - 1 {
                for x in x1..=x2 {
                    let (a, b) = ((x + 2 * y).rem_euclid(12), (x - 2 * y).rem_euclid(12));
                    let s = if a < 2 && b < 2 { "+" } else if a < 2 { "/" } else if b < 2 { "\\" } else { continue };
                    if (a == 1 && s == "/") || (b == 1 && s == "\\") { continue; }
                    scr.put(x, y, s, if s == "+" { C_WHITE } else { 250 });
                }
            }
        }
        // arrows for foes at your sides, and a cry for blows about to fall from where you can't see them
        let cry = |side: Side| self.monsters.iter().filter(|m| self.side_of((m.x, m.y)) == Some(side))
            .find_map(|m| if m.charge.is_some() { Some("CHARGE!") } else { m.raised.then_some("BLOW!") });
        let col = if self.tick / 4 % 2 == 0 { C_RED } else { C_ORANGE };
        let warned = |side: Side| self.warn.is_some_and(|q| q.0 == side) || cry(side).is_some();
        if warned(Side::Left) { scr.put(1, h / 2, &format!("<< {}", cry(Side::Left).unwrap_or("")), col); }
        if warned(Side::Right) { let s = format!("{} >>", cry(Side::Right).unwrap_or("")); scr.put(w - 1 - s.len() as i32, h / 2, &s, col); }
        let behind = warned(Side::Behind).then(|| cry(Side::Behind).map_or("  vv behind you vv  ".into(), |c| format!(" vv {c} vv ")));
        scr.invert = self.hurt > 0;
        if self.show_map { self.draw_map(scr); }
        if self.show_pack { self.draw_pack(scr); }
        let page = self.show_map || self.show_pack;
        if self.show_end { self.draw_end(scr); return; }
        // health: a bar if there is room, then numbers
        let cells = if w >= 80 { 12 } else { 6 };
        let mut x = 0;
        let (n, max) = (self.hp.max(0), self.max_hp);
        scr.put(x, 0, "HP", C_TEXT);
        x += 3;
        let (full, low) = ((n * cells + max - 1) / max, n * 3 <= max);
        for k in 0..cells { scr.put(x + k, 0, if k < full { "█" } else { "░" }, if k >= full { C_DIM } else if low { C_RED } else { C_GREEN }); }
        x += cells + 1;
        let s = format!("{n}/{max}");
        scr.put(x, 0, &s, if low { C_RED } else { C_TEXT });
        x += s.len() as i32 + 2;
        scr.put(x, 0, &if w >= 80 { format!("${}  FLOOR {}{}", self.gold, self.floor, if self.won { "" } else { "/10" }) } else { format!("${} F{}", self.gold, self.floor) }, C_GOLD);
        let right = if w >= 80 { format!("SCORE {:06}  HI {:06}", self.score, hi) } else { format!("{:06} HI {:06}", self.score, hi) };
        scr.put(w - right.len() as i32, 0, &right, C_TEXT);
        if let Some(m) = self.monsters.iter().find(|m| matches!(m.kind, Kind::Dragon | Kind::Lich) && (m.x - self.pos.0).abs() + (m.y - self.pos.1).abs() <= 7).filter(|_| !page) {
            // the dragon's health, across the top
            let col = if m.kind == Kind::Lich || m.element == Element::Fire { C_RED } else { m.element.look().1 };
            let n = w / 3;
            let full = (m.hp.max(0) * n + m.max_hp - 1) / m.max_hp;
            let bar: String = (0..n).map(|k| if k < full { '█' } else { '░' }).collect();
            scr.put(w / 2 - n / 2 - 7, 1, if m.kind == Kind::Lich { "  LICH" } else { "DRAGON" }, col);
            scr.put(w / 2 - n / 2, 1, &bar, col);
        }
        if self.ward > 0 { scr.put(1, 1, &format!("ward {}", self.ward), C_PINK); }
        if self.cloak > 0 { scr.put(9, 1, "flame cloak", C_ORANGE); }
        let secs = |name: &str, t: u32| if t > 0 { format!(" {name} {}s", t.div_ceil(30)) } else { String::new() };
        let magic = secs("might", self.might) + &secs("sight", self.sight) + &secs("bubble", self.bubble);
        scr.put(w - 1 - magic.len() as i32, 1, &magic, C_LIGHT_CYAN);
        if !page {
            // what each hand does, and how many shots are left
            let (a, b) = (self.worn(MELEE), self.worn(RANGED));
            let (name, left, col) = match (self.throwing, BOWS[b.kind].shot, b.shots()) {
                (Some(p), ..) => (format!("potion of {}", p.info().0), self.potions.iter().filter(|&&q| q == p).count() as u32, p.thrown().map_or(C_WHITE, |t| t.0.look().1)),
                (_, Shot::Ammo(ammo, _), _) => (b.name(), self.ammo[ammo as usize], b.col()),
                (_, Shot::Spell(s, ..), shots) => (b.name(), shots.unwrap_or((0, 0)).0, s.element().look().1),
            };
            let mut x = 1;
            // seconds left of each potion on a weapon, in its colour
            let coats = |g: Gear| ELEMENTS.into_iter().filter(move |&e| g.has(e)).map(move |e| (format!(" {}s", g.coats[e as usize].div_ceil(30)), e.look().1));
            let mut row = vec![("space ".to_string(), C_DIM), (a.name(), a.col())];
            row.extend(coats(a));
            row.extend([("   tab ".into(), C_DIM), (name, if self.shoot_cd > 0 || left == 0 { C_DIM } else { col })]);
            row.push((format!(" x{left}"), if left == 0 { C_RED } else { C_TEXT }));
            if self.throwing.is_none() { row.extend(coats(b)); }
            for (s, col) in &row {
                scr.put(x, h - 1, s, *col);
                x += s.len() as i32;
            }
            if x < w - 8 { scr.put(w - 7, h - 1, "r pack", C_DIM); }
        }
        if self.msg.1 > 0 && !page { scr.put_center(2, &format!(" {} ", self.msg.0), C_YELLOW); }
        if let Some(s) = behind { scr.put_center(h - 1, &s, col); }
    }
    fn resize(&mut self, _w: usize, _h: usize) {}
    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.hp <= 0 }
}

/// The README screenshot: deep in the crypt, the dragon breathing fire down the hall at you.
#[cfg(test)]
pub fn screenshot() -> Box<dyn Game> {
    let mut g = tests::on(&["###########", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "###########"], 5, 6);
    (g.floor, g.score, g.gold, g.hp, g.msg) = (7, 18450, 1230, 14, ("a dragon!".into(), 90));
    g.monsters.push(Monster::new(Kind::Dragon, 5, 5, 7));
    g.monsters.push(Monster::new(Kind::Skeleton, 3, 2, 7));
    g.items.push(Item { x: 7, y: 3, loot: Loot::Gold(50) });
    g.look();
    Box::new(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small seeds all start with the same few rolls: go past those.
    fn dice(seed: u64) -> Rng {
        let mut rng = Rng::new(seed);
        for _ in 0..9 { rng.next(); }
        rng
    }

    /// A game on a hand-drawn map: # wall, . floor, > stairs, + door. Starts at (x, y) facing north.
    pub fn on(rows: &[&str], x: i32, y: i32) -> Crypt {
        let mut g = Crypt::new(60, 20, 1);
        g.map = Map::new(rows[0].len() as i32, rows.len() as i32);
        for (yy, r) in rows.iter().enumerate() {
            for (xx, c) in r.chars().enumerate() {
                g.map.set(xx as i32, yy as i32, match c { '#' => Cell::Wall, '>' => Cell::Stairs, '+' => Cell::Door, _ => Cell::Floor });
            }
        }
        (g.pos, g.dir) = ((x, y), Dir::N);
        (g.monsters, g.missiles, g.items) = (vec![], vec![], vec![]);
        g.stairs = None;
        g.altar = None;
        g.rng = dice(1); // the same ones, whatever it took to make the random floor
        g.msg.1 = 0;
        g.gear[ARMOR][0].plus = -1; // stops nothing, so blows do what they say
        g
    }

    pub fn put(g: &mut Crypt, kind: Kind, x: i32, y: i32) {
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
        // it may also walk up to you and bite, so give it a few tries
        let tries: Vec<Crypt> = (1..=40).filter_map(|seed| {
            let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "###"], 1, 4);
            g.rng = dice(seed);
            put(&mut g, Kind::Dragon, 1, 1);
            for _ in 0..200 { g.update(&mut vec![]); if !g.missiles.is_empty() { break; } }
            (!g.missiles.is_empty()).then_some(g)
        }).collect();
        assert!(tries.len() > 15, "it breathes about 3 times in 4: {} of 40", tries.len());
        let mut g = tries.into_iter().next().unwrap();
        assert_eq!(g.missiles.iter().filter(|m| m.harm.element().is_some() && !m.mine).count(), BREATH as usize, "one breath, down the corridor");
        let hp = g.hp;
        for _ in 0..20 { g.update(&mut vec![]); }
        assert!(g.hp < hp, "the flames reached us");
    }

    #[test]
    fn dragons_breathe_fire_ice_or_lightning() {
        let count = |e| (1..=60).filter(|&seed| {
            let mut g = Crypt::new(60, 20, seed);
            g.floor = DRAGON_FLOOR - 1;
            g.descend();
            g.monsters.iter().any(|m| m.element == e && m.kind == Kind::Dragon)
        }).count();
        let n = [count(Element::Fire), count(Element::Frost), count(Element::Storm)];
        assert!(n.iter().all(|k| *k >= 10), "about 20 of each: {n:?}");
        // the breath goes all the way down a long corridor, hurts and slows you
        let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "###"], 1, 9);
        put(&mut g, Kind::Dragon, 1, 1);
        g.monsters[0].element = Element::Frost;
        (g.monsters[0].inhale, g.monsters[0].cd) = (Some((0, 1)), 1);
        g.update(&mut vec![]);
        assert_eq!(g.missiles.iter().filter(|m| m.harm == Harm::Magic(Element::Frost)).count(), BREATH as usize);
        for _ in 0..40 { g.update(&mut vec![]); }
        assert!(g.hp < 20 && g.chill > 0);
        g.key(Key::Down);
        g.pos = (1, 8);
        g.key(Key::Down);
        assert_eq!(g.step_cd, 2 * STEP_FRAMES);
        // what each shrugs off, and what hurts it most
        use Element::*;
        for (e, by, k) in [(Fire, Harm::Magic(Fire), 0.5), (Frost, Harm::Magic(Fire), 2.0), (Storm, Harm::Magic(Storm), 0.5), (Storm, Harm::Pierce, 2.0), (Storm, Harm::Cut, 1.0)] {
            assert_eq!(Monster { element: e, ..Monster::new(Kind::Dragon, 1, 1, 7) }.takes(by), k, "{e:?} {by:?}");
        }
        // lightning hits at once from afar, unless you step aside or a door is shut
        for (door, aside) in [(false, false), (true, false), (false, true)] {
            let mut g = on(&["####", "#.##", "#.##", "#.##", "#.##", "#.##", "#..#", "####"], 1, 6);
            if door { g.map.set(1, 4, Cell::Door); }
            put(&mut g, Kind::Dragon, 1, 1);
            (g.monsters[0].element, g.monsters[0].inhale) = (Storm, Some((0, 1)));
            if aside { g.pos = (2, 6); }
            g.update(&mut vec![]);
            assert!(g.missiles.is_empty() && !g.bolts.is_empty());
            let hit = !door && !aside;
            assert_eq!((g.hp < 20, g.shoot_cd > 0), (hit, hit), "door {door}, aside {aside}");
        }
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
        // with room, it takes the farthest free square
        assert_eq!(on(&["#########", "#.......#", "#########"], 1, 1).dragon_room(5), Some((7, 1)));
    }

    #[test]
    fn map_shows_stairs_as_equals_and_an_arrow_for_facing() {
        let mut g = on(&["#####", "#.>.#", "#####"], 1, 1);
        g.map.seen.iter_mut().for_each(|s| *s = true);
        for (dir, arrow) in [(Dir::N, "^"), (Dir::E, ">"), (Dir::S, "V"), (Dir::W, "<")] {
            g.dir = dir;
            let mut scr = Screen::new(60, 20);
            g.draw_map(&mut scr);
            let row = scr.text().lines().nth(9).unwrap().to_string();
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
    fn a_turn_swings_the_camera_and_settles() {
        let mut g = on(&["###", "#.#", "###"], 1, 1);
        g.key(Key::Right);
        assert_eq!(g.eye().ang, Dir::N.angle(), "starts from the old facing");
        let mut last = 0.0;
        for _ in 0..12 { g.update(&mut vec![]); assert!(g.eye().ang >= last); last = g.eye().ang; }
        assert_eq!(last, Dir::E.angle());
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

    const ALL_KINDS: [Kind; 18] = [Kind::Rat, Kind::Bat, Kind::Skeleton, Kind::Slime, Kind::Slimelet, Kind::Archer, Kind::Spider, Kind::Ghost, Kind::Troll, Kind::Mage, Kind::Minotaur, Kind::Knight, Kind::Wraith, Kind::Necromancer, Kind::Mimic, Kind::Dragon, Kind::Lich, Kind::Hydra];

    #[test]
    fn only_monsters_with_hands_open_doors() {
        for kind in ALL_KINDS {
            let mut g = on(&["###", "#.#", "#.#", "#+#", "#.#", "###"], 1, 4);
            put(&mut g, kind, 1, 1);
            for _ in 0..600 { g.update(&mut vec![]); if g.map.open(1, 3) { break; } }
            assert_eq!(g.map.open(1, 3), kind.has_hands(), "{kind:?}");
        }
        // too far off to hear you
        let mut g = on(&["###", "#.#", "###", "#.#", "#.#", "#+#", "#.#", "#.#", "#.#", "#.#", "#.#", "###"], 1, 10);
        put(&mut g, Kind::Skeleton, 1, 3);
        for _ in 0..600 { g.update(&mut vec![]); }
        assert!(!g.map.open(1, 5));
    }

    #[test]
    fn nothing_hurts_you_through_a_shut_door() {
        for kind in ALL_KINDS.into_iter().filter(|k| !k.phases()) {
            // walled in, with a door on your square and bones to raise; the monster stands behind it
            let mut g = on(&["#####", "#...#", "#...#", "##+##", "##.##", "##.##", "#####"], 2, 4);
            g.floor = 10;
            put(&mut g, kind, 2, 2);
            g.bones = vec![(2, 5)];
            for _ in 0..1500 {
                g.update(&mut vec![]);
                if g.map.open(2, 3) { break; }
                assert!(g.hp == 20 && g.stuck == 0 && g.monsters.iter().all(|m| m.y < 3), "{kind:?}");
            }
        }
    }

    #[test]
    fn ghosts_and_wraiths_drift_through_a_door_but_do_not_strike_in_it() {
        for kind in [Kind::Ghost, Kind::Wraith] {
            let mut g = on(&["###", "#.#", "#+#", "#.#", "#.#", "#.#", "###"], 1, 3);
            put(&mut g, kind, 1, 1);
            for _ in 0..500 { g.update(&mut vec![]); }
            assert_eq!((g.monsters[0].x, g.monsters[0].y, g.hp), (1, 2, 20), "{kind:?} waits in the door");
            g.pos = (1, 5);
            for _ in 0..200 { g.update(&mut vec![]); }
            assert!(g.hp < 20 && !g.map.open(1, 2), "{kind:?} came through, and the door is still shut");
        }
    }

    #[test]
    fn traps_go_off_once() {
        let hall = |trap| {
            let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "#.#", "###"], 1, 5);
            g.map.traps.push(((1, 4), trap));
            g
        };
        let mut g = hall(Trap::Spikes);
        g.key(Key::Up);
        assert!(g.hp == 18 && g.map.traps.is_empty() && g.warn.is_none());
        let mut g = hall(Trap::Flames);
        g.key(Key::Up);
        assert!(g.hp == 18 && g.zone_at((1, 4), Zone::Fire));
        for _ in 0..45 { g.update(&mut vec![]); }
        assert!(g.hp < 18, "it burns on while you stand there");
        let mut g = hall(Trap::Alarm);
        put(&mut g, Kind::Rat, 1, 1);
        g.key(Key::Up);
        assert!(g.hp == 20 && g.monsters[0].hunts);
    }

    #[test]
    fn the_more_traps_you_disarm_the_better_you_get() {
        // how many of 300 tries go well; the others go off at you
        let wins = |rows: &[&str], skill: u32| (0..300).filter(|&seed| {
            let mut g = on(rows, 1, 3);
            (g.rng, g.disarmed) = (dice(seed), skill);
            g.map.traps.push(((1, 2), Trap::Spikes));
            g.key(Key::Char(b' '));
            assert_eq!(g.map.traps.len(), 1, "a sword is no tool for this");
            g.key(Key::Char(b'c'));
            let won = g.disarmed > skill;
            assert!(g.map.traps.is_empty() && g.pos == (1, 3) && g.hp == if won { 20 } else { 18 });
            assert!(g.msg.0.contains(if won { "disarmed" } else { "slips" }));
            won
        }).count();
        let hall = ["###", "#.#", "#.#", "#.#", "###"];
        let (new, old, master) = (wins(&hall, 0), wins(&hall, 8), wins(&hall, 999));
        assert!((55..95).contains(&new) && (145..195).contains(&old) && (290..=300).contains(&master), "{new} {old} {master}");
        let mut g = on(&hall, 1, 3);
        let skill = [0, 1, 2, 10, 20, 40, 999].map(|n| { g.disarmed = n; g.knack() });
        assert_eq!(skill, [25, 30, 35, 62, 81, 94, 99], "smaller and smaller steps");
        // not under a monster's feet
        let mut g = on(&hall, 1, 3);
        g.map.traps.push(((1, 2), Trap::Spikes));
        put(&mut g, Kind::Rat, 1, 2);
        g.key(Key::Char(b'c'));
        assert!(g.map.traps.len() == 1 && g.msg.0.contains("next to you"));
    }

    #[test]
    fn a_rigged_door_goes_off_when_you_open_it() {
        let hall = |trap| {
            let mut g = on(&["###", "#.#", "#+#", "#.#", "#.#", "###"], 1, 3);
            g.map.traps.push(((1, 2), trap));
            g
        };
        for key in [Key::Up, Key::Char(b' ')] {
            let mut g = hall(Trap::Spikes);
            g.key(key);
            assert!(g.hp == 18 && g.map.open(1, 2) && g.map.traps.is_empty());
        }
        let mut g = hall(Trap::Flames);
        g.key(Key::Up);
        assert!(g.zone_at(g.pos, Zone::Fire));
        // the first c sees to the trap, the second opens the door
        let mut g = hall(Trap::Spikes);
        g.key(Key::Char(b'c'));
        assert!(!g.map.open(1, 2) && g.map.traps.is_empty());
        g.key(Key::Char(b'c'));
        assert!(g.map.open(1, 2));
        // one with hands opens it safely
        let mut g = hall(Trap::Spikes);
        g.pos = (1, 4);
        put(&mut g, Kind::Skeleton, 1, 1);
        for _ in 0..60 { g.update(&mut vec![]); if g.map.open(1, 2) { break; } }
        assert!(g.map.open(1, 2) && g.map.traps.is_empty() && g.hp == 20);
    }

    #[test]
    fn traps_lie_on_bare_floor() {
        let (mut n, mut doors) = (0, 0);
        for seed in 1..40 {
            let mut g = Crypt::new(60, 20, seed);
            for _ in 0..4 {
                g.descend();
                n += g.map.traps.len();
                doors += g.map.traps.iter().filter(|t| g.map.get(t.0 .0, t.0 .1) == Cell::Door).count();
                for (p, _) in &g.map.traps { assert!(matches!(g.map.get(p.0, p.1), Cell::Floor | Cell::Door) && *p != g.pos && g.altar != Some(*p) && !g.items.iter().any(|it| (it.x, it.y) == *p)); }
            }
        }
        assert!(n > 39 * 4 && doors > 39, "{n} traps, {doors} on doors");
    }

    #[test]
    fn a_hydra_grows_two_heads_for_each_you_cut_unless_you_burn_the_stump() {
        let fight = || {
            let mut g = on(&["###", "#.#", "#.#", "#.#", "###"], 1, 3);
            put(&mut g, Kind::Hydra, 1, 2);
            g.monsters[0].cd = 9999; // it holds still
            g
        };
        let cut = |g: &mut Crypt| { let n = g.monsters[0].heads; while g.monsters.first().is_some_and(|m| m.heads == n) { g.hit_monster(0, 3, Harm::Cut); } };
        let wait = |g: &mut Crypt, n| for _ in 0..n { g.update(&mut vec![]); };
        // steel alone: 3 heads, 2, 4, 3, 5 ... and never more than 7
        let mut g = fight();
        cut(&mut g);
        assert_eq!((g.monsters[0].heads, g.monsters[0].stumps), (2, 1));
        wait(&mut g, REGROW_FRAMES);
        assert_eq!((g.monsters[0].heads, g.monsters[0].stumps), (4, 0));
        for _ in 0..9 { cut(&mut g); wait(&mut g, REGROW_FRAMES); }
        assert_eq!(g.monsters[0].heads, 7);
        // even with its last head off it is not dead, and grows two
        let mut g = fight();
        for _ in 0..3 { cut(&mut g); }
        g.hit_monster(0, 99, Harm::Cut);
        assert_eq!((g.monsters.len(), g.monsters[0].heads), (1, 0));
        wait(&mut g, REGROW_FRAMES);
        assert_eq!(g.monsters[0].heads, 6);
        // fire on an open stump seals it
        let mut g = fight();
        cut(&mut g);
        g.hit_monster(0, 1, Harm::Magic(Element::Fire));
        g.monsters[0].burn = 0; // or it would lose more heads to the flames
        wait(&mut g, REGROW_FRAMES * 2);
        assert_eq!((g.monsters[0].heads, g.monsters[0].stumps), (2, 0));
        // and while it burns, no cut opens one
        let mut g = fight();
        g.hit_monster(0, 1, Harm::Magic(Element::Fire));
        for _ in 0..3 { cut(&mut g); }
        assert!(g.monsters.is_empty() && g.score > 0, "that is how to kill it");
        // its last head off, the stump burnt: dead
        let mut g = fight();
        for _ in 0..3 { cut(&mut g); }
        g.hit_monster(0, 1, Harm::Magic(Element::Fire));
        assert!(g.monsters.is_empty());
        // a wounded head heals by itself, unless it burns
        for (fire, heals) in [(false, true), (true, false)] {
            let mut g = fight();
            g.pos = (1, 3);
            (g.monsters[0].hp, g.monsters[0].burn) = (2, if fire { 100 } else { 0 });
            g.act(0);
            assert_eq!(g.monsters[0].hp > 2, heals);
        }
    }

    #[test]
    fn c_opens_and_shuts_doors() {
        let mut g = on(&["###", "#.#", "#+#", "#.#", "#.#", "###"], 1, 3);
        g.key(Key::Char(b'c'));
        assert!(g.map.open(1, 2) && g.clear_line((1, 1)), "open: you see past it");
        put(&mut g, Kind::Rat, 1, 2);
        g.key(Key::Char(b'c'));
        assert!(g.map.open(1, 2), "not with a rat in it");
        g.monsters.clear();
        g.dir = Dir::S;
        g.key(Key::Char(b'c'));
        assert!(!g.map.open(1, 2) && !g.clear_line((1, 1)), "shut behind your back");
    }

    #[test]
    fn a_step_or_the_sword_opens_a_door() {
        let mut g = on(&["###", "#.#", "#.#", "#+#", "#.#", "###"], 1, 4);
        put(&mut g, Kind::Rat, 1, 1);
        g.key(Key::Up);
        assert_eq!((g.pos, g.map.get(1, 3)), ((1, 4), Cell::Floor), "the first step opens it");
        for _ in 0..200 { g.update(&mut vec![]); }
        assert!(g.hp < 20, "out comes the rat");
        let mut g = on(&["###", "#.#", "#+#", "#.#", "###"], 1, 3);
        g.key(Key::Char(b' '));
        assert!(g.map.open(1, 2), "the sword opens it too");
        g.key(Key::Up);
        assert_eq!(g.pos, (1, 2));
    }

    #[test]
    fn the_sword_opens_a_secret_door() {
        let (mut prizes, mut guards) = (0, 0);
        for seed in 1..30 {
            let mut g = Crypt::new(60, 20, seed);
            let Some(door) = g.map.secrets.first().map(|s| s.doors[0]) else { continue };
            let dir = [Dir::N, Dir::E, Dir::S, Dir::W].into_iter().find(|d| g.map.open(door.0 - d.step().0, door.1 - d.step().1)).unwrap();
            (g.monsters, g.items) = (vec![], vec![]);
            (g.pos, g.dir) = ((door.0 - dir.step().0, door.1 - dir.step().1), dir);
            g.key(Key::Up);
            assert_eq!(g.pos, (door.0 - dir.step().0, door.1 - dir.step().1), "shut: you can't just walk in");
            g.key(Key::Char(b' '));
            assert!(g.map.open(door.0, door.1) && g.items.len() == 1);
            prizes += 1;
            guards += g.monsters.len();
            for _ in 0..3 { g.update(&mut vec![]); }
            g.monsters.clear();
            g.key(Key::Up);
            assert_eq!(g.pos, door);
        }
        assert!(prizes > 20 && (1..prizes).contains(&guards), "{guards} guards for {prizes} prizes");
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
        assert!(g.monsters[0].raised && g.hp == 20, "first it raises its sword");
        for _ in 0..20 { g.update(&mut vec![]); }
        assert!(g.hp < 20, "it hits us");
        assert_eq!(g.warn.map(|w| w.0), Some(Side::Behind));
    }

    #[test]
    fn walking_into_an_arrow_hurts() {
        let mut g = on(&["###", "#.#", "#.#", "#.#", "###"], 1, 3);
        g.missiles.push(Missile { x: 1, y: 2, d: (0, 1), dmg: 2, mine: false, harm: Harm::Pierce, brand: [false; 3], burst: false, web: false, cd: 1, range: FAR });
        g.key(Key::Up); // onto the arrow's square
        for _ in 0..4 { g.update(&mut vec![]); }
        assert_eq!(g.hp, 18);
        assert!(g.missiles.is_empty());
    }

    #[test]
    fn you_do_not_hide_the_trap_in_front_of_you() {
        for (w, h) in [(60, 20), (80, 24), (120, 40), (200, 60)] {
            for dir in [Dir::N, Dir::E, Dir::S, Dir::W] {
                let shot = |trap: bool| {
                    let mut g = on(&HALL, 5, 5);
                    g.dir = dir;
                    let (x, y) = dir.step();
                    if trap { g.map.traps.push(((5 + x, 5 + y), Trap::Spikes)); }
                    let mut scr = Screen::new(w, h);
                    g.draw(&mut scr, 0);
                    scr.text()
                };
                assert_ne!(shot(true), shot(false), "{w}x{h}: the chipped corners show");
            }
        }
    }

    #[test]
    fn hero_is_big() {
        // about 3/10 of the view's height, at any window size
        for h in [20, 32, 45, 60] {
            let n = hero_art(h).len() as f32 / (h - 2) as f32;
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

    /// Mashes keys at odd window sizes, including resizes mid-turn and with the map open.
    fn random_play(seed: u64) {
        let keys = [Key::Up, Key::Down, Key::Left, Key::Right, Key::Char(b'A'), Key::Char(b'D'), Key::Char(b' '), Key::Char(b'c'), Key::Char(b'\t'), Key::Char(b'm'), Key::Char(b'r'), Key::Char(b'>'), Key::Char(b'x'), Key::Char(b' '), Key::Char(b'\t')];
        let mut g = Crypt::new(60, 20, seed);
        while g.floor < seed as u32 * 2 { g.descend(); } // floors 2 to 10
        for name in ["crossbow", "staff of storms", "staff of hail", "war hammer", "halberd"] { g.take(Loot::Gear(Gear::named(name))); }
        let mut rng = Rng::new(seed);
        for t in 0..2000 {
            g.key(keys[rng.below(keys.len())]);
            if t % 50 == 0 { g.hp = MAX_HP; g.refill(); g.take(Loot::Potion(Potion::ALL[rng.below(6)])); g.take(Loot::Scroll(Scroll::ALL[rng.below(16)])); }
            if g.map.get(g.pos.0, g.pos.1) == Cell::Stairs { g.key(Key::Char(b'>')); }
            g.update(&mut vec![]);
            let (w, h) = [(60, 20), (61, 21), (200, 60), (97, 33)][t / 7 % 4];
            g.resize(w, h);
            let mut scr = Screen::new(w, h);
            g.draw(&mut scr, 0);
        }
    }

    // one test each, so they run side by side
    #[test]
    fn random_play_1() { random_play(1); }
    #[test]
    fn random_play_2() { random_play(2); }
    #[test]
    fn random_play_3() { random_play(3); }
    #[test]
    fn random_play_4() { random_play(4); }
    #[test]
    fn random_play_5() { random_play(5); }

    /// Casts a spell as strong as it comes.
    /// As strong as the wand, staff or scroll that holds it.
    fn cast(g: &mut Crypt, s: Spell) {
        let wand = BOWS.iter().find(|b| matches!(b.shot, Shot::Spell(q, ..) if q == s)).map(|b| b.dmg);
        let n = wand.unwrap_or_else(|| match s { Spell::Ward => Scroll::Ward.power(), Spell::FlameCloak => Scroll::FlameCloak.power(), Spell::IceWall => Scroll::IceWall.power() * 30, Spell::Blink => Scroll::Blink.power(), _ => Scroll::FrostNova.power() });
        assert!(g.magic(s, n), "{s:?}");
    }

    #[test]
    fn frozen_foes_stand_still_and_shatter() {
        let mut g = on(&["###", "#.#", "#.#", "#.#", "###"], 1, 3);
        put(&mut g, Kind::Troll, 1, 1);
        cast(&mut g, Spell::IceShard);
        for _ in 0..12 { g.update(&mut vec![]); }
        let m = &g.monsters[0];
        assert!(m.frozen > 0 && (m.x, m.y) != (1, 3));
        let (hp, at) = (m.hp, (m.x, m.y));
        for _ in 0..30 { g.update(&mut vec![]); }
        assert_eq!((g.monsters[0].x, g.monsters[0].y), at, "frozen");
        g.hit_monster(0, 3, Harm::Cut);
        assert_eq!(g.monsters[0].hp, hp - 6, "a double blow");
        assert_eq!(g.monsters[0].frozen, 0);
    }

    #[test]
    fn lightning_hits_all_in_line_and_bones_do_not_freeze() {
        let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "###"], 1, 4);
        for y in 1..=3 { put(&mut g, Kind::Dragon, 1, y); }
        cast(&mut g, Spell::Lightning);
        assert!(g.monsters.iter().all(|m| m.hp == m.max_hp - 5));
        g.monsters.clear();
        put(&mut g, Kind::Skeleton, 1, 2);
        let hp = g.monsters[0].hp;
        g.hit_monster(0, 9, Harm::Magic(Element::Frost));
        assert_eq!((g.monsters[0].hp, g.monsters[0].frozen), (hp, 0));
    }

    #[test]
    fn cold_slows_and_lightning_stuns_and_stops_magic() {
        let hall = ["###", "#.#", "#.#", "#.#", "#.#", "#.#", "###"];
        let cold = [false, true, false];
        // frames until a mage at your side hits you
        let wait = |slow: bool| {
            let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
            put(&mut g, Kind::Mage, 1, 1);
            g.monsters[0].hp = 99;
            if slow { g.blow((1, 1), 1, Harm::Crush, cold); assert!(g.monsters[0].frozen == 0 && g.monsters[0].slow == SLOW_FRAMES); }
            (1..200).find(|_| { g.update(&mut vec![]); g.hp < MAX_HP }).expect("it hits")
        };
        assert!(wait(true) > wait(false) * 3 / 2, "{} {}", wait(true), wait(false));
        // a shocked one stands still, then works no magic for a while, but fights on
        for kind in [Kind::Mage, Kind::Necromancer, Kind::Lich, Kind::Dragon] {
            let mut g = on(&hall, 1, 5);
            put(&mut g, kind, 1, 1);
            (g.monsters[0].hp, g.monsters[0].inhale, g.bones) = (99, Some((0, 1)), vec![(1, 2)]);
            g.hit_monster(0, 1, Harm::Magic(Element::Storm));
            assert!(g.monsters[0].stunned() && g.monsters[0].inhale.is_none());
            while g.monsters[0].stunned() { assert_eq!((g.monsters[0].x, g.monsters[0].y), (1, 1)); g.update(&mut vec![]); }
            assert!(!g.monsters[0].stunned() && g.monsters[0].silent());
            while g.monsters[0].silent() { g.update(&mut vec![]); assert!(g.missiles.is_empty() && g.monsters.len() == 1 && g.monsters[0].chant.is_none(), "{kind:?}"); }
            let left = g.monsters[0].shock;
            g.hit_monster(0, 1, Harm::Magic(Element::Storm));
            assert_eq!(g.monsters[0].shock, left, "not again at once");
        }
        // bones feel nothing of it
        let mut g = on(&hall, 1, 5);
        put(&mut g, Kind::Skeleton, 1, 4);
        g.blow((1, 4), 0, Harm::Crush, [false, true, true]);
        assert_eq!((g.monsters[0].slow, g.monsters[0].shock), (0, 0));
    }

    #[test]
    fn a_new_wall_of_fire_takes_the_place_of_the_old_one() {
        let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "###"], 1, 4);
        cast(&mut g, Spell::FireWall);
        for _ in 0..50 { g.update(&mut vec![]); }
        cast(&mut g, Spell::FireWall);
        assert!(g.zones.len() == 3 && g.zones.iter().all(|z| z.2 == 180));
    }

    #[test]
    fn ice_wall_blocks_and_blink_leaps_past() {
        let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "###"], 1, 4);
        cast(&mut g, Spell::IceWall);
        assert!(g.zone_at((1, 3), Zone::Ice));
        g.key(Key::Up);
        assert_eq!(g.pos, (1, 4), "you can't walk through it either");
        g.zones.clear();
        put(&mut g, Kind::Rat, 1, 3);
        cast(&mut g, Spell::Blink);
        assert_eq!(g.pos, (1, 1), "past the rat");
    }

    #[test]
    fn ward_and_cloak() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        put(&mut g, Kind::Rat, 1, 1);
        cast(&mut g, Spell::Ward);
        cast(&mut g, Spell::FlameCloak);
        for _ in 0..12 { g.update(&mut vec![]); }
        assert_eq!((g.hp, g.ward), (MAX_HP, 9));
        assert!(g.monsters.is_empty(), "burnt by the cloak");
    }

    #[test]
    fn stepping_away_dodges_a_raised_blow() {
        let mut g = on(&["#####", "#...#", "#...#", "#####"], 2, 2);
        put(&mut g, Kind::Troll, 2, 1);
        g.update(&mut vec![]);
        assert!(g.monsters[0].raised);
        g.key(Key::Char(b'A'));
        for _ in 0..25 { g.update(&mut vec![]); }
        assert_eq!(g.hp, MAX_HP);
    }

    #[test]
    fn a_freeze_does_not_hold_twice_in_a_row() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        put(&mut g, Kind::Dragon, 1, 1);
        g.hit_monster(0, 2, Harm::Magic(Element::Frost));
        g.hit_monster(0, 3, Harm::Cut); // shatters it
        g.hit_monster(0, 2, Harm::Magic(Element::Frost));
        assert_eq!(g.monsters[0].frozen, 0);
    }

    #[test]
    fn a_minotaur_charges_past_and_is_dazed() {
        let mut g = on(&["#####", "#...#", "#...#", "#...#", "#...#", "#####"], 2, 4);
        put(&mut g, Kind::Minotaur, 2, 1);
        g.update(&mut vec![]);
        assert!(g.monsters[0].charge.is_some());
        g.key(Key::Char(b'D')); // out of its way
        for _ in 0..35 { g.update(&mut vec![]); }
        assert_eq!((g.hp, g.monsters[0].y), (MAX_HP, 4), "it ran on to the wall");
        assert!(g.monsters[0].dazed > 0);
    }

    #[test]
    fn a_knight_can_be_struck_from_the_side() {
        let mut g = on(&["####", "#..#", "#..#", "####"], 1, 2);
        put(&mut g, Kind::Knight, 1, 1);
        g.monsters[0].faces = Some((0, 1));
        g.hit_monster(0, 0, Harm::Cut);
        assert!(g.blocks(0), "from the front");
        g.pos = (2, 1);
        assert!(!g.blocks(0), "from its side");
    }

    #[test]
    fn a_knight_blocks_until_it_strikes() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        put(&mut g, Kind::Knight, 1, 1);
        g.key(Key::Char(b' '));
        assert_eq!(g.monsters[0].hp, 10);
        g.update(&mut vec![]);
        assert!(g.monsters[0].raised);
        g.swing = 0;
        g.key(Key::Char(b' '));
        assert_eq!(g.monsters[0].hp, 8, "its mail still stops half of a cut");
    }

    #[test]
    fn a_mimic_waits_and_a_necromancer_raises_bones() {
        let mut g = on(&["#######", "#.....#", "#######"], 1, 1);
        put(&mut g, Kind::Mimic, 5, 1);
        for _ in 0..60 { g.update(&mut vec![]); }
        assert!(g.monsters[0].hiding && g.monsters[0].x == 5);
        g.pos = (4, 1);
        for _ in 0..12 { g.update(&mut vec![]); }
        assert!(!g.monsters[0].hiding);
        let mut g = on(&["#######", "#.....#", "#######"], 1, 1);
        put(&mut g, Kind::Rat, 3, 1);
        g.hit_monster(0, 9, Harm::Cut);
        assert_eq!(g.bones, [(3, 1)]);
        put(&mut g, Kind::Necromancer, 5, 1);
        g.update(&mut vec![]);
        assert!(g.monsters[0].chant.is_some());
        g.hit_monster(0, 1, Harm::Cut);
        assert!(g.monsters[0].chant.is_none(), "a blow breaks the chant");
        for _ in 0..130 { g.update(&mut vec![]); g.hp = 20; }
        assert!(g.monsters.iter().any(|m| m.undead) && g.bones.is_empty());
    }

    #[test]
    fn squads_fit_their_floor() {
        for seed in 1..30 {
            let mut g = Crypt::new(60, 20, seed);
            assert!(g.monsters.len() >= 3 && g.monsters.iter().all(|m| KINDS[..3].contains(&m.kind)), "only the first kinds on floor 1");
            while g.floor < 8 { g.descend(); }
            assert!(g.monsters.len() <= 24 && g.monsters.iter().all(|m| g.map.open(m.x, m.y) && (m.x, m.y) != g.pos));
        }
    }

    #[test]
    fn monsters_find_the_way_round_a_wall() {
        let mut g = on(&["#####", "#.#.#", "#.#.#", "#...#", "#####"], 1, 1);
        put(&mut g, Kind::Skeleton, 3, 1);
        for _ in 0..90 { g.update(&mut vec![]); }
        assert_eq!((g.monsters[0].x, g.monsters[0].y), (1, 2), "round the corner and next to you");
    }

    #[test]
    fn every_floor_has_a_treasure_and_waiting_brings_hunters() {
        let mut g = Crypt::new(60, 20, 3);
        assert!(g.items.iter().any(|it| matches!(it.loot, Loot::Gear(g) if g.known && g.shots().is_some())));
        let n = g.monsters.len();
        for _ in 0..HUNT_AFTER { g.update(&mut vec![]); g.hp = 20; }
        assert!(g.monsters.len() > n && g.monsters.last().unwrap().hunts);
        g.descend();
        assert!(g.items.iter().any(|it| matches!(it.loot, Loot::Heart)));
    }

    #[test]
    fn the_lich_seals_the_stairs_until_it_falls() {
        let mut g = Crypt::new(60, 20, 5);
        while g.floor < LICH_FLOOR { g.descend(); }
        g.pos = g.stairs.unwrap();
        g.key(Key::Char(b'>'));
        assert_eq!(g.floor, LICH_FLOOR, "sealed");
        for _ in 0..600 { g.update(&mut vec![]); g.hp = 20; } // it fights without a panic
        let i = g.monsters.iter().position(|m| m.kind == Kind::Lich).unwrap();
        g.hit_monster(i, 999, Harm::Cut);
        for _ in 0..END_FRAMES { g.key(Key::Char(b' ')); g.update(&mut vec![]); }
        assert!(g.won && g.show_end);
        g.key(Key::Char(b'>'));
        g.pos = g.stairs.unwrap();
        g.key(Key::Char(b'>'));
        assert_eq!(g.floor, LICH_FLOOR + 1);
    }

    #[test]
    fn a_shrine_fills_your_ammo_and_magic_for_gold() {
        let mut g = on(&HALL, 5, 7);
        (g.altar, g.gold) = (Some((5, 7)), 60);
        g.gear[RANGED].push(Gear { charge: 0, ..Gear::named("wand of fire") });
        g.arrive();
        assert!(g.msg.0.contains("$25"));
        g.key(Key::Char(b'>'));
        assert_eq!((g.gold, g.ammo, g.gear[RANGED][1].shots()), (35, [30, 0, 0], Some((6, 6))));
        g.key(Key::Char(b'>'));
        assert!(g.gold == 35 && g.msg.0.contains("are full"));
        (g.gold, g.ammo[0]) = (9, 0);
        g.key(Key::Char(b'>'));
        assert!(g.ammo[0] == 0 && g.msg.0.contains("wants $25"));
    }

    #[test]
    fn a_slime_falls_in_two_unless_burnt() {
        for (by, left) in [(Harm::Cut, 2), (Harm::Magic(Element::Fire), 0)] {
            let mut g = on(&["####", "#..#", "#..#", "####"], 1, 2);
            put(&mut g, Kind::Slime, 1, 1);
            g.hit_monster(0, 20, by);
            assert_eq!(g.monsters.iter().filter(|m| m.kind == Kind::Slimelet).count(), left);
        }
    }

    #[test]
    fn a_web_holds_you_until_you_burn_it() {
        let mut g = on(&["###", "#.#", "#.#", "#.#", "###"], 1, 3);
        g.missiles.push(Missile { x: 1, y: 2, d: (0, 1), dmg: 0, mine: false, harm: Harm::Pierce, brand: [false; 3], burst: false, web: true, cd: 0, range: FAR });
        g.update(&mut vec![]);
        g.key(Key::Up);
        assert_eq!((g.pos, g.hp), ((1, 3), MAX_HP), "held, not hurt");
        cast(&mut g, Spell::Firebolt);
        g.key(Key::Up);
        assert_eq!(g.pos, (1, 2));
    }

    /// How good the bot thinks a thing is; 0 = no use now.
    fn worth(g: &Crypt, q: &Gear) -> f32 {
        let plus = ELEMENTS.into_iter().filter(|&e| q.has(e)).map(|e| brand_dmg(e) as f32).sum::<f32>() + if q.known { q.plus } else { 0 } as f32;
        match q.sort {
            ARMOR => SUITS[q.kind].guard as f32 + plus + 5.0 + q.resists.iter().filter(|&&r| r).count() as f32,
            MELEE => {
                // by how well it hurts the foes of this floor
                let fit = g.monsters.iter().map(|m| m.takes(BLADES[q.kind].harm)).sum::<f32>() / g.monsters.len().max(1) as f32;
                (BLADES[q.kind].dmg as f32 + plus) / BLADES[q.kind].speed as f32 * if g.monsters.is_empty() { 1.0 } else { fit }
            }
            _ => match BOWS[q.kind].shot {
                Shot::Ammo(a, _) if g.ammo[a as usize] > 0 => (BOWS[q.kind].dmg as f32 + plus) / BOWS[q.kind].speed as f32,
                Shot::Spell(s, _, each) if q.charge >= each && !matches!(s, Spell::Steam | Spell::FireWall) => (BOWS[q.kind].dmg as f32 + plus) / BOWS[q.kind].speed as f32,
                _ => 0.0,
            },
        }
    }

    /// The potion that the bot wants on its blade: for a strong foe close by that it hurts.
    fn coats(g: &Crypt) -> Option<usize> {
        let m = g.monsters.iter().find(|m| (m.x - g.pos.0).abs() + (m.y - g.pos.1).abs() <= 3 && matches!(m.kind, Kind::Hydra | Kind::Knight | Kind::Minotaur | Kind::Troll | Kind::Wraith | Kind::Dragon | Kind::Lich))?;
        g.potions.iter().position(|p| p.thrown().is_some_and(|(e, _)| !g.worn(MELEE).has(e) && if m.kind == Kind::Hydra { e == Element::Fire } else { m.takes(Harm::Magic(e)) >= 1.0 }))
    }

    /// The tab and slot of what the bot wants to use from its pack.
    fn wish(g: &Crypt) -> Option<(usize, usize)> {
        let potion = |p: Potion| g.potions.iter().position(|&q| q == p).map(|k| (POTIONS, k));
        let scroll = |s: Scroll| g.scrolls.iter().position(|&q| q == s).map(|k| (SCROLLS, k));
        let far = |m: &Monster| (m.x - g.pos.0).abs() + (m.y - g.pos.1).abs();
        let calm = !g.monsters.iter().any(|m| !m.hiding && far(m) <= 2);
        if g.hp * 2 < g.max_hp { if let Some(w) = potion(Potion::Healing) { return Some(w); } }
        if !calm && g.hp * 2 < g.max_hp && g.bubble == 0 && g.ward == 0 {
            if let Some(w) = [Scroll::Bubble, Scroll::Ward, Scroll::FlameCloak, Scroll::FrostNova].into_iter().find_map(scroll) { return Some(w); }
        }
        if g.hp * 3 < g.max_hp && !calm && g.stairs.is_some() { if let Some(w) = scroll(Scroll::Escape) { return Some(w); } }
        let big = g.monsters.iter().find(|m| matches!(m.kind, Kind::Dragon | Kind::Lich) && far(m) <= 4 || m.kind == Kind::Hydra && far(m) <= 1 && m.burn == 0);
        if let Some(m) = big.filter(|_| g.throwing.is_none() && !g.worn(RANGED).cursed) {
            let of = |p: Potion| m.kind != Kind::Dragon || p.thrown().is_some_and(|t| t.0 != m.element);
            let throw = if m.kind == Kind::Hydra { vec![Potion::Fire] } else { vec![Potion::Lightning, Potion::Fire, Potion::Freeze] };
            if let Some(w) = throw.into_iter().filter(|&p| of(p)).find_map(potion) { return Some(w); }
            if let Some(w) = potion(Potion::Might).filter(|_| g.might == 0) { return Some(w); }
        }
        if !calm { return None; }
        if g.gear.iter().any(|v| v[0].plus < 3) { if let Some(w) = scroll(Scroll::Upgrade) { return Some(w); } }
        if g.gear.iter().flatten().any(|q| !q.known) { if let Some(w) = scroll(Scroll::Truth) { return Some(w); } }
        if g.gear.iter().flatten().any(|q| q.known && q.cursed) { if let Some(w) = scroll(Scroll::Cleansing) { return Some(w); } }
        if g.extra < 4 { if let Some(w) = scroll(Scroll::Strength) { return Some(w); } }
        if let Some(w) = scroll(Scroll::Mapping) { return Some(w); }
        for (e, s) in [Scroll::ResistFire, Scroll::ResistFreeze, Scroll::ResistShock].into_iter().enumerate() { if !g.worn(ARMOR).resists[e] { if let Some(w) = scroll(s) { return Some(w); } } }
        for sort in 0..3 {
            if g.gear[sort][0].cursed { continue; }
            let now = worth(g, &g.gear[sort][0]);
            if let Some(k) = (1..g.gear[sort].len()).find(|&k| worth(g, &g.gear[sort][k]) > now + 0.01) { return Some((sort, k)); }
        }
        None
    }

    /// One key from a plain but not foolish player: fights what is near, shoots at what is in
    /// line, steps out of raised blows, uses what it finds, takes loot, then the stairs.
    fn bot(g: &Crypt) -> Option<Key> {
        const DIRS: [Dir; 4] = [Dir::N, Dir::E, Dir::S, Dir::W];
        if g.show_end { return Some(Key::Char(b'>')); }
        if g.show_pack {
            let pour = coats(g).filter(|_| g.upgrading.is_none());
            let to = if let Some(Loot::Potion(_)) = g.upgrading { Some((MELEE, 0)) } else if pour.is_some() { pour.map(|k| (POTIONS, k)) } else if g.upgrading.is_some() { (0..3).map(|k| [MELEE, ARMOR, RANGED][k]).find(|&t| g.gear[t][0].plus < 3).map(|t| (t, 0)) } else { wish(g) };
            let Some((tab, row)) = to else { return Some(Key::Char(b'r')) };
            return Some(if g.tab != tab { Key::Right } else if g.row < row { Key::Down } else if g.row > row { Key::Up } else { Key::Char(if pour.is_some() { b'c' } else { b' ' }) });
        }
        if g.step_cd > 0 || g.turn.abs() > 0.15 { return None; }
        let face = |d: Dir| if g.dir.right() == d { Key::Right } else { Key::Left };
        let go = |d: Dir| if d == g.dir { Key::Up } else if d == g.dir.left() { Key::Char(b'A') } else if d == g.dir.right() { Key::Char(b'D') } else { Key::Down };
        let next = |d: Dir| (g.pos.0 + d.step().0, g.pos.1 + d.step().1);
        let free = |p: (i32, i32)| (g.map.open(p.0, p.1) || g.map.get(p.0, p.1) == Cell::Door) && g.monster_at(p.0, p.1).is_none() && !g.zone_at(p, Zone::Fire);
        let near: Vec<&Monster> = g.monsters.iter().filter(|m| !m.hiding && (m.x - g.pos.0).abs() + (m.y - g.pos.1).abs() == 1).collect();
        // sidestep what is about to land
        if g.stuck == 0 && near.iter().any(|m| m.raised && m.cd < 8 && m.dmg > 2 && m.kind != Kind::Knight) {
            if let Some(&d) = DIRS.iter().find(|&&d| free(next(d)) && !near.iter().any(|m| (m.x, m.y) == next(d))) { return Some(go(d)); }
        }
        if wish(g).is_some() || coats(g).is_some() { return Some(Key::Char(b'r')); }
        let loaded = g.throwing.is_some() || worth(g, &g.worn(RANGED)) > 0.0;
        let of = match g.throwing.and_then(Potion::thrown) { Some(t) => Some(t.0), None => if let Shot::Spell(s, ..) = BOWS[g.worn(RANGED).kind].shot { Some(s.element()) } else { None } };
        let works = |m: &Monster| loaded && of.is_none_or(|e| m.takes(Harm::Magic(e)) > 0.0);
        // a hydra when you have no fire: run
        let near: Vec<&Monster> = near.into_iter().filter(|m| m.kind != Kind::Hydra || m.burn > 0 || g.worn(MELEE).has(Element::Fire) || of == Some(Element::Fire) && loaded || g.stuck > 0).collect();
        if let Some(m) = near.iter().find(|m| (m.x, m.y) == next(g.dir)) {
            let weak = m.takes(BLADES[g.worn(MELEE).kind].harm) < if of.is_some() { 1.0 } else { 0.5 } || (m.kind == Kind::Hydra && m.burn == 0 && of == Some(Element::Fire));
            if weak && works(m) && g.shoot_cd == 0 { return Some(Key::Char(b'\t')); }
            return (g.swing == 0).then_some(Key::Char(b' '));
        }
        if let Some(m) = near.first() { return DIRS.into_iter().find(|&d| next(d) == (m.x, m.y)).map(face); }
        // something in line: shoot
        let range = if g.throwing.is_some() { 5 } else { BOWS[g.worn(RANGED).kind].range as i32 };
        let line = |m: &&Monster| !m.hiding && (m.x == g.pos.0 || m.y == g.pos.1) && (m.x - g.pos.0).abs() + (m.y - g.pos.1).abs() <= range && g.clear_line((m.x, m.y)) && works(m) && (m.kind != Kind::Hydra || of == Some(Element::Fire));
        if let Some(m) = g.monsters.iter().find(line) {
            let d = DIRS.into_iter().find(|d| d.step() == ((m.x - g.pos.0).signum(), (m.y - g.pos.1).signum()))?;
            if d != g.dir { return Some(face(d)); }
            return (g.shoot_cd == 0).then_some(Key::Char(b'\t'));
        }
        // then loot, shrine, stairs
        let low = g.ammo[0] < 10 && g.gold >= g.price() && g.gear[RANGED].iter().any(|q| matches!(BOWS[q.kind].shot, Shot::Ammo(Ammo::Arrows, _)));
        if g.altar == Some(g.pos) && low { return Some(Key::Char(b'>')); }
        let lich = g.monsters.iter().find(|m| m.kind == Kind::Lich).map(|m| (m.x, m.y));
        let from = g.map.steps_to(g.pos, true);
        let steps = |p: &(i32, i32)| from[(p.1 * g.map.w + p.0) as usize];
        let takes = |it: &&Item| (it.x, it.y) != g.pos && match it.loot {
            Loot::Gear(q) => g.room(q.sort) && !g.gear[q.sort].contains(&q) && (q.sort == RANGED || worth(g, &q) > worth(g, &g.worn(q.sort))),
            Loot::Potion(_) => g.room(POTIONS), Loot::Scroll(_) => g.room(SCROLLS), Loot::Ammo(a, _) => g.ammo[a as usize] < a.most(), _ => true };
        let want = g.items.iter().filter(takes).map(|it| (it.x, it.y)).chain(g.altar.filter(|_| low)).filter(|p| steps(p) < 999).min_by_key(steps);
        let to = want.filter(|_| g.stay < HUNT_AFTER * 2).or(lich).or(g.stairs)?;
        if to == g.pos { return Some(Key::Char(b'>')); }
        let back = g.map.steps_to(to, true);
        let d = DIRS.into_iter().filter(|&d| free(next(d))).min_by_key(|&d| { let p = next(d); back[(p.1 * g.map.w + p.0) as usize] })?;
        Some(if d == g.dir { Key::Up } else if d == g.dir.right().right() { Key::Right } else { face(d) })
    }

    /// How far the bot gets: cargo test crypt_balance -- --ignored --nocapture
    #[test]
    #[ignore = "a tool for tuning, not a check"]
    fn crypt_balance() {
        let n = std::env::var("CRYPT_RUNS").map_or(80, |n| n.parse().unwrap());
        let runs: Vec<_> = (1..=n).map(|k| 2 * k + 1).map(|seed| std::thread::spawn(move || {
            let mut g = Crypt::new(80, 24, seed);
            let (mut lost, mut deaths) = (vec![0; 40], String::new());
            for _ in 0..90_000 {
                if g.hp <= 0 || g.floor > 12 { break; }
                let near = |g: &Crypt| g.monsters.iter().filter(|m| !m.hiding).min_by_key(|m| (m.x - g.pos.0).abs() + (m.y - g.pos.1).abs()).map(|m| m.kind);
                let (hp, by) = (g.hp, near(&g));
                if let Some(k) = bot(&g) { g.key(k); }
                g.update(&mut vec![]);
                if g.hp < hp { if let Some(k) = by { lost[k as usize] += hp - g.hp; } }
                if g.hp <= 0 { deaths = format!("{:?}", by); }
            }
            (g.floor, g.won, g.tick, g.max_hp, g.ammo, [0, 1, 2].map(|k| g.worn(k).full_name()), deaths, lost)
        })).collect();
        let mut out: Vec<_> = runs.into_iter().map(|r| r.join().unwrap()).collect();
        out.sort_by_key(|r| r.0);
        let floors: Vec<u32> = out.iter().map(|r| r.0).collect();
        println!("floors {floors:?}\nwon {}", out.iter().filter(|r| r.1).count());
        let mut deaths = std::collections::BTreeMap::new();
        for r in &out { *deaths.entry(r.6.clone()).or_insert(0) += 1; }
        println!("killed by {deaths:?}");
        let all = KINDS.into_iter().chain([Kind::Slimelet, Kind::Mimic, Kind::Dragon, Kind::Lich]);
        println!("health lost near {:?}", all.map(|k| (k, out.iter().map(|r| r.7[k as usize]).sum::<i32>())).collect::<Vec<_>>());
        for r in out.iter().step_by(n as usize / 5) { println!("floor {} won {} minutes {:.1} hp {} ammo {:?} {:?}", r.0, r.1, r.2 as f32 / 1800.0, r.3, r.4, r.5); }
    }

    #[test]
    #[ignore]
    fn crypt_gallery() {
        let out = std::env::var("CRYPT_GALLERY").expect("set CRYPT_GALLERY to a folder");
        for (name, g) in scenes() {
            for (w, h) in [(60, 20), (80, 24), (120, 40), (200, 60)] {
                let mut scr = Screen::new(w, h);
                g.draw(&mut scr, 0);
                std::fs::write(format!("{out}/{name}_{w}.ans"), scr.render(256)).unwrap();
                std::fs::write(format!("{out}/{name}_{w}.txt"), scr.text()).unwrap();
            }
        }
    }

    pub const HALL: [&str; 9] = ["###########", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "###########"];

    fn scenes() -> Vec<(String, Crypt)> {
        let mut v = vec![];
        v.push(("corridor".to_string(), on(&["#######", "###.###", "###.###", "###...#", "###.###", "#...###", "###.###", "###.###", "#######"], 3, 7)));
        v.push(("room".to_string(), on(&["#########", "#.......#", "#.......#", "#...>...#", "#.......#", "#.......#", "####.####", "#########"], 4, 5)));
        for n in 1..=9 {
            let mut g = on(&["#######", "###.###", "###.###", "#.....#", "#...###", "#...###", "#######"], 3, 4);
            g.dir = Dir::N;
            g.key(Key::Right);
            for _ in 0..n { g.update(&mut vec![]); }
            v.push((format!("turn{n}"), g));
        }
        v.push(("deadend".to_string(), on(&["#####", "##.##", "##.##", "#####"], 2, 2)));
        for kind in KINDS.into_iter().chain([Kind::Mimic, Kind::Dragon, Kind::Lich]) {
            let mut g = on(&HALL, 5, 7);
            for (x, y) in [(5, 6), (7, 5), (3, 4), (6, 3)] { put(&mut g, kind, x, y); }
            if kind == Kind::Spider { g.stuck = 60; }
            if kind == Kind::Mimic { for m in &mut g.monsters[..2] { m.hiding = false; } }
            if kind == Kind::Necromancer { g.bones = vec![(4, 5), (6, 6), (7, 6)]; g.monsters[0].chant = Some((6, 6)); }
            if kind == Kind::Knight { g.monsters[0].raised = true; }
            if kind == Kind::Minotaur { g.monsters[0].dazed = 9; }
            v.push((format!("m_{kind:?}").to_lowercase(), g));
        }
        for level in [3, 5, 7, 9] {
            let mut g = on(&["#######", "###.###", "#.....#", "#...###", "#...###", "###.###", "#######"], 3, 5);
            g.floor = level;
            g.map.hang((3, 3), (1, 0));
            v.push((format!("floor{level}"), g));
        }
        let mut g = on(&HALL, 5, 7);
        g.missiles.push(Missile { x: 6, y: 4, d: (0, -1), dmg: 1, mine: true, harm: Harm::Magic(Element::Fire), brand: [false; 3], burst: false, web: false, cd: 0, range: FAR });
        v.push(("fireball".into(), g));
        for s in [Spell::Firebolt, Spell::IceShard, Spell::Lightning, Spell::Steam, Spell::Fireburst, Spell::Hail, Spell::ChainStorm, Spell::FireWall, Spell::Ward, Spell::FlameCloak, Spell::IceWall, Spell::Blink, Spell::FrostNova] {
            let mut g = on(&HALL, 5, 7);
            for (k, x, y) in [(Kind::Skeleton, 5, 5), (Kind::Troll, 6, 4), (Kind::Archer, 4, 4)] { put(&mut g, k, x, y); g.monsters.last_mut().unwrap().cd = 99; }
            cast(&mut g, s);
            for _ in 0..7 { g.update(&mut vec![]); }
            v.push((format!("s_{s:?}").to_lowercase(), g));
        }
        for n in 1..=5 {
            let mut g = on(&HALL, 5, 7);
            put(&mut g, Kind::Troll, 5, 6);
            g.monsters[0].cd = 99;
            g.key(Key::Char(b' '));
            for _ in 1..n { g.update(&mut vec![]); }
            v.push((format!("swing{n}"), g));
        }
        for kind in [Kind::Skeleton, Kind::Troll, Kind::Knight, Kind::Dragon, Kind::Rat, Kind::Ghost, Kind::Spider, Kind::Minotaur] {
            let mut g = on(&HALL, 5, 7);
            for (x, y) in [(5, 6), (7, 5), (3, 4)] { put(&mut g, kind, x, y); g.monsters.last_mut().unwrap().raised = true; }
            if kind == Kind::Dragon { for m in &mut g.monsters { (m.raised, m.inhale, m.breath) = (false, Some((0, 1)), 9); } }
            v.push((format!("up_{kind:?}").to_lowercase(), g));
        }
        // what you meet when you walk into a room on some floors
        for floor in [2, 4, 6, 8] {
            let mut g = on(&HALL, 5, 7);
            g.floor = floor;
            g.populate();
            for m in &mut g.monsters { m.cd = 99; }
            v.push((format!("squads{floor}"), g));
        }
        let mut g = on(&HALL, 5, 7);
        g.altar = Some((5, 5));
        v.push(("altar".into(), g));
        let mut g = on(&HALL, 5, 7);
        (g.won, g.show_end) = (true, true);
        v.push(("end".into(), g));
        for (n, kind) in [(4, Kind::Troll), (8, Kind::Troll), (8, Kind::Skeleton)] {
            let mut g = on(&HALL, 5, 7);
            put(&mut g, kind, 5, 6);
            g.hit_monster(0, 99, Harm::Cut);
            for _ in 0..n { g.update(&mut vec![]); }
            v.push((format!("dying{n}_{kind:?}").to_lowercase(), g));
        }
        // stairs ahead; walls with all sorts on them; and coming down
        let mut g = on(&["#########", "#.......#", "#.......#", "#...>...#", "#.......#", "#.......#", "#########"], 4, 5);
        g.stairs = Some((4, 3));
        v.push(("stairs".into(), g));
        for (k, floor) in [1, 4, 6].into_iter().enumerate() { let mut g = on(&HALL, 3 + 2 * k as i32, 4); g.floor = floor; v.push((format!("decor{floor}"), g)); }
        let mut g = on(&HALL, 5, 5);
        g.fade = FADE_FRAMES / 2;
        v.push(("fade".into(), g));
        // the ice and storm dragons: at rest, about to breathe, and the breath on its way
        for (n, element) in (0..3).flat_map(|n| [(n, Element::Frost), (n, Element::Storm)]) {
            let mut g = on(&HALL, 5, 7);
            put(&mut g, Kind::Dragon, 5, if n == 0 { 6 } else { 4 });
            (g.monsters[0].element, g.monsters[0].cd) = (element, 99);
            if n > 0 { (g.monsters[0].inhale, g.monsters[0].breath) = (Some((0, 1)), 9); }
            if n == 2 { g.monsters[0].cd = 1; for _ in 0..if element == Element::Storm { 3 } else { 7 } { g.update(&mut vec![]); } }
            v.push((format!("{}{n}", element.look().0), g));
        }
        // hydras with more and more heads, and one with an open stump
        for (n, heads, stumps) in [(0, 1, 0), (1, 2, 1), (2, 5, 0), (3, 7, 0), (4, 0, 1)] {
            let mut g = on(&HALL, 5, 7);
            for (x, y) in [(5, 6), (7, 4)] { put(&mut g, Kind::Hydra, x, y); let m = g.monsters.last_mut().unwrap(); (m.heads, m.stumps, m.regrow) = (heads, stumps, 9); }
            v.push((format!("hydra{n}"), g));
        }
        // doors: ahead, from farther off, beside you, open ahead, in the doorway, and rigged; then open ones
        // from farther off, from the other side, from aside, at your left, at your right, and with a monster in it
        for (n, (x, y)) in [(5, 4), (5, 6), (9, 5), (5, 4), (5, 3), (5, 4), (5, 6), (5, 2), (4, 5), (5, 3), (5, 3), (5, 5)].into_iter().enumerate() {
            let mut g = on(&["###########", "#.........#", "#.........#", "#####+#####", "#.........#", "#.........+", "#.........#", "#.........#", "###########"], x, y);
            put(&mut g, Kind::Troll, 6, 1);
            g.monsters[0].cd = 999;
            if n == 3 || n == 4 || n > 5 { g.map.open_door((5, 3)); }
            g.dir = match n { 7 => Dir::S, 9 => Dir::W, 10 => Dir::E, _ => Dir::N };
            if n == 11 { (g.monsters[0].x, g.monsters[0].y) = (5, 3); }
            if n == 5 { g.map.traps.push(((5, 3), Trap::Spikes)); }
            v.push((format!("door{n}"), g));
        }
        // traps: one and two steps ahead, in a corridor by a torch, and spikes going off
        for (n, y) in [(0, 6), (1, 7), (2, 6), (3, 7)] {
            let mut g = on(&HALL, 5, y);
            if n == 2 { g = on(&["#######", "###.###", "###.###", "###.###", "###.###", "###.###", "###.###", "###.###", "#######"], 3, 6); g.map.hang((3, 4), (1, 0)); }
            g.map.traps.push(((if n == 2 { 3 } else { 5 }, if n == 3 { 6 } else { 5 }), Trap::Spikes));
            if n == 3 { g.key(Key::Up); for _ in 0..5 { g.update(&mut vec![]); } }
            v.push((format!("trap{n}"), g));
        }
        // scrolls and gear on the floor; the pack; foes seen through walls, on the map too; the bubble
        for n in 0..5 {
            let mut g = on(&["###########", "#.........#", "#.........#", "###########", "#.........#", "#.........#", "#.........#", "#.........#", "###########"], 5, 7);
            let some = |name: &str, plus: i32| Gear { plus, cursed: plus < 0, ..Gear::named(name) };
            match n {
                0 => for (x, y, loot) in [(4, 5, Loot::Gear(some("long sword", 1))), (5, 5, Loot::Scroll(Scroll::Truth)), (6, 5, Loot::Gear(some("chain mail", 1))), (3, 4, Loot::Ammo(Ammo::Arrows, 5)), (4, 4, Loot::Scroll(Scroll::Truth)), (6, 4, Loot::Gear(some("mace", 1))), (7, 4, Loot::Ammo(Ammo::Stones, 5))] { g.items.push(Item { x, y, loot }); },
                1 => for (x, y, name) in [(4, 5, "short bow"), (5, 5, "mace"), (6, 5, "spear"), (3, 4, "wand of fire"), (4, 4, "wand of frost"), (6, 4, "staff of storms"), (7, 4, "wand of steam")] { g.items.push(Item { x, y, loot: Loot::Gear(some(name, 0)) }); },
                2 | 3 => {
                    (g.sight, g.show_map) = (700, n == 3);
                    put(&mut g, Kind::Troll, 4, 2);
                    put(&mut g, Kind::Skeleton, 6, 2);
                    put(&mut g, Kind::Rat, 7, 5);
                }
                _ => { (g.bubble, g.gear[MELEE][0].plus) = (140, 1); put(&mut g, Kind::Troll, 5, 6); }
            }
            g.look();
            v.push((format!("scroll{n}"), g));
        }
        // a secret door ahead, one on your left, and the first one as it falls
        for (n, (x, y), dir) in [(0, (5, 1), Dir::N), (1, (5, 2), Dir::N), (2, (1, 4), Dir::N), (3, (5, 1), Dir::N), (4, (5, 1), Dir::N)] {
            let mut g = on(&["###########", "###########", "###########", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "###########"], x, y + 2);
            let door = if n == 2 { (0, 6) } else { (5, 2) };
            g.dir = dir;
            g.map.secrets = vec![map::Secret { room: vec![(5, 1), (4, 1)], way: vec![door], doors: vec![door] }];
            if n > 2 { g.key(Key::Char(b' ')); for _ in 0..if n == 3 { 3 } else { 40 } { g.update(&mut vec![]); } }
            v.push((format!("secret{n}"), g));
        }
        // the pack, tab by tab, full and with the most slots
        for n in 0..7 {
            let mut g = Crypt::new(60, 20, 7);
            for name in ["chain mail", "plate armor", "mace", "halberd", "great sword", "crossbow", "wand of lightning", "staff of storms"] { let q = Gear::named(name); g.take(Loot::Gear(if q.kind % 2 == 1 { q } else { q.rolled(&mut dice(5), 9) })); }
            for p in Potion::ALL { g.take(Loot::Potion(p)); }
            for s in Scroll::ALL { g.take(Loot::Scroll(s)); }
            g.gear[RANGED][1] = Gear { plus: -2, cursed: true, ..g.gear[RANGED][1] };
            g.gear[ARMOR][0].resists = [true, false, true];
            (g.gear[MELEE][1].coats, g.gear[MELEE][3].coats, g.gear[RANGED][0].coats) = ([0, 900, 0], [1800, 600, 900], [500, 0, 0]);
            g.open_pack();
            g.tab = n.min(5) % 5;
            if n == 4 { g.extra = 4; for s in Scroll::ALL { g.take(Loot::Scroll(s)); } g.msg.1 = 0; }
            if n == 5 { (g.tab, g.upgrading) = (MELEE, Some(Loot::Scroll(Scroll::Upgrade))); }
            if n == 6 { (g.tab, g.row) = (POTIONS, 4); g.pack_key(Key::Char(b' ')); }
            v.push((format!("pack{n}"), g));
        }
        // shooting: a bow, a wand, a thrown potion; and holding a mace, a spear
        for n in 0..6 {
            let mut g = on(&HALL, 5, 7);
            put(&mut g, Kind::Skeleton, 5, 4);
            g.monsters[0].cd = 99;
            if n == 1 { g.gear[RANGED][0] = Gear::named("wand of fire"); }
            if n == 2 { (g.potions, g.throwing) = (vec![Potion::Lightning; 2], Some(Potion::Lightning)); }
            if n > 2 { g.gear[MELEE][0] = Gear::named(["mace", "halberd", "long sword"][n - 3]); } else { g.key(Key::Char(b'\t')); }
            if n == 5 { g.gear[RANGED][0].coats = [500, 0, 0]; g.shoot_cd = 0; g.missiles.clear(); g.key(Key::Char(b'\t')); }
            if n > 2 { g.gear[MELEE][0].coats = [[0, 1290, 0], [0, 400, 1700], [1290, 400, 1700]][n - 3]; g.monsters[0] = Monster { slow: 60, shock: [0, SHOCKED, SHOCKED - 40][n - 3], ..Monster::new(Kind::Mage, 5, 4, 1) }; g.monsters[0].cd = 99; }
            for _ in 0..3 { g.update(&mut vec![]); }
            v.push((format!("shoot{n}"), g));
        }
        let mut g = Crypt::new(60, 20, 7);
        g.map.seen.iter_mut().for_each(|s| *s = true);
        g.show_map = true;
        v.push(("map".into(), g));
        for (name, kind) in [("windup", Kind::Troll), ("strike", Kind::Skeleton)] {
            let mut g = on(&HALL, 5, 7);
            put(&mut g, kind, 5, 6);
            g.update(&mut vec![]);
            if name == "strike" { for _ in 0..15 { g.update(&mut vec![]); } g.hurt = 0; }
            g.msg = ("a potion of healing: r opens your pack".into(), 50);
            v.push((name.to_string(), g));
        }
        let mut g = on(&HALL, 5, 7);
        g.items.push(Item { x: 4, y: 6, loot: Loot::Potion(Potion::Healing) });
        g.items.push(Item { x: 6, y: 6, loot: Loot::Potion(Potion::Fire) });
        g.items.push(Item { x: 3, y: 5, loot: Loot::Heart });
        g.items.push(Item { x: 6, y: 4, loot: Loot::Potion(Potion::Freeze) });
        g.items.push(Item { x: 7, y: 5, loot: Loot::Gold(5) });
        v.push(("loot".into(), g));
        for (name, g) in &mut v {
            g.tick = 5;
            if name.starts_with("m_") || name.starts_with("s_") || name == "room" { for x in [2, 8] { g.map.hang((x, 1), (0, -1)); } }
            if name == "corridor" { g.map.hang((3, 5), (1, 0)); g.map.hang((3, 2), (-1, 0)); }
        }
        v
    }

    #[test]
    fn the_weakness_table_has_a_good_row_for_each_monster() {
        let rows: Vec<_> = WEAKNESS.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(rows.len(), 20);
        for l in rows { assert!(l.len() == 19 && l[13..].chars().all(|c| ".+-0".contains(c)), "{l}"); }
        for k in KINDS.into_iter().chain([Kind::Slimelet, Kind::Mimic, Kind::Lich]) { Monster::new(k, 1, 1, 1).takes(Harm::Cut); }
        let m = Monster::new(Kind::Mage, 1, 1, 1);
        let by = [Harm::Cut, Harm::Crush, Harm::Pierce, Harm::Magic(Element::Fire), Harm::Magic(Element::Frost), Harm::Magic(Element::Storm)];
        assert_eq!(by.map(|h| m.takes(h)), [2.0, 1.0, 2.0, 0.5, 0.5, 2.0], "the columns are in this order");
    }

    #[test]
    fn no_guarded_treasure_without_stairs_or_room() {
        for (rows, x, y) in [(&HALL[..], 5, 7), (&["####", "#.>#", "####"], 1, 1)] {
            let mut g = on(rows, x, y);
            g.populate();
            assert!(!g.items.iter().any(|i| matches!(i.loot, Loot::Heart) || matches!(i.loot, Loot::Gear(g) if g.known)));
        }
    }

    #[test]
    fn a_lich_next_to_you_may_step_through_the_dark() {
        let away = (1..=60).filter(|&seed| {
            let mut g = on(&HALL, 5, 7);
            g.rng = dice(seed);
            put(&mut g, Kind::Lich, 5, 6);
            let mut sfx = vec![];
            g.update(&mut sfx);
            let m = &g.monsters[0];
            let gone = (m.x, m.y) != (5, 6);
            if gone { assert!((m.x - 5).abs() + (m.y - 7).abs() >= 3 && !m.raised && sfx.contains(&Sfx::Warp), "seed {seed}"); }
            gone
        }).count();
        assert!((8..=35).contains(&away), "one time in three: {away} of 60");
    }

    #[test]
    fn a_cornered_lich_stays_and_calls_no_dead() {
        for (lich, row) in [(2, "next to you"), (1, "one step off")] {
            for seed in 1..=40 {
                let mut g = on(&["###", "#.#", "#.#", "#.#", "###"], 1, 3);
                g.rng = dice(seed);
                put(&mut g, Kind::Lich, 1, lich);
                g.update(&mut vec![]);
                assert!(g.bones.is_empty() && g.monsters.len() == 1 && g.monsters[0].x == 1, "{row}, seed {seed}");
            }
        }
    }

    #[test]
    fn a_secret_way_may_lead_to_no_room() {
        let mut g = on(&["###", "###", "#.#", "###"], 1, 2);
        g.map.secrets = vec![map::Secret { room: vec![], way: vec![(1, 1)], doors: vec![(1, 1)] }];
        assert!(g.break_door((1, 1)) && g.items.is_empty() && g.monsters.is_empty());
    }
}
