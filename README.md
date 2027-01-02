# Console Arcade

Seven arcade-style games drawn in text in your terminal, in color, with sound. Written in Rust.

```
             ___    ___    _  _   ___    ___    _      ___
            / __|  / _ \  | \| | / __|  / _ \  | |    | __|
           | (__  | (_) | | .` | \__ \ | (_) | | |__  | _|
            \___|  \___/  |_|\_| |___/  \___/  |____| |___|
```

## Build

You need Rust ([rustup.rs](https://rustup.rs), or `brew install rust` on macOS).

```sh
cargo run --release
```

On Linux, real sound needs the ALSA dev files to build:

- Debian/Ubuntu: `sudo apt install libasound2-dev pkg-config`
- Fedora: `sudo dnf install alsa-lib-devel pkgconf`

If you can't install them, build without sound. The games then use the terminal bell:

```sh
cargo run --release --no-default-features
```

The games run on macOS and Linux. They do not run on Windows, because they use `stty`.

## Play

Choose a game with ↑ ↓, or type the first letters of its name, and press Space or Enter. The games you play most are at the top. Each game has its own title screen and its own high score table.

These keys work in every game (in the menu, letters spell names, so `w` `a` `s` `d` are not arrows there):

| Key | Action |
|-----|--------|
| `w` `a` `s` `d` | Same as the arrows ↑ ← ↓ → |
| Space | Start (on a title screen) |
| `p` | Pause / resume |
| `q` | Back: game → title screen → menu → quit. During a game it asks first: `y` quits, `n` plays on |
| Ctrl-C | Quit at once |

### The games

| Game | Style | Keys |
|------|-------|------|
| **Sentinel** | Side-scrolling shooter. Save the humanoids `Y` from the landers `<o>`. | arrows fly, Space fire, `b` smart bomb |
| **Meteors** | Turn and thrust in open space. Shoot the rocks; big rocks split. | ← → turn, ↑ thrust, Space fire, ↓ hyperspace |
| **Burrow** | Dig tunnels. Harpoon the critters and pump them until they pop, or drop rocks on them. | arrows dig, Space harpoon (again to pump) |
| **Vortex** | Ride the rim of a tube and shoot what climbs up out of it. | ← → move, Space fire, `b` zapper (once a level) |
| **Armada** | A fleet marches across and down. Hide behind the bunkers and shoot back. | ← → move, Space fire |
| **Swarm** | A swarm flies into formation, then dives at you. A diving commander `<#>` shields its escorts: hit it first. | ← → move, Space fire |
| **Crypt** | Crawl a dungeon seen over your shoulder in 3D. Fight 18 kinds of monster with blades, bows, wands and potions, find each floor's treasure, and beat the lich king on floor 10. | ↑ ↓ step, ← → turn, Shift+← → or `A` `D` strafe, Space hit, Tab or Return shoot, `r` pack, `c` door or disarm a trap, `m` map, `>` stairs, shrine or take from the floor |

