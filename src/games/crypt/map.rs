//! A floor of the dungeon: rooms on a 3x3 grid, joined by corridors, with stairs down.
use crate::common::Rng;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cell { Wall, Floor, Stairs, Door }

/// A hidden room and the way to it. All of it is wall until a door is broken, so nothing walks
/// in or out, and the map gives nothing away.
pub struct Secret {
    pub room: Vec<(i32, i32)>,
    pub way: Vec<(i32, i32)>,
    /// The wall squares that show a crack: one, or two if the way leads on to another place.
    pub doors: Vec<(i32, i32)>,
}

/// What a loose stone in the floor, or a rigged door, sets off.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trap { Spikes, Flames, Alarm }

pub struct Map {
    pub w: i32,
    pub h: i32,
    cells: Vec<Cell>,
    /// Squares the player has seen (for the map overlay).
    pub seen: Vec<bool>,
    /// Wall torches: the open square and the side of it the torch hangs on.
    pub torches: Vec<((i32, i32), (i32, i32))>,
    pub secrets: Vec<Secret>,
    /// On floor squares and shut doors.
    pub traps: Vec<((i32, i32), Trap)>,
    /// Doors that stand open: floor for now, with the door back against the wall.
    pub opened: Vec<(i32, i32)>,
    /// Torchlight on each square, 0..1.
    light: Vec<f32>,
}

/// How far torchlight reaches, in steps.
const REACH: f32 = 5.0;

impl Map {
    pub fn new(w: i32, h: i32) -> Map { Map { w, h, cells: vec![Cell::Wall; (w * h) as usize], seen: vec![false; (w * h) as usize], torches: vec![], secrets: vec![], traps: vec![], opened: vec![], light: vec![0.0; (w * h) as usize] } }
    pub fn inside(&self, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < self.w && y < self.h }
    /// Outside the map is wall.
    pub fn get(&self, x: i32, y: i32) -> Cell { if self.inside(x, y) { self.cells[(y * self.w + x) as usize] } else { Cell::Wall } }
    pub fn set(&mut self, x: i32, y: i32, c: Cell) { if self.inside(x, y) { self.cells[(y * self.w + x) as usize] = c; } }
    /// Free to walk, see and shoot through. A shut door is not.
    pub fn open(&self, x: i32, y: i32) -> bool { !matches!(self.get(x, y), Cell::Wall | Cell::Door) }

    /// Shuts the door at p, if there is an open one.
    pub fn shut_door(&mut self, p: (i32, i32)) -> bool {
        let Some(k) = self.opened.iter().position(|&q| q == p) else { return false };
        self.opened.swap_remove(k);
        self.set(p.0, p.1, Cell::Door);
        true
    }

    /// Opens the door at p, if there is a shut one.
    pub fn open_door(&mut self, p: (i32, i32)) -> bool {
        if self.get(p.0, p.1) != Cell::Door { return false; }
        self.set(p.0, p.1, Cell::Floor);
        self.opened.push(p);
        true
    }

    /// Hangs up to n doors where a corridor meets a room, not close to each other.
    fn add_doors(&mut self, rng: &mut Rng, n: usize) {
        let wall = |x: i32, y: i32| self.get(x, y) == Cell::Wall;
        let mut spots: Vec<(i32, i32)> = (1..self.h - 1).flat_map(|y| (1..self.w - 1).map(move |x| (x, y))).filter(|&(x, y)| {
            self.get(x, y) == Cell::Floor && !self.torches.iter().any(|t| t.0 == (x, y)) && [(1, 0), (0, 1)].iter().any(|&(dx, dy)| {
                let wide = |x: i32, y: i32| self.open(x + dy, y + dx) || self.open(x - dy, y - dx);
                wall(x + dy, y + dx) && wall(x - dy, y - dx) && self.open(x + dx, y + dy) && self.open(x - dx, y - dy)
                    && (wide(x + dx, y + dy) || wide(x - dx, y - dy))
            })
        }).collect();
        for _ in 0..n {
            if spots.is_empty() { return; }
            let p = spots.swap_remove(rng.below(spots.len()));
            self.set(p.0, p.1, Cell::Door);
            spots.retain(|q| (q.0 - p.0).abs() + (q.1 - p.1).abs() > 3);
        }
    }

    /// Takes away the trap at p, if there is one.
    pub fn take_trap(&mut self, p: (i32, i32)) -> Option<Trap> {
        Some(self.traps.swap_remove(self.traps.iter().position(|t| t.0 == p)?).1)
    }

