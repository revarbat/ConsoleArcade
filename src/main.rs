//! Console Arcade: classic-style arcade games drawn in text in the terminal.
//! The menu lives here; shared code is in common/, each game in games/<id>/.
mod common;
mod games;

use common::shell::{self, Ctx, Exit};
use common::*;

fn main() {
    let colors = match term::check() {
        Ok(c) => c,
        Err(msg) => { eprintln!("{}", msg); std::process::exit(1); }
    };
    // open audio before raw mode, so any ALSA warnings print as normal lines
    let audio = audio::Audio::new();
    let _term = term::Term::enter();
    let mut ctx = Ctx::new(term::spawn_input(), audio, colors);
    menu(&mut ctx);
}

/// Every game with its best score, the most played first.
fn list() -> Vec<(&'static Info, u32)> {
    let mut games = games::ALL.to_vec();
    games.sort_by_cached_key(|g| std::cmp::Reverse(scores::plays(g.id)));
    games.into_iter().map(|g| (g, scores::best(&scores::load(g.id)))).collect()
}

/// Pick a game with the arrows, start it with space or Enter.
fn menu(ctx: &mut Ctx) {
    let mut games = list();
    let mut sel = 0;
    loop {
        let Some(keys) = ctx.frame() else { return };
        for k in keys {
            match k.wasd() {
                Key::Up => sel = (sel + games.len() - 1) % games.len(),
                Key::Down => sel = (sel + 1) % games.len(),
                Key::Char(b' ' | b'\r') => {
                    let played = games[sel].0;
                    if let Exit::Quit = shell::run(played, ctx) { return; }
                    games = list();
                    sel = games.iter().position(|g| g.0.id == played.id).unwrap_or(0); // stay on it, wherever it went
                }
                Key::Char(b'q' | b'Q') => return,
                _ => {}
            }
        }
        let (tick, scr) = (ctx.tick, &mut ctx.scr);
        scr.clear();
        scr.stars(tick);
        for (i, line) in big_text("CONSOLE").iter().chain(big_text("ARCADE").iter()).enumerate() {
            scr.put_center(1 + i as i32, line, C_RAINBOW[(i + tick as usize / 4) % C_RAINBOW.len()]);
        }
        for (i, (g, best)) in games.iter().enumerate() {
            let line = format!("{} {:<10} HI {:06}", if i == sel { ">" } else { " " }, g.name.to_uppercase(), best);
            let col = if i == sel { if tick / 8 % 2 == 0 { C_YELLOW } else { C_ORANGE } } else { C_TEXT };
            scr.put_center(10 + i as i32, &line, col);
        }
        scr.put_center(scr.h as i32 - 2, "arrows/ws choose   space play   q quit", C_DIM);
        ctx.present(&[]);
    }
}