In Crypt, you start with a short sword, a short bow and leather armor. Space hits with what you hold, and Tab (or Return) shoots. You find better things on the floor and on dead monsters. A monster shows `/!\` just before it strikes: step away, and it hits nothing. Red dragons breathe fire down the corridor, blue ones ice that slows you, and yellow ones lightning that numbs your hands: step aside. Cut off a hydra's head and two grow back, unless you burn the stump. Each hydra has a potion of fire somewhere on its floor. Walk into a door to open it, and press `c` to shut it again. Nothing can hurt you through a shut door, but monsters with hands open it when they hear you, and ghosts and wraiths drift through. A stone in the floor that looks a little wrong is a trap: walk round it, or face it from a step away and press `c` to disarm it. You start with a 25% chance. Each trap you disarm makes you better, first by 5% and then by less and less, up to 99%. If your hand slips, it goes off. Some doors are trapped too: look at the ring, and press `c` before you walk in. Most floors hide a secret room: look for a thin crack in a wall close by, and hit it with your weapon.

The pack (`r`) has slots for 3 suits of armor, 4 melee weapons, 5 ranged weapons, 8 potions and 8 scrolls. The arrow keys pick a thing, Space uses it, and `x` drops it. You use one armor, one melee weapon and one ranged weapon at a time.

- **Melee weapons** cut, crush or pierce. Each monster is weak to some sorts of harm and resists others: crushing breaks skeletons, spiders and mimics, but not slimes, bats or trolls. `src/games/crypt/weakness.txt` has the whole table. `src/games/crypt/items.txt` has the numbers of all weapons, potions and scrolls. Spears and halberds reach 2 squares.
- **Ranged weapons**: bows need arrows, crossbows need bolts, slings need stones. Half of what you shoot can be picked up again. Wands and staves hold magic that fills up slowly.
- **Shrines** fill all your ammo and magic for gold.
- **Potions** wait until you drink them: healing, might (blows hit twice as hard) and charging (fills your wands). Pick fire, freeze or lightning to throw it with Tab. Or press `c` to put it on a melee weapon, bow, crossbow or sling: it stays for 30 seconds. Fire keeps burning, ice makes a monster slow, and lightning stuns it and stops its magic for a moment. You can have all three on one weapon.
- **Scrolls**, 1 to 5 on each floor: upgrade (+1 for a weapon or armor you pick), strength (1 more slot of each sort), mapping, sight (shows monsters through walls), truth (tells what is cursed), cleansing (breaks curses), bubble, ward, flame cloak, ice wall, blink, frost nova, escape (takes you to the stairs), and resist fire, freeze or shock (the armor you wear halves that harm for good).
- **Curses**: a `?` after a name means you don't know yet. One thing in four is cursed: it is bad, and once you use it, it won't come off until you read a scroll of cleansing.

Terminals do not send a key-release signal. So a held key repeats after a short delay, and in some games (Sentinel, Meteors) your ship slides to a stop when you let go.

### Screenshots

| | |
|---|---|
| ![Sentinel](docs/screenshots/sentinel.svg) Sentinel | ![Meteors](docs/screenshots/meteors.svg) Meteors |
| ![Burrow](docs/screenshots/burrow.svg) Burrow | ![Vortex](docs/screenshots/vortex.svg) Vortex |
| ![Armada](docs/screenshots/armada.svg) Armada | ![Swarm](docs/screenshots/swarm.svg) Swarm |
| ![Crypt](docs/screenshots/crypt.svg) Crypt | |

### High scores

Each game keeps its top 10 scores in `~/.console_arcade/<game>.scores`. When you get a high score, type your 3 initials and press Enter. To reset a table, delete its file. `<game>.plays` counts how often you started the game.

## Notes

- Your terminal must be at least 60×20. If you make the window smaller while you play, the game pauses.
- At start, the arcade checks your terminal (using `tput`). It uses 256 colors if the terminal supports them, 16 colors if not, and no color on very old terminals. To turn off color, set `NO_COLOR=1`.
- If the terminal cannot move the cursor (for example `TERM=dumb`), or if you run the arcade through a pipe, it tells you why and stops.
- Burrow, Armada and Crypt use a few block and symbol characters (█ ▓ ▒ ░ Θ). Use a UTF-8 terminal (all modern ones are).
- To play without sound, set `NO_SOUND=1`. You then get the terminal bell.
- If there is no sound and no bell, turn on the audible bell in your terminal settings.

## Code layout

```
src/main.rs            the menu
src/common/            shared code
  term.rs              terminal checks, raw mode, keyboard
  screen.rs            the text screen, colors, big title letters
  audio.rs             sound effects (made in code) and the bell fallback
  scores.rs            high score files
  shell.rs             title screen, pause, game over, initials; the Game trait
src/games/<game>/      one folder per game
```

To add a game: make `src/games/<id>/mod.rs` with a `pub const INFO: Info` and a type that implements `Game` (see `src/common/shell.rs`), then add it to `src/games/mod.rs`.

## Tests

```sh
cargo test
```

To see which lines the tests run (100% of them, last we looked), you need LLVM's `llvm-cov` and `llvm-profdata` (`brew install llvm`):

```sh
tests/coverage.sh
```

To make the screenshots again after you change a game:

```sh
cargo test screenshots -- --ignored
```

## License

MIT. See [LICENSE](LICENSE).
