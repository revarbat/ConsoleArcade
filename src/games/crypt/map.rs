//! A floor of the dungeon: rooms on a 3x3 grid, joined by corridors, with stairs down.
use crate::common::Rng;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cell { Wall, Floor, Stairs }

pub struct Map {
    pub w: i32,
    pub h: i32,
    cells: Vec<Cell>,
    /// Squares the player has seen (for the map overlay).
    pub seen: Vec<bool>,
    /// Wall torches: the open square and the side of it the torch hangs on.
    pub torches: Vec<((i32, i32), (i32, i32))>,
    /// Torchlight on each square, 0..1.
    light: Vec<f32>,
}

/// How far torchlight reaches, in steps.
const REACH: f32 = 5.0;

impl Map {
    pub fn new(w: i32, h: i32) -> Map { Map { w, h, cells: vec![Cell::Wall; (w * h) as usize], seen: vec![false; (w * h) as usize], torches: vec![], light: vec![0.0; (w * h) as usize] } }
    pub fn inside(&self, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < self.w && y < self.h }
    /// Outside the map is wall.
    pub fn get(&self, x: i32, y: i32) -> Cell { if self.inside(x, y) { self.cells[(y * self.w + x) as usize] } else { Cell::Wall } }
    pub fn set(&mut self, x: i32, y: i32, c: Cell) { if self.inside(x, y) { self.cells[(y * self.w + x) as usize] = c; } }
    pub fn open(&self, x: i32, y: i32) -> bool { self.get(x, y) != Cell::Wall }

    /// Steps to walk to p from every square; u32::MAX where there is no way.
    pub fn steps_to(&self, p: (i32, i32)) -> Vec<u32> {
        let mut steps = vec![u32::MAX; self.cells.len()];
        let mut todo = std::collections::VecDeque::from([(p, 0)]);
        while let Some(((x, y), n)) = todo.pop_front() {
            if !self.open(x, y) || steps[(y * self.w + x) as usize] <= n { continue; }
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
            let mut reached = vec![false; (m.w * m.h) as usize];
            let mut todo = vec![start];
            while let Some((x, y)) = todo.pop() {
                if !m.open(x, y) || reached[(y * m.w + x) as usize] { continue; }
                reached[(y * m.w + x) as usize] = true;
                todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
            }
            let mut stairs = 0;
            for y in 0..m.h {
                for x in 0..m.w {
                    if m.open(x, y) { assert!(reached[(y * m.w + x) as usize], "seed {} cell {},{} cut off", seed, x, y); }
                    if m.get(x, y) == Cell::Stairs { stairs += 1; }
                }
            }
            assert_eq!(stairs, 1, "seed {}", seed);
            assert!(m.torches.len() >= 3 && m.torches.iter().all(|&(p, d)| m.open(p.0, p.1) && !m.open(p.0 + d.0, p.1 + d.1)), "torches hang on walls");
        }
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
