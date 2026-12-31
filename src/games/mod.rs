//! One folder per game. To add a game: make games/<id>/mod.rs with a `pub const INFO: Info`
//! and a type that implements `Game`, then list it here.
use crate::common::Info;

pub mod sentinel;
pub mod meteors;
pub mod burrow;
pub mod vortex;
pub mod armada;
pub mod swarm;
pub mod crypt;

pub const ALL: [&Info; 7] = [&sentinel::INFO, &meteors::INFO, &burrow::INFO, &vortex::INFO, &armada::INFO, &swarm::INFO, &crypt::INFO];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{Key, Rng, Screen};

    #[test]
    fn titles_fit_the_smallest_window() {
        for g in ALL {
            let logo = (g.logo)();
            let wide = logo[0].chars().count();
            assert!(logo.len() == 4 && wide <= 56 && logo.iter().all(|r| r.chars().count() == wide), "{}", g.id);
            assert!(g.help.chars().count() <= 60 && g.tagline.chars().count() <= 60, "{}", g.id);
        }
    }

    #[test]
    fn the_pause_screen_lists_every_key() {
        for g in ALL {
            let mut scr = Screen::new(60, 20);
            scr.put(0, 0, "the HUD", 7);
            crate::common::shell::draw_pause(&mut scr, g, true);
            let text = scr.text();
            println!("{text}"); // cargo test pause_screen -- --nocapture
            assert!(text.starts_with("the HUD") && text.contains("P A U S E D") && text.contains("q = title"), "{text}");
            for (key, what) in g.keys { assert!(key.len() < 12 && text.contains(&format!("  {key:<12}{what}  ")), "{key} in {}", g.id); }
        }
    }

    /// Mashes the keys in every game, at several window sizes, until it is over a few times.
    #[test]
    fn every_game_plays_to_the_end() {
        std::thread::scope(|s| for info in ALL {
            s.spawn(move || for seed in 1..=3 {
                let mut rng = Rng::new(seed * 7919);
                let (mut w, mut h) = (60, 20);
                let mut g = (info.make)(w, h, seed);
                let keys = [Key::Left, Key::Right, Key::Up, Key::Down, Key::Char(b' '), Key::Char(b' '), Key::Char(b' '), Key::Char(b'z')];
                let (mut score, mut after) = (0, 0);
                for t in 0..6_000 {
                    if t % 3 == 0 { g.key(keys[rng.below(keys.len())]); }
                    if t % 500 == 499 {
                        (w, h) = [(80, 24), (60, 20), (133, 41)][rng.below(3)];
                        g.resize(w, h);
                    }
                    let mut sfx = vec![];
                    g.update(&mut sfx);
                    assert!(sfx.len() < 100, "{}", info.id);
                    assert!(g.score() >= score, "{}: the score only goes up", info.id);
                    score = g.score();
                    if t % 5 == 0 || after > 0 {
                        let mut scr = Screen::new(w, h);
                        g.draw(&mut scr, 987_654);
                        assert!(scr.text().lines().next().unwrap().contains("987654"), "{}: the high score is on row 0", info.id);
                    }
                    if g.over() { after += 1; }
                    if after > 60 { break; } // the end goes on moving behind the shell's panel
                }
            });
        });
    }
}

/// Makes the README screenshots: plays each game a little, then saves a frame to
/// docs/screenshots/<id>.svg. Run it with `cargo test screenshots -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn screenshots() {
    use crate::common::{Key, Rng, Screen};
    let dir = std::env::var("SHOTS").unwrap_or("docs/screenshots".into()); // SHOTS=folder puts them elsewhere
    std::fs::create_dir_all(&dir).unwrap();
    for (info, frames) in ALL.iter().zip([400, 300, 500, 300, 250, 350, 0]) {
        let (w, h) = (80, 24);
        let mut g = (info.make)(w, h, 12345);
        let mut rng = Rng::new(99);
        // Crypt gets a set-up scene; the rest play themselves for a while
        let frames = if info.id == "crypt" { g = crypt::screenshot(); 0 } else { frames };
        for f in 0..frames {
            // a few random keys a second, fire most of all
            if f % 4 == 0 {
                let keys = [Key::Left, Key::Right, Key::Up, Key::Down, Key::Char(b' '), Key::Char(b' '), Key::Char(b' ')];
                g.key(keys[rng.below(keys.len())]);
            }
            g.update(&mut vec![]);
        }
        let mut scr = Screen::new(w, h);
        g.draw(&mut scr, 0);
        println!("== {}\n{}", info.id, scr.text());
        std::fs::write(format!("{dir}/{}.svg", info.id), scr.svg()).unwrap();
    }
}
