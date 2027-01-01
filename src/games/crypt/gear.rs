//! What you carry: armor, weapons, potions and scrolls, each in slots of their own.
use super::*;
use std::sync::LazyLock;

const MOST_PLUS: i32 = 3;
const MOST_EXTRA: usize = 4; // more slots than this don't fit the page in a small window
const THROW_RANGE: u32 = 5;
const GUARD: f32 = 0.06; // how much of a blow each point of armor stops

/// What a bow, crossbow or sling needs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ammo { Arrows, Bolts, Stones }
impl Ammo {
    pub const ALL: [Ammo; 3] = [Ammo::Arrows, Ammo::Bolts, Ammo::Stones];
    pub fn name(self) -> &'static str { ["arrows", "bolts", "stones"][self as usize] }
    /// The most you can carry.
    pub fn most(self) -> u32 { [30, 20, 30][self as usize] }
}

/// What comes out of a ranged weapon: ammo of a kind, or a spell, with this many charges, and frames to get one back.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shot { Ammo(Ammo, Harm), Spell(Spell, u32, u32) }

/// Name, the first floor it turns up on, and points of guard.
pub struct Suit { pub name: &'static str, from: u32, pub guard: i32 }
/// Frames a blow takes, and how many squares off it lands.
pub struct Blade { pub name: &'static str, from: u32, pub dmg: i32, pub harm: Harm, pub speed: u32, pub reach: i32 }
/// `speed`: frames between shots. `range` is only for show on a wand: each spell has its own.
pub struct Bow { pub name: &'static str, from: u32, pub dmg: i32, pub range: u32, pub speed: u32, pub shot: Shot }

// you start with the first of each
pub const SUITS: [Suit; 5] = [
    Suit { name: "leather armor", from: 1, guard: 1 },
    Suit { name: "ring mail", from: 1, guard: 2 },
    Suit { name: "chain mail", from: 3, guard: 3 },
    Suit { name: "scale mail", from: 5, guard: 4 },
    Suit { name: "plate armor", from: 7, guard: 5 },
];
/// The numbers of the weapons, potions and scrolls: waits are in frames, a refill in seconds for one shot.
const ITEMS: &str = include_str!("items.txt");
/// The rows under a heading: a name, and what stands after it.
fn rows(head: &'static str) -> impl Iterator<Item = (&'static str, Vec<&'static str>)> {
    ITEMS.lines().skip_while(move |l| !l[1..].trim_start().starts_with(head)).skip(1).take_while(|l| !l.starts_with('#')).map(|l| { let (name, rest) = l.split_at(18); (name.trim_end(), rest.split_whitespace().collect()) })
}
/// A number from the table; 0 for a dash.
fn num(s: &str) -> u32 { s.parse().unwrap_or(0) }
fn harm(s: &str) -> Harm { match s { "cut" => Harm::Cut, "crush" => Harm::Crush, _ => Harm::Pierce } }

pub static BLADES: LazyLock<Vec<Blade>> = LazyLock::new(|| rows("Melee").map(|(name, c)| Blade { name, from: num(c[0]), dmg: num(c[1]) as i32, harm: harm(c[2]), speed: num(c[3]), reach: num(c[4]) as i32 }).collect());
pub static BOWS: LazyLock<Vec<Bow>> = LazyLock::new(|| {
    use Spell::*;
    // in the order of the rows: first those that need ammo
    let ammo = [Ammo::Arrows, Ammo::Stones, Ammo::Arrows, Ammo::Bolts];
    let spells = [Firebolt, IceShard, Lightning, Steam, FireWall, Fireburst, Hail, ChainStorm];
    rows("Ranged").enumerate().map(|(k, (name, c))| {
        let shot = if k < ammo.len() { Shot::Ammo(ammo[k], harm(c[2])) } else { Shot::Spell(spells[k - ammo.len()], num(c[5]), num(c[6]) * 30) };
        Bow { name, from: num(c[0]), dmg: num(c[1]) as i32, speed: num(c[3]), range: num(c[4]), shot }
    }).collect()
});
/// How often each turns up, and how strong it is; in the order of the enums.
/// What a potion does on a weapon: harm added, and seconds.
static COATS: LazyLock<Vec<(i32, u32)>> = LazyLock::new(|| rows("Potions").map(|(_, c)| (num(c[2]) as i32, num(c[3]))).collect());
static POTION_ROWS: LazyLock<Vec<(i32, i32)>> = LazyLock::new(|| rows("Potions").map(|(_, c)| (num(c[0]) as i32, num(c[1]) as i32)).collect());
static SCROLL_ROWS: LazyLock<Vec<(i32, i32)>> = LazyLock::new(|| rows("Scrolls").map(|(_, c)| (num(c[0]) as i32, num(c[1]) as i32)).collect());
/// One row, by its chance.
fn draw_lot(rng: &mut Rng, rows: &[(i32, i32)]) -> usize {
    let mut n = rng.below(rows.iter().map(|r| r.0 as usize).sum()) as i32;
    rows.iter().position(|r| { n -= r.0; n < 0 }).expect("below the sum")
}

/// Which slots: the tabs of the pack.
pub const ARMOR: usize = 0;
pub const MELEE: usize = 1;
pub const RANGED: usize = 2;
pub const POTIONS: usize = 3;
pub const SCROLLS: usize = 4;
const TABS: [(&str, usize); 5] = [("ARMOR", 3), ("MELEE", 4), ("RANGED", 5), ("POTIONS", 8), ("SCROLLS", 8)];

/// A suit of armor or a weapon: `sort` is its tab, `kind` its row in the table of that sort. Each plus is
/// one more damage or point of guard. A cursed one has a minus, and won't come off.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gear { pub sort: usize, pub kind: usize, pub plus: i32, pub cursed: bool, pub known: bool,
    /// Frames of charge in a wand or staff.
    pub charge: u32,
    /// Which elements a suit of armor resists, thanks to scrolls: fire, frost, storm.
    pub resists: [bool; 3],
    /// Frames left of the fire, frost and storm potions on a weapon: each blow or shot does some harm of those too.
    pub coats: [u32; 3] }

impl Gear {
    /// A plain one, and you know it is.
    pub fn plain(sort: usize, kind: usize) -> Gear { Gear { sort, kind, plus: 0, cursed: false, known: true, charge: u32::MAX, resists: [false; 3], coats: [0; 3] }.topped() }
    /// The one with this name.
    pub fn named(name: &str) -> Gear {
        (0..3).flat_map(|s| (0..Gear::kinds(s)).map(move |k| Gear::plain(s, k))).find(|g| g.base().0 == name).expect("a name from the tables")
    }
    fn kinds(sort: usize) -> usize { [SUITS.len(), BLADES.len(), BOWS.len()][sort] }

    /// Something a floor may hold: better further down, but one in four is cursed.
    pub fn random(rng: &mut Rng, floor: u32, sort: usize) -> Gear {
        let fit: Vec<usize> = (0..Gear::kinds(sort)).filter(|&k| Gear::plain(sort, k).base().1 <= floor).collect();
        // the newest kinds are the likeliest
        Gear::plain(sort, fit[rng.below(fit.len()).max(rng.below(fit.len()))]).rolled(rng, floor)
    }
    /// The same kind, with a plus or a curse that you don't know of.
    pub fn rolled(self, rng: &mut Rng, floor: u32) -> Gear {
        let cursed = rng.below(4) == 0;
        let plus = if cursed { -1 - rng.below(2) as i32 } else { (rng.below(2 + floor as usize / 3) as i32).min(MOST_PLUS) };
        Gear { plus, cursed, known: false, ..self }
    }
    /// A floor's treasure: never cursed, and you can see that it is good.
    pub fn fine(rng: &mut Rng, floor: u32) -> Gear {
        let g = if floor == 1 { Gear::named(["wand of fire", "wand of frost"][rng.below(2)]) } else { let sort = rng.below(3); Gear::random(rng, floor + 1, sort) };
        Gear { plus: if floor == 1 { 0 } else { (1 + floor as i32 / 5).min(MOST_PLUS) }, cursed: false, known: true, ..g }
    }

