//! Armada: a fixed shooter. An alien fleet marches side to side, stepping down at
//! each edge; hide behind the bunkers and shoot it down before it lands.
use crate::common::*;

pub const INFO: Info = Info {
    id: "armada",
    name: "Armada",
    logo,
    tagline: "the fleet is landing - hold the line",
    help: "left/right move   space fire",
    keys: &[("left right", "move"), ("space", "fire")],
    make: |w, h, seed| Box::new(Armada::new(w, h, seed)),
};

// The playfield is a fixed 60x19 box (row 0 of the screen is the HUD), centred on screen,
// so a resize never changes the game.
const PW: i32 = 60;
const PH: i32 = 19;
const CY: i32 = 17; // cannon row; the fleet reaching it lands
const GROUND: i32 = 18;
const BUNKER_Y: i32 = 13;
const ROWS: usize = 5;
const COLS: usize = 8;
const GAP: i32 = 5; // columns from one alien to the next
const BONUS_EVERY: u32 = 1500;

const SHAPES: [[&str; 2]; 3] = [["/o\\", "\\o/"], ["{@}", "}@{"], ["d=b", "q=p"]];
const POINTS: [u32; 3] = [30, 20, 10];
const ROW_COL: [u8; ROWS] = [C_RED, C_ORANGE, C_YELLOW, C_CYAN, C_MAGENTA];
const BUNKER: [&str; 3] = [" ##### ", "#######", "##   ##"];
const BLOCKS: [char; 4] = [' ', '░', '▓', '█'];
const STEPS: [Sfx; 4] = [Sfx::Step1, Sfx::Step2, Sfx::Step3, Sfx::Step4];

/// "ARMADA" in big letters; big_text has no M, so that one is drawn here.
fn logo() -> Vec<String> {
    let m = [" __  __ ", "|  \\/  |", "| |\\/| |", "|_|  |_|"];
    let letters: Vec<Vec<String>> = "ARMADA".chars().map(|c| match c {
        'M' => m.iter().map(|s| s.to_string()).collect(),
        c => big_text(&c.to_string()),
    }).collect();
    (0..4).map(|row| letters.iter().map(|l| l[row].as_str()).collect::<Vec<_>>().join(" ")).collect()
}

fn kind(r: usize) -> usize { match r { 0 => 0, 1 | 2 => 1, _ => 2 } }

/// A short-lived bit of text: explosions, points, wave banners.
struct Pop { x: i32, y: i32, life: i32, text: String, col: u8 }

pub struct Armada {
    sw: usize, sh: usize,
    alive: [[bool; COLS]; ROWS], fx: i32, fy: i32, dir: i32, frame: usize, beat: usize, march: i32,
    px: i32, shot: Option<(i32, i32)>, bombs: Vec<(i32, f32)>, bunk: Vec<u8>, saucer: Option<(f32, f32)>,
    pops: Vec<Pop>,
    score: u32, next_bonus: u32, lives: u32, wave: u32, dead: i32, over: bool,
    sfx: Vec<Sfx>, rng: Rng, tick: u64,
}

impl Armada {
    fn new(sw: usize, sh: usize, seed: u64) -> Armada {
        let mut g = Armada {
            sw, sh, alive: [[true; COLS]; ROWS], fx: 0, fy: 0, dir: 1, frame: 0, beat: 0, march: 0,
            px: PW / 2 - 1, shot: None, bombs: vec![], bunk: vec![], saucer: None, pops: vec![],
            score: 0, next_bonus: BONUS_EVERY, lives: 3, wave: 0, dead: 0, over: false,
            sfx: vec![], rng: Rng::new(seed), tick: 0,
        };
        g.next_wave();
        g
    }

    fn next_wave(&mut self) {
        self.wave += 1;
        self.alive = [[true; COLS]; ROWS];
        self.fx = (PW - (COLS as i32 - 1) * GAP - 3) / 2;
        self.fy = 2 + (self.wave as i32 - 1).min(2); // later waves start lower
        self.dir = 1;
        self.march = 45;
        self.bombs.clear();
        self.shot = None;
        self.saucer = None;
        self.bunk = vec![0; (PW * PH) as usize];
        for b in 0..4 {
            for (dy, row) in BUNKER.iter().enumerate() {
                for (dx, ch) in row.chars().enumerate() {
                    if ch == '#' { self.bunk[(idx(4 + 15 * b + dx as i32, BUNKER_Y + dy as i32)).unwrap()] = 3; }
                }
            }
        }
        self.pops.push(Pop { x: PW / 2 - 5, y: 10, life: 45, text: format!("W A V E  {}", self.wave), col: C_WHITE });
    }

    fn count(&self) -> usize { self.alive.iter().flatten().filter(|&&a| a).count() }

