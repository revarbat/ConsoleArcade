//! What you carry: scrolls, a sword and armor.
use super::*;

const SIGHT_FRAMES: u32 = 900; // half a minute
pub const BUBBLE_FRAMES: u32 = 150;
const MOST_PLUS: i32 = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scroll { Mapping, Sight, Sharpness, Mail, Truth, Cleansing, Bubble, Escape }
use Scroll::*;

impl Scroll {
    /// In the order of the keys 1 to 8 in the pack.
    pub const ALL: [Scroll; 8] = [Mapping, Sight, Sharpness, Mail, Truth, Cleansing, Bubble, Escape];
    /// Name, and what it does, in at most 36 letters.
    pub fn info(self) -> (&'static str, &'static str) {
        match self {
            Mapping => ("mapping", "puts all of this floor on your map"),
            Sight => ("sight", "you see foes through walls, 30 s"),
            Sharpness => ("sharpness", "your sword gets +1"),
            Mail => ("mail", "your armor gets +1"),
            Truth => ("truth", "shows which gear here is cursed"),
            Cleansing => ("cleansing", "breaks the curse on what you wear"),
            Bubble => ("bubble", "nothing can hurt you for 5 s"),
            Escape => ("escape", "takes you to the stairs down"),
        }
    }
}

/// A sword or a suit of armor. Each plus of a sword is one more damage; each plus of armor stops
/// a tenth of a blow. A cursed one has a minus, and won't come off.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gear { pub armor: bool, pub plus: i32, pub cursed: bool, pub known: bool }

impl Gear {
    /// What you start with: the sword, then the armor.
    pub const PLAIN: [Gear; 2] = [Gear { armor: false, plus: 0, cursed: false, known: true }, Gear { armor: true, plus: 0, cursed: false, known: true }];

    /// Something a floor may hold: better further down, but one in three is cursed.
    pub fn random(rng: &mut Rng, floor: u32) -> Gear {
        let (armor, cursed) = (rng.below(2) == 0, rng.below(3) == 0);
        let plus = if cursed { -1 - rng.below(2) as i32 } else { (1 + floor as i32 / 5).min(MOST_PLUS) };
        Gear { armor, plus, cursed, known: false }
    }

    pub fn kind(self) -> &'static str { if self.armor { "armor" } else { "sword" } }

    pub fn name(self) -> String {
        if !self.known { return format!("unknown {}", self.kind()); }
        format!("{}{} {:+}", if self.cursed { "cursed " } else { "" }, self.kind(), self.plus)
    }

    pub fn col(self) -> u8 { if !self.known { C_TEXT } else if self.cursed { C_PURPLE } else if self.plus > 0 { C_LIGHT_CYAN } else { C_WHITE } }
}

impl Crypt {
    /// Scrolls, 1 to 5 of them but mostly 1 or 2, and now and then a sword or armor.
    pub fn strew(&mut self) {
        let mut n = 1;
        while n < 5 && self.rng.below(5) < 2 { n += 1; }
        for k in 0..=n {
            // the strong ones are rarer: they get a second roll
            let mut s = Scroll::ALL[self.rng.below(8)];
            if matches!(s, Sharpness | Mail | Bubble) { s = Scroll::ALL[self.rng.below(8)]; }
            let loot = if k < n { Loot::Scroll(s) } else if self.rng.below(3) == 0 { Loot::Gear(Gear::random(&mut self.rng, self.floor)) } else { return };
            let bare = |g: &Crypt, p| g.altar != Some(p) && !g.map.traps.iter().any(|t| t.0 == p);
            let Some((x, y)) = (0..20).find_map(|_| self.free_spot(2).filter(|&p| bare(self, p))) else { return };
            self.items.push(Item { x, y, loot });
        }
    }

    pub fn sword_dmg(&self) -> i32 { (SWORD_DMG + self.gear[0].plus).max(1) }

    /// What is left of a blow after your armor. Parts of a point are left to luck.
    pub fn armored(&mut self, dmg: i32) -> i32 {
        let plus = self.gear[1].plus;
        if plus == 0 { return dmg; }
        ((dmg as f32 * (1.0 - 0.1 * plus as f32) + self.rng.f()) as i32).max(dmg.min(1))
    }

    /// The gear at your feet.
    fn at_feet(&self) -> Option<usize> { self.items.iter().position(|it| (it.x, it.y) == self.pos && matches!(it.loot, Loot::Gear(_))) }

