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
pub const DEPTH: i32 = 6;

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

    /// The flat face of a block at distance z, from lateral a to b, with an edge line on the
    /// left and/or right where the wall ends.
    fn face(&mut self, z: f32, a: f32, b: f32, ledge: bool, redge: bool) {
        let (g, col) = (self.g, shade(z));
        let (x0, x1) = (g.x(a, z).round() as i32, g.x(b, z).round() as i32);
        for y in g.ceil(z).round() as i32..=g.floor(z).round() as i32 {
            for x in x0.max(0)..x1.min(g.w) {
                let edge = (ledge && x == x0) || (redge && x == x1 - 1) || y == g.ceil(z).round() as i32;
                self.plot(x, y, if edge { '#' } else { '▒' }, col);
            }
        }
    }

    /// A side face: the wall plane `lat` squares to the side (negative = left), from distance zn
    /// to zf, with a corner line at the near and/or far end where the wall turns.
    fn side(&mut self, lat: f32, zn: f32, zf: f32, near: bool, far: bool) {
        let g = self.g;
        let mut cols = vec![]; // (x, z) of each column of this wall, outer end first
        for x in 0..g.w {
            let off = x as f32 + 0.5 - g.cx; // columns from the centre
            if off * lat <= 0.0 { continue; }
            let z = lat * g.f / off; // the wall's distance at this column
            if z >= zn && z < zf { cols.push((x, z)); }
        }
        if lat > 0.0 { cols.reverse(); }
        for (i, &(x, z)) in cols.iter().enumerate() {
            let (t, b) = (g.ceil(z).round() as i32, g.floor(z).round() as i32);
            let corner = (near && i == 0) || (far && i + 1 == cols.len());
            for y in t + 1..b { self.plot(x, y, if corner { '|' } else { '░' }, shade(z)); }
            // top and bottom edges slope towards the horizon
            self.plot(x, t, if lat < 0.0 { '\\' } else { '/' }, shade(z));
            self.plot(x, b, if lat < 0.0 { '/' } else { '\\' }, shade(z));
        }
    }

    /// The far edge of the floor square `lat` squares to the side, at distance z.
    fn floor_line(&mut self, z: f32, lat: f32) {
        let g = self.g;
        let y = g.floor(z).round() as i32;
        for x in g.x(lat - 0.5, z).round() as i32..g.x(lat + 0.5, z).round() as i32 { self.plot(x, y, '_', 238); }
    }

    /// Stairs down on the floor square `lat` squares to the side, between distances zn and zf.
    fn stairs(&mut self, zn: f32, zf: f32, lat: f32) {
        let g = self.g;
        for y in g.floor(zf).round() as i32..=g.floor(zn).round() as i32 {
            let z = g.hf / (y as f32 - g.y0).max(0.5); // the floor's distance on this row
            for x in g.x(lat - 0.35, z).round() as i32..=g.x(lat + 0.35, z).round() as i32 { self.plot(x, y, '=', C_GOLD); }
        }
    }

    fn sprite(&mut self, sp: &Sprite, d: i32, lat: i32) {
        let g = self.g;
        let z = d as f32 + CAM + 0.5;
        let lines = sp.art[[0, 0, 1, 2, 3][d.clamp(0, 4) as usize]]; // past depth 4: the 1-character art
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
/// Every square that could be on screen is drawn, far to near and outside in,
/// so nearer walls cover what is behind them.
pub fn draw_view(scr: &mut Screen, map: &Map, pos: (i32, i32), dir: Dir, sprites: &[Sprite], ox: i32) {
    let g = geom(scr.w, scr.h);
    let (f, r) = (dir.step(), dir.right().step());
    let at = |d: i32, lat: i32| (pos.0 + f.0 * d + r.0 * lat, pos.1 + f.1 * d + r.1 * lat);
    let open = |d: i32, lat: i32| { let (x, y) = at(d, lat); map.open(x, y) };
    // (depth, lateral) of a sprite relative to the player
    let rel = |sp: &Sprite| {
        let (dx, dy) = (sp.x - pos.0, sp.y - pos.1);
        (dx * f.0 + dy * f.1, dx * r.0 + dy * r.1)
    };
    // which faces show: a front face when the square in front of it is open,
    // a side face when the square beside it, towards the middle, is open
    let front = |d: i32, lat: i32| !open(d, lat) && open(d - 1, lat);
    let side = |d: i32, lat: i32| lat != 0 && !open(d, lat) && open(d, lat - lat.signum());
    let mut pen = Pen { scr, g: &g, ox };
    for d in (0..=DEPTH).rev() {
        let (zn, zf) = (d as f32 + CAM, d as f32 + CAM + 1.0);
        // the screen edge is 1 square out per square of distance, so d + 2 squares out is enough
        let reach = d + 2;
        let lats = (1..=reach).rev().flat_map(|k| [-k, k]).chain([0]);
        for lat in lats {
            let l = lat as f32;
            if !open(d, lat) {
                // edge lines only where a wall turns, not between squares of one wall
                if d > 0 && front(d, lat) { pen.face(zn, l - 0.5, l + 0.5, !front(d, lat - 1), !front(d, lat + 1)); }
                if side(d, lat) { pen.side(l - 0.5 * l.signum(), zn, zf, !side(d - 1, lat), !side(d + 1, lat)); }
            } else {
                pen.floor_line(zf, l);
                let (x, y) = at(d, lat);
                if map.get(x, y) == Cell::Stairs { pen.stairs(zn, zf, l); }
            }
            for sp in sprites.iter().filter(|sp| rel(sp) == (d, lat)) { pen.sprite(sp, d, lat); }
        }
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
    fn room_wall_two_squares_left_is_drawn() {
        // in a room 3 wide: the room's left wall is 2 squares to our left
        let m = map_from(&["#######", "##...##", "##...##", "##...##", "#######"]);
        let mut scr = Screen::new(100, 30);
        draw_view(&mut scr, &m, (3, 3), Dir::N, &[], 0);
        let g = geom(100, 30);
        assert_eq!(scr.get(10, g.y0.round() as usize), '░');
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
