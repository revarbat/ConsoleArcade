//! The text art of everything that stands, lies or flies in the crypt.
use crate::common::*;

/// One thing's looks. The view picks the biggest drawing that fits the thing's height there.
pub struct Art {
    /// Drawings from biggest to smallest. Spaces that reach the edge of the drawing are
    /// see-through; spaces closed in by the outline are the body.
    pub sizes: &'static [&'static str],
    /// Its height, where 1 is floor to ceiling.
    pub tall: f32,
    pub col: u8,
    /// The colour of the body inside the outline, or None for hollow (bones).
    pub fill: Option<u8>,
    /// Characters with a colour of their own.
    pub tints: &'static [(&'static str, u8)],
}

impl Art {
    /// The biggest drawing at most `rows` high, or the smallest one there is.
    pub fn fit(&self, rows: f32) -> Drawing {
        let big = |s: &&&str| s.trim_matches('\n').lines().count() as f32 <= rows + 0.5;
        self.draw(self.sizes.iter().find(big).unwrap_or(&self.sizes[self.sizes.len() - 1]))
    }

    /// Colours a drawing in: cells are None where you can see past it.
    pub fn draw(&self, text: &str) -> Drawing {
        let lines: Vec<Vec<char>> = text.trim_matches('\n').lines().map(|l| l.chars().collect()).collect();
        let (w, h) = (lines.iter().map(Vec::len).max().unwrap_or(0), lines.len());
        let at = |x: usize, y: usize| *lines[y].get(x).unwrap_or(&' ');
        // spread in from the edges through the spaces
        let mut out = vec![false; w * h];
        let mut todo: Vec<(usize, usize)> = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)])).collect();
        while let Some((x, y)) = todo.pop() {
            if x >= w || y >= h || out[y * w + x] || at(x, y) != ' ' { continue; }
            out[y * w + x] = true;
            todo.extend([(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))]);
        }
        // small bodies are blocks with a face: at that size an outline is only clutter
        let has = |eyes: &[char]| self.tints.iter().any(|t| t.0.contains(eyes));
        let block = if self.fill.is_some() { h <= 7 && has(&['o', 'O', '@']) } else { h <= 6 && has(&['o', 'O']) };
        (0..h).map(|y| {
            let mut run = 0; // body cells since the last line on this row: lit from the left
            (0..w).map(|x| {
                if out[y * w + x] { run = 0; return None; }
                let ch = at(x, y);
                if block && ch != '~' && !self.tints.iter().any(|t| t.0.contains(ch)) {
                    let end = x == 0 || out[y * w + x - 1] || x + 1 == w || out[y * w + x + 1];
                    if !end || ch == '|' || ch == '(' || ch == ')' { return Some(('▓', self.fill.unwrap_or(self.col))); }
                }
                if ch != ' ' { run = 0; return Some((ch, self.tint(ch))); }
                run += 1;
                Some(match self.fill { Some(c) => (if run <= 2 { '▒' } else { '░' }, c), None => (' ', self.col) })
            }).collect()
        }).collect()
    }
    pub fn tint(&self, ch: char) -> u8 { self.tints.iter().find(|t| t.0.contains(ch)).map_or(self.col, |t| t.1) }
}

/// Rows of cells: a character and its colour, or None for see-through.
pub type Drawing = Vec<Vec<Option<(char, u8)>>>;

const BONE: u8 = 230;

pub static RAT: Art = Art { tall: 0.46, col: 137, fill: Some(94), tints: &[("oO", C_RED), ("~", 175), ("v", C_WHITE), ("\"", 175)], sizes: &[r#"
  .-.     .-.
 (   )___(   )
  `-/     \-'
   |  o o  |   _
   (  =Y=  )  ( \
    \ vv  /    ) )
   /`-----'\__/ /
  (  "   "  )__/
   `"-----"'
"#, r#"
 (\___/)
 ( o o )  ,~
 (  Y  )_/ ~
  "vv"-"~~'
"#, r#"
(\_/)
(o.o)~
"#, r#"
(oo)~
"#] };

pub static SKELETON: Art = Art { tall: 0.9, col: BONE, fill: None, tints: &[("oO", C_RED), ("!^", 250), ("+", C_GOLD)], sizes: &[r#"
      .-----.         ^
     /       \       | |
    |  _   _  |      | |
    | (O) (O) |      | |
     \   A   /       | |
      |HHHHH|        | |
       `-.-'         | |
    .---=|=---.      | |
   / .-==|==-. \   +=====+
  / / -==|==- \ \____/ !
 | |  -==|==-  \____/  !
 (_)   `=|='
       /`-'\
      / / \ \
     | |   | |
     | |   | |
    _|_|   |_|_
"#, r#"
   .---.     ^
  / _ _ \    !
  |(o o)|    !
   \ A /     !
  .-HHH-.  +-!-+
 / ==|== \__/!
 |  =|=
   /   \
  _|   |_
"#, r#"
  .-.  !
 (o o) !
 /=H=\_+
  =|=
  / \
"#, r#"
(oo)!
/H\+
/ \
"#, r#"
oo
/\
"#] };

pub static ARCHER: Art = Art { tall: 0.7, col: 71, fill: Some(64), tints: &[("oO", C_YELLOW), ("}", 173), ("=", 252), ("#%", 94), ("w", C_WHITE)], sizes: &[r#"
     __.---.__        \
 .-'/  _   _  \'-.    |\
  `-| (o) (o) |-'     | \
     \   ^   /        |  }
      \wwwww/         |  }
    .--`---'--.       |  }
   /  %#%#%#%  \_.----+=====>
  / /|%#%#%#%|\__.-'  |  }
  \ \|%#%#%#%|        |  }
   (_)#######         | /
     |  | |  |        |/
     |__| |__|        /
"#, r#"
 __.---._    \
 `( o o )'   |}
   \_w_/     | }
  /#%#%#\_.--+==>
  \|%#%|     | }
   |_||_|    |}
"#, r#"
<(o o)> \
 /#%#\==+>
  | |   /
"#, r#"
<oo>|
/%\=+
"#] };