    /// Is this wall square a secret door?
    pub fn secret_door(&self, p: (i32, i32)) -> bool { self.secrets.iter().any(|s| s.doors.contains(&p)) }

    /// Breaks the secret door at p, if there is one, and opens all that lies behind it.
    pub fn break_door(&mut self, p: (i32, i32)) -> Option<Secret> {
        let s = self.secrets.swap_remove(self.secrets.iter().position(|s| s.doors.contains(&p))?);
        for &(x, y) in s.room.iter().chain(&s.way) { self.set(x, y, Cell::Floor); }
        Some(s)
    }

    /// Hides one more room in the solid rock, if a random try finds a place for it.
    fn hide(&mut self, rng: &mut Rng) {
        const WAYS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        const LONGEST: i32 = 5;
        for _ in 0..200 {
            let (w, h) = (1 + rng.below(3) as i32, 1 + rng.below(3) as i32);
            if w * h < 2 { continue; }
            let (x0, y0) = (1 + rng.below((self.w - w - 1) as usize) as i32, 1 + rng.below((self.h - h - 1) as usize) as i32);
            let rock = |x: i32, y: i32| self.get(x, y) == Cell::Wall && !self.secrets.iter().any(|s| s.room.contains(&(x, y)) || s.way.contains(&(x, y)));
            if !(y0 - 1..=y0 + h).all(|y| (x0 - 1..=x0 + w).all(|x| rock(x, y))) { continue; }
            let room: Vec<(i32, i32)> = (y0..y0 + h).flat_map(|y| (x0..x0 + w).map(move |x| (x, y))).collect();
            // straight ways out through rock, with rock on both sides; the last square is the door
            let mut ways: Vec<Vec<(i32, i32)>> = vec![];
            for &(x, y) in &room {
                for d in WAYS {
                    if room.contains(&(x + d.0, y + d.1)) { continue; }
                    let at = |k: i32| (x + d.0 * k, y + d.1 * k);
                    let way: Vec<_> = (1..=LONGEST).map(at).take_while(|p| rock(p.0, p.1) && rock(p.0 + d.1, p.1 + d.0) && rock(p.0 - d.1, p.1 - d.0)).collect();
                    let (Some(&door), out) = (way.last(), at(way.len() as i32 + 1)) else { continue };
                    let torch = self.torches.iter().any(|(p, d)| (p.0 + d.0, p.1 + d.1) == door);
                    if self.get(out.0, out.1) == Cell::Floor && !torch { ways.push(way); }
                }
            }
            if ways.is_empty() { continue; }
            let mut way = ways.swap_remove(rng.below(ways.len()));
            let mut doors = vec![way[way.len() - 1]];
            // half of them go on to somewhere else: a door well away from the first
            ways.retain(|w| { let (a, b) = (w[w.len() - 1], doors[0]); (a.0 - b.0).abs() + (a.1 - b.1).abs() > 4 });
            if !ways.is_empty() && rng.below(2) == 0 {
                let on = ways.swap_remove(rng.below(ways.len()));
                doors.push(on[on.len() - 1]);
                way.extend(on);
            }
            self.secrets.push(Secret { room, way, doors });
            return;
        }
    }

    /// Steps to walk to p from every square; u32::MAX where there is no way. `doors` =
    /// shut doors count as a way.
    pub fn steps_to(&self, p: (i32, i32), doors: bool) -> Vec<u32> {
        let mut steps = vec![u32::MAX; self.cells.len()];
        let mut todo = std::collections::VecDeque::from([(p, 0)]);
        while let Some(((x, y), n)) = todo.pop_front() {
            if !(self.open(x, y) || doors && self.get(x, y) == Cell::Door) || steps[(y * self.w + x) as usize] <= n { continue; }
            steps[(y * self.w + x) as usize] = n;
            todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)].map(|q| (q, n + 1)));
        }
        steps
    }

    /// Hangs a torch on the wall `d` of the open square p. Its light spreads over open squares.
    pub fn hang(&mut self, p: (i32, i32), d: (i32, i32)) {
        self.torches.push((p, d));
        let mut steps = vec![f32::MAX; self.light.len()];
        let mut todo = std::collections::VecDeque::from([(p, 0.0)]);
        while let Some(((x, y), n)) = todo.pop_front() {
            let i = (y * self.w + x) as usize;
            if n >= REACH || !self.open(x, y) || steps[i] <= n { continue; }
            steps[i] = n;
            self.light[i] = (self.light[i] + (1.0 - n / REACH).powi(2)).min(1.0);
            todo.extend([(1, 0), (-1, 0), (0, 1), (0, -1)].map(|d| ((x + d.0, y + d.1), n + 1.0)));
        }
    }

    /// No wall on the straight way between two spots close to each other.
    pub fn sees(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        (1..8).all(|k| {
            let t = k as f32 / 8.0;
            self.open((a.0 + (b.0 - a.0) * t).floor() as i32, (a.1 + (b.1 - a.1) * t).floor() as i32)
        })
    }

    /// Torchlight at a spot, blended from the open squares around it.
    pub fn light_at(&self, x: f32, y: f32) -> f32 {
        let (gx, gy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (gx.floor(), gy.floor());
        let (mut sum, mut all) = (0.0, 0.0001);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (cx, cy) = (x0 as i32 + dx, y0 as i32 + dy);
            if !self.open(cx, cy) { continue; }
            let k = (1.0 - (gx - cx as f32).abs()) * (1.0 - (gy - cy as f32).abs());
            sum += k * self.light[(cy * self.w + cx) as usize];
            all += k;
        }
        sum / all
    }
}