    fn base(self) -> (&'static str, u32) {
        match self.sort { ARMOR => (SUITS[self.kind].name, SUITS[self.kind].from), MELEE => (BLADES[self.kind].name, BLADES[self.kind].from), _ => (BOWS[self.kind].name, BOWS[self.kind].from) }
    }
    /// "mace +1"; "mace ?" until you know.
    pub fn name(self) -> String {
        let on: Vec<&str> = ELEMENTS.iter().zip(["fire ", "frost ", "shock "]).filter(|(&e, _)| self.has(e)).map(|q| q.1).collect();
        let name = format!("{}{}", match on[..] { [] => "", [one] => one, _ => "magic " }, self.base().0);
        if !self.known { format!("{name} ?") } else if self.plus == 0 { name } else { format!("{name} {:+}", self.plus) }
    }
    pub fn full_name(self) -> String { format!("{}{}", if self.known && self.cursed { "cursed " } else { "" }, self.name()) }
    pub fn col(self) -> u8 { if !self.known { C_TEXT } else if self.cursed { C_PURPLE } else if self.plus > 0 { C_LIGHT_CYAN } else { C_WHITE } }
    pub fn art(self) -> &'static Art {
        match self.sort {
            ARMOR => &MAIL,
            MELEE => if BLADES[self.kind].harm == Harm::Crush { &MACE } else if BLADES[self.kind].reach > 1 { &SPEAR } else { &BLADE },
            _ => match BOWS[self.kind].shot { Shot::Ammo(..) => &BOW, Shot::Spell(s, ..) => &WANDS[s.element() as usize] },
        }
    }

