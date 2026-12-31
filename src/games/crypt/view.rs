//! The over-the-shoulder 3D view. The camera sits one square behind the player and looks over
//! them. One ray per screen column finds the wall there, so the camera can look in any
//! direction: at rest it faces one of the 4 ways, and it swings and glides in between.
use super::art::Art;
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
    /// Clockwise from north, in radians.
    pub fn angle(self) -> f32 { self as i32 as f32 * std::f32::consts::FRAC_PI_2 }
}

/// Something drawn in the view: a monster, a missile, loot. (x, y) is its square.
pub struct Sprite {
    pub x: f32,
    pub y: f32,
    pub art: &'static Art,
    /// One colour for all of it, e.g. when it is hurt.
    pub flash: Option<u8>,
    /// 0 = stands on the floor, 0.4 = floats at about middle height.
    pub lift: f32,
    /// A sign over its head.
    pub mark: Option<(&'static str, u8)>,
    /// How much of it has fallen to dust, 0..1.
    pub gone: f32,
    /// Shows through walls, as a shade.
    pub through: bool,
}

/// Where you stand and which way you look. In between squares and facings while you move.
pub struct Eye {
    pub x: f32,
    pub y: f32,
    /// Clockwise from north, in radians.
    pub ang: f32,
}

/// Squares ahead that count as seen, for the map.
pub const DEPTH: i32 = 6;
/// How far the camera sits behind the middle of your square.
const BACK: f32 = 1.0;
/// The view starts here, at the back edge of your own square.
const NEAR: f32 = 0.5;
/// Past this it is dark.
const FAR: f32 = 14.0;

/// The view's projection for a w x h screen. Row 0 is the HUD and the last row is for messages.
pub struct Geom {
    pub cx: f32,
    /// Columns per square of width at distance 1.
    pub f: f32,
    /// Horizon row; the camera is high, so it sits above the middle.
    pub y0: f32,
    /// Rows from the horizon up to the ceiling and down to the floor, at distance 1.
    hc: f32,
    hf: f32,
}

pub fn geom(w: usize, h: usize) -> Geom {
    let vh = h as f32 - 2.0;
    Geom { cx: w as f32 / 2.0, f: 0.5 * w as f32, y0: 1.0 + 0.4 * vh, hc: 0.4 * vh, hf: 0.6 * vh }
}

impl Geom {
    /// Screen column of a point `lat` squares to the right, at distance z.
    fn x(&self, lat: f32, z: f32) -> f32 { self.cx + lat * self.f / z }
    fn ceil(&self, z: f32) -> f32 { self.y0 - self.hc / z }
    fn floor(&self, z: f32) -> f32 { self.y0 + self.hf / z }
}

/// Colours from dark to bright.
pub type Ramp = &'static [u8];
const GREY: Ramp = &[234, 235, 236, 237, 238, 239, 240, 242, 244, 246, 248, 250];
/// The stone of each pair of floors: grey, mossy, frozen, blood red, and violet from there down.
const STONES: [Ramp; 5] = [
    GREY,
    &[234, 235, 236, 237, 238, 239, 65, 65, 65, 108, 108, 151],
    &[234, 235, 236, 237, 238, 60, 60, 67, 67, 103, 110, 153],
    &[234, 235, 236, 237, 52, 95, 95, 95, 131, 131, 138, 181],
    &[234, 235, 236, 237, 53, 60, 96, 96, 97, 97, 140, 183],
];
/// Stone in firelight.
pub const WARM: Ramp = &[234, 236, 237, 94, 94, 94, 137, 137, 137, 179, 180, 222];

/// Stone in the light of each other rune.
pub const COLD: Ramp = &[234, 236, 237, 24, 24, 67, 67, 74, 74, 117, 153, 195];
pub const BRIGHT: Ramp = &[235, 237, 239, 101, 101, 143, 143, 185, 186, 228, 229, 230];
pub const PINK: Ramp = &[234, 236, 237, 53, 96, 96, 133, 133, 139, 176, 182, 225];

/// A light that comes and goes, such as a fireball. Reaches about 2.5 squares.
pub struct Glow { pub x: f32, pub y: f32, pub ramp: Ramp }

/// All there is to see.
pub struct Scene<'a> {
    pub map: &'a Map,
    pub eye: Eye,
    pub sprites: Vec<Sprite>,
    pub glows: Vec<Glow>,
    /// The floor of the dungeon, from 1: it sets the colour of the stone.
    pub level: u32,
    /// How bright the torches are right now, about 1.
    pub flicker: f32,
}