    /// What lies at your feet, as you step on it.
    pub fn at_gear(&mut self) {
        let Some(Item { loot: Loot::Gear(g), .. }) = self.at_feet().map(|k| &self.items[k]) else { return };
        let g = *g;
        self.say(&format!("{} here: > swaps your {}", g.name(), self.gear[g.armor as usize].name()));
    }

    /// Swaps the gear at your feet with yours. False if there is none.
    pub fn swap_gear(&mut self) -> bool {
        let Some(k) = self.at_feet() else { return false };
        let Loot::Gear(new) = &mut self.items[k].loot else { return false };
        let old = &mut self.gear[new.armor as usize];
        if old.cursed {
            let s = format!("your cursed {} won't come off!", old.kind());
            self.say(&s);
            return true;
        }
        std::mem::swap(old, new);
        old.known = true;
        let on = *old;
        self.sfx.push(if on.cursed { Sfx::Splat } else { Sfx::Rescue });
        self.say(&if on.cursed { format!("{}! it sticks to you", on.name()) } else { format!("you wear the {}", on.name()) });
        true
    }

    /// A key in the pack: 1 to 8 reads a scroll, r shuts it.
    pub fn pack_key(&mut self, k: Key) {
        match k {
            Key::Char(b'r' | b'R') => self.show_pack = false,
            Key::Char(c @ b'1'..=b'8') if self.scrolls[(c - b'1') as usize] > 0 => {
                self.show_pack = false;
                let s = Scroll::ALL[(c - b'1') as usize];
                if self.read(s) { self.scrolls[s as usize] -= 1; self.blessed = 40; }
            }
            _ => {}
        }
    }

    /// The magic of a scroll. False if it would be a waste: then you keep it.
    fn read(&mut self, s: Scroll) -> bool {
        let (mut sound, mut text) = (Sfx::Rescue, String::new());
        match s {
            Mapping => {
                for y in 0..self.map.h { for x in 0..self.map.w {
                    // the floor and the walls round it: a secret room stays a secret
                    let near = (-1..=1).any(|b| (-1..=1).any(|a| !matches!(self.map.get(x + a, y + b), Cell::Wall)));
                    if near { self.map.seen[(y * self.map.w + x) as usize] = true; }
                } }
                text += "you know this floor now: m shows it";
            }
            Sight => { self.sight = SIGHT_FRAMES; text += "the walls turn thin: you see your foes"; }
            Sharpness | Mail => {
                let g = &mut self.gear[(s == Mail) as usize];
                if g.plus >= MOST_PLUS { let t = format!("your {} can't get better", g.name()); self.say(&t); return false; }
                g.plus += 1;
                text = format!("you have a {} now", g.name());
            }
            Truth => {
                let (mut n, mut bad) = (0, 0);
                for it in &mut self.items {
                    if let Loot::Gear(g) = &mut it.loot { if !g.known { g.known = true; n += 1; bad += g.cursed as i32; } }
                }
                if n == 0 { self.say("no unknown gear on this floor: keep it"); return false; }
                text += if bad > 0 { "the gear on this floor is cursed!" } else { "the gear on this floor is safe" };
            }
            Cleansing => {
                if !self.gear.iter().any(|g| g.cursed) { self.say("you wear nothing cursed: keep it"); return false; }
                for g in self.gear.iter_mut().filter(|g| g.cursed) { (g.cursed, g.plus) = (false, g.plus.max(0)); }
                text += "the curse is broken";
            }
            Bubble => { self.bubble = BUBBLE_FRAMES; text += "a bubble closes round you"; }
            Escape => {
                // on the stairs, or as near to them as nothing stands
                let Some(stairs) = self.stairs else { self.say("there are no stairs here"); return false };
                let from = self.map.steps_to(stairs, true);
                let free = |p: &(i32, i32)| self.map.open(p.0, p.1) && self.monster_at(p.0, p.1).is_none() && !self.zone_at(*p, Zone::Ice);
                let Some(p) = (0..self.map.h).flat_map(|y| (0..self.map.w).map(move |x| (x, y))).filter(free).min_by_key(|p| from[(p.1 * self.map.w + p.0) as usize]) else { return false };
                self.flash(self.pos, Rune::Spirit);
                (self.pos, self.glide, self.stuck, self.fade) = (p, (0, (0, 0)), 0, FADE_FRAMES);
                self.flash(p, Rune::Spirit);
                self.arrive();
                sound = Sfx::Warp;
            }
        }
        if !text.is_empty() { self.say(&text); }
        self.sfx.push(sound);
        true
    }

