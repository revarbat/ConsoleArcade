//! The text screen games draw into, the colour palette, and big title letters.

// xterm 256-colour palette numbers. Use these, so 16-colour terminals get a good match (basic_color).
pub const C_TEXT: u8 = 252;
pub const C_DIM: u8 = 242;
pub const C_WHITE: u8 = 231;
pub const C_CYAN: u8 = 51;
pub const C_LIGHT_CYAN: u8 = 87;
pub const C_BLUE: u8 = 27;
pub const C_RED: u8 = 196;
pub const C_ORANGE: u8 = 208;
pub const C_YELLOW: u8 = 226;
pub const C_GOLD: u8 = 220;
pub const C_GREEN: u8 = 46;
pub const C_DARK_GREEN: u8 = 28;
pub const C_MAGENTA: u8 = 201;
pub const C_PURPLE: u8 = 129;
pub const C_PINK: u8 = 213;
pub const C_BROWN: u8 = 130;
/// Earth / hills from dark to light.
pub const C_EARTH: [u8; 5] = [94, 130, 166, 172, 214];
pub const C_RAINBOW: [u8; 6] = [196, 208, 226, 46, 51, 201];

/// Nearest of the 16 basic ANSI colours for each palette colour, for terminals without 256 colours.
pub fn basic_color(c: u8) -> u8 {
    match c {
        C_RED => 91,
        C_ORANGE | C_GOLD | 94 | C_BROWN | 166 => 33, // yellow-brown
        C_YELLOW | 172 | 214 => 93,
        C_GREEN => 92,
        C_DARK_GREEN => 32,
        C_MAGENTA | C_PINK => 95,
        C_PURPLE => 35,
        C_CYAN | C_LIGHT_CYAN => 96,
        C_BLUE => 94,
        C_WHITE => 97,
        C_DIM => 90,
        // the rest of the colour cube: on or off for each of red, green and blue
        16..=231 => {
            let c = c - 16;
            let (r, g, b) = (c / 36, c / 6 % 6, c % 6);
            let top = r.max(g).max(b);
            let on = |v: u8| (v * 5 > top * 3) as u8;
            let n = on(r) + 2 * on(g) + 4 * on(b);
            match (n, top) { (0, _) => 90, (7, 0..=2) => 90, (7, _) => 37, (_, 5) => 90 + n, _ => 30 + n }
        }
        232..=241 => 90,
        _ => 37,
    }
}

/// A grid of coloured characters. (0, 0) is the top-left cell.
pub struct Screen {
    pub w: usize,
    pub h: usize,
    cells: Vec<(char, u8)>,
    /// Draw the whole frame in reverse video (a flash).
    pub invert: bool,
}

impl Screen {
    pub fn new(w: usize, h: usize) -> Screen {
        Screen { w, h, cells: vec![(' ', C_TEXT); w * h], invert: false }
    }

    pub fn clear(&mut self) {
        self.cells.fill((' ', C_TEXT));
        self.invert = false;
    }

    /// Writes s from (x, y) to the right. Parts off the screen are cut off.
    pub fn put(&mut self, x: i32, y: i32, s: &str, col: u8) {
        if y < 0 || y as usize >= self.h { return; }
        for (k, ch) in s.chars().enumerate() {
            let x = x + k as i32;
            if x >= 0 && (x as usize) < self.w { self.cells[y as usize * self.w + x as usize] = (ch, col); }
        }
    }

    /// Column that centres s.
    pub fn center(&self, s: &str) -> i32 { (self.w as i32 - s.chars().count() as i32) / 2 }

    pub fn put_center(&mut self, y: i32, s: &str, col: u8) { self.put(self.center(s), y, s, col); }

    /// Blanks a rectangle (for panels drawn over a game).
    pub fn fill(&mut self, x: i32, y: i32, w: usize, h: usize) {
        let blank = " ".repeat(w);
        for r in 0..h as i32 { self.put(x, y + r, &blank, C_TEXT); }
    }