impl Scene<'_> {
    /// The colour of a spot of stone at (x, y), z squares away. `up` makes it brighter or
    /// darker (1 = black to white); `id` is the stone, as lit stones change colour one by one.
    fn tone(&self, x: f32, y: f32, z: f32, up: f32, id: u32) -> u8 {
        let mut best = (self.map.light_at(x, y), WARM);
        for g in &self.glows {
            let l = 1.0 - ((g.x - x).powi(2) + (g.y - y).powi(2)).sqrt() / 2.5;
            if l > best.0 && self.map.sees((x, y), (g.x, g.y)) { best = (l, g.ramp); }
        }
        let ramp = if best.0 > 0.38 + 0.12 * (id >> 4 & 7) as f32 / 7.0 { best.1 } else { STONES[((self.level.max(1) as usize - 1) / 2).min(STONES.len() - 1)] };
        let bright = (0.86 - 0.07 * z).max(0.46) + up + 0.4 * best.0 * self.flicker;
        ramp[(bright.clamp(0.0, 0.999) * ramp.len() as f32) as usize]
    }
}

/// A fixed random number for a spot in the dungeon, so stones look the same from everywhere.
fn hash(a: i32, b: i32, c: i32) -> u32 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77) ^ (c as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 13)
}

/// Where a ray meets a wall.
#[derive(Clone, Copy)]
struct Hit {
    z: f32,
    /// How far along the wall, in squares from the edge of the map.
    u: f32,
    /// Which wall plane: walls on one plane join up into one long wall.
    plane: i32,
    /// The wall square.
    cell: (i32, i32),
    /// The spot, a little in front of the wall.
    at: (f32, f32),
}

struct Cam { x: f32, y: f32, f: (f32, f32), r: (f32, f32), at: (f32, f32) }

impl Cam {
    fn new(e: &Eye) -> Cam {
        let (s, c) = e.ang.sin_cos();
        let (at, f) = ((e.x + 0.5, e.y + 0.5), (s, -c));
        Cam { x: at.0 - f.0 * BACK, y: at.1 - f.1 * BACK, f, r: (c, s), at }
    }

    /// The floor spot at distance z, `off` squares to the right per square of distance.
    fn spot(&self, off: f32, z: f32) -> (f32, f32) {
        (self.x + (self.f.0 + self.r.0 * off) * z, self.y + (self.f.1 + self.r.1 * off) * z)
    }

    fn cast(&self, map: &Map, off: f32) -> Option<Hit> {
        let d = (self.f.0 + self.r.0 * off, self.f.1 + self.r.1 * off);
        let p = self.spot(off, NEAR);
        // start inside the squares you are on: halfway a turn the corners of the view poke out of them
        let hold = |p: f32, at: f32| p.clamp((at - 0.499).floor() + 0.001, (at + 0.499).floor() + 0.999);
        let p = (hold(p.0, self.at.0), hold(p.1, self.at.1));
        let mut cell = (p.0.floor() as i32, p.1.floor() as i32);
        // distance to the next line of the grid, both ways
        let first = |p: f32, d: f32| if d.abs() < 1e-5 { f32::MAX } else if d > 0.0 { (p.floor() + 1.0 - p) / d } else { (p - p.floor()) / -d };
        let mut t = (first(p.0, d.0), first(p.1, d.1));
        loop {
            let side = t.0 < t.1;
            let far = t.0.min(t.1);
            let z = NEAR + far;
            if z > FAR { return None; }
            if side { cell.0 += d.0.signum() as i32; t.0 += 1.0 / d.0.abs(); } else { cell.1 += d.1.signum() as i32; t.1 += 1.0 / d.1.abs(); }
            if !map.open(cell.0, cell.1) {
                let at = (p.0 + d.0 * (far - 0.01), p.1 + d.1 * (far - 0.01));
                return Some(if side { Hit { z, u: p.1 + d.1 * far, plane: cell.0 * 2 + (d.0 > 0.0) as i32, cell, at } }
                    else { Hit { z, u: p.0 + d.0 * far, plane: (cell.1 * 2 + (d.1 > 0.0) as i32) ^ 0x4000, cell, at } });
            }
        }
    }
}

