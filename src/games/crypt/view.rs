//! The over-the-shoulder 3D view. The camera sits half a square behind the player,
//! so slice 0 is the player's own square and slices 1..4 are ahead of it.
use super::map::{Cell, Map};
use crate::common::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dir { N, E, S, W }

impl Dir {
    /// One step forward, as (dx, dy). North is up (y - 1).
    pub fn step(self) -> (i32, i32) {
        match self { Dir::N => (0, -1), Dir::E => (1, 0), Dir::S => (0, 1), Dir::W => (-1, 0) }
    }
    pub fn right(self) -> Dir { match self { Dir::N => Dir::E, Dir::E => Dir::S, Dir::S => Dir::W, Dir::W => Dir::N } }
    pub fn left(self) -> Dir { self.right().right().right() }
}

/// Something drawn in the view: a monster, a missile, loot.
pub struct Sprite {
    pub x: i32,
    pub y: i32,
    /// Text art for depth 0-1, 2, 3 and 4 (biggest first).
    pub art: &'static [&'static [&'static str]; 4],
    pub col: u8,
    /// 0 = stands on the floor, 0.4 = floats at about middle height.
    pub lift: f32,
}

/// How far the camera sits behind the player's square, in squares.
const CAM: f32 = 0.5;
/// Squares ahead that are drawn.
const DEPTH: i32 = 4;

/// The view's projection for a w x h screen. Row 0 is the HUD and the last row is for messages.
pub struct Geom {
    pub cx: f32,
    /// Columns per square of width at distance 1.
    pub f: f32,
    /// Horizon row; the camera is high, so it sits above the middle.
    pub y0: f32,
    hc: f32,
    hf: f32,
    w: i32,
    top: i32,
    bot: i32,
}

pub fn geom(w: usize, h: usize) -> Geom {
    let vh = h as f32 - 2.0;
    Geom { cx: w as f32 / 2.0, f: 0.5 * w as f32, y0: 1.0 + 0.4 * vh, hc: 0.4 * vh, hf: 0.6 * vh, w: w as i32, top: 1, bot: h as i32 - 2 }
}

impl Geom {
    /// Screen column of a point `lat` squares to the right, at distance z.
    fn x(&self, lat: f32, z: f32) -> f32 { self.cx + lat * self.f / z }
    fn ceil(&self, z: f32) -> f32 { self.y0 - self.hc / z }
    fn floor(&self, z: f32) -> f32 { self.y0 + self.hf / z }
}

/// Further = darker.
fn shade(z: f32) -> u8 { [252, 249, 246, 243, 240, 238][(z as usize).min(5)] }

/// Draws into one view-sized window at column offset ox; nothing spills outside it
/// (so two views can sit side by side while turning).
struct Pen<'a> { scr: &'a mut Screen, g: &'a Geom, ox: i32 }

impl Pen<'_> {
    fn plot(&mut self, x: i32, y: i32, ch: char, col: u8) {
        if x >= 0 && x < self.g.w && y >= self.g.top && y <= self.g.bot { self.scr.put(x + self.ox, y, ch.encode_utf8(&mut [0; 4]), col); }
    }

    /// The flat face of a block at distance z, from lateral a to b.
    fn face(&mut self, z: f32, a: f32, b: f32) {
        let (g, col) = (self.g, shade(z));
        let (x0, x1) = (g.x(a, z).round() as i32, g.x(b, z).round() as i32);
        for y in g.ceil(z).round() as i32..=g.floor(z).round() as i32 {
            for x in x0.max(0)..x1.min(g.w) {
                let edge = x == x0 || x == x1 - 1 || y == g.ceil(z).round() as i32;
                self.plot(x, y, if edge { '#' } else { '▒' }, col);
            }
        }
    }

    /// A side wall (side = -1 left, 1 right) from distance zn to zf. zn <= 0 means from the screen edge.
    fn side(&mut self, side: f32, zn: f32, zf: f32) {
        let g = self.g;
        let mut cols = vec![]; // (x, z) of each column of this wall, outer end first
        for x in 0..g.w {
            let off = (x as f32 + 0.5 - g.cx) * side; // columns out from the centre, on this side
            if off <= 0.0 { continue; }
            let z = 0.5 * g.f / off; // the wall's distance at this column
            if z >= zn && z < zf { cols.push((x, z)); }
        }
        if side > 0.0 { cols.reverse(); }
        for (i, &(x, z)) in cols.iter().enumerate() {
            let (t, b) = (g.ceil(z).round() as i32, g.floor(z).round() as i32);
            // corners where the wall starts and ends (no start corner off the screen edge)
            let corner = i + 1 == cols.len() || (i == 0 && zn > 0.0);
            for y in t + 1..b { self.plot(x, y, if corner { '|' } else { '░' }, shade(z)); }
            // top and bottom edges slope towards the horizon
            self.plot(x, t, if side < 0.0 { '\\' } else { '/' }, shade(z));
            self.plot(x, b, if side < 0.0 { '/' } else { '\\' }, shade(z));
        }
    }

    /// Floor edge across the corridor at distance z.
    fn floor_line(&mut self, z: f32) {
        let g = self.g;
        let y = g.floor(z).round() as i32;
        for x in g.x(-0.5, z).round() as i32..g.x(0.5, z).round() as i32 { self.plot(x, y, '_', 238); }
    }