    #[allow(dead_code)]
    pub fn get(&self, x: usize, y: usize) -> char { self.cells[y * self.w + x].0 }

    /// The screen as plain text, one line per row (for tests).
    #[allow(dead_code)]
    pub fn text(&self) -> String {
        self.cells.chunks(self.w).map(|r| r.iter().map(|c| c.0).collect::<String>()).collect::<Vec<_>>().join("\n")
    }

    /// The frame as an SVG picture in xterm colours, for the README screenshots.
    /// Each run of one colour is stretched to its cells, so columns line up in any font.
    #[cfg(test)]
    pub fn svg(&self) -> String {
        let rgb = |c: u8| -> (u8, u8, u8) {
            const BASIC: [(u8, u8, u8); 16] = [(0, 0, 0), (205, 0, 0), (0, 205, 0), (205, 205, 0), (0, 0, 238), (205, 0, 205), (0, 205, 205), (229, 229, 229),
                (127, 127, 127), (255, 0, 0), (0, 255, 0), (255, 255, 0), (92, 92, 255), (255, 0, 255), (0, 255, 255), (255, 255, 255)];
            let lv = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            match c {
                0..=15 => BASIC[c as usize],
                16..=231 => { let n = c - 16; (lv(n / 36), lv(n / 6 % 6), lv(n % 6)) }
                _ => { let g = 8 + 10 * (c - 232); (g, g, g) }
            }
        };
        let (cw, ch) = (9.0, 18.0);
        // blocks are drawn as plain rectangles, the way a terminal shows them
        let shade = |c: char| match c { '░' => 0.25, '▒' => 0.5, '▓' => 0.75, '█' => 1.0, _ => 0.0 };
        let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n\
            <rect width=\"100%\" height=\"100%\" rx=\"6\" fill=\"#0c0c0c\"/>\n\
            <g font-family=\"Menlo, Consolas, 'DejaVu Sans Mono', monospace\" font-size=\"15\" xml:space=\"preserve\">\n",
            w = self.w as f32 * cw + 16.0, h = self.h as f32 * ch + 16.0);
        for (r, row) in self.cells.chunks(self.w).enumerate() {
            let mut x = 0;
            while x < row.len() {
                let (col, dark) = (row[x].1, shade(row[x].0));
                let end = (x..row.len()).find(|&k| row[k].1 != col || shade(row[k].0) != dark).unwrap_or(row.len());
                let run: String = row[x..end].iter().map(|c| c.0).collect();
                let (cr, cg, cb) = rgb(col);
                if dark > 0.0 {
                    out += &format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{ch}\" fill=\"#{cr:02x}{cg:02x}{cb:02x}\" fill-opacity=\"{dark}\" shape-rendering=\"crispEdges\"/>\n",
                        8.0 + x as f32 * cw, 8.0 + r as f32 * ch, (end - x) as f32 * cw);
                } else if !run.trim().is_empty() {
                    let text = run.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                    out += &format!("<text x=\"{}\" y=\"{}\" fill=\"#{cr:02x}{cg:02x}{cb:02x}\" textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\">{text}</text>\n",
                        8.0 + x as f32 * cw, 8.0 + (r as f32 + 0.8) * ch, (end - x) as f32 * cw);
                }
                x = end;
            }
        }
        out + "</g>\n</svg>\n"
    }

    /// ANSI text for the whole frame. Only emits a colour code when the colour changes.
    pub fn render(&self, colors: u16) -> String {
        let mut out = String::from(if self.invert { "\x1b[H\x1b[7m" } else { "\x1b[H\x1b[27m" });
        let mut cur = None;
        for (r, row) in self.cells.chunks(self.w).enumerate() {
            if r > 0 { out.push_str("\r\n"); }
            for &(ch, col) in row {
                if colors > 0 && cur != Some(col) {
                    if colors >= 256 { out.push_str(&format!("\x1b[38;5;{}m", col)); } else { out.push_str(&format!("\x1b[{}m", basic_color(col))); }
                    cur = Some(col);
                }
                out.push(ch);
            }
        }
        out
    }

    /// Twinkling stars behind title screens and menus.
    pub fn stars(&mut self, tick: u64) {
        let mut r = 0x9E37_79B9_7F4A_7C15u64;
        for i in 0..(self.w * self.h / 40) as u64 {
            r ^= r << 13; r ^= r >> 7; r ^= r << 17;
            let (x, y) = ((r % self.w as u64) as i32, ((r >> 20) % self.h as u64) as i32);
            let bright = (tick / 8 + i) % 7 == 0;
            self.put(x, y, if bright { "*" } else { "." }, if bright { C_WHITE } else { C_DIM });
        }
    }
}