/// How far an open door stands out from the wall of its doorway, in radians: not quite all the way open.
const AJAR: f32 = 0.34;

impl Cam {
    /// Where a ray meets the nearest open door. It hangs in its doorway from one corner.
    fn leaf(&self, map: &Map, off: f32) -> Option<Hit> {
        let d = (self.f.0 + self.r.0 * off, self.f.1 + self.r.1 * off);
        map.opened.iter().filter_map(|&(x, y)| {
            let across = !map.open(x - 1, y) && !map.open(x + 1, y); // the way through runs north and south
            let turn = |a: f32, b: f32| if across { (a, b) } else { (b, a) };
            let (hinge, e) = (turn(0.02, 0.95), turn(0.8 * AJAR.sin(), -0.8 * AJAR.cos()));
            let a = (x as f32 + hinge.0, y as f32 + hinge.1);
            // you are in the doorway, with the door at your back: it would hide all you look at
            let mid = (a.0 + e.0 / 2.0 - self.at.0, a.1 + e.1 / 2.0 - self.at.1);
            if mid.0.hypot(mid.1) < 0.6 && mid.0 * self.f.0 + mid.1 * self.f.1 < -0.2 { return None; }
            // camera + d * z = a + e * s
            let (cx, cy, det) = (a.0 - self.x, a.1 - self.y, d.1 * e.0 - d.0 * e.1);
            let (z, s) = ((cy * e.0 - cx * e.1) / det, (cy * d.0 - cx * d.1) / det);
            // the wood of a door is 0.72 wide: see door()
            (z >= NEAR && z < FAR && (0.0..1.0).contains(&s)).then(|| Hit { z, u: 0.14 + 0.72 * s, plane: y * map.w + x, cell: (x, y), at: (a.0 + e.0 * s, a.1 + e.1 * s) })
        }).min_by(|a, b| a.z.total_cmp(&b.z))
    }
}

/// What is on this face of wall at (u, v), both 0..1 from its top left: a banner, a niche with a
/// candle and a skull, or a grate. Most walls are bare. `fine` = there is room for the small parts.
fn on_wall(sc: &Scene, hit: &Hit, v: f32, fine: bool) -> Option<(char, u8)> {
    let sq = (hit.at.0.floor() as i32, hit.at.1.floor() as i32);
    let (u, h) = (hit.u.fract() - 0.5, hash(hit.u.floor() as i32, hit.plane, 77));
    if h % 7 > 2 || sc.map.torches.iter().any(|t| t.0 == sq) { return None; }
    let fade = |c: u8| dim(c, (hit.z - 2.5).clamp(0.0, 2.0) as u8);
    match h % 7 {
        0 => {
            // a banner with gold hems, cut to two points
            let col = [124, 25, 91, 29][(h >> 5) as usize % 4];
            let end = 0.72 - 0.1 * (1.0 - u.abs() / 0.24);
            if u.abs() > 0.24 || !(0.12..end).contains(&v) { return None; }
            if fine && (v < 0.17 || u.abs() > 0.2) { return Some(('▒', fade(178))); }
            let gem = u.abs() / 0.12 + (v - 0.38).abs() / 0.11;
            Some(if (0.55..1.0).contains(&gem) { ('▓', fade(178)) } else { (if h >> 9 & 1 == 0 { '▓' } else { '▒' }, fade(col)) })
        }
        1 => {
            // an arched niche
            let top = 0.3 + 0.12 * (u / 0.26).powi(2);
            if u.abs() > 0.26 || !(top..0.66).contains(&v) { return None; }
            if v > 0.6 { return Some(('▒', fade(244))); }
            let (du, dv) = (u + 0.07, v - 0.52);
            if (du / 0.09).powi(2) + (dv / 0.08).powi(2) < 1.0 {
                return Some(if fine && dv.abs() < 0.03 && (du.abs() - 0.045).abs() < 0.025 { (' ', 0) } else { ('▓', fade(250)) });
            }
            if (u - 0.14).abs() < 0.03 && v > 0.42 { return Some(if v < 0.49 { ('*', C_YELLOW) } else { ('│', 230) }); }
            Some((' ', 0))
        }
        _ => {
            // a grate over a dark hole
            if u.abs() > 0.25 || !(0.36..0.66).contains(&v) { return None; }
            let bar = (u + 0.25) * 8.0;
            Some(if fine && bar.fract() < 0.4 { ('║', fade(245)) } else { (' ', 0) })
        }
    }
}

