//! High score tables: the top 10 of each game, as "SCORE NAME" lines in ~/.console_arcade/<game>.scores
//! And how often each game was played, as one number in <game>.plays.
use std::path::PathBuf;

pub type Table = Vec<(u32, String)>;
pub const LEN: usize = 10;

fn path(id: &str, what: &str) -> Option<PathBuf> {
    let home = if cfg!(test) { Some(std::env::temp_dir().into()) } else { std::env::var_os("HOME") }; // tests keep off your scores
    home.map(|h| PathBuf::from(h).join(".console_arcade").join(format!("{id}.{what}")))
}

pub fn parse(s: &str) -> Table {
    let mut t = vec![];
    for line in s.lines() {
        if let Some((score, name)) = line.trim().split_once(' ') {
            if let Ok(score) = score.parse() { add(&mut t, score, name.trim().chars().take(3).collect()); }
        }
    }
    t
}

pub fn load(id: &str) -> Table {
    path(id, "scores").and_then(|p| std::fs::read_to_string(p).ok()).map(|s| parse(&s)).unwrap_or_default()
}

pub fn save(id: &str, t: &Table) {
    write(id, "scores", t.iter().map(|(s, n)| format!("{} {}\n", s, n)).collect());
}

/// How often this game was started. Before the first count, each high score stands for one play.
pub fn plays(id: &str) -> u32 {
    path(id, "plays").and_then(|p| std::fs::read_to_string(p).ok()?.trim().parse().ok()).unwrap_or_else(|| load(id).len() as u32)
}

pub fn count_play(id: &str) { write(id, "plays", format!("{}\n", plays(id).saturating_add(1))); }

fn write(id: &str, what: &str, text: String) {
    let Some(path) = path(id, what) else { return };
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    // write a temp file, then rename: a crash mid-write can never wipe the old table
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, text).is_ok() { let _ = std::fs::rename(&tmp, &path); }
    // ponytail: a failed save is silent; the game must not crash over a score file
}

pub fn qualifies(t: &Table, score: u32) -> bool {
    score > 0 && (t.len() < LEN || score > t[LEN - 1].0)
}

/// Sorted high to low; on a tie the older score stays above. Returns the row the new score is on.
pub fn add(t: &mut Table, score: u32, name: String) -> usize {
    let row = t.iter().filter(|e| e.0 >= score).count();
    t.push((score, name));
    t.sort_by(|a, b| b.0.cmp(&a.0)); // stable sort keeps tie order
    t.truncate(LEN);
    row
}

pub fn best(t: &Table) -> u32 { t.first().map_or(0, |e| e.0) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_score_table() {
        let mut t = parse("500 AAA\n900 BBB\njunk line\njunk\n500 CCC\n");
        assert_eq!(t, vec![(900, "BBB".into()), (500, "AAA".into()), (500, "CCC".into())]);
        assert_eq!([add(&mut t, 500, "TIE".into()), add(&mut t, 700, "MID".into()), add(&mut t, 950, "TOP".into())], [3, 1, 0]);
        for i in 0..20 { add(&mut t, 1000 + i, "ZZZ".into()); }
        assert_eq!(t.len(), 10);
        assert!(!qualifies(&t, 1010) && qualifies(&t, 1011) && !qualifies(&vec![], 0));
        assert_eq!(best(&t), 1019);
    }

    #[test]
    fn plays_are_counted_on_from_the_high_scores() {
        let id = format!("plays-test-{}", std::process::id());
        assert_eq!(plays(&id), 0);
        save(&id, &parse("500 AAA\n900 BBB\n"));
        assert_eq!(plays(&id), 2);
        count_play(&id);
        count_play(&id);
        assert_eq!((plays(&id), load(&id).len()), (4, 2));
        for what in ["plays", "scores"] { std::fs::remove_file(path(&id, what).unwrap()).unwrap(); }
    }
}
