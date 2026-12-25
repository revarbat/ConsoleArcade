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

/// Makes the README screenshots: plays each game a little, then saves a frame to
/// docs/screenshots/<id>.svg. Run it with `cargo test screenshots -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn screenshots() {
    use crate::common::{Key, Rng, Screen};
    std::fs::create_dir_all("docs/screenshots").unwrap();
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
        std::fs::write(format!("docs/screenshots/{}.svg", info.id), scr.svg()).unwrap();
    }
}