    /// The pack: your scrolls and gear.
    pub fn draw_pack(&self, scr: &mut Screen) {
        let (w, h) = (scr.w as i32, scr.h as i32);
        scr.fill(0, 1, scr.w, scr.h - 1);
        let (x, y) = ((w - 56).max(0) / 2, ((h - 18) / 2).max(1));
        scr.put_center(y, "Y O U R   P A C K", C_GOLD);
        for (dx, head) in [(0, "KEY"), (5, "SCROLL"), (16, "HAVE"), (22, "WHAT IT DOES")] { scr.put(x + dx, y + 2, head, C_CYAN); }
        for (i, s) in Scroll::ALL.into_iter().enumerate() {
            let (y, n, (name, what)) = (y + 3 + i as i32, self.scrolls[i], s.info());
            let col = |c: u8| if n > 0 { c } else { 238 };
            scr.put(x + 1, y, &(i + 1).to_string(), col(C_YELLOW));
            scr.put(x + 5, y, name, col(C_WHITE));
            scr.put(x + 16, y, &format!("{n:>3}"), col(C_LIGHT_CYAN));
            scr.put(x + 22, y, what, col(C_TEXT));
        }
        let [sword, armor] = self.gear;
        scr.put(x, y + 12, "GEAR AND SKILL", C_CYAN);
        scr.put(x + 5, y + 13, &sword.name(), sword.col());
        scr.put(x + 22, y + 13, &format!("{} damage a blow", self.sword_dmg()), C_TEXT);
        scr.put(x + 5, y + 14, &armor.name(), armor.col());
        scr.put(x + 22, y + 14, &if armor.plus < 0 { format!("blows hurt {}% more", -10 * armor.plus) } else { format!("stops {}% of each blow", 10 * armor.plus) }, C_TEXT);
        scr.put(x + 5, y + 15, "disarm traps", C_WHITE);
        scr.put(x + 22, y + 15, &format!("{}% chance ({} so far)", self.knack(), self.disarmed), C_TEXT);
        scr.put_center(h - 1, "1-8 reads a scroll   r back", C_CYAN);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{on, put, HALL};
    use super::*;

    /// Opens the pack and reads this scroll, of which you get one.
    fn read(g: &mut Crypt, s: Scroll) {
        g.scrolls[s as usize] = 1;
        g.key(Key::Char(b'r'));
        assert!(g.show_pack);
        g.key(Key::Char(b'1' + s as u8));
        assert!(!g.show_pack);
    }
    fn drop_gear(g: &mut Crypt, x: i32, y: i32, armor: bool, plus: i32, cursed: bool) {
        g.items.push(Item { x, y, loot: Loot::Gear(Gear { armor, plus, cursed, known: false }) });
    }
    fn left(g: &Crypt, s: Scroll) -> u32 { g.scrolls[s as usize] }

    #[test]
    fn each_floor_has_1_to_5_scrolls_and_some_have_gear() {
        let (mut count, mut gear, mut cursed) = ([0; 6], 0, 0);
        for seed in 1..=60 {
            let mut g = Crypt::new(60, 20, seed);
            for _ in 0..5 {
                count[g.items.iter().filter(|i| matches!(i.loot, Loot::Scroll(_))).count()] += 1;
                for i in &g.items { if let Loot::Gear(q) = i.loot { gear += 1; cursed += q.cursed as i32; assert!(q.cursed == (q.plus < 0) && !q.known); } }
                g.descend();
            }
        }
        assert!(count[0] == 0 && count[1] > count[2] && count[2] > count[3] && count[4] > 0 && count[5] > 0, "{count:?}");
        assert!((70..130).contains(&gear) && (15..55).contains(&cursed), "{gear} pieces, {cursed} cursed");
    }

    #[test]
    fn nothing_is_strewn_where_there_is_no_room() {
        let mut g = on(&["###", "#.#", "###"], 1, 1);
        g.strew();
        assert!(g.items.is_empty());
    }

    #[test]
    fn you_pick_scrolls_up_and_read_them_from_the_pack() {
        let mut g = on(&["###", "#.#", "#.#", "###"], 1, 2);
        g.items.push(Item { x: 1, y: 1, loot: Loot::Scroll(Bubble) });
        g.key(Key::Up);
        assert_eq!(left(&g, Bubble), 1);
        g.key(Key::Char(b'r'));
        let tick = g.tick;
        g.update(&mut vec![]);
        assert_eq!(g.tick, tick, "the world stops");
        g.key(Key::Char(b'1')); // you have none of these
        assert!(g.show_pack);
        g.key(Key::Char(b'r'));
        assert!(!g.show_pack && left(&g, Bubble) == 1);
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
    fn sword_and_armor_get_better_up_to_a_point() {
        let mut g = on(&HALL, 5, 7);
        for n in 1..=MOST_PLUS { read(&mut g, Sharpness); read(&mut g, Mail); assert_eq!([g.gear[0].plus, g.gear[1].plus], [n; 2]); }
        read(&mut g, Mail);
        assert_eq!((left(&g, Mail), g.gear[1].plus), (1, MOST_PLUS), "a waste, so you keep it");
        put(&mut g, Kind::Troll, 5, 6);
        let hp = g.monsters[0].hp;
        g.key(Key::Char(b' '));
        assert_eq!(hp - g.monsters[0].hp, 6);
        let n = (0..400).map(|_| g.armored(4)).sum::<i32>();
        assert!((1060..1180).contains(&n), "+3 stops 30%: {n} of 1600");
        assert_eq!((g.armored(1), g.armored(0)), (1, 0), "never all of it");
        g.gear[1].plus = -2;
        assert!((0..400).map(|_| g.armored(4)).sum::<i32>() > 1850, "a curse lets more in");
    }

    #[test]
    fn a_cursed_sword_sticks_until_it_is_cleansed() {
        let mut g = on(&HALL, 5, 7);
        read(&mut g, Cleansing);
        assert_eq!(left(&g, Cleansing), 1, "nothing to cleanse");
        drop_gear(&mut g, 5, 6, false, -2, true);
        g.msg.1 = 0;
        g.key(Key::Up);
        assert!(g.msg.0.contains("unknown sword here") && g.items.len() == 1, "{}", g.msg.0);
        g.key(Key::Char(b'>'));
        assert!(g.gear[0].cursed && g.sword_dmg() == 1 && g.msg.0.contains("cursed sword -2"));
        g.key(Key::Char(b'>'));
        assert!(g.gear[0].cursed && g.msg.0.contains("won't come off"));
        read(&mut g, Cleansing);
        assert_eq!((g.gear[0].cursed, g.gear[0].plus, left(&g, Cleansing)), (false, 0, 0));
        g.key(Key::Char(b'>'));
        assert_eq!(g.gear[0], Gear::PLAIN[0], "you have your old one back");
    }

    #[test]
    fn truth_tells_what_is_cursed() {
        for (cursed, word) in [(true, "cursed"), (false, "safe")] {
            let mut g = on(&HALL, 5, 7);
            read(&mut g, Truth);
            assert_eq!(left(&g, Truth), 1, "nothing to look at");
            drop_gear(&mut g, 5, 6, true, if cursed { -1 } else { 2 }, cursed);
            read(&mut g, Truth);
            assert!(left(&g, Truth) == 0 && g.msg.0.contains(word));
            g.msg.1 = 0;
            g.key(Key::Up);
            assert!(g.msg.0.contains(if cursed { "cursed armor -1 here" } else { "armor +2 here" }), "{}", g.msg.0);
            if !cursed { g.key(Key::Char(b'>')); assert!(g.gear[1].plus == 2 && g.msg.0.contains("you wear")); }
        }
    }

    #[test]
    fn nothing_hurts_you_in_the_bubble_until_it_bursts() {
        let mut g = on(&HALL, 5, 7);
        read(&mut g, Bubble);
        assert!(!g.hit_player(9, (5, 6)) && g.hp == MAX_HP);
        for _ in 0..BUBBLE_FRAMES { g.update(&mut vec![]); }
        assert!(g.hit_player(9, (5, 6)) && g.hp == MAX_HP - 9);
    }

    #[test]
    fn escape_takes_you_to_the_stairs_or_next_to_them() {
        for (troll, end) in [(false, (3, 1)), (true, (3, 2))] {
            let mut g = on(&["#####", "#.#>#", "#.#.#", "#...#", "#####"], 1, 1);
            read(&mut g, Escape);
            assert_eq!((left(&g, Escape), g.pos), (1, (1, 1)), "no stairs known");
            g.stairs = Some((3, 1));
            if troll { put(&mut g, Kind::Troll, 3, 1); }
            read(&mut g, Escape);
            assert_eq!((left(&g, Escape), g.pos), (0, end));
        }
    }
}