    /// Shots left and the most it holds, for a wand or staff.
    pub fn shots(self) -> Option<(u32, u32)> {
        if self.sort != RANGED { return None; }
        let Shot::Spell(_, most, each) = BOWS[self.kind].shot else { return None };
        Some((self.charge / each, most))
    }
    /// With no more charge than it can hold.
    pub fn topped(self) -> Gear {
        let most = if self.sort != RANGED { 0 } else if let Shot::Spell(_, most, each) = BOWS[self.kind].shot { most * each } else { 0 };
        Gear { charge: self.charge.min(most), ..self }
    }
    /// A potion of this element is on it.
    pub fn has(self, e: Element) -> bool { self.coats.get(e as usize).is_some_and(|&t| t > 0) }
    /// The colours of the potions on it, one after the other along the blade.
    pub fn sheen(self, k: usize) -> Option<u8> { let on: Vec<u8> = ELEMENTS.iter().filter(|&&e| self.has(e)).map(|e| e.look().1).collect(); on.get(k % on.len().max(1)).copied() }
    /// "+1 fire+1 freeze": what the potions on it add.
    fn extra(self) -> String { ELEMENTS.iter().filter(|&&e| self.has(e)).map(|&e| format!("+{} {}", brand_dmg(e), e.look().0)).collect() }
    /// " fire shock": the elements it resists.
    fn resisted(self) -> String { [Element::Fire, Element::Frost, Element::Storm].iter().filter(|&&e| self.resists[e as usize]).map(|e| format!(" {}", e.look().0)).collect() }
    /// The plus, as far as you know it.
    fn seen_plus(self) -> i32 { if self.known { self.plus } else { 0 } }
    /// What the pack says about it.
    fn about(self) -> String {
        let plus = self.seen_plus();
        // with more than one potion on it there is no room for the rest
        let full = self.coats.iter().filter(|&&t| t > 0).count() > 1;
        match self.sort {
            ARMOR => { let n = ((SUITS[self.kind].guard + plus) as f32 * GUARD * 100.0).round() as i32; if self.resists != [false; 3] { format!("stops {n}% resist{}", self.resisted()) } else if n < 0 { format!("blows hurt {}% more", -n) } else { format!("stops {n}% of each blow") } }
            MELEE => {
                let b = &BLADES[self.kind];
                if full { return format!("{} {}{}", (b.dmg + plus).max(1), b.harm.name(), self.extra()); }
                let pace = if b.speed < 8 { "  fast" } else if b.speed > 11 { "  slow" } else { "" };
                format!("{} {}{}{pace}{}", (b.dmg + plus).max(1), b.harm.name(), self.extra(), if b.reach > 1 { "  reach 2" } else { "" })
            }
            _ => {
                let b = &BOWS[self.kind];
                match b.shot {
                    Shot::Ammo(_, harm) if full => format!("{} {}{}", (b.dmg + plus).max(1), harm.name(), self.extra()),
                    Shot::Ammo(a, harm) => format!("{} {}{}  range {}  {}", (b.dmg + plus).max(1), harm.name(), self.extra(), b.range, a.name()),
                    Shot::Spell(s, ..) => { let (left, most) = self.shots().unwrap_or((0, 0)); format!("{} {}  range {}  {left}/{most}", (b.dmg + plus).max(1), s.element().look().0, b.range) }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Potion { Healing, Might, Charging, Fire, Freeze, Lightning }

impl Potion {
    pub const ALL: [Potion; 6] = [Potion::Healing, Potion::Might, Potion::Charging, Potion::Fire, Potion::Freeze, Potion::Lightning];
    pub fn random(rng: &mut Rng) -> Potion {
        Potion::ALL[draw_lot(rng, &POTION_ROWS)]
    }
    /// Health, seconds or damage.
    pub fn power(self) -> i32 { POTION_ROWS[self as usize].1 }
    pub fn coat(self) -> (i32, u32) { COATS[self as usize] }
    pub fn info(self) -> (&'static str, String) {
        let (n, w) = (self.power(), self.coat().0);
        match self {
            Potion::Healing => ("healing", format!("drink it: +{n} health")),
            Potion::Might => ("might", format!("drink it: blows hit twice as hard, {n} s")),
            Potion::Charging => ("charging", "drink it: fills your wands and staves".into()),
            Potion::Fire => ("fire", format!("throw it: {n} fire   c: +{w} on a weapon")),
            Potion::Freeze => ("freeze", format!("throw it: freezes   c: +{w} on a weapon")),
            Potion::Lightning => ("lightning", format!("throw it: {n} shock   c: +{w} on a weapon")),
        }
    }
    /// What it does where it breaks, for one that you throw.
    pub fn thrown(self) -> Option<(Element, i32)> {
        let e = match self { Potion::Fire => Element::Fire, Potion::Freeze => Element::Frost, Potion::Lightning => Element::Storm, _ => return None };
        Some((e, self.power()))
    }
}

/// The elements that do harm.
pub const ELEMENTS: [Element; 3] = [Element::Fire, Element::Frost, Element::Storm];
/// The harm that a potion on your weapon adds to each blow.
pub fn brand_dmg(e: Element) -> i32 { match e { Element::Fire => Potion::Fire, Element::Frost => Potion::Freeze, _ => Potion::Lightning }.coat().0 }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scroll { Upgrade, Strength, Mapping, Sight, Truth, Cleansing, Bubble, Escape, Ward, FlameCloak, IceWall, Blink, FrostNova, ResistFire, ResistFreeze, ResistShock }
use Scroll::*;

impl Scroll {
    pub const ALL: [Scroll; 16] = [Upgrade, Strength, Mapping, Sight, Truth, Cleansing, Bubble, Escape, Ward, FlameCloak, IceWall, Blink, FrostNova, ResistFire, ResistFreeze, ResistShock];
    fn random(rng: &mut Rng) -> Scroll {
        Scroll::ALL[draw_lot(rng, &SCROLL_ROWS)]
    }
    /// Seconds, squares or damage.
    pub fn power(self) -> i32 { SCROLL_ROWS[self as usize].1 }
    /// Name, and what it does, in at most 40 letters.
    pub fn info(self) -> (&'static str, String) {
        let n = self.power();
        let (name, what) = match self {
            Upgrade => ("upgrade", "+1 for a weapon or armor you pick"),
            Strength => ("strength", "1 more slot of every sort"),
            Mapping => ("mapping", "puts all of this floor on your map"),
            Sight => return ("sight", format!("you see foes through walls, {n} s")),
            Truth => ("truth", "shows if your gear is cursed"),
            Cleansing => ("cleansing", "breaks the curses on your gear"),
            Bubble => return ("bubble", format!("nothing can hurt you for {n} s")),
            Escape => ("escape", "takes you to the stairs down"),
            Ward => return ("ward", format!("soaks up the next {n} damage")),
            FlameCloak => ("flame cloak", "burns whoever strikes you, 12 s"),
            IceWall => return ("ice wall", format!("blocks the way ahead, {n} s")),
            Blink => ("blink", "leaps ahead, past any foe"),
            FrostNova => ("frost nova", "freezes all close to you"),
            ResistFire => return ("resist fire", format!("the armor you wear takes {n}% off fire")),
            ResistFreeze => return ("resist freeze", format!("the armor you wear takes {n}% off freeze")),
            ResistShock => return ("resist shock", format!("the armor you wear takes {n}% off shock")),
        };
        (name, what.into())
    }
}

impl Crypt {
    /// Scrolls, 1 to 5 of them but mostly 1 or 2, some gear, and something to shoot.
    pub fn strew(&mut self) {
        let mut loot = vec![Loot::Scroll(Scroll::random(&mut self.rng))];
        while loot.len() < 5 && self.rng.below(5) < 2 { loot.push(Loot::Scroll(Scroll::random(&mut self.rng))); }
        for _ in 0..1 + self.rng.below(2) { let sort = self.rng.below(3); loot.push(Loot::Gear(Gear::random(&mut self.rng, self.floor, sort))); }
        for _ in 0..2 { loot.push(self.bundle()); }
        // you need fire for a hydra
        loot.extend(self.monsters.iter().filter(|m| m.kind == Kind::Hydra).map(|_| Loot::Potion(Potion::Fire)));
        for loot in loot {
            let bare = |g: &Crypt, p| g.altar != Some(p) && !g.map.traps.iter().any(|t| t.0 == p);
            let Some((x, y)) = (0..20).find_map(|_| self.free_spot(2).filter(|&p| bare(self, p))) else { return };
            self.items.push(Item { x, y, loot });
        }
    }

    /// Ammo for a weapon you have, or else arrows.
    fn bundle(&mut self) -> Loot {
        let mine: Vec<Ammo> = self.gear[RANGED].iter().filter_map(|g| if let Shot::Ammo(a, _) = BOWS[g.kind].shot { Some(a) } else { None }).collect();
        let a = if mine.is_empty() { Ammo::Arrows } else { mine[self.rng.below(mine.len())] };
        Loot::Ammo(a, 5 + self.rng.below(4) as u32)
    }

    /// What a dead monster has on it, if anything.
    pub(super) fn body(&mut self, kind: Kind) -> Option<Loot> {
        let gear: &[&str] = match kind {
            Kind::Skeleton => &["short sword", "dagger", "mace", "spear", "ring mail"],
            Kind::Archer => &["short bow", "long bow", "crossbow"],
            Kind::Knight => &["long sword", "halberd", "chain mail", "plate armor"],
            Kind::Troll => &["mace", "war hammer", "sling"],
            Kind::Minotaur => &["hand axe", "great sword", "war hammer"],
            Kind::Mage => &["wand of fire", "wand of frost", "wand of lightning", "wand of steam"],
            Kind::Necromancer => &["staff of flames", "staff of fire", "staff of hail", "staff of storms"],
            _ => &[],
        };
        let roll = self.rng.below(100);
        if !gear.is_empty() && roll < 12 { return Some(Loot::Gear(Gear::named(gear[self.rng.below(gear.len())]).rolled(&mut self.rng, self.floor))); }
        if kind == Kind::Archer && roll < 60 { return Some(Loot::Ammo(Ammo::Arrows, 3 + self.rng.below(4) as u32)); }
        match roll { 12..=19 => Some(Loot::Potion(Potion::random(&mut self.rng))), 20..=22 => Some(Loot::Scroll(Scroll::random(&mut self.rng))), 60.. => Some(Loot::Gold(5 * self.floor)), _ => None }
    }

    /// The slots of a tab.
    pub fn slots(&self, tab: usize) -> usize { TABS[tab].1 + self.extra }
    fn used(&self, tab: usize) -> usize { match tab { POTIONS => self.potions.len(), SCROLLS => self.scrolls.len(), _ => self.gear[tab].len() } }
    pub fn room(&self, tab: usize) -> bool { self.used(tab) < self.slots(tab) }
    /// What you wear or hold: always the first of its sort.
    pub fn worn(&self, sort: usize) -> Gear { self.gear[sort][0] }

    /// Puts something from the floor into your pack. Gives it back if there is no room.
    pub(super) fn take(&mut self, loot: Loot) -> Option<Loot> {
        let (tab, name) = match &loot {
            Loot::Potion(p) => (POTIONS, format!("a potion of {}", p.info().0)),
            Loot::Scroll(s) => (SCROLLS, format!("a scroll of {}", s.info().0)),
            Loot::Gear(g) => (g.sort, g.full_name()),
            Loot::Ammo(a, n) => {
                let have = &mut self.ammo[*a as usize];
                if *have >= a.most() { let s = format!("you can't carry more {}", a.name()); self.say(&s); return Some(loot); }
                *have = (*have + n).min(a.most());
                self.sfx.push(Sfx::Pop);
                self.say(&format!("+{n} {}", a.name()));
                return None;
            }
            Loot::Gold(n) => { self.gold += n; self.score += n; self.sfx.push(Sfx::Pop); self.say(&format!("+{n} gold")); return None; }
            Loot::Heart => { self.max_hp += 4; self.hp = self.max_hp; self.blessed = 40; self.sfx.push(Sfx::Rescue); self.say("a heart stone! +4 health for good"); return None; }
        };
        if !self.room(tab) { self.say(&format!("no slot for {name}: r, x drops")); return Some(loot); }
        match loot { Loot::Potion(p) => self.potions.push(p), Loot::Scroll(s) => self.scrolls.push(s), Loot::Gear(g) => self.gear[tab].push(g), _ => {} }
        self.sfx.push(Sfx::Pump);
        self.say(&format!("{name}: r opens your pack"));
        None
    }

    pub fn melee_dmg(&self) -> i32 {
        let g = self.worn(MELEE);
        (BLADES[g.kind].dmg + g.plus).max(1) * if self.might > 0 { 2 } else { 1 }
    }

    /// The part of this element that gets through to you: less than 1 if your armor resists it.
    pub fn let_in(&self, by: Option<Element>) -> f32 {
        let scroll = match by { Some(Element::Fire) => ResistFire, Some(Element::Frost) => ResistFreeze, Some(Element::Storm) => ResistShock, _ => return 1.0 };
        if self.worn(ARMOR).resists[by.map_or(0, |e| e as usize)] { 1.0 - scroll.power() as f32 / 100.0 } else { 1.0 }
    }

    /// What is left of a blow after your armor. Parts of a point are left to luck.
    pub fn armored(&mut self, dmg: i32, by: Option<Element>) -> i32 {
        let guard = SUITS[self.worn(ARMOR).kind].guard + self.worn(ARMOR).plus;
        let k = self.let_in(by);
        if guard == 0 && k == 1.0 { return dmg; }
        // at least 1 gets through, unless it is an element you resist
        ((dmg as f32 * (1.0 - GUARD * guard as f32) * k + self.rng.f()) as i32).max(if k < 1.0 { 0 } else { dmg.min(1) })
    }

    /// Tab: throws the potion in your hand, or else shoots what you hold.
    pub fn shoot(&mut self) {
        if self.shoot_cd > 0 { return; }
        let d = self.dir.step();
        let (x, y) = self.pos;
        if let Some(p) = self.throwing {
            if let Some(k) = self.potions.iter().position(|&q| q == p) { self.potions.remove(k); }
            if !self.potions.contains(&p) { self.throwing = None; }
            let Some((e, dmg)) = p.thrown() else { return };
            self.missiles.push(Missile { x, y, d, dmg, mine: true, harm: Harm::Magic(e), brand: [false; 3], burst: true, web: false, cd: 0, range: THROW_RANGE });
            (self.shoot_cd, self.aim) = (15, 6);
            self.sfx.push(Sfx::Thrust);
            return;
        }
        let g = self.worn(RANGED);
        let b = &BOWS[g.kind];
        match b.shot {
            Shot::Ammo(a, harm) => {
                if self.ammo[a as usize] == 0 { self.say(&format!("no {} left", a.name())); self.shoot_cd = 10; return; }
                self.ammo[a as usize] -= 1;
                self.missiles.push(Missile { x, y, d, dmg: (b.dmg + g.plus).max(1), mine: true, harm, brand: g.coats.map(|t| t > 0), burst: false, web: false, cd: 0, range: b.range });
                self.sfx.push(Sfx::Laser);
            }
            Shot::Spell(s, _, each) => {
                if g.charge < each { self.say(&format!("the {} is empty: it fills up slowly", b.name)); self.shoot_cd = 10; return; }
                if !self.magic(s, (b.dmg + g.plus).max(1)) { return; }
                self.gear[RANGED][0].charge -= each;
            }
        }
        (self.shoot_cd, self.aim) = (b.speed, 6);
    }

    /// Fills all your ammo, wands and staves. False if they are full.
    pub fn refill(&mut self) -> bool {
        let mut did = false;
        for g in &mut self.gear[RANGED] {
            if let Shot::Ammo(a, _) = BOWS[g.kind].shot { did |= self.ammo[a as usize] < a.most(); self.ammo[a as usize] = a.most(); }
            let full = Gear { charge: u32::MAX, ..*g }.topped();
            did |= full != *g;
            *g = full;
        }
        did
    }

    /// A key in the pack.
    pub fn pack_key(&mut self, k: Key) {
        match k {
            Key::Char(b'r' | b'R') => if self.upgrading.is_some() { self.upgrading = None; } else { self.show_pack = false; },
            Key::Left | Key::Right => {
                // an upgrade works on gear only, and a potion not on armor
                let tabs: &[usize] = match self.upgrading { None => &[ARMOR, MELEE, RANGED, POTIONS, SCROLLS], Some(Loot::Scroll(_)) => &[ARMOR, MELEE, RANGED], _ => &[MELEE, RANGED] };
                let (n, at) = (tabs.len(), tabs.iter().position(|&t| t == self.tab).unwrap_or(0));
                (self.tab, self.row) = (tabs[(at + if k == Key::Right { 1 } else { n - 1 }) % n], 0);
            }
            Key::Up => self.row = self.row.saturating_sub(1),
            Key::Down => self.row = (self.row + 1).min(self.used(self.tab).saturating_sub(1)),
            Key::Char(b' ' | b'\r' | b'\t') if self.row < self.used(self.tab) => {
                match self.tab {
                    POTIONS => self.drink(self.row),
                    SCROLLS => {
                        let s = self.scrolls[self.row];
                        if s == Upgrade { (self.upgrading, self.tab, self.row) = (Some(Loot::Scroll(s)), MELEE, 0); }
                        else if self.read(s) { self.spend(s); }
                    }
                    _ => match self.upgrading {
                        None => self.equip(self.tab, self.row),
                        Some(Loot::Potion(p)) => self.coat(p),
                        _ => self.upgrade(),
                    },
                }
                self.row = self.row.min(self.used(self.tab).saturating_sub(1));
            }
            Key::Char(b'c' | b'C') if self.upgrading.is_none() && self.tab == POTIONS && self.row < self.potions.len() => {
                let p = self.potions[self.row];
                if p.thrown().is_none() { self.say(&format!("a potion of {} is no use on a weapon", p.info().0)); return; }
                (self.upgrading, self.tab, self.row) = (Some(Loot::Potion(p)), MELEE, 0);
            }
            Key::Char(b'x' | b'X') if self.upgrading.is_none() && self.row < self.used(self.tab) => self.drop_it(),
            _ => {}
        }
    }

    pub fn open_pack(&mut self) { (self.show_pack, self.upgrading, self.row, self.msg.1) = (true, None, 0, 0); }

    /// Takes the scroll you just read out of the pack, and shuts it.
    fn spend(&mut self, s: Scroll) {
        if let Some(k) = self.scrolls.iter().position(|&q| q == s) { self.scrolls.remove(k); }
        (self.show_pack, self.upgrading, self.blessed) = (false, None, 40);
    }

    /// Puts on or takes in hand gear k of its sort. It changes places with the first, which is the one you wear.
    pub fn equip(&mut self, sort: usize, k: usize) {
        let old = self.worn(sort);
        if old.cursed && (k > 0) { self.say(&format!("your cursed {} won't come off!", old.base().0)); return; }
        self.gear[sort].swap(0, k);
        if sort == RANGED { self.throwing = None; }
        let g = &mut self.gear[sort][0];
        g.known = true;
        let g = *g;
        self.sfx.push(if g.cursed { Sfx::Splat } else { Sfx::Rescue });
        self.say(&if g.cursed { format!("{}! it sticks to you", g.full_name()) } else { format!("you {} the {}", if sort == ARMOR { "wear" } else { "hold" }, g.name()) });
    }

    fn drink(&mut self, k: usize) {
        let p = self.potions[k];
        match p {
            Potion::Healing => {
                if self.hp == self.max_hp { self.say("you are not hurt: keep it"); return; }
                let n = (self.max_hp - self.hp).min(p.power());
                self.hp += n;
                self.say(&format!("+{n} health"));
            }
            Potion::Might => { self.might = p.power() as u32 * 30; self.say("you feel mighty"); }
            Potion::Charging => {
                let full: Vec<Gear> = self.gear[RANGED].iter().map(|&g| Gear { charge: u32::MAX, ..g }.topped()).collect();
                if full == self.gear[RANGED] { self.say("no wand or staff to fill: keep it"); return; }
                self.gear[RANGED] = full;
                self.say("your wands and staves are full");
            }
            _ => {
                if self.worn(RANGED).cursed { self.say(&format!("your cursed {} won't come off!", self.worn(RANGED).base().0)); return; }
                self.throwing = Some(p);
                self.say(&format!("Tab throws the potion of {}", p.info().0));
                return;
            }
        }
        self.potions.remove(k);
        (self.show_pack, self.blessed) = (false, 30);
        self.sfx.push(Sfx::Rescue);
    }

    /// The scroll of upgrade on the gear you picked.
    fn upgrade(&mut self) {
        let g = &mut self.gear[self.tab][self.row];
        if g.plus >= MOST_PLUS { let s = format!("the {} can't get better", g.name()); self.say(&s); return; }
        g.plus += 1;
        let s = format!("{} glows: +1", g.base().0);
        self.say(&s);
        self.sfx.push(Sfx::Rescue);
        self.spend(Upgrade);
    }

    /// Pours the potion over the weapon you picked. Others stay on it; more of the same lasts the full time again.
    fn coat(&mut self, p: Potion) {
        let g = &mut self.gear[self.tab][self.row];
        let old = g.base().0;
        if g.shots().is_some() { self.say(&format!("the {old} has magic of its own")); return; }
        let Some((e, _)) = p.thrown() else { return };
        g.coats[e as usize] = p.coat().1 * 30;
        let what = ["burns", "turns icy", "crackles"][e as usize];
        self.say(&format!("your {old} {what} for {} s", p.coat().1));
        self.sfx.push(Sfx::Rescue);
        if let Some(k) = self.potions.iter().position(|&q| q == p) { self.potions.remove(k); }
        if self.throwing.is_some_and(|q| !self.potions.contains(&q)) { self.throwing = None; }
        (self.show_pack, self.upgrading, self.blessed) = (false, None, 40);
    }

    /// The potions on your weapons wear off.
    pub fn wear_off(&mut self) {
        let mut gone = None;
        for g in self.gear[MELEE..=RANGED].iter_mut().flatten() {
            let name = g.base().0;
            for e in ELEMENTS {
                let t = &mut g.coats[e as usize];
                if *t == 1 { gone = Some((e, name)); }
                *t = t.saturating_sub(1);
            }
        }
        if let Some((e, name)) = gone { self.say(&format!("the {} on your {name} is gone", ["fire", "ice", "lightning"][e as usize])); }
    }

    /// Lays what you picked on the floor at your feet.
    fn drop_it(&mut self) {
        let (tab, k) = (self.tab, self.row);
        if tab < POTIONS && k == 0 { self.say("you are using it: take another one first"); return; }
        let loot = match tab { POTIONS => Loot::Potion(self.potions.remove(k)), SCROLLS => Loot::Scroll(self.scrolls.remove(k)), _ => Loot::Gear(self.gear[tab].remove(k)) };
        if self.throwing.is_some_and(|p| !self.potions.contains(&p)) { self.throwing = None; }
        self.items.push(Item { x: self.pos.0, y: self.pos.1, loot });
        self.row = k.min(self.used(tab).saturating_sub(1));
        self.sfx.push(Sfx::Step2);
        self.say("dropped: > takes things from the floor");
    }

    /// The magic of a scroll. False if it would be a waste: then you keep it.
    fn read(&mut self, s: Scroll) -> bool {
        let (mut sound, mut text) = (Sfx::Rescue, String::new());
        match s {
            Upgrade => return false, // it asks what for first: see pack_key
            Strength => {
                if self.extra >= MOST_EXTRA { self.say("you can't get stronger: keep it"); return false; }
                self.extra += 1;
                text += "you are stronger: 1 more slot of each";
            }
            Mapping => {
                for y in 0..self.map.h { for x in 0..self.map.w {
                    // the floor and the walls round it: a secret room stays a secret
                    let near = (-1..=1).any(|b| (-1..=1).any(|a| !matches!(self.map.get(x + a, y + b), Cell::Wall)));
                    if near { self.map.seen[(y * self.map.w + x) as usize] = true; }
                } }
                text += "you know this floor now: m shows it";
            }
            Sight => { self.sight = s.power() as u32 * 30; text += "the walls turn thin: you see your foes"; }
            Truth => {
                let (mut n, mut bad) = (0, 0);
                let floor = self.items.iter_mut().filter_map(|it| if let Loot::Gear(g) = &mut it.loot { Some(g) } else { None });
                for g in self.gear.iter_mut().flatten().chain(floor).filter(|g| !g.known) { g.known = true; n += 1; bad += g.cursed as i32; }
                if n == 0 { self.say("you know all your gear: keep it"); return false; }
                text = if bad > 0 { format!("{bad} of {n} unknown things are cursed!") } else { "none of your gear is cursed".into() };
            }
            Cleansing => {
                if !self.gear.iter().flatten().any(|g| g.cursed && g.known) { self.say("no curse that you know of: keep it"); return false; }
                for g in self.gear.iter_mut().flatten().filter(|g| g.cursed) { (g.cursed, g.plus) = (false, g.plus.max(0)); }
                text += "the curse is broken";
            }
            Bubble => { self.bubble = s.power() as u32 * 30; text += "a bubble closes round you"; }
            ResistFire | ResistFreeze | ResistShock => {
                let e = s as usize - ResistFire as usize;
                let what = ["fire", "freeze", "shock"][e];
                let suit = &mut self.gear[ARMOR][0];
                if suit.resists[e] { self.say(&format!("your armor resists {what}: keep it")); return false; }
                suit.resists[e] = true;
                text = format!("your {} resists {what} now", suit.base().0);
            }
            Ward | FlameCloak | IceWall | Blink | FrostNova => {
                let spell = match s { Ward => Spell::Ward, FlameCloak => Spell::FlameCloak, IceWall => Spell::IceWall, Blink => Spell::Blink, _ => Spell::FrostNova };
                return self.magic(spell, s.power() * if s == IceWall { 30 } else { 1 });
            }
            Escape => {
                // on the stairs, or as near to them as nothing stands
                let Some(stairs) = self.stairs else { self.say("there are no stairs here"); return false };
                let from = self.map.steps_to(stairs, true);
                let free = |p: &(i32, i32)| self.map.open(p.0, p.1) && self.monster_at(p.0, p.1).is_none() && !self.zone_at(*p, Zone::Ice);
                let Some(p) = (0..self.map.h).flat_map(|y| (0..self.map.w).map(move |x| (x, y))).filter(free).min_by_key(|p| from[(p.1 * self.map.w + p.0) as usize]) else { return false };
                self.flash(self.pos, Element::Spirit);
                (self.pos, self.glide, self.stuck, self.fade) = (p, (0, (0, 0)), 0, FADE_FRAMES);
                self.flash(p, Element::Spirit);
                self.arrive();
                sound = Sfx::Warp;
            }
        }
        if !text.is_empty() { self.say(&text); }
        self.sfx.push(sound);
        true
    }

    /// The pack: a tab for each sort of slot.
    pub fn draw_pack(&self, scr: &mut Screen) {
        let (w, h) = (scr.w as i32, scr.h as i32);
        scr.fill(0, 1, scr.w, scr.h - 1);
        let tabs: Vec<String> = (0..5).map(|t| format!("{} {}/{}", TABS[t].0, self.used(t), self.slots(t))).collect();
        let long = tabs.iter().map(|t| t.len() as i32).sum::<i32>();
        let gap = ((w - long) / 5).clamp(1, 4);
        let (mut x, y) = ((w - long - 4 * gap) / 2, ((h - 24) / 3).max(1));
        for (t, s) in tabs.iter().enumerate() {
            let on = t == self.tab;
            scr.put(x, y + 1, s, if on { C_GOLD } else { C_CYAN });
            if on { scr.put(x, y + 2, &"~".repeat(s.len()), C_GOLD); }
            x += s.len() as i32 + gap;
        }
        let x = (w - 58).max(0) / 2;
        for k in 0..self.slots(self.tab) {
            let y = y + 3 + k as i32;
            let (name, what, col, mark) = match self.tab {
                _ if k >= self.used(self.tab) => ("-".into(), String::new(), 238, false),
                POTIONS => { let p = self.potions[k]; let (n, what) = p.info(); (n.to_string(), what, C_WHITE, self.throwing == Some(p)) }
                SCROLLS => { let (n, what) = self.scrolls[k].info(); (n.to_string(), what, C_WHITE, false) }
                t => { let g = self.gear[t][k]; (g.name(), g.about(), g.col(), k == 0 && (t != RANGED || self.throwing.is_none())) }
            };
            if k == self.row { scr.put(x, y, ">", C_YELLOW); }
            if mark { scr.put(x + 1, y, "*", C_GREEN); }
            scr.put(x + 3, y, &name, col);
            scr.put(x + if self.tab < POTIONS { 24 } else { 17 }, y, &what, if k == self.row { C_TEXT } else { C_DIM });
        }
        let [a, b, c] = Ammo::ALL.map(|a| format!("{} {}", a.name(), self.ammo[a as usize]));
        scr.put_center(h - 3, &format!("{a}   {b}   {c}   disarm traps {}%", self.knack()), C_TEXT);
        if self.msg.1 > 0 { scr.put_center(h - 2, &self.msg.0, C_YELLOW); }
        let foot = if let Some(s) = self.upgrading { if s == Loot::Scroll(Upgrade) { "UPGRADE WHAT?  arrows pick   space +1   r back" } else { "ON WHICH WEAPON?  arrows pick   space pours it   r back" } } else {
            ["arrows pick   space wears it   x drops it   r back", "arrows pick   space holds it   x drops it   r back", "arrows pick   space holds it   x drops it   r back", "space drinks or throws   c on a weapon   x drops   r back", "arrows pick   space reads it   x drops it   r back"][self.tab]
        };
        scr.put_center(h - 1, foot, if self.upgrading.is_some() { C_YELLOW } else { C_CYAN });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{on, put, HALL};
    use super::*;

    /// Opens the pack, goes to this tab and slot, and presses space.
    fn pick(g: &mut Crypt, tab: usize, row: usize) {
        if !g.show_pack { g.key(Key::Char(b'r')); }
        while g.tab != tab { g.key(Key::Right); }
        for _ in 0..20 { g.key(Key::Up); }
        for _ in 0..row { g.key(Key::Down); }
        g.key(Key::Char(b' '));
    }
    /// Reads one of these, which you have just one of.
    fn read(g: &mut Crypt, s: Scroll) {
        g.scrolls = vec![s];
        pick(g, SCROLLS, 0);
    }
    fn lay(g: &mut Crypt, x: i32, y: i32, loot: Loot) { g.items.push(Item { x, y, loot }); }
    fn cursed(name: &str, plus: i32) -> Gear { Gear { plus, cursed: true, known: false, ..Gear::named(name) } }
    fn shut(g: &mut Crypt) { if g.show_pack { g.key(Key::Char(b'r')); } }

    #[test]
    fn you_start_with_plain_gear_and_slots_for_each_sort() {
        let g = Crypt::new(60, 20, 1);
        assert_eq!([0, 1, 2].map(|s| g.worn(s).name()), ["leather armor", "short sword", "short bow"]);
        assert_eq!([0, 1, 2, 3, 4].map(|t| g.slots(t)), [3, 4, 5, 8, 8]);
    }

    #[test]
    fn the_items_table_is_whole() {
        assert_eq!((BLADES.len(), BOWS.len()), (9, 12));
        assert!(BLADES[0].from == 1 && BOWS[0].from == 1, "you start with these");
        assert!(BLADES.iter().all(|b| b.dmg > 0 && b.speed > 0 && (1..=2).contains(&b.reach)));
        assert!(BOWS.iter().all(|b| b.dmg > 0 && b.speed > 0 && b.range > 0 && if let Shot::Spell(_, most, each) = b.shot { most > 0 && each > 0 } else { true }));
        assert_eq!(rows("Potions").map(|r| r.0).collect::<Vec<_>>(), Potion::ALL.map(|p| p.info().0));
        assert_eq!(rows("Scrolls").map(|r| r.0).collect::<Vec<_>>(), Scroll::ALL.map(|s| s.info().0));
        assert_eq!([harm("cut"), harm("crush"), harm("pierce")], [Harm::Cut, Harm::Crush, Harm::Pierce]);
        assert_eq!([Spell::Ward, Spell::Blink].map(Spell::element), [Element::Spirit; 2]);
        // nothing with no chance, and the rest in their shares
        let mut n = [0; 3];
        let mut rng = Rng::new(7);
        for _ in 0..4000 { n[draw_lot(&mut rng, &[(1, 0), (0, 0), (3, 0)])] += 1; }
        assert!(n[1] == 0 && (850..1150).contains(&n[0]), "{n:?}");
    }

    #[test]
    fn each_floor_has_1_to_5_scrolls_and_some_gear() {
        let (mut count, mut gear, mut bad) = ([0; 6], 0, 0);
        for seed in 1..=60 {
            let mut g = Crypt::new(60, 20, seed);
            for _ in 0..5 {
                count[g.items.iter().filter(|i| matches!(i.loot, Loot::Scroll(_))).count()] += 1;
                for i in &g.items { if let Loot::Gear(q) = i.loot { if !q.known { gear += 1; bad += q.cursed as i32; } assert!(q.cursed == (q.plus < 0)); } }
                g.descend();
            }
        }
        assert!(count[0] == 0 && count[1] > count[2] && count[2] > count[3] && count[4] > 0 && count[5] > 0, "{count:?}");
        assert!((350..550).contains(&gear) && (70..150).contains(&bad), "{gear} pieces, {bad} cursed");
    }

    #[test]
    fn each_hydra_comes_with_fire() {
        let mut g = on(&HALL, 5, 7);
        for x in 1..=3 { put(&mut g, Kind::Hydra, x, 1); }
        g.strew();
        assert_eq!(g.items.iter().filter(|i| i.loot == Loot::Potion(Potion::Fire)).count(), 3);
    }

    #[test]
    fn nothing_is_strewn_where_there_is_no_room() {
        let mut g = on(&["###", "#.#", "###"], 1, 1);
        g.strew();
        assert!(g.items.is_empty());
    }

    #[test]
    fn the_dead_leave_what_they_carried() {
        let mut g = on(&HALL, 5, 7);
        for kind in [Kind::Skeleton, Kind::Archer, Kind::Knight, Kind::Troll, Kind::Minotaur, Kind::Mage, Kind::Necromancer, Kind::Rat] {
            let all: Vec<Loot> = (0..600).filter_map(|_| g.body(kind)).collect();
            let n = |f: fn(&Loot) -> bool| all.iter().filter(|l| f(l)).count();
            let gear = n(|l| matches!(l, Loot::Gear(_)));
            assert!(if kind == Kind::Rat { gear == 0 } else { (40..110).contains(&gear) }, "{kind:?}: {gear}");
            assert!(n(|l| matches!(l, Loot::Potion(_))) > 0 || kind == Kind::Archer);
            assert_eq!(n(|l| matches!(l, Loot::Ammo(..))) > 200, kind == Kind::Archer);
        }
    }

    #[test]
    fn what_has_no_slot_stays_on_the_floor() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        for name in ["ring mail", "plate armor", "chain mail"] { lay(&mut g, 1, 1, Loot::Gear(Gear::named(name))); }
        for loot in [Loot::Gold(5), Loot::Ammo(Ammo::Bolts, 99), Loot::Ammo(Ammo::Bolts, 1), Loot::Scroll(Sight)] { lay(&mut g, 1, 1, loot); }
        g.key(Key::Up);
        assert_eq!(g.items.iter().map(|i| i.loot).collect::<Vec<_>>(), [Loot::Gear(Gear::named("chain mail")), Loot::Ammo(Ammo::Bolts, 1)]);
        assert_eq!((g.gold, g.ammo[1], g.gear[ARMOR].len(), g.scrolls.len()), (5, 20, 3, 1));
        // drop the ring mail, and take the other one
        g.key(Key::Char(b'r'));
        while g.tab != ARMOR { g.key(Key::Left); }
        g.key(Key::Char(b'x'));
        assert!(g.msg.0.contains("using it") && g.gear[ARMOR].len() == 3);
        g.key(Key::Down);
        g.key(Key::Char(b'x'));
        shut(&mut g);
        g.key(Key::Char(b'>'));
        assert_eq!(g.gear[ARMOR].iter().map(|q| q.name()).collect::<Vec<_>>(), ["leather armor -1", "plate armor", "chain mail"]);
        assert!(g.items.iter().any(|i| i.loot == Loot::Gear(Gear::named("ring mail"))));
    }

    #[test]
    fn potions_wait_until_you_drink_them() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        g.potions.clear();
        g.hp = 5;
        lay(&mut g, 1, 1, Loot::Potion(Potion::Healing));
        g.key(Key::Up);
        assert_eq!((g.hp, g.potions.len()), (5, 1));
        g.key(Key::Char(b'r'));
        let tick = g.tick;
        g.update(&mut vec![]);
        assert_eq!(g.tick, tick, "the world stops");
        pick(&mut g, POTIONS, 0);
        assert!(g.hp == 13 && g.potions.is_empty() && !g.show_pack);
        g.potions = vec![Potion::Healing, Potion::Charging, Potion::Might];
        g.hp = g.max_hp;
        for k in 0..2 { pick(&mut g, POTIONS, k); assert!(g.show_pack && g.potions.len() == 3 && g.msg.0.contains("keep it")); }
        g.gear[RANGED].push(Gear { charge: 0, ..Gear::named("wand of frost") });
        pick(&mut g, POTIONS, 1);
        assert_eq!((g.gear[RANGED][1].shots(), g.potions.len()), (Some((8, 8)), 2));
        pick(&mut g, POTIONS, 1);
        assert_eq!(g.melee_dmg(), 6, "mighty");
        pick(&mut g, SCROLLS, 0);
        assert!(g.show_pack, "nothing there");
        g.key(Key::Char(b'x'));
        // dropping potions and scrolls
        g.scrolls = vec![Sight];
        g.key(Key::Char(b'x'));
        while g.tab != POTIONS { g.key(Key::Left); }
        g.key(Key::Char(b'x'));
        assert!(g.scrolls.is_empty() && g.potions.is_empty() && g.items.len() == 2);
    }

    #[test]
    fn you_throw_fire_freeze_and_lightning() {
        for p in [Potion::Fire, Potion::Freeze, Potion::Lightning] {
            let mut g = on(&HALL, 5, 7);
            g.potions = vec![p, p];
            for (x, y) in [(5, 4), (4, 4)] { put(&mut g, Kind::Ghost, x, y); }
            for m in &mut g.monsters { (m.hp, m.cd) = (40, 999); }
            pick(&mut g, POTIONS, 0);
            assert!(g.throwing == Some(p) && g.potions.len() == 2);
            shut(&mut g);
            g.key(Key::Char(b'\t'));
            g.key(Key::Char(b'\t')); // too soon
            for _ in 0..20 { g.update(&mut vec![]); }
            assert!(g.monsters.iter().all(|m| m.hp < 40), "both are hit");
            assert!(g.potions.len() == 1 && g.throwing == Some(p));
            g.key(Key::Char(b'\r')); // Return shoots too
            assert!(g.potions.is_empty() && g.throwing.is_none(), "back to the bow");
        }
        // dropping the last one, or taking a bow in hand, ends it
        let mut g = on(&HALL, 5, 7);
        g.potions = vec![Potion::Fire];
        pick(&mut g, POTIONS, 0);
        pick(&mut g, RANGED, 0);
        assert!(g.throwing.is_none());
        pick(&mut g, POTIONS, 0);
        g.key(Key::Char(b'x'));
        assert!(g.throwing.is_none());
        g.potions = vec![Potion::Fire];
        g.gear[RANGED][0] = cursed("sling", -1);
        pick(&mut g, POTIONS, 0);
        assert!(g.throwing.is_none() && g.msg.0.contains("won't come off"));
    }

    #[test]
    fn a_bow_needs_arrows_and_has_a_range() {
        let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "#.#", "###"], 1, 10);
        put(&mut g, Kind::Troll, 1, 5);
        g.monsters[0].cd = 999;
        g.ammo[0] = 2;
        let left = g.monsters[0].hp - (BOWS[0].dmg as f32 * g.monsters[0].takes(Harm::Pierce)).ceil() as i32;
        g.key(Key::Char(b'\t'));
        for _ in 0..20 { g.update(&mut vec![]); }
        assert_eq!((g.monsters[0].hp, g.ammo[0]), (left, 1));
        g.monsters[0].y = 2;
        g.key(Key::Char(b'\t'));
        for _ in 0..40 { g.update(&mut vec![]); }
        assert!(g.monsters[0].hp == left && g.missiles.is_empty(), "too far");
        g.key(Key::Char(b'\t'));
        assert!(g.missiles.is_empty() && g.msg.0.contains("no arrows"));
        // about half of them can be used again
        let back = (0..200).filter(|_| { g.items.clear(); g.land(&Missile { x: 1, y: 4, d: (0, -1), dmg: 3, mine: true, harm: Harm::Pierce, brand: [false; 3], burst: false, web: false, cd: 0, range: 1 }, (1, 4)); g.items.len() == 1 }).count();
        assert!((70..130).contains(&back), "{back}");
    }

    #[test]
    fn wands_run_dry_and_fill_up_slowly() {
        let mut g = on(&HALL, 5, 7);
        g.gear[RANGED].push(Gear::named("wand of fire"));
        pick(&mut g, RANGED, 1);
        shut(&mut g);
        for _ in 0..6 { g.shoot_cd = 0; g.key(Key::Char(b'\t')); }
        assert_eq!((g.missiles.len(), g.worn(RANGED).shots()), (6, Some((0, 6))));
        g.shoot_cd = 0;
        g.key(Key::Char(b'\t'));
        assert!(g.missiles.len() == 6 && g.msg.0.contains("empty"));
        for _ in 0..210 { g.update(&mut vec![]); }
        assert_eq!(g.worn(RANGED).shots(), Some((1, 6)));
        // no shot is lost when a spell finds no foe
        g.gear[RANGED][0] = Gear::named("staff of storms");
        g.shoot_cd = 0;
        g.key(Key::Char(b'\t'));
        assert_eq!(g.worn(RANGED).shots(), Some((3, 3)));
        assert!(g.worn(MELEE).shots().is_none());
    }

    #[test]
    fn every_ranged_weapon_hurts_what_is_in_front_of_you() {
        for b in BOWS.iter() {
            let mut g = on(&HALL, 5, 7);
            put(&mut g, Kind::Troll, 5, 5);
            (g.monsters[0].cd, g.monsters[0].hp) = (999, 99);
            g.gear[RANGED][0] = Gear::named(b.name);
            g.ammo = [9; 3];
            g.key(Key::Char(b'\t'));
            for _ in 0..25 { g.update(&mut vec![]); }
            assert!(g.monsters[0].hp < 99, "{}", b.name);
        }
    }

    #[test]
    fn melee_weapons_differ_in_damage_reach_and_speed() {
        for (name, kind, y) in [("short sword", Kind::Skeleton, 6), ("mace", Kind::Skeleton, 6), ("dagger", Kind::Skeleton, 6), ("spear", Kind::Troll, 5), ("short sword", Kind::Troll, 5), ("mace", Kind::Slime, 6)] {
            let mut g = on(&HALL, 5, 7);
            put(&mut g, kind, 5, y);
            g.monsters[0].hp = 100;
            g.gear[MELEE][0] = Gear::named(name);
            g.key(Key::Char(b' '));
            let b = &BLADES[g.worn(MELEE).kind];
            let dmg = if 7 - y <= b.reach { (b.dmg as f32 * g.monsters[0].takes(b.harm)).ceil() as i32 } else { 0 };
            assert_eq!(g.monsters[0].hp, 100 - dmg, "{name} on {kind:?}");
            assert_eq!(g.swing, b.speed);
        }
    }

    #[test]
    fn armor_stops_part_of_a_blow() {
        let mut g = on(&HALL, 5, 7);
        assert_eq!(g.armored(4, None), 4, "the tests wear rags");
        g.gear[ARMOR][0] = Gear { plus: 3, ..Gear::named("plate armor") };
        let n = (0..400).map(|_| g.armored(4, None)).sum::<i32>();
        assert!((790..870).contains(&n), "8 points stop 48%: {n} of 1600");
        assert_eq!((g.armored(1, None), g.armored(0, None)), (1, 0), "never all of it");
        g.gear[ARMOR][0] = cursed("leather armor", -2);
        assert!((0..400).map(|_| g.armored(4, None)).sum::<i32>() > 1650, "a curse lets more in");
    }

    #[test]
    fn upgrade_works_on_what_you_pick() {
        let mut g = on(&HALL, 5, 7);
        for (tab, lefts) in [(MELEE, 0), (ARMOR, 1), (RANGED, 2)] {
            let old = g.worn(tab).plus;
            g.scrolls = vec![Upgrade];
            pick(&mut g, SCROLLS, 0);
            assert!(g.upgrading.is_some() && g.scrolls.len() == 1);
            for _ in 0..lefts { g.key(Key::Left); }
            g.key(Key::Char(b' '));
            assert!(g.worn(tab).plus == old + 1 && g.scrolls.is_empty() && !g.show_pack, "{tab}");
        }
        g.gear[MELEE][0].plus = MOST_PLUS;
        g.scrolls = vec![Upgrade];
        pick(&mut g, SCROLLS, 0);
        g.key(Key::Char(b' '));
        assert!(g.scrolls.len() == 1 && g.msg.0.contains("can't get better"));
        g.key(Key::Char(b'r'));
        assert!(g.upgrading.is_none() && g.show_pack, "r goes back to the pack");
        assert!(!g.read(Upgrade), "not without a pick");
    }

    #[test]
    fn strength_gives_a_slot_of_each_sort_up_to_a_point() {
        let mut g = on(&HALL, 5, 7);
        for n in 1..=4 { read(&mut g, Strength); assert_eq!([0, 1, 2, 3, 4].map(|t| g.slots(t)), [3, 4, 5, 8, 8].map(|k| k + n)); }
        read(&mut g, Strength);
        assert!(g.extra == 4 && g.scrolls.len() == 1);
    }

    #[test]
    fn a_cursed_weapon_sticks_until_it_is_cleansed() {
        let mut g = on(&HALL, 5, 7);
        g.gear[MELEE].push(cursed("mace", -2));
        read(&mut g, Cleansing);
        assert!(g.scrolls.len() == 1, "you don't know of a curse");
        assert_eq!(g.gear[MELEE][1].full_name(), "mace ?");
        pick(&mut g, MELEE, 1);
        assert!(g.worn(MELEE).full_name() == "cursed mace -2" && g.melee_dmg() == (BLADES[g.worn(MELEE).kind].dmg - 2).max(1) && g.msg.0.contains("sticks"));
        pick(&mut g, MELEE, 1);
        assert!(g.worn(MELEE).cursed && g.msg.0.contains("won't come off"));
        read(&mut g, Cleansing);
        assert_eq!((g.worn(MELEE), g.scrolls.len()), (Gear::named("mace"), 0));
        pick(&mut g, MELEE, 1);
        assert_eq!(g.worn(MELEE).name(), "short sword");
        pick(&mut g, ARMOR, 0);
        assert!(g.msg.0.contains("you wear"));
    }

    #[test]
    fn truth_tells_what_is_cursed() {
        let mut g = on(&HALL, 5, 7);
        read(&mut g, Truth);
        assert_eq!(g.scrolls.len(), 1, "nothing to look at");
        g.gear[MELEE].push(cursed("mace", -2));
        lay(&mut g, 2, 2, Loot::Gear(Gear { known: false, ..Gear::named("sling") }));
        lay(&mut g, 3, 2, Loot::Gold(1));
        read(&mut g, Truth);
        assert!(g.scrolls.is_empty() && g.msg.0.contains("1 of 2") && g.gear[MELEE][1].known, "{}", g.msg.0);
        g.gear[MELEE][0].known = false;
        read(&mut g, Truth);
        assert!(g.msg.0.contains("none"));
    }

    #[test]
    fn mapping_shows_the_floor_but_no_secret_room() {
        let mut g = on(&["#########", "#...#####", "###.#####", "#...###.#", "#########"], 1, 1);
        read(&mut g, Mapping);
        let seen = |x: i32, y: i32| g.map.seen[(y * g.map.w + x) as usize];
        assert!(seen(1, 3) && seen(0, 4) && !seen(5, 1));
    }

    #[test]
    fn sight_shows_foes_through_walls_and_on_the_map() {
        let shot = |sight: bool, map: bool| {
            let mut g = on(&["#####", "#...#", "#####", "#...#", "#...#", "#####"], 2, 4);
            put(&mut g, Kind::Troll, 2, 1);
            if sight { read(&mut g, Sight); }
            (g.msg.1, g.blessed, g.show_map) = (0, 0, map);
            let mut scr = Screen::new(80, 24);
            g.draw(&mut scr, 0);
            scr.text()
        };
        assert_ne!(shot(true, false), shot(false, false));
        assert!(shot(true, true).lines().nth(10).unwrap().contains('M') && !shot(false, true).lines().nth(10).unwrap().contains('M'));
    }

    #[test]
    fn a_potion_puts_an_element_on_the_weapon_you_pick_for_a_while() {
        for (p, e, name) in [(Potion::Fire, Element::Fire, "fire"), (Potion::Freeze, Element::Frost, "frost"), (Potion::Lightning, Element::Storm, "shock")] {
            let mut g = on(&["###", "#.#", "#.#", "#.#", "#.#", "###"], 1, 4);
            g.ammo[0] = 9;
            g.gear[RANGED].push(Gear::named("wand of fire"));
            for (tab, old) in [(MELEE, "short sword"), (RANGED, "short bow")] {
                g.potions = vec![p];
                pick(&mut g, POTIONS, 0); // ready to throw: that stops when it is poured out
                assert!(g.throwing == Some(p) && g.show_pack);
                g.key(Key::Char(b'c'));
                assert!(g.upgrading.is_some());
                if tab == RANGED { g.key(Key::Right); }
                g.key(Key::Char(b' '));
                assert_eq!((g.worn(tab).name(), g.potions.len(), g.throwing), (format!("{name} {old}"), 0, None));
                assert!(g.worn(tab).about().contains(&format!("+{} {}", brand_dmg(e), e.look().0)), "{}", g.worn(tab).about());
            }
            // both do the harm of steel and of the element
            let harm = |g: &Crypt, by: Harm, dmg: i32| (dmg as f32 * g.monsters[0].takes(by)).ceil() as i32;
            for (key, y, dmg, by) in [(b' ', 3, BLADES[0].dmg, BLADES[0].harm), (b'\t', 2, BOWS[0].dmg, Harm::Pierce)] {
                g.pops.clear();
                g.monsters.clear();
                put(&mut g, Kind::Minotaur, 1, y);
                (g.monsters[0].hp, g.monsters[0].cd) = (99, 999);
                let n = harm(&g, by, dmg) + harm(&g, Harm::Magic(e), brand_dmg(e));
                g.key(Key::Char(key));
                for _ in 0..10 { if g.monsters[0].hp < 99 { break; } g.update(&mut vec![]); }
                assert_eq!(g.monsters[0].hp, 99 - n, "{name}");
                let m = &g.monsters[0];
                assert_eq!((m.burn > 0, m.slow > 0, m.frozen > 0, m.stunned()), (e == Element::Fire, e == Element::Frost, false, e == Element::Storm));
                assert!(g.pops.len() == 1 && g.pops[0].text.contains(" + "), "one pop for both");
            }
            // another one goes on top of it, but not on a wand
            let other = if p == Potion::Fire { Potion::Freeze } else { Potion::Fire };
            g.potions = vec![other, other];
            for lefts in [0, 1] {
                while !g.show_pack || g.tab != POTIONS { g.key(if g.show_pack { Key::Right } else { Key::Char(b'r') }); }
                g.key(Key::Char(b'c'));
                for _ in 0..lefts { g.key(Key::Left); g.key(Key::Down); }
                g.key(Key::Char(b' '));
            }
            assert!(g.tab == RANGED && g.potions.len() == 1 && g.msg.0.contains("magic of its own"), "armor is not for this, and a wand has its own");
            let (q, f) = (g.worn(MELEE), other.thrown().unwrap().0);
            assert!(q.has(e) && q.has(f) && q.name() == "magic short sword" && q.about().matches('+').count() == 2, "{}", q.about());
            assert!(q.sheen(0) != q.sheen(1) && q.sheen(0) == q.sheen(2));
            shut(&mut g);
            shut(&mut g);
            // and it wears off
            g.monsters.clear();
            for _ in 0..other.coat().1 * 30 { assert!(g.worn(MELEE).has(f)); g.update(&mut vec![]); }
            assert!(g.worn(MELEE).coats == [0; 3] && g.worn(RANGED).coats == [0; 3] && g.msg.0.ends_with("is gone"));
            g.potions = vec![Potion::Healing];
            g.key(Key::Char(b'r'));
            while g.tab != POTIONS { g.key(Key::Right); }
            g.key(Key::Char(b'c'));
            assert!(g.upgrading.is_none() && g.msg.0.contains("no use on a weapon"));
        }
    }

    #[test]
    fn a_fire_sword_seals_a_hydras_stump_and_burns_a_slime_whole() {
        let mut g = on(&HALL, 5, 7);
        g.gear[MELEE][0].coats = [99, 0, 0];
        put(&mut g, Kind::Hydra, 5, 6);
        g.monsters[0].hp = 1;
        g.key(Key::Char(b' '));
        assert_eq!((g.monsters[0].heads, g.monsters[0].stumps), (2, 0));
        g.monsters.clear();
        put(&mut g, Kind::Slime, 5, 6);
        g.monsters[0].hp = 3;
        g.swing = 0;
        g.key(Key::Char(b' '));
        assert!(g.monsters.is_empty(), "no halves");
    }

    #[test]
    fn a_scroll_makes_your_armor_resist_an_element() {
        for (s, e, other) in [(ResistFire, Element::Fire, Element::Frost), (ResistFreeze, Element::Frost, Element::Storm), (ResistShock, Element::Storm, Element::Fire)] {
            let mut g = on(&HALL, 5, 7);
            read(&mut g, s);
            assert!(g.scrolls.is_empty() && g.worn(ARMOR).about().ends_with(&format!("resist {}", e.look().0)), "{}", g.worn(ARMOR).about());
            let k = 1.0 - s.power() as f32 / 100.0;
            let n = (0..1000).map(|_| g.armored(4, Some(e))).sum::<i32>() as f32;
            assert!((n - 4000.0 * k).abs() < 200.0, "{s:?}: {n} of 4000");
            assert_eq!([Some(other), Some(Element::Spirit), None].map(|by| g.armored(4, by)), [4; 3], "only that one");
            read(&mut g, s);
            assert!(g.scrolls.len() == 1 && g.msg.0.contains("keep it"));
            // it is in the armor, not in you
            g.gear[ARMOR][0] = Gear::named("ring mail");
            assert_eq!(g.let_in(Some(e)), 1.0);
        }
    }

    #[test]
    fn nothing_hurts_you_in_the_bubble_until_it_bursts() {
        let mut g = on(&HALL, 5, 7);
        read(&mut g, Bubble);
        assert!(!g.hit_player(9, (5, 6), None) && g.hp == MAX_HP);
        for _ in 0..Bubble.power() * 30 { g.update(&mut vec![]); }
        assert!(g.hit_player(9, (5, 6), None) && g.hp == MAX_HP - 9);
    }

    #[test]
    fn escape_takes_you_to_the_stairs_or_next_to_them() {
        for (troll, end) in [(false, (3, 1)), (true, (3, 2))] {
            let mut g = on(&["#####", "#.#>#", "#.#.#", "#...#", "#####"], 1, 1);
            read(&mut g, Escape);
            assert_eq!((g.scrolls.len(), g.pos), (1, (1, 1)), "no stairs known");
            g.stairs = Some((3, 1));
            if troll { put(&mut g, Kind::Troll, 3, 1); }
            read(&mut g, Escape);
            assert_eq!((g.scrolls.len(), g.pos), (0, end));
        }
    }

    #[test]
    fn spells_that_help_are_on_scrolls() {
        for s in [Ward, FlameCloak, IceWall, Blink, FrostNova] {
            let mut g = on(&HALL, 5, 7);
            read(&mut g, s);
            assert!(g.scrolls.is_empty(), "{s:?}");
            assert!(match s { Ward => g.ward == 10, FlameCloak => g.cloak > 0, IceWall => g.zone_at((5, 6), Zone::Ice), Blink => g.pos == (5, 3), _ => !g.fx.is_empty() }, "{s:?}");
        }
        // no room: you keep it
        for s in [IceWall, Blink] { let mut g = on(&["###", "#.#", "###"], 1, 1); read(&mut g, s); assert_eq!(g.scrolls.len(), 1); }
    }

    #[test]
    fn a_wraith_drinks_from_your_wand() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        g.gear[RANGED][0] = Gear::named("wand of fire");
        put(&mut g, Kind::Wraith, 1, 1);
        for _ in 0..25 { g.update(&mut vec![]); }
        assert!(g.hp < MAX_HP && g.worn(RANGED).shots() == Some((3, 6)));
    }

    #[test]
    fn the_pack_fits_the_smallest_window() {
        for s in Scroll::ALL { assert!(s.info().1.len() <= 40, "{s:?}"); }
        for p in Potion::ALL { assert!(p.info().1.len() <= 40, "{p:?}"); }
        let mut g = on(&HALL, 5, 7);
        g.extra = MOST_EXTRA;
        (g.scrolls, g.potions, g.show_pack) = (vec![ResistFreeze; 12], vec![Potion::Might; 12], true);
        for sort in 0..3 { for k in 0..Gear::kinds(sort) { assert!(Gear::plain(sort, k).about().len() <= 34 && Gear { plus: -2, cursed: true, ..Gear::plain(sort, k) }.name().len() <= 20); } }
        for (sort, n) in [(MELEE, BLADES.len()), (RANGED, 4)] { for k in 0..n { for coats in [[0, 9, 0], [9; 3]] { let q = Gear { plus: -2, cursed: true, coats, ..Gear::plain(sort, k) }; assert!(q.name().len() <= 20 && q.about().len() <= 35, "{}: {}", q.name(), q.about()); } } }
        assert!(Gear { resists: [true; 3], ..Gear::named("plate armor") }.about().len() <= 34);
        for tab in 0..5 {
            g.tab = tab;
            let mut scr = Screen::new(60, 20);
            g.draw(&mut scr, 0);
            let text = scr.text();
            for (name, _) in TABS { assert!(text.contains(name)); }
            assert!(text.contains("SCROLLS 12/12") && text.contains("r back") && text.contains("disarm traps 25%"), "{text}");
        }
    }
}