    /// Stairs down on the floor between distances zn and zf.
    fn stairs(&mut self, zn: f32, zf: f32) {
        let g = self.g;
        for y in g.floor(zf).round() as i32..=g.floor(zn).round() as i32 {
            let z = g.hf / (y as f32 - g.y0).max(0.5); // the floor's distance on this row
            for x in g.x(-0.35, z).round() as i32..=g.x(0.35, z).round() as i32 { self.plot(x, y, '=', C_GOLD); }
        }
    }

    fn sprite(&mut self, sp: &Sprite, d: i32, lat: i32) {
        let g = self.g;
        let z = d as f32 + CAM + 0.5;
        let lines = sp.art[[0, 0, 1, 2, 3][d.clamp(0, 4) as usize]];
        let feet = (g.floor(z) - sp.lift * (g.hf + g.hc) / z).round() as i32;
        let xc = g.x(lat as f32, z);
        for (i, line) in lines.iter().enumerate() {
            let y = feet - (lines.len() - 1 - i) as i32;
            let x0 = (xc - line.chars().count() as f32 / 2.0).round() as i32;
            for (k, ch) in line.chars().enumerate() {
                if ch != ' ' { self.plot(x0 + k as i32, y, ch, sp.col); }
            }
        }
    }
}

/// Draws the view from `pos` facing `dir`, shifted ox columns (for the turn animation).
pub fn draw_view(scr: &mut Screen, map: &Map, pos: (i32, i32), dir: Dir, sprites: &[Sprite], ox: i32) {
    let g = geom(scr.w, scr.h);
    let (f, r) = (dir.step(), dir.right().step());
    let at = |d: i32, lat: i32| (pos.0 + f.0 * d + r.0 * lat, pos.1 + f.1 * d + r.1 * lat);
    let open = |d: i32, lat: i32| { let (x, y) = at(d, lat); map.open(x, y) };
    let wall_d = (1..=DEPTH).find(|&d| !open(d, 0));
    let mut pen = Pen { scr, g: &g, ox };
    // sprites by slice: (depth, lateral) relative to the player
    let rel = |sp: &Sprite| {
        let (dx, dy) = (sp.x - pos.0, sp.y - pos.1);
        (dx * f.0 + dy * f.1, dx * r.0 + dy * r.1)
    };
    let draw_sprites = |pen: &mut Pen, d: i32, lats: &[i32]| {
        for &lat in lats {
            for sp in sprites.iter().filter(|sp| rel(sp) == (d, lat)) { pen.sprite(sp, d, lat); }
        }
    };
    let last = match wall_d {
        Some(d) => {
            pen.face(d as f32 + CAM, -0.5, 0.5);
            draw_sprites(&mut pen, d, &[0]); // a ghost inside the wall
            d - 1
        }
        None => DEPTH,
    };
    // far to near, so nearer walls cover what is behind them
    for d in (-1..=last).rev() {
        let (zn, zf) = (d as f32 + CAM, d as f32 + CAM + 1.0);
        pen.floor_line(zf);
        if map.get(at(d, 0).0, at(d, 0).1) == Cell::Stairs { pen.stairs(zn, zf); }
        for lat in [-1, 1] {
            // behind the player: if we stand with our back to a wall, show walls on both sides
            if !open(d, lat) || (d < 0 && !open(d, 0)) { pen.side(lat as f32, zn, zf); }
            else if !open(d + 1, lat) {
                let (a, b) = if lat < 0 { (-1.5, -0.5) } else { (0.5, 1.5) };
                pen.face(zf, a, b);
            }
        }
        if d >= 0 { draw_sprites(&mut pen, d, &[-1, 1, 0]); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_from(rows: &[&str]) -> Map {
        let mut m = Map::new(rows[0].len() as i32, rows.len() as i32);
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                m.set(x as i32, y as i32, match c { '#' => Cell::Wall, '>' => Cell::Stairs, _ => Cell::Floor });
            }
        }
        m
    }

    #[test]
    fn view_draws_corridor() {
        // facing north up a dead end; at depth 2 there is an opening on the right only
        let m = map_from(&["#####", "##.##", "##..#", "##.##", "##.##", "#####"]);
        let mut scr = Screen::new(100, 30);
        draw_view(&mut scr, &m, (2, 4), Dir::N, &[], 0);
        let g = geom(100, 30);
        let row = g.y0.round() as usize;
        assert_eq!(scr.get(50, row), '▒', "front wall straight ahead");
        // the middle of depth 2 (z = 2 + CAM .. 3 + CAM), on each side
        let off = 0.5 * g.f / (2.5 + CAM);
        assert_eq!(scr.get((g.cx + off) as usize, row), '▒', "right opening shows the far wall across it");
        assert_eq!(scr.get((g.cx - off) as usize, row), '░', "left is a side wall");
    }

    #[test]
    fn stairs_show_on_the_floor() {
        let m = map_from(&["###", "#>#", "#.#", "###"]);
        let mut scr = Screen::new(60, 20);
        draw_view(&mut scr, &m, (1, 2), Dir::N, &[], 0);
        assert!(scr.text().contains("==="), "stairs one square ahead");
    }

    #[test]
    fn turning_changes_facing() {
        assert_eq!(Dir::N.right(), Dir::E);
        assert_eq!(Dir::N.left(), Dir::W);
        assert_eq!(Dir::W.step(), (-1, 0));
    }
}
