//! High score tables: the top 10 of each game, as "SCORE NAME" lines in ~/.console_arcade/<game>.scores
use std::path::PathBuf;

pub type Table = Vec<(u32, String)>;
pub const LEN: usize = 10;

fn path(id: &str) -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".console_arcade").join(format!("{}.scores", id)))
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
    let read = |p: Option<PathBuf>| p.and_then(|p| std::fs::read_to_string(p).ok());
    let mut text = read(path(id));
    if text.is_none() && id == "sentinel" {
        // scores from before the arcade, when this was just the Defender-style game
        text = read(std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".defender_scores")));
    }
    text.map(|s| parse(&s)).unwrap_or_default()
}

pub fn save(id: &str, t: &Table) {
    let Some(path) = path(id) else { return };
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    let text: String = t.iter().map(|(s, n)| format!("{} {}\n", s, n)).collect();
    // write a temp file, then rename: a crash mid-write can never wipe the old table
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, text).is_ok() { let _ = std::fs::rename(&tmp, &path); }
    // ponytail: a failed save is silent; the game must not crash over a score file
}

pub fn qualifies(t: &Table, score: u32) -> bool {
    score > 0 && (t.len() < LEN || score > t[LEN - 1].0)
}

/// Sorted high to low; on a tie the older score stays above.
pub fn add(t: &mut Table, score: u32, name: String) {
    t.push((score, name));
    t.sort_by(|a, b| b.0.cmp(&a.0)); // stable sort keeps tie order
    t.truncate(LEN);
}

pub fn best(t: &Table) -> u32 { t.first().map_or(0, |e| e.0) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_score_table() {
        let mut t = parse("500 AAA\n900 BBB\njunk line\n500 CCC\n");
        assert_eq!(t, vec![(900, "BBB".into()), (500, "AAA".into()), (500, "CCC".into())]);
        for i in 0..20 { add(&mut t, 1000 + i, "ZZZ".into()); }
        assert_eq!(t.len(), 10);
        assert!(!qualifies(&t, 1010) && qualifies(&t, 1011) && !qualifies(&vec![], 0));
        assert_eq!(best(&t), 1019);
    }
}