    /// Screen position (field coordinates) of alien r, c.
    fn pos(&self, r: usize, c: usize) -> (i32, i32) { (self.fx + c as i32 * GAP, self.fy + r as i32 * 2) }

    fn alien_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        let (dx, dy) = (x - self.fx, y - self.fy);
        if dx < 0 || dy < 0 || dy % 2 != 0 || dx % GAP > 2 { return None; }
        let (r, c) = ((dy / 2) as usize, (dx / GAP) as usize);
        (r < ROWS && c < COLS && self.alive[r][c]).then_some((r, c))
    }

    /// Knocks one strength level off a bunker cell. True if there was bunker there.
    fn erode(&mut self, x: i32, y: i32) -> bool {
        match idx(x, y) {
            Some(i) if self.bunk[i] > 0 => { self.bunk[i] -= 1; true }
            _ => false,
        }
    }

    fn add_score(&mut self, n: u32) {
        self.score += n;
        if self.score >= self.next_bonus {
            self.next_bonus += BONUS_EVERY;
            self.lives += 1;
            self.sfx.push(Sfx::Rescue);
        }
    }

    /// Fleet steps sideways, or down and back at an edge; it eats bunkers it touches.
    fn step_fleet(&mut self) {
        let cols: Vec<usize> = (0..COLS).filter(|&c| (0..ROWS).any(|r| self.alive[r][c])).collect();
        let (Some(&lo), Some(&hi)) = (cols.first(), cols.last()) else { return };
        let (left, right) = (self.fx + lo as i32 * GAP, self.fx + hi as i32 * GAP + 2);
        if (self.dir > 0 && right + 1 >= PW) || (self.dir < 0 && left < 1) {
            self.fy += 1;
            self.dir = -self.dir;
        } else {
            self.fx += self.dir;
        }
        self.frame ^= 1;
        self.sfx.push(STEPS[self.beat % 4]);
        self.beat += 1;
        let mut lowest = 0;
        for r in 0..ROWS {
            for c in 0..COLS {
                if !self.alive[r][c] { continue; }
                let (x, y) = self.pos(r, c);
                lowest = lowest.max(y);
                for i in (x..x + 3).filter_map(|x| idx(x, y)) { self.bunk[i] = 0; }
            }
        }
        if lowest >= CY {
            self.lives = 0;
            self.over = true;
            self.boom(self.px, CY, "*#*", C_ORANGE);
            self.sfx.push(Sfx::Die);
        }
    }

    /// Frames between fleet steps: the fewer aliens, the faster.
    fn interval(&self) -> i32 {
        (2 + self.count() as i32 * 16 / (ROWS * COLS) as i32 - (self.wave as i32 - 1).min(4)).max(2)
    }

    fn boom(&mut self, x: i32, y: i32, text: &str, col: u8) {
        self.pops.push(Pop { x, y, life: 10, text: text.into(), col });
    }

    fn kill_player(&mut self) {
        self.lives -= 1;
        self.dead = 60;
        self.bombs.clear();
        self.shot = None;
        self.sfx.push(Sfx::Die);
        if self.lives == 0 { self.over = true; }
    }

    fn move_shot(&mut self) {
        let Some((x, y)) = self.shot else { return };
        let y = y - 1;
        self.shot = None;
        if y < 0 { return; }
        if let Some((sx, _)) = self.saucer {
            if y == 0 && x >= sx as i32 && x < sx as i32 + 5 {
                self.saucer = None;
                let pts = 50 * (1 + self.rng.below(6) as u32);
                self.add_score(pts);
                self.pops.push(Pop { x: sx as i32, y: 0, life: 40, text: pts.to_string(), col: C_WHITE });
                self.sfx.push(Sfx::Bomb);
                return;
            }
        }
        if let Some((r, c)) = self.alien_at(x, y) {
            self.alive[r][c] = false;
            self.add_score(POINTS[kind(r)]);
            let (ax, ay) = self.pos(r, c);
            self.boom(ax, ay, "\\*/", C_WHITE);
            self.sfx.push(Sfx::Boom);
            return;
        }
        if self.erode(x, y) { return; }
        // shot meets bomb (check the row it came from too, so they can't pass through each other)
        if let Some(i) = self.bombs.iter().position(|&(bx, by)| bx == x && (by as i32 == y || by as i32 == y + 1)) {
            self.bombs.swap_remove(i);
            self.boom(x, y, "+", C_PINK);
            self.sfx.push(Sfx::Pop);
            return;
        }
        self.shot = Some((x, y));
    }

    fn drop_bombs(&mut self) {
        let max = (2 + self.wave as usize / 2).min(5);
        if self.bombs.len() >= max || self.rng.f() > 0.03 + 0.005 * self.wave as f32 { return; }
        let cols: Vec<usize> = (0..COLS).filter(|&c| (0..ROWS).any(|r| self.alive[r][c])).collect();
        if cols.is_empty() { return; }
        // half the time aim: the column nearest the cannon
        let c = if self.rng.f() < 0.5 {
            *cols.iter().min_by_key(|&&c| (self.pos(0, c).0 + 1 - (self.px + 1)).abs()).unwrap()
        } else {
            cols[self.rng.below(cols.len())]
        };
        let r = (0..ROWS).rev().find(|&r| self.alive[r][c]).unwrap();
        let (x, y) = self.pos(r, c);
        self.bombs.push((x + 1, (y + 1) as f32));
    }

    fn move_bombs(&mut self) {
        let speed = (0.35 + 0.05 * self.wave as f32).min(0.8);
        let mut i = 0;
        while i < self.bombs.len() {
            self.bombs[i].1 += speed;
            let (x, y) = (self.bombs[i].0, self.bombs[i].1 as i32);
            if self.erode(x, y) {
                self.bombs.swap_remove(i);
            } else if y == CY && x >= self.px && x < self.px + 3 {
                self.kill_player();
                return;
            } else if y >= GROUND {
                self.bombs.swap_remove(i);
                self.boom(x, GROUND - 1, ".", C_DIM);
            } else {
                i += 1;
            }
        }
    }

    fn move_saucer(&mut self) {
        match self.saucer {
            None => if self.count() >= 8 && self.rng.below(500) == 0 {
                let left = self.rng.f() < 0.5;
                self.saucer = Some(if left { (-5.0, 0.35) } else { (PW as f32, -0.35) });
                self.sfx.push(Sfx::Dive);
            },
            Some((x, dx)) => {
                let x = x + dx;
                self.saucer = (x > -6.0 && x < PW as f32 + 1.0).then_some((x, dx));
                if self.saucer.is_some() && self.tick % 9 == 0 { self.sfx.push(Sfx::Hum); } // 9 frames = one 0.3 s hum
            }
        }
    }
}

