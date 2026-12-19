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

/// Pick a game with the arrows, start it with space or Enter.
fn menu(ctx: &mut Ctx) {
    let games = &games::ALL;
    let mut best: Vec<u32> = games.iter().map(|g| scores::best(&scores::load(g.id))).collect();
    let mut sel = 0;
    loop {
        let Some(keys) = ctx.frame() else { return };
        for k in keys {
            match k.wasd() {
                Key::Up => sel = (sel + games.len() - 1) % games.len(),
                Key::Down => sel = (sel + 1) % games.len(),
                Key::Char(b' ' | b'\r') => {
                    if let Exit::Quit = shell::run(games[sel], ctx) { return; }
                    best[sel] = scores::best(&scores::load(games[sel].id));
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
        for (i, g) in games.iter().enumerate() {
            let line = format!("{} {:<10} HI {:06}", if i == sel { ">" } else { " " }, g.name.to_uppercase(), best[i]);
            let col = if i == sel { if tick / 8 % 2 == 0 { C_YELLOW } else { C_ORANGE } } else { C_TEXT };
            scr.put_center(10 + i as i32, &line, col);
        }
        scr.put_center(scr.h as i32 - 2, "arrows/ws choose   space play   q quit", C_DIM);
        ctx.present(&[]);
    }
}