/// Past this the crack round a secret door does not show. The wall right in front of you is at 1.5.
const CRACK_FAR: f32 = 3.0;

/// Past this a trap in the floor does not show. The square in front of you is at 2.
const PLATE_FAR: f32 = 3.6;

/// The thin crack round a secret door, if it runs here: straight across the stones, as faint as
/// mortar (false) but for one black chip on each side (true). All faint, and nobody finds it; all
/// black, and nobody can miss it.
fn crack(u: f32, v: f32, du: f32, dv: f32) -> Option<bool> {
    let (side, top) = ((u - 0.5).abs() - 0.3, v - 0.2);
    let chip = if u < 0.5 { 0.3..0.48 } else { 0.5..0.68 };
    if side.abs() <= du / 2.0 && top > 0.0 { return Some(chip.contains(&v)); }
    (top.abs() <= dv / 2.0 && side < 0.0).then_some(false)
}

/// A wooden door in a stone frame, with iron bands and a ring to pull: gold, or dull iron if the
/// door is rigged. `fine` as for on_wall.
fn door(hit: &Hit, v: f32, fine: bool, rigged: bool) -> Option<(char, u8)> {
    let u = hit.u.fract() - 0.5;
    if u.abs() > 0.4 || v < 0.12 { return None; }
    let fade = |c: u8| dim(c, (hit.z - 2.5).clamp(0.0, 2.0) as u8);
    if u.abs() > 0.36 || v < 0.17 { return Some((' ', 0)); } // the gap round it
    if ((u - 0.25) / 0.06).powi(2) + ((v - 0.56) / 0.05).powi(2) < 1.0 { return Some(('▓', fade(if rigged { 242 } else { 178 }))); }
    if [0.3, 0.8].iter().any(|b| (v - b).abs() < 0.035) { return Some(('▓', fade(242))); }
    let plank = (u + 0.36) / 0.144;
    if fine && plank.fract() < 0.12 { return Some(('░', fade(94))); }
    Some((if plank as i32 % 2 == 0 { '▓' } else { '▒' }, fade(94)))
}

/// One screen cell of a stone wall, `v` = 0..1 down from the ceiling; `du` and `dv` are the
/// size of the cell in squares along the wall and in wall heights.
fn stone(sc: &Scene, hit: &Hit, v: f32, du: f32, dv: f32) -> (char, u8) {
    let ew = if hit.plane & 0x4000 == 0 { -0.08 } else { 0.0 }; // walls facing east and west get less light
    let tone = |up: f32, id: u32| sc.tone(hit.at.0, hit.at.1, hit.z, ew + up, id);
    if sc.map.get(hit.cell.0, hit.cell.1) == Cell::Door {
        if let Some(cell) = door(hit, v, du < 0.09 && dv < 0.06, sc.map.traps.iter().any(|t| t.0 == hit.cell)) { return cell; }
    } else if sc.map.secret_door(hit.cell) {
        if let Some(black) = crack(hit.u.fract(), v, du, dv).filter(|_| hit.z < CRACK_FAR) { return if black { (' ', 0) } else { ('░', tone(-0.12, 0)) }; }
    } else if let Some(cell) = on_wall(sc, hit, v, du < 0.09 && dv < 0.06) { return cell; }
    // fewer, bigger courses when the wall is small on the screen: a course needs 3 rows to read
    let Some(c) = [6.0, 4.0, 2.0].into_iter().find(|c| dv * c <= 0.34) else { return ('▒', tone(0.0, 0)) };
    let row = (v * c).floor();
    let along = (hit.u + if row as i32 % 2 == 0 { 0.0 } else { 0.25 }) * 2.0; // two stones to a square
    let h = hash(along.floor() as i32, row as i32, hit.plane);
    // mortar: a darker line
    if (v * c).fract() < dv * c || (du * 2.0 <= 0.25 && along.fract() < du * 2.0) { return ('░', tone(-0.12, h)); }
    (if h % 3 == 0 { '▓' } else { '▒' }, tone(-0.1 * (h >> 8 & 1) as f32, h))
}

