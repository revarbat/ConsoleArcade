//! Rune magic: load one or two runes, then cast. Every pair is a spell of its own.
use crate::common::*;

/// The four runes, on keys 1 to 4. Also what hurts a monster (None = steel).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Rune { Fire, Frost, Storm, Spirit }
use Rune::*;

impl Rune {
    pub const ALL: [Rune; 4] = [Fire, Frost, Storm, Spirit];
    /// Name, sign and colour.
    pub fn look(self) -> (&'static str, char, u8) {
        match self { Fire => ("fire", '^', C_ORANGE), Frost => ("frost", '*', C_LIGHT_CYAN), Storm => ("storm", 'z', C_YELLOW), Spirit => ("spirit", '+', C_PINK) }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spell { Firebolt, IceShard, Lightning, Ward, Fireburst, FrostNova, ChainStorm, Mend, Steam, FireWall, FlameCloak, Hail, IceWall, Blink }

impl Spell {
    /// The spell for one or two loaded runes, in any order.
    pub fn of(runes: &[Rune]) -> Spell {
        let mut r = runes.to_vec();
        r.sort();
        match r[..] {
            [Fire] => Spell::Firebolt,
            [Frost] => Spell::IceShard,
            [Storm] => Spell::Lightning,
            [Fire, Fire] => Spell::Fireburst,
            [Fire, Frost] => Spell::Steam,
            [Fire, Storm] => Spell::FireWall,
            [Fire, Spirit] => Spell::FlameCloak,
            [Frost, Frost] => Spell::FrostNova,
            [Frost, Storm] => Spell::Hail,
            [Frost, Spirit] => Spell::IceWall,
            [Storm, Storm] => Spell::ChainStorm,
            [Storm, Spirit] => Spell::Blink,
            [Spirit, Spirit] => Spell::Mend,
            _ => Spell::Ward,
        }
    }

    /// Name, mana cost and what it does.
    pub fn info(self) -> (&'static str, i32, &'static str) {
        match self {
            Spell::Firebolt => ("Firebolt", 3, "a bolt that sets a foe on fire"),
            Spell::IceShard => ("Ice Shard", 2, "freezes; blows on ice hit twice"),
            Spell::Lightning => ("Lightning", 4, "hits everything in line ahead"),
            Spell::Ward => ("Ward", 3, "soaks up the next blows"),
            Spell::Fireburst => ("Fireburst", 6, "a bolt that blows up all around"),
            Spell::FrostNova => ("Frost Nova", 5, "freezes all close to you"),
            Spell::ChainStorm => ("Chain Storm", 7, "leaps from foe to foe"),
            Spell::Mend => ("Mend", 6, "heals you"),
            Spell::Steam => ("Steam", 4, "a scalding cloud that blinds"),
            Spell::FireWall => ("Fire Wall", 5, "the floor ahead burns for a while"),
            Spell::FlameCloak => ("Flame Cloak", 5, "burns whoever strikes you"),
            Spell::Hail => ("Hail", 6, "ice rains on the squares ahead"),
            Spell::IceWall => ("Ice Wall", 4, "blocks the way ahead"),
            Spell::Blink => ("Blink", 3, "leaps ahead, past any foe"),
        }
    }
}

/// All 14 spells by their runes, single ones first.
pub fn book() -> Vec<Vec<Rune>> {
    let pairs = Rune::ALL.iter().enumerate().flat_map(|(i, &a)| Rune::ALL[i..].iter().map(move |&b| vec![a, b]));
    Rune::ALL.iter().map(|&r| vec![r]).chain(pairs).collect()
}

/// A square under a spell for a while.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone { Fire, Steam, Ice }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pair_is_its_own_spell_in_any_order() {
        let all: Vec<Spell> = book().iter().map(|r| Spell::of(r)).collect();
        for r in book() { assert_eq!(Spell::of(&r), Spell::of(&r.iter().rev().copied().collect::<Vec<_>>())); }
        assert_eq!(all.len(), 14);
        for (i, s) in all.iter().enumerate() { assert!(!all[..i].contains(s), "{s:?} twice"); assert!(s.info().2.len() <= 33, "{s:?} is cut off in the book at 60 wide"); }
    }
}