/// Big 4-row title letters. Knows A C D E I L N O R S T and space; other letters print small.
pub fn big_text(s: &str) -> Vec<String> {
    let glyph = |c: char| -> Option<[&'static str; 4]> {
        Some(match c {
            'A' => ["   _   ", "  /_\\  ", " / _ \\ ", "/_/ \\_\\"],
            'C' => ["  ___ ", " / __|", "| (__ ", " \\___|"],
            'D' => [" ___  ", "|   \\ ", "| |) |", "|___/ "],
            'E' => [" ___ ", "| __|", "| _| ", "|___|"],
            'I' => [" ___ ", "|_ _|", " | | ", "|___|"],
            'L' => [" _    ", "| |   ", "| |__ ", "|____|"],
            'N' => [" _  _ ", "| \\| |", "| .` |", "|_|\\_|"],
            'O' => ["  ___  ", " / _ \\ ", "| (_) |", " \\___/ "],
            'R' => [" ___ ", "| _ \\", "|   /", "|_|_\\"],
            'S' => [" ___ ", "/ __|", "\\__ \\", "|___/"],
            'T' => [" _____ ", "|_   _|", "  | |  ", "  |_|  "],
            ' ' => ["  ", "  ", "  ", "  "],
            _ => return None,
        })
    };
    (0..4).map(|row| {
        s.chars().map(|c| match glyph(c) {
            Some(g) => g[row].to_string(),
            None => if row == 2 { c.to_string() } else { " ".into() },
        }).collect::<Vec<_>>().join(" ")
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_colour_has_a_basic_fallback() {
        let all = [C_DIM, C_WHITE, C_CYAN, C_LIGHT_CYAN, C_BLUE, C_RED, C_ORANGE, C_YELLOW, C_GOLD, C_GREEN,
            C_DARK_GREEN, C_MAGENTA, C_PURPLE, C_PINK, C_BROWN];
        for c in all.iter().chain(&C_EARTH).chain(&C_RAINBOW) { assert_ne!(basic_color(*c), 37, "colour {} falls back to plain white", c); }
    }

    #[test]
    fn big_text_rows_line_up() {
        let rows = big_text("CONSOLE ARCADE SENTINEL");
        assert!(rows.iter().all(|r| r.chars().count() == rows[0].chars().count()));
    }

    #[test]
    fn put_clips_at_the_edges() {
        let mut s = Screen::new(5, 2);
        s.put(-2, 0, "abcdefgh", C_TEXT);
        s.put(0, 5, "zz", C_TEXT);
        assert_eq!(s.text(), "cdefg\n     ");
    }

    #[test]
    fn other_colours_become_the_nearest_basic_one() {
        // (palette number, ANSI code): black, dark red, bright red-ish, grey, dark grey, light grey
        for (c, code) in [(16, 90), (88, 31), (203, 91), (59, 90), (145, 37), (235, 90), (250, 37)] { assert_eq!(basic_color(c), code, "colour {c}"); }
    }

    #[test]
    fn letters_without_a_big_shape_print_small() { assert_eq!(big_text("LZ")[2], "| |__  Z"); }
}
