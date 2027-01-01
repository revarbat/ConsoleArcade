//! What hurts a monster, and the spells that wands, staves and scrolls hold.
use crate::common::*;

/// Spirit is only for show (wards, blinks, a necromancer's bolts): nothing of yours does harm with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Element { Fire, Frost, Storm, Spirit }
use Element::*;

impl Element {
    /// Name and colour.
    pub fn look(self) -> (&'static str, u8) {
        match self { Fire => ("fire", C_ORANGE), Frost => ("freeze", C_LIGHT_CYAN), Storm => ("shock", C_YELLOW), Spirit => ("spirit", C_PINK) }
    }
}

/// What a blow is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Harm { Cut, Crush, Pierce, Magic(Element) }

impl Harm {
    pub fn name(self) -> &'static str { match self { Harm::Cut => "cut", Harm::Crush => "crush", Harm::Pierce => "pierce", Harm::Magic(e) => e.look().0 } }
    pub fn element(self) -> Option<Element> { if let Harm::Magic(e) = self { Some(e) } else { None } }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spell { Firebolt, IceShard, Lightning, Steam, Fireburst, Hail, ChainStorm, FireWall, Ward, FlameCloak, IceWall, Blink, FrostNova }

impl Spell {
    pub fn element(self) -> Element {
        match self {
            Spell::Firebolt | Spell::Steam | Spell::Fireburst | Spell::FireWall | Spell::FlameCloak => Fire,
            Spell::IceShard | Spell::Hail | Spell::IceWall | Spell::FrostNova => Frost,
            Spell::Lightning | Spell::ChainStorm => Storm,
            Spell::Ward | Spell::Blink => Spirit,
        }
    }
}

/// A square under a spell for a while.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone { Fire, Steam, Ice }