pub static GHOST: Art = Art { tall: 0.8, col: 123, fill: Some(67), tints: &[("@", C_WHITE), ("O", C_BLUE), ("~", 67), ("'`", 117)], sizes: &[r#"
        .-------.
      .'         '.
     /   _     _   \
    |   (@)   (@)   |
    |      ___      |
    |     (OOO)     |
  __|      OOO      |__
 (                     )
  `-.               .-'
     |             |
     |             |
      \     ~     /
       \  ~   ~  /
   ~    \~     ~/   ~
     ~   `~_~_~'  ~
"#, r#"
    .---.
  .'     '.
  | @   @ |
 _|   O   |_
(_         _)
  |       |
   \ ~ ~ /
  ~ `~_~'  ~
"#, r#"
  .-.
 (@ @)
<  O  >
 `~~~'
  ~ ~
"#, r#"
(@@)
 ~~
"#] };

pub static TROLL: Art = Art { tall: 1.0, col: 65, fill: Some(65), tints: &[("oO", C_ORANGE), ("V", C_WHITE), ("%&", 94), ("#", 130)], sizes: &[r#"
          ___-----___               .--.
        .'  _______  '.            /%&%&\
       /  -'       '-  \          |&%&%&%|
    _  |   (O)   (O)   |  _       |%&%&%&|
   ( '-|      ___      |-' )       \&%&%/
    '-.|     (___)     |.-'         |##|
       \   V_______V   /            |##|
     ___\  '-------'  /___          |##|
   .'    '-._______.-'    '.        |##|
  /   .                 .   \_______|##|
 |   /|                 |\          )##)
 |  | |      .   .      | '---------|##|
 |  | |                 |           |##|
 |  | |#################|           |##|
 (___)|%&%&%&%&%&%&%&%&%|
       |      | |      |
       |      | |      |
      _|      | |      |_
     (________| |________)
"#, r#"
     .-----.        .-.
    / -. .- \      (&%&)
  <|  o   o  |>    (%&%)
   \  V___V  /      |#|
  .-'-------'-.     |#|
 /  |       |  \____|#|
 | ||       ||______)#)
 (_)|#######|       |#|
    |%&%|%&%|
   (____|____)
"#, r#"
   .---.   .-.
  ( o o )  (&)
  .VvvvV.  |#|
 / |   | \_|#|
 \_|###| `-|#|
   |_|_|
"#, r#"
 (oo) &
/|VV|\#
 |##|
 |_|_|
"#, r#"
(oo)&
|##|'
"#] };

pub static MAGE: Art = Art { tall: 0.9, col: 98, fill: Some(61), tints: &[("*", C_ORANGE), ("oO", C_YELLOW), ("|!", 137), ("=", C_GOLD), ("~", 252)], sizes: &[r#"
          /\
         /  \            .*.
        / /\ \          *(*)*
       / /  \ \          '*'
      /=/====\=\          !
     /__________\         !
      ( O    O )         _!_
      (   /\   )        ( ! )
       \ ~~~~ /     ___.-)!('
      .-\~~~~/-.   /  .-' !
     /   \~~/   \_/  /    !
    / /   \/   \____/     !
   / /    ==    \         !
   \_\   /==\    \        !
     /  /    \    \       !
    /  /      \    \      !
   /__/________\____\     !
"#, r#"
     /\       *
    /==\     *O*
   /____\     *
   ( oo )     !
   /\~~/\__.-(!)
  / /~~\ \_/  !
  \_\==/      !
   /    \     !
  /______\    !
"#, r#"
   /\   *
  /==\  !
  (oo)  !
 /\~~/\-!
  /==\  !
 /____\ !
"#, r#"
 /\ *
(oo)!
/~~\!
"#, r#"
/\*
/\!
"#] };

pub static DRAGON: Art = Art { tall: 1.0, col: 160, fill: Some(124), tints: &[("oO", C_YELLOW), ("V", C_WHITE), ("=", 214), ("w", 88), ("*", C_ORANGE)], sizes: &[r#"
   /|                  \|         |/                  |\
  / |\                __\\_______//__                /| \
 /  | \__            /   _       _   \            __/ |  \
|   |    \__        |  \(O)\   /(O)/  |        __/    |   |
|  /|\      \__      \    `     '    /      __/      /|\  |
| / | \   /\   \__    \   .     .   /    __/   /\   / | \ |
|/  |  \ /  \     \__  |  (o) (o)  |  __/     /  \ /  |  \|
    | / \    \  /\   \_|  V_V_V_V  |_/   /\  /    / \ |
    |/   \    \/  \    \\ |*****| //    /  \/    /   \|
          \       /\    \\ V V V //    /\       /
           '-._  /  \____\\_____//____/  \  _.-'
               `/     /  =========  \     \'
                 ____|   =========   |____
                /  / |   =========   | \  \
               |  |   \   =======   /   |  |
               /VVV\   \___=====___/   /VVV\
"#, r#"
  /\          \   /          /\
 /  \__     __/\_/\__     __/  \
| /\   \__ / (O) (O) \ __/   /\ |
|/  \ /\  \|   . .   |/  /\ /  \|
     v  \/\ \ V_V_V / /\/  v
          \_ \*****/ _/
           /\ V_V_V /\
          | | ===== | |
          /VV\_===_/VV\
"#, r#"
 /\_    \_/    _/\
|/\ \_ (O O) _/ /\|
   \/ \ V_V / \/
      _|===|_
     /VV\_/VV\
"#, r#"
/\ (OO) /\
 \\ VV //
  |====|
"#, r#"
/\oo/\
  VV
"#] };

const ICE_TINTS: &[(&str, u8)] = &[("oO", C_WHITE), ("V", C_WHITE), ("=", 153), ("w", 24), ("*", C_LIGHT_CYAN)];
/// The dragon that breathes ice.
pub static ICE_DRAGON: Art = Art { tall: DRAGON.tall, col: 74, fill: Some(25), tints: ICE_TINTS, sizes: DRAGON.sizes };
pub static ICE_DRAGON_UP: Art = Art { tall: DRAGON_UP.tall, col: 74, fill: Some(25), tints: ICE_TINTS, sizes: DRAGON_UP.sizes };

const STORM_TINTS: &[(&str, u8)] = &[("oO", C_LIGHT_CYAN), ("V", C_WHITE), ("=", 229), ("w", 100), ("*", C_YELLOW)];
/// The dragon that breathes lightning.
pub static STORM_DRAGON: Art = Art { tall: DRAGON.tall, col: 185, fill: Some(100), tints: STORM_TINTS, sizes: DRAGON.sizes };
pub static STORM_DRAGON_UP: Art = Art { tall: DRAGON_UP.tall, col: 185, fill: Some(100), tints: STORM_TINTS, sizes: DRAGON_UP.sizes };

/// The most heads a hydra can have.
pub const MOST_HEADS: usize = 7;

/// The hydra with this many heads, and with or without a bleeding stump.
pub fn hydra(heads: i32, stump: bool) -> &'static Art {
    static ALL: std::sync::LazyLock<Vec<Art>> = std::sync::LazyLock::new(|| (0..=MOST_HEADS).flat_map(|n| [false, true].map(|stump| {
        let sizes: Vec<&'static str> = (0..HYDRAS.len()).map(|k| &*Box::leak(draw_hydra(&HYDRAS[k], n, stump).into_boxed_str())).collect();
        Art { tall: 0.98, col: 71, fill: Some(65), tints: &[("oO", C_YELLOW), ("V", C_WHITE), ("=", 143), ("▒", 65), ("*", C_RED)], sizes: Box::leak(sizes.into_boxed_slice()) }
    })).collect());
    &ALL[(heads.max(0) as usize).min(MOST_HEADS) * 2 + stump as usize]
}

/// One size of hydra: its head, its body, columns between heads, the rows of the heads at the
/// back, at the sides and in front, the row of the body, and how thick a neck is.
struct Hydra { head: &'static str, body: &'static str, apart: f32, rows: [i32; 3], top: i32, neck: i32 }

const HYDRAS: [Hydra; 5] = [
    Hydra { head: r#"
 .-^-^-.
/(O) (O)\
|  . .  |
 \V_V_V/"#, body: r#"
      .-'''''''''''-.
   .-'               '-.
  /     ===========     \        /|
 |     =============     |   __.' /
 |     =============     '--'   .'
  \     ===========      .___.-'
 /VVV\_____________/VVV\-'"#, apart: 10.0, rows: [0, 2, 6], top: 11, neck: 3 },
    Hydra { head: r#"
 .^^.
/O  O\
 \VV/"#, body: r#"
    .-'''''''-.
  .'  =======  '.    /|
 |   =========   |__/ /
 |   =========   ___.'
 /VV\_=======_/VV\"#, apart: 6.4, rows: [0, 1, 3], top: 6, neck: 2 },
    Hydra { head: "\n(oo)\n\\VV/", body: r#"
   .-----.
 .' ===== '. /|
 |  =====  |_//
 /V\_===_/V\-'"#, apart: 4.6, rows: [0, 0, 2], top: 5, neck: 1 },
    Hydra { head: "\noo\nVV", body: r#"
  .-----.
 / ===== \_/|
 \_=====___/"#, apart: 3.4, rows: [0, 0, 2], top: 4, neck: 1 },
    Hydra { head: "\no", body: "\n(===)~", apart: 1.5, rows: [0, 0, 1], top: 2, neck: 1 },
];

fn draw_hydra(s: &Hydra, heads: usize, stump: bool) -> String {
    // where heads grow, in the order they do: across, and which row
    const SPOTS: [(f32, usize); MOST_HEADS] = [(0.0, 0), (-1.1, 1), (1.1, 1), (-0.55, 2), (0.55, 2), (-1.75, 2), (1.75, 2)];
    let (wide, mid) = ((s.apart * 3.5) as usize + 14, (s.apart * 1.75) as i32 + 5);
    let size = |t: &str| (t.lines().skip(1).map(|l| l.chars().count()).max().unwrap_or(0) as i32, t.lines().count() as i32 - 1);
    let ((hw, hh), (_, bh)) = (size(s.head), size(s.body));
    let bw = s.body.lines().nth(1).unwrap_or("").chars().count() as i32; // without the tail
    let mut out = vec![vec![' '; wide]; (s.top + bh) as usize];
    let mut put = |x: i32, y: i32, c: char| if let Some(cell) = out.get_mut(y.max(0) as usize).and_then(|r| r.get_mut(x.max(0) as usize)) { *cell = c; };
    // a drawing with its spaces: those inside the outline cover what is behind
    let stamp = |t: &str, x: i32, y: i32, put: &mut dyn FnMut(i32, i32, char)| for (j, l) in t.lines().skip(1).enumerate() {
        let lead = l.chars().take_while(|c| *c == ' ').count();
        for (i, c) in l.chars().enumerate().skip(lead) { put(x + i as i32, y + j as i32, c); }
    };
    let count = (heads + stump as usize).min(MOST_HEADS);
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&k| SPOTS[k].1);
    for k in order {
        let (across, row) = SPOTS[k];
        let bleeds = stump && k + 1 == count;
        let (hx, hy) = (mid as f32 + across * s.apart, s.rows[row] + if bleeds { hh } else { 0 });
        for y in hy + hh - bleeds as i32..=s.top {
            // the neck bends in towards the shoulders
            let t = (y - hy) as f32 / (s.top - hy).max(1) as f32;
            let x = hx + (mid as f32 + across * s.apart * 0.45 - hx) * t * t;
            for i in 0..s.neck { put(x.round() as i32 - s.neck / 2 + i, y, if bleeds && y < hy + hh { '*' } else { '▒' }); }
        }
        if !bleeds { stamp(s.head, hx.round() as i32 - hw / 2, hy, &mut put); }
    }
    stamp(s.body, mid - bw / 2, s.top, &mut put);
    // empty rows keep their spaces, so it is as tall without its upper heads
    out.iter().map(|r| r.iter().collect::<String>()).collect::<Vec<_>>().join("\n")
}

const BAT_TINTS: &[(&str, u8)] = &[("o", C_YELLOW), ("vV", C_WHITE)];
/// Wings up, wings down.
pub static BAT: [Art; 2] = [
    Art { tall: 0.42, col: 133, fill: Some(96), tints: BAT_TINTS, sizes: &[r#"
 /\                     /\
/  \__     /\_/\     __/  \
|     \___/ o o \___/     |
|  /\   _ \  .  / _   /\  |
| /  \_/ \ \VvV/ / \_/  \ |
|/        \_\_/_/        \|
            ^ ^
"#, r#"
/\_   /\_/\   _/\
|  \_( o o )_/  |
|/\/\ \VvV/ /\/\|
     \_^_^_/
"#, r#"
/\(o o)/\
\/ VvV \/
"#, "^oo^"] },
    Art { tall: 0.42, col: 133, fill: Some(96), tints: BAT_TINTS, sizes: &[r#"
           /\_/\
    ______/ o o \______
 .-'      \  .  /      '-.
/   __   _ \VvV/ _   __   \
|  /  \_/ \_\_/_/ \_/  \  |
| /         ^ ^         \ |
|/                       \|
"#, r#"
   __ /\_/\ __
 _/  ( o o )  \_
/ _/\ \VvV/ /\_ \
|/   \_^_^_/   \|
"#, r#"
 _(o o)_
/\ VvV /\
"#, "vooV"] },
];

pub static SLIME: Art = Art { tall: 0.52, col: 112, fill: Some(70), tints: &[("@", C_WHITE), ("o.", 154), ("O", 22)], sizes: &[r#"
         .------.
      .-'        '-.
    .'   __    __   '.
   /    (@@)  (@@)    \
  /   .            o   \
 |   o    \____/    .   |
 |         \OO/         |
(   .   o        .   o   )
 \_    __    ___     __ /
   '--'  '--'   '---'  '
"#, r#"
    .---.
  .' @ @ '.
 /   \O/   \
(  o     .  )
 '-._.-.__.-'
"#, r#"
  .--.
 ( @@ )
(_.__o_)
"#, "(@@)"] };
/// Half a slime.
pub static SLIMELET: Art = Art { tall: 0.3, ..SLIME };

pub static SPIDER: Art = Art { tall: 0.6, col: 131, fill: Some(95), tints: &[("oO", C_RED), ("vV", C_WHITE), ("#", 88)], sizes: &[r#"
    /\        ____        /\
   /  \     .'####'.     /  \
  / /\ \   / ###### \   / /\ \
 / /  \ \_|  ######  |_/ /  \ \
/ /  /\\__|   ####   |__//\  \ \
    /  ___\ o  oo  o /___  \
   /  / __/  (O)(O)  \__ \  \
  /  / /  \   vVVv   /  \ \  \
 /  / /  / '-.____.-' \  \ \  \
   / /  /  /      \    \  \ \
     \_/   \_      _/   \_/
"#, r#"
 /\  .-##-.  /\
/ /\_(####)_/\ \
 /\_/ oOOo \_/\
/ / \ vVVv / \ \
 / /  '--'  \ \
"#, r#"
/\(##)/\
//(oo)\\
/ /VV\ \
"#, "/oo\\"] };
pub static WEB: Art = Art { tall: 0.4, col: 253, fill: None, tints: &[], sizes: &[" \\ | /\n--\\+/--\n |-+-|\n--/+\\--\n / | \\", "\\|/\n-#-\n/|\\", "#"] };

pub static MINOTAUR: Art = Art { tall: 0.95, col: 137, fill: Some(94), tints: &[("oO", C_RED), ("=", C_GOLD), ("#", 130), ("%", 95), ("!", 230)], sizes: &[r#"
 !                         !
 !!_                     _!!
  !!!__   .-------.   __!!!
   `-!!!\/         \/!!!-'
      `-|  _     _  |-'
        |  (O) (O)  |
         \    _    /
          |  (oo)  |
      ____ \  (=) / ____
   .-'    '.`---'.'    '-.
  /   .                .  \
 |   /|                |\  |
 |  | |     \    /     | | |
 |  | |      `--'      | | |
 (__) |################| (_)
      |%%%%%%%||%%%%%%%|
      |      |  |      |
      (______|  |______)
"#, r#"
 !_   .---.   _!
  !!\/     \/!!
    | o   o |
     \ (=) /
  .--'-----'--.
 / |  \_._/  | \
(_)|#########|(_)
   |%%%|_|%%%|
   (___) (___)
"#, r#"
!_.-._!
 (o o)
.-\=/-.
| |#| |
 _| |_
"#, "!oo!\n(##)"] };

pub static KNIGHT: Art = Art { tall: 0.92, col: 146, fill: Some(60), tints: &[("o", C_CYAN), ("#", 103), ("+", C_GOLD), ("!^", C_WHITE), ("=", 180)], sizes: &[r#"
        ___
      .'###'.
     /#######\
     |#=====#|       ^
     |#o###o#|      ! !
     |##|||##|      ! !
      \#####/       ! !
  .-----===-----.   ! !
 /  .---------.  \  ! !
|  /     +     \  |+===+
| |      +      | |_)!(
| |  +++++++++  | |  !
|  \     +     /  |
 \  \    +    /  /
  |  `-. + .-'  |
  |___| `-' |___|
  (____)   (____)
"#, r#"
    .-=-.
   /#####\    ^
   |#o#o#|    !
  .-\###/-.   !
 / .-----. \ =!=
| /  +++  \ |_!
| \   +   / |
 \ `-.+.-' /
  |__| |__|
"#, r#"
  .=.
 (o#o)  !
/.---.\ !
|\+++/|=!
 '`-'`'
"#, "[oo]!\n(++)="] };

/// A chest with teeth. At rest it looks just like GOLD.
pub static MIMIC: Art = Art { tall: 0.6, col: 136, fill: Some(94), tints: &[("vV^", C_WHITE), ("oO", C_RED), ("~", C_PINK), ("$", C_GOLD), ("=", C_GOLD)], sizes: &[r#"
     .-"""""""""""-.
   .'  (O)     (O)  '.
  /===================\
  |V V V V V V V V V V|
   \v v v v v v v v v/
      ~~~~~~
     ~~~~~~~~~
   /^ ^~~~~~~~ ^ ^ ^ \
  |=======~~~~~~======|
  | $  [ ] ~~~~   $   |
  |________~~~________|
"#, r#"
  .-"""""-.
 / (O) (O) \
 |VvVvVvVvV|
   ~~~~
 |^v^~~~v^v|
 |==[~~~]==|
 |____~~___|
"#, r#"
 .oo"o.
 VvVvVV
 ^~~^^^
[=~~==]
"#, "voov\n[~~]"] };

pub static NECROMANCER: Art = Art { tall: 0.95, col: 71, fill: Some(240), tints: &[("oO", C_GREEN), ("!", 95), ("%", BONE), ("*", 155), ("#", 242), ("=", 65)], sizes: &[r#"
                      *
        .---.       *.-.*
      .'#####'.     (o o)
     /##.---.##\     |=|
    |##/     \##|     !
    |#| O   O |#|     !
    |##\  .  /##|     !
     \##`%%%'##/    __!
    .-\#######/-.  / _!_)
   /####\###/####\/ / !
  /##/|##\#/##|\##_/  !
 |##/ |###%###| \/    !
 (_)  |###%###|       !
      |###%###|       !
     /####%####\      !
    /###########\     !
   /_/\_/\_/\_/\_\    !
"#, r#"
    .--.     *
   /####\   (oo)
  |#/  \#|   !
  |# oo #|   !
  .\#%%#/.__(!)
 /##\##/##_/ !
 \_|##%##|   !
   /##%##\   !
  /_/\_/\_\  !
"#, r#"
  .-.  *
 (#o#) o
 /\#/\-!
  |%|  !
 /_^_\ !
"#, "(oo)*\n/##\\!"] };

/// The lord of the crypt.
pub static LICH: Art = Art { tall: 1.0, col: 141, fill: Some(54), tints: &[("oO", 51), ("*", C_GOLD), ("M", C_GOLD), ("!", 95), ("#", 235), ("^", BONE), ("%", BONE), ("=", C_GOLD), ("$", 201)], sizes: &[r#"
         *   *   *
         M\ /M\ /M            .$.
         MMMMMMMMM           $ O $
        /%%%%%%%%%\           '$'
       |%%%%%%%%%%%|           !
       |%/##\%/##\%|           !
       |%|O#|%|O#|%|           !
       |%\##/^\##/%|           !
        \%%%%#%%%%/            !
   .-.   |%^%^%^%|   .-.       !
  /   \=.'\%%%%%/'.=/   \      !
 /     \=='-----'==/     \   __!
|       \====*====/       \_/%%!%
|   |\   \=======/   /|     /%%!%
|   | \   |  =  |   / |    /   !
|   |  |  |  =  |  |  '---'    !
 \  |  |  |  *  |  |           !
  %%%  |     =     |           !
  %%% /      =      \          !
     /       *       \         !
    /        =        \        !
   /_/\_/\__/=\__/\_/\_\       !
"#, r#"
    *  *  *
    M\/M\/M      $
    MMMMMMM    $O$
   |%%%%%%%|    !
   |%O#%O#%|    !
    \%%#%%/     !
  .-.|^^^|.-.   !
 /   \===/   \_%!%
|  \  =*=  /  __!
|  |\  =  /|_/  !
 \%|   =   |    !
   |   *   |    !
  /    =    \   !
 /_/\_/=\_/\_\  !
"#, r#"
  *M*M*
  |%%%|  $
  |O%O|  !
 / ^^^ \_!
|\ =*= / !
 | === | !
 /_/=\_\ !
"#, "*M*M*\n(O%O)$\n/=*=\\!\n/_=_\\!", "MMM\nO^O\n/_\\"] };
/// The shrine: fills ammo and magic, for gold.
/// Spikes out of the floor.
pub static SPIKES: Art = Art { tall: 0.4, col: 250, fill: None, tints: &[], sizes: &[r#"
  ^    ^    ^    ^
 /|\  /|\  /|\  /|\
 |||  |||  |||  |||
 |||  |||  |||  |||
"#, r#"
 ^   ^   ^
/|\ /|\ /|\
||| ||| |||
"#, "^ ^ ^\n| | |", "^^^"] };

/// A secret door, as it falls to bits.
pub static RUBBLE: Art = Art { tall: 0.8, col: 242, fill: None, tints: &[], sizes: &[r#"
▒▒▒▒▒▒░▓▓▓▓▓▓▓░▒▒▒▒▒▒▒
▒▒▒▒▒▒░▓▓▓▓▓▓▓░▒▒▒▒▒▒▒
░░░░░░░░░░░░░░░░░░░░░░
▓▓░▒▒▒▒▒▒▒▒░▒▒▒▒▒▒░▓▓▓
▓▓░▒▒▒▒▒▒▒▒░▒▒▒▒▒▒░▓▓▓
░░░░░░░░░░░░░░░░░░░░░░
▒▒▒▒▒▒░▒▒▒▒▒▒▒░▓▓▓▓▓▓▓
▒▒▒▒▒▒░▒▒▒▒▒▒▒░▓▓▓▓▓▓▓
░░░░░░░░░░░░░░░░░░░░░░
▓▓░▓▓▓▓▓▓▓▓░▒▒▒▒▒▒░▒▒▒
▓▓░▓▓▓▓▓▓▓▓░▒▒▒▒▒▒░▒▒▒
"#, r#"
▒▒▒▒░▓▓▓▓▓░▒▒▒
░░░░░░░░░░░░░░
▓▓░▒▒▒▒▒░▒▒▒▒▒
░░░░░░░░░░░░░░
▒▒▒▒░▒▒▒▒▒░▓▓▓
░░░░░░░░░░░░░░
▓▓░▓▓▓▓▓░▒▒▒▒▒
"#, r#"
▒▒▒░▓▓▓
▓░▒▒▒░▒
▒▒▒░▓▓▓
"#] };

pub static ALTAR: Art = Art { tall: 0.5, col: 250, fill: Some(240), tints: &[("*", C_WHITE), ("$", C_GOLD), ("^", C_ORANGE), ("z", C_YELLOW), ("+", C_PINK), ("~", 201)], sizes: &[r#"
      ~  *  ~
     ~  ~*~  ~
 ._______________.
 |_______________|
   | ^  *  z  + |
   |  .-----.   |
   |  | $ $ |   |
   |  '-----'   |
 __|____________|__
|__________________|
"#, r#"
    ~ * ~
 .___________.
 |___________|
   | ^*z+  |
   |  $$   |
 __|_______|__
"#, r#"
  ~*~
.______.
 |^z+|
 |_$_|
"#, "~*~\nI^I"] };

pub static WRAITH: Art = Art { tall: 0.95, col: 105, fill: Some(55), tints: &[("oO", C_WHITE), ("~", 61), ("#", 60), ("!", 189)], sizes: &[r#"
         .-~~~-.
       .'       '.
      /  .-----.  \
     |  /#######\  |
     | |##O###O##| |
     |  \#######/  |
  !   \  '-###-'  /   !
 !!!   \    #    /   !!!
  \ \__.'       '.__/ /
   \__      .      __/
      \     .     /
       |    .    |
       \   . .   /
        \  ~ ~  /
      ~  \~   ~/  ~
        ~ '~_~' ~
          ~   ~
"#, r#"
    .~~~.
   / .-. \
  | |O#O| |
!  \ '#' /  !
!\__\   /__/!
 \_   .   _/
   \  .  /
    \~ ~/ ~
  ~  '~'
"#, r#"
  .~.
 (O#O)
!\   /!
  \~/
 ~ '
"#, "(OO)\n ~~"] };
/// What a slain foe leaves; a necromancer can raise it.
pub static BONES: Art = Art { tall: 0.16, col: 187, fill: None, tints: &[], sizes: &["  _.(oo)=~\n=~-==/-=\\-", "-(oo)=~", "=o~", "~"] };

// Poses for a raised blow. Same size as the figure at rest, so it doesn't jump.
pub static SKELETON_UP: Art = Art { sizes: &[r#"
      .-----.   ^
     /       \ / /
    |  _   _  / /
    | (O) (O)/ /
     \   A  / /
      |HHHH/ /
       `-.+=+\
    .---=|=(_)\
   / .-==|==-./
  / / -==|==-'
 | |  -==|==-
 (_)   `=|='
       /`-'\
      / / \ \
     | |   | |
     | |   | |
    _|_|   |_|_
"#, r#"
   .---.  .^
  / _ _ \/!
  |(o o)/!
   \ A /!
  .-HH+=+
 / ==|=(_)
 |  =|=
   /   \
  _|   |_
"#, r#"
  .-. /!
 (o o)!
 /=H=+)
  =|=
  / \
"#, "(oo)/!\n/H\\+\n/ \\", "oo/\n/\\"], ..SKELETON };

pub static TROLL_UP: Art = Art { sizes: &[r#"
     .-------------------------.
    /%&%&%&%&\#################|
    \&%&%&%&%/#################|
   __`---.___-----___.----|(__)|
  (  '-.'  _______  '.    |  | |
   \  /  -'       '-  \  /  / /
    \|   (O)   (O)   | |/  / /
     |      ___      |  /  /
     |     (___)     |_/  /
      \   V_______V  /   /
       \  |vvvvvvv| /  .'
       .'-._______.-'.'_
      |                 |
      |     .     .     |
      |#################|
      |%&%&%&%&%&%&%&%&%|
        |      | |      |
       _|      | |      |_
      (________| |________)
"#, r#"
    .---------------.
   (%&%&)########(__)
   _`---.-----.--'| |
  ( \ / -. .- \  / /
   \ |  o   o  |/ /
    \ \ V___V / _/
     |  |vvv|  |
     |#########|
      |%&%|%&%|
     (____|____)
"#, r#"
  (&&)####)
  \.---. //
  ( o o )/
  |VvvvV|
   |###|
   |_|_|
"#, "(&)##)\n|(oo)|\n |##|\n |_|_|", "&##\n(oo)"], ..TROLL };

pub static KNIGHT_UP: Art = Art { sizes: &[r#"
        ___        ^
      .'###'.     /!/
     /#######\   /!/
     |#=====#|  /!/
     |#o###o#| /!/
     |##|||##|/!/
      \#####/+=+
  .-----===-(__)
 /  .-----.   /
|  /   +   \ |
| |    +    ||
| | +++++++ ||
|  \   +   / |
 \  \  +  / /
  |  `-+-'  |
  |___| |___|
  (____)(____)
"#, r#"
    .-=-.   /^
   /#####\ /!
   |#o#o#|/!
  .-\###/+=+
 / .---. (_)
| / +++ \ |
| \  +  / |
 \ `-+-' /
  |__| |__|
"#, r#"
  .=. /!
 (o#o)!
/.--.=+)
|\++/|
 '`'`'
"#, "[oo]/\n(++)="], ..KNIGHT };

pub static DRAGON_UP: Art = Art { sizes: &[r#"
   /|                  \|         |/                  |\
  / |\                __\\_______//__                /| \
 /  | \__            /   _       _   \            __/ |  \
|   |    \__        |  \(O)\   /(O)/  |        __/    |   |
|  /|\      \__      \    `     '    /      __/      /|\  |
| / | \   /\   \__    \  (o) (o)    /    __/   /\   / | \ |
|/  |  \ /  \     \__  | V_V_V_V_V |  __/     /  \ /  |  \|
    | / \    \  /\   \_|V  *****  V|_/   /\  /    / \ |
    |/   \    \/  \    | ********* |    /  \/    /   \|
          \       /\   | ********* |   /\       /
           '-._  /  \__|V ******* V|__/  \  _.-'
               `/     / V_V_V_V_V \     \'
                 ____|   =========   |____
                /  / |   =========   | \  \
               |  |   \   =======   /   |  |
               /VVV\   \___=====___/   /VVV\
"#, r#"
  /\          \   /          /\
 /  \__     __/\_/\__     __/  \
| /\   \__ / (O) (O) \ __/   /\ |
|/  \ /\  \| V_V_V_V |/  /\ /  \|
     v  \/\ \V*****V/ /\/  v
          \_ |*****| _/
           /\ V_V_V /\
          | | ===== | |
          /VV\_===_/VV\
"#, r#"
 /\_    \_/    _/\
|/\ \_ (O O) _/ /\|
   \/ \V***V/ \/
      _|V_V|_
     /VV\_/VV\
"#, "/\\ (OO) /\\\n \\\\V**V//\n  |====|", "/\\oo/\\\n  **"], ..DRAGON };

/// Up on its hind legs, teeth bared.
pub static RAT_UP: Art = Art { sizes: &[r#"
   .-.     .-.
  (   )___(   )
   `-/     \-'
    | O   O |
  _ (  =Y=  ) _
 (,\/\VVVVV/\/,)
    | \vvv/ |
    |  ---  |   _
    \_"___"_/__/ )
"#, r#"
 (\___/)
_( O O )_
"\\VVV/"  ,~
  (_v_)__/ ~
"#, r#"
(\_/)
\OvO/~
"#, r#"
(OO)~
"#], ..RAT };
/// Arms thrown up, mouth wide.
pub static GHOST_UP: Art = Art { sizes: &[r#"
  _     .-------.     _
 ( \  .'         '.  / )
  \ \/   _     _   \/ /
   \    (@)   (@)    /
    |    .-----.    |
    |   |OOOOOOO|   |
    |   |OOOOOOO|   |
    |   |OOOOOOO|   |
    |    '-----'    |
     |             |
     |             |
      \     ~     /
       \  ~   ~  /
   ~    \~     ~/   ~
     ~   `~_~_~'  ~
"#, r#"
 _  .---.  _
( \'     '/ )
 \  @   @  /
  | .---. |
  | |OOO| |
  |  '-'  |
   \ ~ ~ /
  ~ `~_~'  ~
"#, r#"
\ .-. /
 (@ @)
 | O |
 `~~~'
  ~ ~
"#, r#"
\@@/
 ~~
"#], ..GHOST };
/// Front legs up, fangs out.
pub static SPIDER_UP: Art = Art { sizes: &[r#"
 /\                       /\
/  \       ____          /  \
    \    .'####'.       /
 /\  \  / ###### \  /\ /
/  \  \_|  ######  |_/ /  \
    \___| o  oo  o |____/
   ____  \ (O)(O) /  ____
  /  _ \__| vVVv |__/ _  \
 /  / \    \VVVV/    / \  \
/  /   \   /'--'\   /   \  \
  /     \_/      \_/     \
"#, r#"
\ \  .-##-.  / /
 \ \(######)/ /
/\__( oOOo )__/\
  _/ \VVVV/ \_
 /    \vv/    \
"#, r#"
\ (##) /
 \(oo)/
_/ VV \_
"#, "\\OO/"], ..SPIDER };
/// Head down, horns first.
pub static MINOTAUR_UP: Art = Art { sizes: &[r#"
       ____________
    .-'            '-.
   /    .        .    \
  |  /|            |\  |
  | | |   ______   | | |
 !| | |.-'      '-.| | |!
 !!  \/   _    _   \/  !!
 !!!__|  \O)  (O/  |__!!!
  `!!!|     __     |!!!'
    `-|    /  \    |-'
       \  ( oo )  /
        \  (==)  /
         '.____.'
      |%%%%%%%||%%%%%%%|
      |%%%%%%%||%%%%%%%|
      |      |  |      |
      (______|  |______)
"#, r#"
    .-------.
  .'         '.
 /  |       |  \
|  /  .---.  \  |
!!_|/ \   / \|_!!
 !!| (O   O) |!!
    \  (=)  /
   |%%'---'%%|
   (___) (___)
"#, r#"
 .---.
/     \
!(O O)!
!!\=/!!
 _| |_
"#, "(##)\n!OO!"], ..MINOTAUR };

pub static ARROW: Art = Art { tall: 0.15, col: C_TEXT, fill: None, tints: &[("#", 130)], sizes: &["##-==>", "#->", "-"] };
pub static FIRE: Art = Art { tall: 0.45, col: C_ORANGE, fill: None, tints: &[("@", C_YELLOW), ("'", C_RED), ("#", C_WHITE)], sizes: &[r#"
    ' * . '
  '  *@@@*  '
 ' *@@###@@* '
. *@@#####@@* .
 ' *@@###@@* '
  '  *@@@*  '
    ' * ' .
"#, r#"
 ' *** '
 *@@#@@*
 *@###@*
 ' *@* '
"#, r#"
'*@*'
*@#@*
'*@*'
"#, r#"
*@*
"#, "*"] };
pub static GOLD: Art = Art { tall: 0.3, col: C_GOLD, fill: Some(94), tints: &[("_/\\|", 130), ("*", C_WHITE)], sizes: &[r#"
    .-$$*$$-.
  .$$$*$$$$$$$.
 /=============\
 |     [O]     |
 |_____________|
"#, r#"
 _.$*$$._
|__[$]__|
|_______|
"#, r#"
.$$$.
|_$_|
"#, r#"
$$$
"#, "$"] };
pub static POTION: Art = Art { tall: 0.26, col: 252, fill: None, tints: &[("%", C_MAGENTA), ("*", C_PINK)], sizes: &[r#"
   [=]
   | |
  /   \
 /%%*%%\
 \%%%%%/
"#, r#"
  =
 / \
(%*%)
"#, r#"
 =
(%)
"#, "%"] };

pub static SCROLL: Art = Art { tall: 0.24, col: 230, fill: Some(223), tints: &[("~", 130), ("%", C_RED)], sizes: &[r#"
 .-------------.
(%)_____________)
 |  ~~~~ ~~~~  |
 |  ~~ ~~~~ ~  |
(%)_____________)
"#, r#"
 .-------.
(%)_~~~~_)
(%)______)
"#, "(%~~%)", "?"] };
/// A sword that lies on the floor, point up on a stone.
pub static BLADE: Art = Art { tall: 0.42, col: 252, fill: Some(250), tints: &[("+X=", C_GOLD), ("o", 178), ("~", 243)], sizes: &[r#"
      /\
      ||
      ||
      ||
      ||
  +===XX===+
      XX
      oo
   ~~~~~~~~
"#, r#"
    ^
    |
    |
 +==X==+
    X
  ~~~~~
"#, "  |\n+=X=+\n ~~~", "+"] };
pub static MAIL: Art = Art { tall: 0.42, col: 250, fill: Some(67), tints: &[("o", C_GOLD), ("~", 243)], sizes: &[r#"
  .--.    .--.
 /    \__/    \
|  |        |  |
|__|   oo   |__|
   |        |
   |   oo   |
   |________|
   ~~~~~~~~~~
"#, r#"
 .-.__.-.
|_|    |_|
  |    |
  |____|
"#, "[\\__/]\n |__|", "M"] };

pub static ICE_BOLT: Art = Art { tall: 0.3, col: C_LIGHT_CYAN, fill: None, tints: &[("*", C_WHITE)], sizes: &["   /\\\n--<**>--\n   \\/", "-<*>-", "<*>", "*"] };
pub static ICE_WALL: Art = Art { tall: 0.95, col: 117, fill: Some(74), tints: &[("*'", C_WHITE)], sizes: &[r#"
      /\      /\
  /\ /  \  /\/  \
 /  V    \/  \   \ /\
|  * \   |  '  \  V  \
| /   \  | /    | |   |
|/  '  \ |/   * | | * |
|   |   \|      |/    |
| * |  '  \  |  /  '  |
|   |      | | /      |
|  /|  *   |  /   *   |
| / |      | /        |
|/  |______|/_________|
"#, r#"
  /\   /\
 /  \ /  \/\
|  * |  '   \
| /  | /  *  |
|/ ' |/   |  |
|  * |  ' |  |
|____|____|__|
"#, r#"
 /\_/\
|* |' |
| '| *|
|__|__|
"#, "/\\/\\\n|*'|\n|__|", "/\\\n||"] };
pub static FLAMES: [Art; 2] = [
    Art { tall: 0.5, col: C_ORANGE, fill: None, tints: &[("*", C_YELLOW), ("'.,", C_RED)], sizes: &["    (      )   .\n )  ))  ' (  (\n(( (**) ) )) ))\n \\)*****(*(**(/\n (*********))*)", "  (  ) .\n ))(* ))\n((****(*)", " ( )\n(***)", "(*)"] },
    Art { tall: 0.5, col: C_ORANGE, fill: None, tints: &[("*", C_YELLOW), ("'.,", C_RED)], sizes: &["  .    )     (\n  (  '((  )   )\n ))  )**)(( (( \n((**(****)**)*)\n(*(*********))", " ( .  )\n ((* (( )\n(*)****))", " ) (\n(***)", "(*)"] },
];
pub static STEAM: [Art; 2] = [
    Art { tall: 0.8, col: 250, fill: Some(244), tints: &[], sizes: &["     .--.   .-.\n  .-(    )-(   ).\n (      .    )   )\n(   .--.   (    .-)\n (  (   )   )  (   )\n(  .     )  .-. '  )\n '-(   .-'--'  )-'\n    '-'      '-'", "   .-. .-.\n .(   )   )\n(   .  ( .-)\n '(   ) )  )\n   '-'--'-'", " .-.-.\n(  )  )\n '-'-'", "(~)"] },
    Art { tall: 0.8, col: 250, fill: Some(244), tints: &[], sizes: &["   .-.    .--.\n  (   )--(    )-.\n(    )   .      )\n (-.    )   .--.  )\n(   )  (   (   ) )\n (  ' .-.  )     .)\n  '-(  '--'-.   )-'\n     '-'      '-'", "  .-. .-.\n (   (   ).\n(-. )  .   )\n (  ( (   )'\n  '-'--'-'", "  .-.-.\n (  (  )\n  '-'-'", "(~)"] },
];
/// One colour for each sort, in the order of gear::Potion.
pub static POTIONS_ART: [Art; 6] = [
    Art { tall: 0.26, ..POTION },
    Art { tints: &[("%", 130), ("*", C_GOLD)], ..POTION },
    Art { tints: &[("%", 33), ("*", 117)], ..POTION },
    Art { tints: &[("%", C_ORANGE), ("*", C_YELLOW)], ..POTION },
    Art { tints: &[("%", C_LIGHT_CYAN), ("*", C_WHITE)], ..POTION },
    Art { tints: &[("%", C_YELLOW), ("*", C_WHITE)], ..POTION },
];
pub static MACE: Art = Art { tall: 0.42, col: 250, fill: Some(244), tints: &[("#", 130), ("o", C_GOLD), ("~", 243)], sizes: &[r#"
   .-^-.
  <     >
  <     >
   '-v-'
     #
     #
     #
     o
  ~~~~~~~
"#, r#"
 .^.
<   >
 'v'
  #
  #
 ~~~
"#, "<O>\n #\n~~~", "o"] };
pub static SPEAR: Art = Art { tall: 0.55, col: 252, fill: None, tints: &[("#", 130), ("~", 243)], sizes: &[r#"
    ^
   / \
   \ /
    V
    #
    #
    #
    #
    #
 ~~~~~~~
"#, r#"
  ^
 / \
  V
  #
  #
  #
 ~~~
"#, " ^\n #\n #\n~~~", "!"] };
pub static BOW: Art = Art { tall: 0.42, col: 137, fill: None, tints: &[("|", C_WHITE), ("~", 243)], sizes: &[r#"
   .--.
  /   |
 /    |
(     |
(     |
 \    |
  \   |
   '--'
 ~~~~~~~
"#, r#"
  .-.
 /  |
(   |
 \  |
  '-'
 ~~~~
"#, " /|\n( |\n \\|", ")"] };
const STICK: Art = Art { tall: 0.42, col: 130, fill: None, tints: &[], sizes: &[r#"
  '  .  '
   \ | /
 - -(*)- -
   / | \
     #
     #
     #
     #
  ~~~~~~~
"#, r#"
 \ | /
--(*)--
 / | \
   #
   #
 ~~~~~
"#, "\\|/\n-*-\n #", "\\*/\n #", "*"] };
/// Wands and staves, in the order of magic::Element.
pub static WANDS: [Art; 4] = [
    Art { tints: &[("*", C_WHITE), ("'.\\/|()-", C_ORANGE), ("~", 243)], ..STICK },
    Art { tints: &[("*", C_WHITE), ("'.\\/|()-", C_LIGHT_CYAN), ("~", 243)], ..STICK },
    Art { tints: &[("*", C_WHITE), ("'.\\/|()-", C_YELLOW), ("~", 243)], ..STICK },
    Art { tints: &[("*", C_WHITE), ("'.\\/|()-", C_PINK), ("~", 243)], ..STICK },
];
pub static QUIVER: Art = Art { tall: 0.26, col: C_TEXT, fill: None, tints: &[("#", 130), ("v", C_RED)], sizes: &[r#"
 vv  vv  vv
  \\ || //
   #####
   #####
   '###'
"#, r#"
 v v v
  \|/
  ###
"#, "\\|/\n #", "/"] };
pub static PEBBLES: Art = Art { tall: 0.13, col: 249, fill: None, tints: &[], sizes: &["  .-.\n (_)(_)", "(_)o", "o"] };

/// Stands over the stairs, so you can tell them from afar.
pub static SIGN: Art = Art { tall: 0.2, col: C_GOLD, fill: None, tints: &[("v", C_WHITE)], sizes: &["\\  v  /\n \\ v /\n  \\v/", "\\v/", "v"] };
/// More health for good, on a plinth.
pub static HEART: Art = Art { tall: 0.62, col: C_RED, fill: Some(C_RED), tints: &[("*", C_WHITE), ("[]=I", 250), ("'", C_PINK)], sizes: &[r#"
 '  .--.   .--.  '
   /    \_/    \
  |  *          |
  |             |
   \           /
 '   '.     .'   '
       '. .'
         V
   [=============]
     I I I I I I
   [=============]
"#, r#"
' .-. .-. '
 (  *'   )
  \     /
'  '. .'  '
     V
 [=======]
  I I I I
"#, r#"
 .-v-.
 \ * /
  'V'
 [===]
"#, "(V)\n[=]"] };
const BLAST: &[(&str, u8)] = &[("@", C_YELLOW), ("#", C_WHITE), ("'.,", C_RED), ("~", 242)];
const SPARK: &[(&str, u8)] = &[("*", C_WHITE), ("'.,", 185)];
const SOUL: &[(&str, u8)] = &[("+", C_WHITE), ("'.,", C_PURPLE)];
/// What an element does to a square, from first flash to last wisp. In the order of magic::Element.
pub static BURSTS: [[Art; 3]; 4] = [
    [
        Art { tall: 0.4, col: C_ORANGE, fill: None, tints: BLAST, sizes: &[" .***.\n*@###@*\n*#####*\n*@###@*\n '***'", ".*.\n*#*\n'*'", "*"] },
        Art { tall: 0.85, col: C_ORANGE, fill: Some(C_ORANGE), tints: BLAST, sizes: &[r#"
      '  .   *   .  '
   .  *\  **@**  /*  .
  '  **@@@@###@@@@**  '
 .  *@@@##########@@@*  .
   *@@######  #####@@@*
 --*@@####      ####@@*--
   *@@#####    #####@@*
  . *@@@##########@@@* .
   ' **@@@@####@@@@** '
  .  */  **@@@**  \*  .
     '  .   *   .  '
"#, r#"
  ' . * . '
 . *@@@@* .
 *@@####@@*
-*@##  ##@*-
 *@@####@@*
 . *@@@@* .
"#, " '*@*'\n*@###@*\n '*@*'", "*@*"] },
        Art { tall: 0.95, col: C_RED, fill: None, tints: BLAST, sizes: &["   ~    '    ~~\n ~~  .      ~   '\n   *    ~     .  ~\n '     ~~  *\n ~  .        ~~  '\n    ~  *  .    ~\n  '  .    ~  *", " ~  ' ~~\n   *    .\n~  .  ~ '\n  *  '  ~", "~ '\n . ~"] },
    ],
    [
        Art { tall: 0.3, col: C_LIGHT_CYAN, fill: None, tints: &[("*", C_WHITE)], sizes: &["  /\\   /\\\n /*\\\\_//*\\", " /\\/\\\n/*\\/*\\", "/\\"] },
        Art { tall: 0.42, col: C_LIGHT_CYAN, fill: Some(74), tints: &[("*'", C_WHITE)], sizes: &[r#"
         /\
        /  \    /|
   |\   |   |  / |
   | \  | ' | /  |
   |  \ |   |/ ' |  /|
 |\| ' \|  '|    | / |
 | \    \   | *  |/  |
 |  \ *  |  |    | ' |
/_*__\___|__|____|___|\
"#, "     /\\\n |\\ |  | /|\n | \\| '|/ |\n/|' |  | *|\\\n/___|__|__|\\", "  /\\\n|\\||/|\n|*||*|", "/|\\"] },
        Art { tall: 0.8, col: 74, fill: None, tints: &[("*", C_WHITE)], sizes: &["  *    .     *\n     *    '\n .      *    .\n   '  .    *\n *      '    .\n    *  .   '", " *  . '\n   *   .\n '  . *", "* '\n . *"] },
    ],
    [
        Art { tall: 0.5, col: C_YELLOW, fill: None, tints: SPARK, sizes: &["   \\ | /\n  -- * --\n   / | \\", "\\|/\n-*-\n/|\\", "*"] },
        Art { tall: 0.9, col: C_YELLOW, fill: None, tints: SPARK, sizes: &[r#"
 \      _/       /
  \_   /   .   _/
    \_ \  /\  /
  '   \/ /  \/   '
 ---.  \ ** /  .---
     \_/****\_/
 ---'  /*  *\  '---
  .   /_    _\   .
    _/  \  /  \_
   /    /  \    \
"#, " \\  _/ /\n  \\/ \\/\n--/**\\--\n  \\**/\n _/  \\_\n/  '   \\", " \\/ /\n-*#*-\n / /\\", "\\*/"] },
        Art { tall: 0.8, col: 185, fill: None, tints: SPARK, sizes: &["  '   .    '\n .  _/  '\n   /     \\_ .\n '     .   \\\n   .  '   '", " ' .\n _/  '\n.  \\_", "' ."] },
    ],
    [
        Art { tall: 0.8, col: C_PINK, fill: None, tints: SOUL, sizes: &["    .-.\n   ( + )\n    '-'", "(+)", "+"] },
        Art { tall: 0.9, col: C_PINK, fill: None, tints: SOUL, sizes: &["     .---.\n  .-'  +  '-.\n /  .-----.  \\\n|  /   +   \\  |\n| |  + + +  | |\n|  \\   +   /  |\n \\  '-----'  /\n  '-.  +  .-'\n     '---'", "  .-+-.\n / .-. \\\n+ ( + ) +\n \\ '-' /\n  '-+-'", " .+.\n(+++)\n '+'", "(+)"] },
        Art { tall: 1.0, col: 139, fill: None, tints: SOUL, sizes: &["  +     '     +\n     .     +\n '      +     .\n   +       '\n      .  +   +", " + ' +\n  .  +\n+  '  .", "+ '"] },
    ],
];

const TORCH_TINTS: &[(&str, u8)] = &[("#", 94), ("\"", 240), ("(){}", C_ORANGE), ("*", C_YELLOW), ("'.,", C_RED)];
/// A wall torch, in two flickers.
pub static TORCHES: [Art; 2] = [
    Art { tall: 0.3, col: C_ORANGE, fill: None, tints: TORCH_TINTS, sizes: &["  .\n ( )\n(***)\n \"#\"\n  #\n  #", " .\n(*)\n\"#\"\n #", "(*)\n #", "*\n#", "*"] },
    Art { tall: 0.3, col: C_ORANGE, fill: None, tints: TORCH_TINTS, sizes: &["   '\n ( }\n{***)\n \"#\"\n  #\n  #", " '\n{*)\n\"#\"\n #", "{*}\n #", "*\n#", "*"] },
];

/// You, from behind, in a hooded cloak. The last row repeats to make you as tall as needed.
pub static HERO: Art = Art { tall: 0.3, col: C_LIGHT_CYAN, fill: Some(31), tints: &[(":", 24), ("=", C_GOLD), ("░▒", 31)], sizes: &[r#"
         .-"""-.
       .'       '.
      /     .     \
     |      :      |
     |      :      |
      \     :     /
       '.   :   .'
     .-'`-.___.-'`-.
   .'   \==(_)==/   '.
  /      `-._.-'      \
 /    .     :     .    \
|▒▒░░░:░░░░░:░░░░░:░░░░░|
"#, r#"
      .-"-.
    .'     '.
   /    .    \
   |    :    |
    \   :   /
   .-`-._.-'-.
  /  \=(_)=/  \
 /  .   :   .  \
|▒▒░:░░░:░░░:░░░|
"#, r#"
    .-"-.
   /  .  \
   \  :  /
  .-`---'-.
 /  \=o=/  \
|▒▒:░░:░░:░░|
"#] };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_picks_the_biggest_that_fits() {
        assert_eq!(SKELETON.fit(9.3).len(), 9);
        assert_eq!(SKELETON.fit(0.1).len(), 2, "never nothing");
        for a in [&RAT, &SKELETON, &ARCHER, &GHOST, &TROLL, &MAGE, &DRAGON, &BAT[0], &BAT[1], &SLIME, &SPIDER, &MINOTAUR, &KNIGHT, &MIMIC, &NECROMANCER, &LICH, &ALTAR, &WRAITH, &SKELETON_UP, &TROLL_UP, &RAT_UP, &GHOST_UP, &SPIDER_UP, &MINOTAUR_UP, &KNIGHT_UP, &DRAGON_UP, &BONES, &WEB, &ARROW, &FIRE, &GOLD, &POTION, &HEART, &RUBBLE, &SPIKES, &SCROLL, &BLADE, &MAIL, &MACE, &SPEAR, &BOW, &WANDS[0], &QUIVER, &PEBBLES, &POTIONS_ART[3]] {
            assert!(a.sizes.windows(2).all(|p| p[0].trim().lines().count() >= p[1].trim().lines().count()), "sizes go down");
        }
    }

    #[test]
    fn inside_is_body_and_outside_is_see_through() {
        let d = GOLD.draw("  _ \n | | x\n |_|");
        assert_eq!(d[1][2], Some(('▒', 94)), "closed in");
        assert_eq!((d[0][0], d[1][4]), (None, None), "open to the edge");
    }
}