/// Where on a w x h screen a spot shows: column, row and distance. (x, y) is a square and
/// `up` the height, where 1 is floor to ceiling. None = behind the view.
pub fn project(w: usize, h: usize, eye: &Eye, x: f32, y: f32, up: f32) -> Option<(f32, f32, f32)> {
    let (g, cam) = (geom(w, h), Cam::new(eye));
    let (dx, dy) = (x + 0.5 - cam.x, y + 0.5 - cam.y);
    let (z, lat) = (dx * cam.f.0 + dy * cam.f.1, dx * cam.r.0 + dy * cam.r.1);
    (z > 0.4).then(|| (g.x(lat, z), g.floor(z) - up * (g.hf + g.hc) / z, z))
}

/// Draws the view and everything in it.
pub fn draw_view(scr: &mut Screen, sc: &Scene) {
    let (g, cam, map) = (geom(scr.w, scr.h), Cam::new(&sc.eye), sc.map);
    let (w, top, bot) = (scr.w as i32, 1, scr.h as i32 - 2);
    let scr_cells = scr.w * scr.h;
    let off = |x: i32| (x as f32 + 0.5 - g.cx) / g.f;
    let mut hits: Vec<Option<Hit>> = (0..w).map(|x| cam.cast(map, off(x))).collect();
    let mut plot = |x: i32, y: i32, ch: char, col: u8| {
        if x >= 0 && x < w && y >= top && y <= bot { scr.put(x, y, ch.encode_utf8(&mut [0; 4]), col); }
    };
    // floor and ceiling: the square under each cell, seen through it
    for y in top..=bot {
        let below = y as f32 + 0.5 - g.y0;
        let (z, z2) = if below > 0.0 { (g.hf / below, g.hf / (below + 1.0)) } else { (g.hc / -below, g.hc / (1.0 - below)) };
        for x in 0..w {
            // behind a wall: use the spot at its foot, which shows where the wall ends part way down a cell
            let z = hits[x as usize].map_or(z, |h| z.min(h.z - 0.01));
            if z > FAR { continue; }
            let (px, py) = cam.spot(off(x), z);
            let sq = (px.floor() as i32, py.floor() as i32);
            let (u, v) = (px.fract() - 0.5, py.fract() - 0.5);
            if below > 0.0 && map.get(sq.0, sq.1) == Cell::Stairs && u.abs().max(v.abs()) < 0.46 {
                // a hole with a gold rim, and steps that go down into the dark, away from you
                let deep = (u * cam.f.0 + v * cam.f.1 + 0.4) / 0.8;
                let step = (deep * 5.0).clamp(0.0, 4.0);
                if u.abs().max(v.abs()) > 0.4 { plot(x, y, '▓', if z < 5.0 { 220 } else { 178 }); }
                else { plot(x, y, '=', [222, 137, 95, 239, 235][step as usize]); }
                continue;
            }
            if below > 0.0 && z < PLATE_FAR && u.abs().max(v.abs()) < 0.34 && map.traps.iter().any(|t| t.0 == sq) {
                // a loose stone: one slab where there should be four, a shade too dark, with two chipped corners
                if u * v > 0.0 && u.abs().min(v.abs()) > 0.2 { plot(x, y, ' ', 0); } else { plot(x, y, '░', sc.tone(px, py, z, -0.08, 0)); }
                continue;
            }
            if below > 0.0 && sq != (cam.at.0 as i32, cam.at.1 as i32) && hash(sq.0, sq.1, 9) % 11 == 0 && (u / 0.4).powi(2) + (v / 0.3).powi(2) < 1.0 {
                // a puddle
                let shine = hash((px * 6.0) as i32, (py * 9.0) as i32, 4) % 5 == 0;
                plot(x, y, if shine { '~' } else { '░' }, if shine { 74 } else { 24 });
                continue;
            }
            if below < 0.0 {
                // ceiling: a beam along each grid line that crosses the view
                let next = cam.spot(off(x), z2);
                if (next.0.floor() as i32, next.1.floor() as i32) != sq { plot(x, y, '░', sc.tone(px, py, z, -0.25, hash(sq.0, sq.1, 3))); }
                // boards between the beams, just out of the dark near a light
                else if (px * 3.0).floor() as i32 % 2 == 0 && sc.tone(px, py, z, -0.3, 0) > 235 { plot(x, y, '░', sc.tone(px, py, z, -0.42, 0)); }
                continue;
            }
            // flagstones, two by two to a square, each with its own tone
            let (hx, hy) = ((px * 2.0).floor() as i32, (py * 2.0).floor() as i32);
            let h = hash(hx, hy, 1);
            plot(x, y, '░', sc.tone(px, py, z, 0.06 - 0.07 * (h % 3) as f32, h));
        }
    }
    // walls, then the open doors in front of them: you see past a door, and over it
    let doors: Vec<Option<Hit>> = (0..w).map(|x| cam.leaf(map, off(x)).filter(|d| hits[x as usize].is_none_or(|h| d.z < h.z))).collect();
    for (x, leaf) in (0..w).map(|x| (x, false)).chain((0..w).map(|x| (x, true))) {
        if leaf && x == 0 { for (h, d) in hits.iter_mut().zip(&doors) { *h = d.or(*h); } } // things hide behind doors too
        let Some(hit) = (if leaf { doors[x as usize] } else { hits[x as usize] }) else { continue };
        let (t, b) = (g.ceil(hit.z), g.floor(hit.z));
        // how far along the wall one column takes us, from a neighbour on the same wall
        let du = [x - 1, x + 1].iter().filter_map(|&n| *hits.get(n as usize)?).filter(|n| n.plane == hit.plane)
            .map(|n| (n.u - hit.u).abs()).fold(0.0, f32::max);
        for y in (t.floor() as i32).max(top)..=(b.floor() as i32).min(bot) {
            let (y0, y1) = ((y as f32).max(t), (y as f32 + 1.0).min(b));
            let (v, dv) = (((y0 + y1) / 2.0 - t) / (b - t), 1.0 / (b - t));
            let Some((ch, col)) = (if leaf { door(&hit, v, du < 0.09 && dv < 0.06, false) } else { Some(stone(sc, &hit, v, du, dv)) }) else { continue };
            if y1 - y0 >= 0.5 { plot(x, y, ch, col); }
        }
    }
    // things, far to near, hidden by nearer walls
    let mut order: Vec<(f32, f32, &Sprite)> = sc.sprites.iter().map(|sp| {
        let (dx, dy) = (sp.x + 0.5 - cam.x, sp.y + 0.5 - cam.y);
        (dx * cam.f.0 + dy * cam.f.1, dx * cam.r.0 + dy * cam.r.1, sp)
    }).filter(|s| s.0 > 0.6 && s.0 < FAR).collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut taken = vec![false; scr_cells]; // cells with a figure in them
    for (z, lat, sp) in order {
        let tall = g.hf + g.hc;
        let lines = sp.art.fit(sp.art.tall * tall / z);
        let feet = (g.floor(z) - sp.lift * tall / z).round() as i32;
        let x0 = (g.x(lat, z) - lines[0].len() as f32 / 2.0).round() as i32;
        if let Some((text, col)) = sp.mark {
            let y = (feet - lines.len() as i32).max(top);
            for (k, ch) in text.chars().enumerate() { plot(g.x(lat, z) as i32 - text.len() as i32 / 2 + k as i32, y, ch, col); }
        }
        let solid = |i: i32, k: i32| i >= 0 && k >= 0 && lines.get(i as usize).and_then(|l| l.get(k as usize)).is_some_and(|c| c.is_some());
        for i in -1..=lines.len() as i32 {
            let y = feet - (lines.len() as i32 - 1 - i);
            for k in -1..=lines[0].len() as i32 {
                let x = x0 + k;
                if x < 0 || x >= w || y < top || y > bot { continue; }
                if hits[x as usize].is_some_and(|h| h.z < z - 0.5) {
                    if sp.through && solid(i, k) { plot(x, y, '▒', if z < 4.0 { 170 } else { 133 }); }
                    continue;
                }
                let at = (y * w + x) as usize;
                if !solid(i, k) {
                    // a dark rim where it stands in front of another figure, to tell them apart
                    if taken[at] && [(0, 1), (0, -1), (1, 0), (-1, 0)].iter().any(|d| solid(i + d.0, k + d.1)) { plot(x, y, ' ', 0); }
                    continue;
                }
                let Some((ch, col)) = lines[i as usize][k as usize] else { continue };
                if sp.gone > 0.0 {
                    // crumbles from the top down, and what is loose drops
                    let r = (hash(i, k, 5) % 100) as f32 / 100.0;
                    let left = sp.gone * 1.6 - i as f32 / lines.len() as f32 * 0.6;
                    if r < left - 0.25 { continue; }
                    if r < left { plot(x, (y + (sp.gone * 6.0) as i32).min(feet), if k % 2 == 0 { '.' } else { '\'' }, 247); continue; }
                }
                taken[at] = true;
                // far bodies are plain and solid
                plot(x, y, if ch == '░' && z > 3.5 { '▒' } else { ch }, sp.flash.unwrap_or_else(|| dim(col, (z - 2.5).clamp(0.0, 2.0) as u8)));
            }
        }
    }
}