/// Index of a field cell, if it is inside the field.
fn idx(x: i32, y: i32) -> Option<usize> {
    (x >= 0 && x < PW && y >= 0 && y < PH).then(|| (y * PW + x) as usize)
}

impl Game for Armada {
    fn key(&mut self, k: Key) {
        if self.dead > 0 || self.over { return; }
        match k {
            Key::Left => self.px = (self.px - 2).max(0),
            Key::Right => self.px = (self.px + 2).min(PW - 3),
            Key::Char(b' ') if self.shot.is_none() => {
                self.shot = Some((self.px + 1, CY));
                self.sfx.push(Sfx::Laser);
            }
            _ => {}
        }
    }

    fn update(&mut self, sfx: &mut Vec<Sfx>) {
        self.tick += 1;
        for p in &mut self.pops { p.life -= 1; }
        self.pops.retain(|p| p.life > 0);
        if self.dead > 0 && !self.over {
            self.dead -= 1;
        } else if !self.over {
            self.move_shot();
            self.march -= 1;
            if self.march <= 0 {
                self.step_fleet();
                self.march = self.interval();
            }
            self.drop_bombs();
            self.move_bombs();
            self.move_saucer();
            if self.count() == 0 {
                self.sfx.push(Sfx::Warp);
                self.next_wave();
            }
        }
        sfx.append(&mut self.sfx);
    }

    fn draw(&self, scr: &mut Screen, hi: u32) {
        let ox = (self.sw as i32 - PW) / 2;
        let oy = 1 + (self.sh as i32 - 20) / 2;
        scr.put(ox, 0, &format!("SCORE {:06}", self.score), C_WHITE);
        scr.put(ox + 18, 0, &format!("HI {:06}", hi), C_GOLD);
        scr.put(ox + 33, 0, &format!("LIVES {}", "▄".repeat(self.lives.min(6) as usize)), C_GREEN);
        scr.put(ox + 51, 0, &format!("WAVE {}", self.wave), C_LIGHT_CYAN);

        if let Some((x, _)) = self.saucer {
            scr.put(ox + x as i32, oy, "<=O=>", if self.tick / 4 % 2 == 0 { C_PINK } else { C_WHITE });
        }
        for r in 0..ROWS {
            for c in 0..COLS {
                if !self.alive[r][c] { continue; }
                let (x, y) = self.pos(r, c);
                scr.put(ox + x, oy + y, SHAPES[kind(r)][self.frame], ROW_COL[r]);
            }
        }
        for (i, &hp) in self.bunk.iter().enumerate() {
            if hp > 0 {
                let (x, y) = (i as i32 % PW, i as i32 / PW);
                scr.put(ox + x, oy + y, &BLOCKS[hp as usize].to_string(), C_DARK_GREEN);
            }
        }
        if let Some((x, y)) = self.shot { scr.put(ox + x, oy + y, "|", C_WHITE); }
        for &(x, y) in &self.bombs {
            scr.put(ox + x, oy + y as i32, if (y * 2.0) as i32 % 2 == 0 { "/" } else { "\\" }, C_PINK);
        }
        let cannon = if self.dead > 0 || self.lives == 0 {
            if self.tick / 3 % 2 == 0 { "*#*" } else { "#*#" }
        } else { "▄█▄" };
        scr.put(ox + self.px, oy + CY, cannon, if self.dead > 0 || self.lives == 0 { C_ORANGE } else { C_GREEN });
        scr.put(ox, oy + GROUND, &"▀".repeat(PW as usize), C_DARK_GREEN);
        for p in &self.pops { scr.put(ox + p.x, oy + p.y, &p.text, p.col); }
    }