const CW: i32 = 10; // each of the 3x3 grid cells holds one room
const CH: i32 = 8;

/// A new random floor and the start square.
pub fn generate(rng: &mut Rng) -> (Map, (i32, i32)) {
    let mut m = Map::new(CW * 3, CH * 3);
    // one room per grid cell, with at least one wall between neighbours
    let mut centers = vec![];
    for gy in 0..3 {
        for gx in 0..3 {
            let (rw, rh) = (2 + rng.below(5) as i32, 2 + rng.below(4) as i32);
            let x0 = gx * CW + 1 + rng.below((CW - 1 - rw) as usize) as i32;
            let y0 = gy * CH + 1 + rng.below((CH - 1 - rh) as usize) as i32;
            for y in y0..y0 + rh { for x in x0..x0 + rw { m.set(x, y, Cell::Floor); } }
            centers.push((x0 + rw / 2, y0 + rh / 2));
        }
    }
    // a random spanning tree over the grid, plus two extra links for loops
    let mut links = vec![];
    let (mut inside, mut stack) = (vec![false; 9], vec![rng.below(9)]);
    inside[stack[0]] = true;
    while let Some(&i) = stack.last() {
        let next: Vec<usize> = neighbours(i).into_iter().filter(|&j| !inside[j]).collect();
        if next.is_empty() { stack.pop(); continue; }
        let j = next[rng.below(next.len())];
        inside[j] = true;
        links.push((i, j));
        stack.push(j);
    }
    for _ in 0..2 {
        let i = rng.below(9);
        let n = neighbours(i);
        links.push((i, n[rng.below(n.len())]));
    }
    for (i, j) in links { dig(&mut m, centers[i], centers[j], rng.below(2) == 0); }
    let s = rng.below(9);
    let t = (s + 1 + rng.below(8)) % 9;
    m.set(centers[t].0, centers[t].1, Cell::Stairs);
    // torches: tries all over the floor, not too close together
    for _ in 0..400 {
        let p = (rng.below(m.w as usize) as i32, rng.below(m.h as usize) as i32);
        let d = [(1, 0), (-1, 0), (0, 1), (0, -1)][rng.below(4)];
        let near = |t: &((i32, i32), (i32, i32))| (t.0 .0 - p.0).abs() + (t.0 .1 - p.1).abs() < 9;
        if m.get(p.0, p.1) == Cell::Floor && !m.open(p.0 + d.0, p.1 + d.1) && !m.torches.iter().any(near) { m.hang(p, d); }
    }
    let n = 1 + rng.below(3);
    m.add_doors(rng, n);
    for _ in 0..1 + rng.below(2) { m.hide(rng); }
    (m, centers[s])
}

/// Grid cells next to cell i (0..9, row by row).
fn neighbours(i: usize) -> Vec<usize> {
    let (x, y) = (i % 3, i / 3);
    let mut n = vec![];
    if x > 0 { n.push(i - 1); }
    if x < 2 { n.push(i + 1); }
    if y > 0 { n.push(i - 3); }
    if y < 2 { n.push(i + 3); }
    n
}

