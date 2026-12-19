# Defender (ASCII)

A Defender-style arcade shooter drawn in text in your terminal. Written in Rust.

```
SCORE 001350  HI 009999  SHIPS 3  BOMBS 2  HUMANS 9  WAVE 2
================================================================
        -==>  -----=          <o>
                                         }X{
                     Y
      ________________/     \___   Y    _______
```

## Build

You need Rust ([rustup.rs](https://rustup.rs), or `brew install rust` on macOS).

```sh
cargo run --release
```

On Linux, real sound needs the ALSA dev files to build:

- Debian/Ubuntu: `sudo apt install libasound2-dev pkg-config`
- Fedora: `sudo dnf install alsa-lib-devel pkgconf`

If you can't install them, build without sound. The game then uses the terminal bell:

```sh
cargo run --release --no-default-features
```

The game runs on macOS and Linux. It does not run on Windows, because it uses `stty`.

## Play

| Key | Action |
|-----|--------|
| ← → | Fly left / right (tap or hold to speed up) |
| ↑ ↓ | Move up / down |
| Space | Fire |
| `b` or Enter | Smart bomb: destroys every enemy on screen |
| `p` | Pause / resume |
| `q` or Ctrl-C | Quit |

- **Landers** `<o>` try to take the **humanoids** `Y` away. A humanoid blinks red when a lander holds it.
- If a lander carries a humanoid to the top, the humanoid dies. The lander becomes a **mutant** `}X{`, which chases you.
- Shoot the lander, and the humanoid falls. Catch it with your ship, then fly to the lowest row to put it down.
- The row under the score is the **scanner**. It shows the whole world: `x` enemy, `.` humanoid, `@` you, and `[ ]` your view.
- You start with 3 ships and 3 smart bombs. Every 10,000 points gives you 1 more of each. You get 10 new humanoids every 5 waves.

### Scoring

| Event | Points |
|-------|--------|
| Enemy destroyed | 150 |
| Falling humanoid caught | 500 |
| Humanoid set down safely | 500 |
| Humanoid lands safely after a short fall | 250 |
| End of wave, for each humanoid alive | 100 × wave |

### High scores

The top 10 scores are saved in `~/.defender_scores`. When you get a high score, type your 3 initials and press Enter. To reset the table, delete the file.

## Notes

- At start, the game checks your terminal (using `tput`). It uses 256 colors if the terminal supports them, 16 colors if not, and no color on very old terminals. To turn off color, set `NO_COLOR=1`.
- If the terminal cannot move the cursor (for example `TERM=dumb`), or if you run the game through a pipe, the game tells you why and stops.
- Your terminal must be at least 60×16. If you make the window smaller while you play, the game pauses.
- Most terminals do not send a key-release signal. So the ship slides to a stop slowly when you let go.
- If there is no sound and no bell, turn on the audible bell in your terminal settings.

## Tests

```sh
cargo test
```
