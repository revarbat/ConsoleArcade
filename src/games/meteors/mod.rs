//! Meteors: Asteroids-style: a ship that turns and thrusts, shooting rocks that split.
//! Placeholder until the game is written.
use crate::common::*;

pub const INFO: Info = Info {
    id: "meteors",
    name: "Meteors",
    logo: || vec!["METEORS".to_string()],
    tagline: "coming soon",
    help: "",
    make: |_, _, _| Box::new(Placeholder),
};

struct Placeholder;

impl Game for Placeholder {
    fn key(&mut self, _: Key) {}
    fn update(&mut self, _: &mut Vec<Sfx>) {}
    fn draw(&self, scr: &mut Screen, _: u32) { scr.put_center(scr.h as i32 / 2, "coming soon   (q = back)", C_TEXT); }
    fn resize(&mut self, _: usize, _: usize) {}
    fn score(&self) -> u32 { 0 }
    fn over(&self) -> bool { false }
}