    fn resize(&mut self, w: usize, h: usize) { (self.sw, self.sh) = (w, h); }
    fn score(&self) -> u32 { self.score }
    fn over(&self) -> bool { self.over }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Armada {
        let mut g = Armada::new(60, 20, 7);
        g.march = 1000; // hold the fleet still unless a test steps it
        g
    }

    #[test]
    fn fleet_reverses_and_steps_down_at_the_edge() {
        let mut g = game();
        let fy = g.fy;
        g.step_fleet();
        assert_eq!((g.fx, g.fy), (12, fy)); // a normal step sideways
        g.fx = PW - 3 - (COLS as i32 - 1) * GAP; // right column touching the edge
        let fx = g.fx;
        g.step_fleet();
        assert_eq!((g.fx, g.fy, g.dir), (fx, fy + 1, -1));
        // with the right column shot away, the fleet can go further right
        for r in 0..ROWS { g.alive[r][COLS - 1] = false; }
        g.dir = 1;
        g.step_fleet();
        assert_eq!(g.fx, fx + 1);
    }

    #[test]
    fn bomb_erodes_a_bunker_cell() {
        let mut g = game();
        let (x, y) = (4 + 3, BUNKER_Y);
        let i = idx(x, y).unwrap();
        assert_eq!(g.bunk[i], 3);
        g.bombs = vec![(x, y as f32 - 0.1)];
        g.move_bombs();
        assert_eq!(g.bunk[i], 2);
        assert!(g.bombs.is_empty());
    }

    #[test]
    fn only_one_shot_at_a_time_and_it_kills() {
        let mut g = game();
        g.px = g.fx - 1; // shot column lines up with the first alien column's middle
        g.key(Key::Char(b' '));
        let first = g.shot;
        g.key(Key::Char(b' '));
        assert_eq!(g.shot, first);
        for _ in 0..20 { g.move_shot(); }
        assert!(!g.alive[ROWS - 1][0]);
        assert_eq!(g.score, POINTS[2]);
        assert!(g.shot.is_none());
    }

    #[test]
    fn fleet_landing_ends_the_game() {
        let mut g = game();
        g.fy = CY - 2 * (ROWS as i32 - 1) - 1;
        g.fx = PW - 3 - (COLS as i32 - 1) * GAP; // at the edge: next step goes down
        g.step_fleet();
        assert!(g.over());
    }

    #[test]
    fn resize_keeps_playing_and_draws() {
        let mut g = game();
        for (w, h) in [(200, 50), (60, 20), (61, 21)] {
            g.resize(w, h);
            let mut sfx = vec![];
            for _ in 0..50 { g.update(&mut sfx); }
            let mut s = Screen::new(w, h);
            g.draw(&mut s, 0);
            assert!(s.text().contains("SCORE") && s.text().contains("LIVES"));
        }
    }

    #[test]
    fn logo_rows_line_up() {
        let l = logo();
        assert!(l.iter().all(|r| r.chars().count() == l[0].chars().count() && r.chars().count() <= 56));
    }

    #[test]
    fn a_bonus_cannon_at_each_step_of_the_score() {
        let mut g = game();
        g.add_score(BONUS_EVERY - 1);
        assert_eq!(g.lives, 3);
        g.add_score(1);
        assert_eq!((g.lives, g.next_bonus), (4, 2 * BONUS_EVERY));
    }

    #[test]
    fn the_last_alien_ends_the_wave() {
        let mut g = game();
        g.alive = [[false; COLS]; ROWS];
        let mut sfx = vec![];
        g.update(&mut sfx);
        assert!(sfx.contains(&Sfx::Warp));
        assert_eq!((g.wave, g.count()), (2, ROWS * COLS));
    }

    #[test]
    fn a_shot_hits_the_saucer() {
        let mut g = game();
        g.saucer = Some((20.0, 0.35));
        g.shot = Some((22, 1));
        g.move_shot();
        assert!(g.saucer.is_none() && g.shot.is_none() && (50..=300).contains(&g.score));
    }
}