/// Colour c, n steps darker but still the same hue: things fade into the dark.
fn dim(c: u8, n: u8) -> u8 {
    (0..n).fold(c, |c, _| match c {
        16..=231 => {
            let c = c - 16;
            let v = [c / 36, c / 6 % 6, c % 6];
            if v.iter().all(|&v| v <= 2) { return c + 16; } // any darker and it turns grey or garish
            let top = v[0].max(v[1]).max(v[2]);
            let v = v.map(|v| (v * (top - 1) + top / 2) / top);
            16 + 36 * v[0] + 6 * v[1] + v[2]
        }
        232.. => c.saturating_sub(4).max(235),
        _ => c,
    })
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

    fn scene(map: &Map, eye: Eye) -> Scene<'_> { Scene { map, eye, sprites: vec![], glows: vec![], level: 1, flicker: 1.0 } }

    /// Is there wall about here? Floor and ceiling never have these.
    fn wall(scr: &Screen, x: usize, y: usize) -> bool {
        (y - 2..=y + 2).any(|y| "▒▓".contains(scr.get(x, y)))
    }

    #[test]
    fn view_draws_corridor() {
        // facing north up a dead end; at depth 2 there is an opening on the right only
        let m = map_from(&["#####", "##.##", "##..#", "##.##", "##.##", "#####"]);
        let mut scr = Screen::new(100, 30);
        draw_view(&mut scr, &scene(&m, Eye { x: 2.0, y: 4.0, ang: 0.0 }));
        let g = geom(100, 30);
        let row = g.y0.round() as usize;
        assert!(wall(&scr, 50, row), "front wall straight ahead");
        // the middle of depth 2 (z = 2.5 .. 3.5), on each side
        let off = 0.5 * g.f / 3.0;
        assert!(wall(&scr, (g.cx + off) as usize, row), "right opening shows the far wall across it");
        assert!(wall(&scr, (g.cx - off) as usize, row), "left is a side wall");
    }

    #[test]
    fn room_wall_two_squares_left_is_drawn() {
        // in a room 3 wide: the room's left wall is 2 squares to our left
        let m = map_from(&["#######", "##...##", "##...##", "##...##", "#######"]);
        let mut scr = Screen::new(100, 30);
        draw_view(&mut scr, &scene(&m, Eye { x: 3.0, y: 3.0, ang: 0.0 }));
        let g = geom(100, 30);
        assert!(wall(&scr, 10, g.y0.round() as usize));
    }

    #[test]
    fn a_trap_shows_only_from_close_by() {
        let shot = |y: f32, trap: bool| {
            let mut m = Map::new(3, 9);
            for y in 1..8 { m.set(1, y, Cell::Floor); }
            if trap { m.traps.push(((1, 1), crate::games::crypt::map::Trap::Spikes)); }
            let mut scr = Screen::new(60, 20);
            draw_view(&mut scr, &scene(&m, Eye { x: 1.0, y, ang: 0.0 }));
            scr.render(256)
        };
        assert!(shot(2.0, true) != shot(2.0, false) && shot(3.0, true) != shot(3.0, false), "one and two steps off");
        assert!(shot(5.0, true) == shot(5.0, false), "not from afar");
    }

    #[test]
    fn a_secret_door_shows_only_from_close_by() {
        // a wall that is bare without the door too, so the crack is the only difference
        let x = (1..20).find(|&x| hash(x, 0x4000, 77) % 7 > 2).unwrap();
        let shot = |y: f32, secret: bool| {
            let mut m = Map::new(21, 6);
            for y in 1..5 { m.set(x, y, Cell::Floor); }
            if secret { m.secrets.push(crate::games::crypt::map::Secret { room: vec![], way: vec![], doors: vec![(x, 0)] }); }
            let mut scr = Screen::new(80, 24);
            draw_view(&mut scr, &scene(&m, Eye { x: x as f32, y, ang: 0.0 }));
            scr.render(256)
        };
        assert!(shot(1.0, true) != shot(1.0, false), "right in front of it");
        assert!(shot(4.0, true) == shot(4.0, false), "not from afar");
    }

    #[test]
    fn an_open_door_stands_out_from_the_wall_and_you_see_past_it() {
        // a door between two rooms, seen from each side: north and south, or east and west
        let rows = [["#####", "#...#", "##.##", "#...#", "#####"], ["#####", "#.#.#", "#...#", "#.#.#", "#####"]];
        for (rows, looks) in rows.iter().zip([[(2.0, 3.0, Dir::N), (2.0, 1.0, Dir::S)], [(1.0, 2.0, Dir::E), (3.0, 2.0, Dir::W)]]) {
            let mut m = map_from(rows);
            m.opened.push((2, 2));
            // columns of the view, of 100, that the door takes up
            let wide = |x: f32, y: f32, dir: Dir| {
                let cam = Cam::new(&Eye { x, y, ang: dir.angle() });
                (0..100).filter(|&c| cam.leaf(&m, (c as f32 - 49.5) / 50.0).is_some()).count()
            };
            for (x, y, dir) in looks {
                let n = wide(x, y, dir);
                assert!((3..20).contains(&n), "{dir:?}: {n} of the 33 columns of the doorway");
            }
            // in the doorway: the door is flat ahead of you one way, and at your back the other way
            let mut sides = [looks[0].2.left(), looks[0].2.right()].map(|dir| wide(2.0, 2.0, dir));
            sides.sort();
            assert!(sides[0] == 0 && sides[1] > 20, "{sides:?}");
        }
    }

    #[test]
    fn a_near_open_door_hides_a_far_one() {
        let mut m = map_from(&["#####", "##.##", "#...#", "##.##", "#...#", "#####"]);
        m.opened = vec![(2, 1), (2, 3)];
        let cam = Cam::new(&Eye { x: 2.0, y: 4.0, ang: 0.0 });
        let seen: Vec<_> = (0..100).filter_map(|c| cam.leaf(&m, (c as f32 - 49.5) / 50.0)).collect();
        assert!(seen.iter().any(|h| h.cell == (2, 3)));
        assert!(seen.iter().all(|h| h.cell == (2, 3) || h.z > 3.0));
    }

    #[test]
    fn stairs_show_on_the_floor() {
        let m = map_from(&["###", "#>#", "#.#", "###"]);
        let mut scr = Screen::new(60, 20);
        draw_view(&mut scr, &scene(&m, Eye { x: 1.0, y: 2.0, ang: 0.0 }));
        assert!(scr.text().contains("==="), "stairs one square ahead");
    }

    #[test]
    fn turning_changes_facing() {
        assert_eq!(Dir::N.right(), Dir::E);
        assert_eq!(Dir::N.left(), Dir::W);
        assert_eq!(Dir::W.step(), (-1, 0));
    }

    #[test]
    fn the_first_16_colours_do_not_dim() { assert_eq!((dim(7, 3), dim(C_DIM, 1)), (7, 238)); }
}
