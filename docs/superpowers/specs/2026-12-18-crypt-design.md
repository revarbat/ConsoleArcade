# Crypt: a first-person dungeon crawl

## Intent

A seventh Console Arcade game. You crawl through a dungeon seen in first person,
drawn in text as a 3D corridor. Inspiration: somewhere between Rogue (random
floors, stairs down, many monster kinds) and Bard's Tale (step-by-step
first-person view). Fun to play in a terminal, like the other six games.

## Goals

- First-person step view: walls drawn in text, with depth. Side openings show
  as you pass them.
- Monsters of several kinds, each with its own skill, drawn in the view and
  smaller when farther away.
- Real-time: monsters act on their own clock, even when you stand still
  (the user's pick, over turn-based and menu fights).
- Turning is animated: the view slides sideways over a few frames
  (the user's request).
- A new random floor each level, with stairs down. Deeper = harder.

## Non-goals

- No menu fights, no party, no character classes, no inventory screen, no save.
- No smooth free movement (no raycaster).

## Anti-goals

- It must not stop feeling like the step view. Movement is square by square,
  facing one of 4 directions.

## Constraints (from the project)

- Lives in `src/games/crypt/mod.rs`, with `pub const INFO: Info` and a type that
  implements `Game` (see `src/common/shell.rs`). Listed in `src/games/mod.rs`
  and the README game table.
- The shell owns `p`, `q` and Ctrl-C. About 30 frames a second.
- Works on a screen of 60x20 and up. The view scales to the window size;
  `resize()` keeps the game going.
- Row 0 is the HUD (score, hi, HP, mana, floor).
- Use the shared palette (`C_*`), `Rng`, and the existing `Sfx` sounds. No new
  dependencies.
- One life: `over()` is true when HP reaches 0.

## Approaches

1. **Step view (picked).** Grid movement, 4 facings. The view is up to 5 depth
   slices; each slice is a smaller rectangle. Walls, side openings and far walls
   are drawn per slice. Matches Bard's Tale, with the camera pulled back over your shoulder.
2. Smooth raycaster view. Smoother, but less like Bard's Tale, and text walls
   look rough at odd angles. Dropped.

Fights: real-time (picked) over turn-based and Bard's Tale menu fights.

## Design

**Map.** Each floor is a grid of rooms joined by corridors (Rogue style), with
one stairs-down square. You start on a floor square. Squares you have seen are
remembered for the map.

**View.** The camera is over your shoulder: above you and a little behind you
(the user's request). So slice 0 is your own square, and you are drawn in it
from behind, low in the middle of the view. Slices 1..4 are the squares in
front of you. For each slice: left wall or left opening, right wall or right
opening, and a front wall if the corridor ends. Through an opening (a side
corridor, or a room), a little of the side square shows, so a monster right
beside you (or beside a farther slice) is partly visible at the edge of that
slice. Slice sizes come from the window size. Stairs show on the floor of
their slice. Monsters and missiles in a slice are drawn there, at its size.

**Turning animation.** About 6 frames. The old view slides out to one side and
the new view slides in from the other. Keys pressed during it wait until it
ends (or are dropped; builder's call).

**Keys.**

| Key | Action |
|-----|--------|
| ↑ / ↓ | step forward / back |
| ← / → | turn left / right (animated) |
| Space | sword hit on the square in front |
| `f` | fireball down the corridor (costs mana) |
| `m` | show/hide the map of seen squares |
| `>` or Enter | go down the stairs when on them |

**Attacks from the side or behind.** Monsters can hit you from any side (the
user's pick: from any side, with a warning). Beside you they are partly
visible through the over-the-shoulder view. A hit or a monster from a square
you cannot see flashes an arrow at that edge of the view and plays a sound
(builder's call on which). Ghosts follow the same rule.

**Pauses.** The world stops while the map (`m`) is open. It keeps running
during the turn animation (about 0.2 s).

**You.** HP and mana. Mana refills slowly. A short wait between sword hits.
Being hit flashes the screen (`Screen::invert`).

**Monsters.** Each kind has HP, damage, move speed, and a skill:

| Kind | Skill |
|------|-------|
| Rat | fast, weak |
| Skeleton | normal |
| Goblin archer | keeps its distance, shoots arrows down the corridor |
| Troll | slow, very strong, heals over time |
| Ghost | moves through walls, flickers |
| Mage | shoots fireballs |

Monsters chase you when they can see you, else wander. Deeper floors have more
monsters and tougher kinds. Each kind has text art at 3 sizes (near, middle,
far); past that it is one character.

**Missiles.** Arrows and fireballs move one square at a time down a line and
show in the view when in front of you.

**Loot.** Potions (HP) and gold lie on floor squares; step on them to take them.

**Score.** Gold + points per kill + a bonus per floor reached.

**Tests.** One check that a floor's map is connected and has stairs; one that a
known small map draws the expected wall characters.

## Left to the builder

- Exact numbers: HP, damage, speeds, map size, slice sizes, how many frames per
  monster step.
- The text art for walls and monsters, and colours.
- Which `Sfx` fits each event.
- How the map overlay looks.

## Changes, 2026-12-30

- The view now casts one ray per screen column, so turning is a true camera swing.
  Movement is still square by square, facing one of 4 directions.
- Magic: 4 runes, 14 spells of one or two runes, a spell book page, altars that
  raise a rune for gold.
- 18 monster kinds that come in squads, show a raised blow before they strike, and
  walk round walls. The lich king on floor 10 seals the stairs; after it, play is endless.
- Each floor hides a guarded treasure. Hunters come if you stay on a floor too long.
- `cargo test crypt_balance -- --ignored --nocapture` lets a bot play 80 runs, for tuning.
- Secret doors: 1 or 2 on a floor, where the rock has room. A thin crack shows from close by,
  and only the sword opens one (the user's pick, over walking in or a search key). Behind it is a
  small room with a prize, sometimes a guard, and about half the time a second door to another
  place. Stairs, runes and altars are never hidden there.
- Doors: 1 to 3 on a floor, where a corridor meets a room. A step or a sword blow opens one, and
  `c` opens or shuts it. A shut door stops sight, missiles, magic and most monsters; an open one
  stops nothing. By the user's rules, nothing strikes you through a shut door, only human-shaped
  monsters open one (when you are within 5 steps or they hunt you), and ghosts and wraiths drift
  through without opening it.
- Traps: 2 to 5 on a floor, more as you go down: spikes, flames, or an alarm that sets what is near
  on your trail. The only sign is a slab a shade too dark with chipped corners, seen from about 2
  steps. A trap goes off once, under you only; a sword blow from a step away breaks it.
  One door in three is rigged the same way: its ring is dull iron, not gold.
- Hydra, from floor 6: 3 heads, each with its own health. A head cut off leaves a stump, and after
  about 2 seconds two heads grow from it, up to 7 in all. Fire on the stump, or a cut while the
  hydra burns, seals it. It heals when it does not burn, and dies with no head and no open stump.
- Dragons come in three kinds, one third each, and none is hurt by its own element. All breathe
  down the whole corridor. Red: fire; weak to frost. Blue: ice, which slows your steps; weak to
  fire. Yellow: lightning, which hits at once and stops your spells for a moment; weak to steel.