/// An L-shaped corridor from a to b.
fn dig(m: &mut Map, a: (i32, i32), b: (i32, i32), x_first: bool) {
    let corner = if x_first { (b.0, a.1) } else { (a.0, b.1) };
    for (p, q) in [(a, corner), (corner, b)] {
        let (mut x, mut y) = p;
        loop {
            if m.get(x, y) == Cell::Wall { m.set(x, y, Cell::Floor); }
            if (x, y) == q { break; }
            x += (q.0 - x).signum();
            y += (q.1 - y).signum();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_is_connected() {
        for seed in 1..50 {
            let (m, start) = generate(&mut Rng::new(seed));
            assert_eq!(m.get(start.0, start.1), Cell::Floor);
            let steps = m.steps_to(start, true);
            let mut stairs = 0;
            for y in 0..m.h {
                for x in 0..m.w {
                    if m.get(x, y) != Cell::Wall { assert!(steps[(y * m.w + x) as usize] != u32::MAX, "seed {} cell {},{} cut off", seed, x, y); }
                    if m.get(x, y) == Cell::Stairs { stairs += 1; }
                }
            }
            assert_eq!(stairs, 1, "seed {}", seed);
            assert!(m.torches.len() >= 3 && m.torches.iter().all(|&(p, d)| m.open(p.0, p.1) && !m.open(p.0 + d.0, p.1 + d.1)), "torches hang on walls");
        }
    }

    #[test]
    fn doors_stand_between_walls_and_open() {
        let mut floors = 0;
        for seed in 1..=200 {
            let (mut m, _) = generate(&mut Rng::new(seed));
            let doors: Vec<_> = (0..m.h).flat_map(|y| (0..m.w).map(move |x| (x, y))).filter(|p| m.get(p.0, p.1) == Cell::Door).collect();
            assert!(doors.len() <= 3);
            floors += !doors.is_empty() as u32;
            for (x, y) in doors {
                let shut = |x, y| m.get(x, y) == Cell::Wall;
                assert!(shut(x - 1, y) && shut(x + 1, y) || shut(x, y - 1) && shut(x, y + 1), "seed {seed}: walls on both sides");
                assert!(!m.open(x, y) && m.open_door((x, y)) && m.open(x, y) && !m.open_door((x, y)));
                assert!(m.shut_door((x, y)) && !m.open(x, y) && !m.shut_door((x, y)));
            }
        }
        println!("{floors} of 200 floors have a door");
        assert!(floors >= 180, "{floors}");
    }

    #[test]
    fn secrets_are_shut_off_until_a_door_breaks() {
        let (mut some, mut two) = (0, 0);
        for seed in 1..=200 {
            let (mut m, start) = generate(&mut Rng::new(seed));
            some += !m.secrets.is_empty() as u32;
            while let Some(s) = m.secrets.first() {
                let (room, doors) = (s.room.clone(), s.doors.clone());
                two += (doors.len() == 2) as u32;
                let inner = |p: &(i32, i32)| p.0 > 0 && p.1 > 0 && p.0 < m.w - 1 && p.1 < m.h - 1;
                assert!(room.iter().chain(&s.way).all(|p| inner(p) && !m.open(p.0, p.1)), "seed {seed}: in solid rock");
                for d in &doors {
                    let near = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter(|s| m.open(d.0 + s.0, d.1 + s.1)).count();
                    assert_eq!(near, 1, "seed {seed}: a door shows on one side only");
                }
                assert!(m.break_door((0, 0)).is_none() && m.break_door(doors[doors.len() - 1]).is_some());
                let steps = m.steps_to(start, true);
                assert!(room.iter().chain(&doors).all(|p| steps[(p.1 * m.w + p.0) as usize] != u32::MAX), "seed {seed}: you can walk in");
                assert!(m.torches.iter().all(|&(p, d)| !m.open(p.0 + d.0, p.1 + d.1)), "seed {seed}: no torch hangs in the air");
            }
        }
        println!("{some} of 200 floors have a secret; {two} go on to another place");
        assert!(some >= 180 && two >= 20, "{some} floors, {two} with two doors");
    }

    #[test]
    fn torchlight_fades_and_stops_at_walls() {
        let mut m = Map::new(9, 3);
        for x in [1, 2, 3, 4, 6, 7] { m.set(x, 1, Cell::Floor); }
        m.hang((1, 1), (0, -1));
        let l = |x: f32| m.light_at(x + 0.5, 1.5);
        assert!(l(1.0) > l(2.0) && l(2.0) > l(4.0) && l(4.0) > 0.0);
        assert_eq!(l(6.0), 0.0, "behind a wall");
    }
}
