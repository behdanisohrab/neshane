use clap::{Parser, Subcommand};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod db;
use db::{Database, Entry};

#[derive(Parser)]
#[command(name = "neshane")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Add { path: String },
    Scan { root: String, depth: Option<usize> },
    Rm { query: Vec<String> },
    List,
    Go { query: Vec<String> },
    Init { shell: String },
    Prune,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.command {
        Command::Add { path } => cmd_add(&path),
        Command::Scan { root, depth } => cmd_scan(&root, depth.unwrap_or(5)),
        Command::Rm { query } => cmd_rm(&query),
        Command::List => cmd_list(),
        Command::Go { query } => cmd_go(&query),
        Command::Init { shell } => cmd_init(&shell),
        Command::Prune => cmd_prune(),
    }
}

fn get_segments(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| {
            if let std::path::Component::Normal(s) = c {
                Some(s.to_string_lossy().to_string())
            } else {
                None
            }
        })
        .collect()
}

fn resolve_aliases(paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
    if paths.is_empty() {
        return vec![];
    }

    let mut indexed: Vec<(usize, PathBuf, Vec<String>)> = paths
        .iter()
        .enumerate()
        .map(|(i, p)| (i, p.clone(), get_segments(p)))
        .collect();

    indexed.sort_by(|a, b| a.1.cmp(&b.1));

    let n = indexed.len();
    let mut widths = vec![1usize; n];
    let max_possible = indexed.iter().map(|(_, _, s)| s.len()).max().unwrap_or(1);

    loop {
        let mut alias_map: HashMap<String, Vec<usize>> = HashMap::new();

        for (idx, (_, _, segments)) in indexed.iter().enumerate() {
            let w = widths[idx].min(segments.len());
            let alias = segments[segments.len() - w..].join("/");
            alias_map.entry(alias).or_default().push(idx);
        }

        let mut has_collision = false;
        for (_, indices) in &alias_map {
            if indices.len() > 1 {
                has_collision = true;
                for &i in indices {
                    widths[i] += 1;
                }
            }
        }

        if !has_collision {
            break;
        }

        if widths.iter().all(|w| *w > max_possible) {
            break;
        }
    }

    indexed
        .iter()
        .enumerate()
        .map(|(i, (_, path, segments))| {
            let w = widths[i].min(segments.len());
            let alias = segments[segments.len() - w..].join("/");
            (path.clone(), alias)
        })
        .collect()
}

fn tokenize(query: &[String]) -> Vec<String> {
    query
        .iter()
        .flat_map(|arg| arg.split('/'))
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn match_segments(segments: &[String], tokens: &[String]) -> Option<usize> {
    let mut used = vec![false; segments.len()];
    for token in tokens {
        let mut found = false;
        for (i, segment) in segments.iter().enumerate() {
            if !used[i] && segment.starts_with(token) {
                used[i] = true;
                found = true;
                break;
            }
        }
        if !found {
            return None;
        }
    }
    Some(used.iter().filter(|&&u| u).count())
}

fn cmd_add(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let db = Database::open()?;
    let canonical = std::fs::canonicalize(path)?;

    if !canonical.is_dir() {
        return Err("path is not a directory".into());
    }

    let existing = db.all_entries()?;
    let path_str = canonical.to_string_lossy().to_string();

    if existing.iter().any(|e| e.path == path_str) {
        return Err("path already exists in database".into());
    }

    let old_scores: HashMap<&str, (&str, f64, u64)> = existing
        .iter()
        .map(|e| (e.path.as_str(), (e.source.as_str(), e.score, e.last_accessed)))
        .collect();

    let canonical_str = canonical.to_string_lossy().to_string();

    let mut all_paths: Vec<PathBuf> = existing.iter().map(|e| PathBuf::from(&e.path)).collect();
    all_paths.push(canonical.clone());

    let resolved = resolve_aliases(&all_paths);

    db.clear()?;

    for (path, alias) in &resolved {
        let p_str = path.to_string_lossy().to_string();
        let (source, score, last_accessed) = if let Some(&(s, sc, la)) = old_scores.get(p_str.as_str()) {
            (s.to_string(), sc, la)
        } else {
            ("bookmarked".to_string(), 10.0, 0)
        };

        let entry = Entry {
            path: p_str,
            alias: alias.clone(),
            source,
            score,
            last_accessed,
        };
        db.insert_entry(&entry)?;
    }

    db.flush()?;
    println!("added: {canonical_str}");
    Ok(())
}

fn cmd_scan(root: &str, depth: usize) -> Result<(), Box<dyn std::error::Error>> {
    let db = Database::open()?;
    let root_path = std::fs::canonicalize(root)?;

    if !root_path.is_dir() {
        return Err("scan root is not a directory".into());
    }

    let mut walk = ignore::WalkBuilder::new(&root_path);
    walk.max_depth(Some(depth));
    walk.require_git(false);
    walk.git_ignore(true);
    walk.git_global(true);
    walk.git_exclude(true);

    walk.filter_entry(|entry| {
        let name = entry.file_name();
        name != ".git" && name != "node_modules" && name != "target" && name != "build"
    });

    let mut scanned = vec![];
    for result in walk.build() {
        if let Ok(entry) = result {
            if entry.path() == root_path {
                continue;
            }
            if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                scanned.push(entry.path().to_path_buf());
            }
        }
    }

    let existing = db.all_entries()?;
    let root_str = root_path.to_string_lossy().to_string();

    let mut preserve: Vec<Entry> = vec![];
    let mut old_scores: HashMap<String, (String, f64, u64)> = HashMap::new();

    for entry in existing {
        if !entry.path.starts_with(&root_str) {
            old_scores.insert(entry.path.clone(), (entry.source.clone(), entry.score, entry.last_accessed));
            preserve.push(entry);
        }
    }

    let mut all_paths: Vec<PathBuf> = preserve.iter().map(|e| PathBuf::from(&e.path)).collect();
    let preserve_paths: HashSet<String> = preserve.iter().map(|e| e.path.clone()).collect();

    for p in &scanned {
        let p_str = p.to_string_lossy().to_string();
        if !preserve_paths.contains(&p_str) {
            all_paths.push(p.clone());
        }
    }

    let resolved = resolve_aliases(&all_paths);

    db.clear()?;

    for (path, alias) in &resolved {
        let p_str = path.to_string_lossy().to_string();
        let (source, score, last_accessed) = if let Some((s, sc, la)) = old_scores.remove(&p_str) {
            (s, sc, la)
        } else {
            ("bookmarked".to_string(), 10.0, 0)
        };

        let entry = Entry {
            path: p_str,
            alias: alias.clone(),
            source,
            score,
            last_accessed,
        };
        db.insert_entry(&entry)?;
    }

    db.flush()?;
    println!("scan complete: {} entries", resolved.len());
    Ok(())
}

fn cmd_rm(query: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if query.is_empty() {
        return Err("no query provided".into());
    }

    let db = Database::open()?;
    let entries = db.all_entries()?;
    let tokens = tokenize(query);

    if tokens.is_empty() {
        return Err("no query provided".into());
    }

    let exact_alias = tokens.join("/");

    let matches: Vec<Entry> = if let Some(entry) = entries.iter().find(|e| e.alias == exact_alias) {
        vec![entry.clone()]
    } else {
        entries
            .iter()
            .filter(|e| {
                let segments = get_segments(Path::new(&e.path));
                match_segments(&segments, &tokens).is_some()
            })
            .cloned()
            .collect()
    };

    match matches.len() {
        0 => Err("no match found".into()),
        1 => {
            db.remove_by_alias(&matches[0].alias)?;
            db.flush()?;
            println!("removed: {}", matches[0].path);
            Ok(())
        }
        _ => {
            println!("multiple matches:");
            for m in &matches {
                println!("  {}  (alias: {}, score: {})", m.path, m.alias, m.score);
            }
            Err("narrow your query".into())
        }
    }
}

fn cmd_list() -> Result<(), Box<dyn std::error::Error>> {
    let db = Database::open()?;
    let mut entries = db.all_entries()?;

    if entries.is_empty() {
        println!("no entries");
        return Ok(());
    }

    entries.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));

    println!("{:<25} {:<6} {:<12} path", "alias", "score", "source");
    for entry in &entries {
        println!(
            "{:<25} {:<6.1} {:<12} {}",
            entry.alias, entry.score, entry.source, entry.path
        );
    }

    Ok(())
}

fn cmd_go(query: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if query.is_empty() {
        return Ok(());
    }

    let tokens = tokenize(query);
    if tokens.is_empty() {
        return Ok(());
    }

    let db = Database::open()?;
    let entries = db.all_entries()?;
    let exact_alias = tokens.join("/");

    let mut processed: HashSet<String> = HashSet::new();

    if let Some(entry) = entries.iter().find(|e| e.alias == exact_alias) {
        processed.insert(entry.alias.clone());
        if Path::new(&entry.path).exists() {
            let mut entry = entry.clone();
            entry.score += 1.0;
            entry.last_accessed = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            db.insert_entry(&entry)?;
            db.flush()?;
            println!("{}", entry.path);
            return Ok(());
        }
    }

    struct Match {
        entry: Entry,
        matched: usize,
    }

    let mut results: Vec<Match> = vec![];

    for entry in &entries {
        if processed.contains(&entry.alias) {
            continue;
        }
        let segments = get_segments(Path::new(&entry.path));
        if let Some(count) = match_segments(&segments, &tokens) {
            results.push(Match {
                entry: entry.clone(),
                matched: count,
            });
        }
    }

    results.sort_by(|a, b| {
        b.matched
            .cmp(&a.matched)
            .then_with(|| b.entry.score.partial_cmp(&a.entry.score).unwrap_or(std::cmp::Ordering::Equal))
    });

    for m in &results {
        if Path::new(&m.entry.path).exists() {
            let mut entry = m.entry.clone();
            entry.score += 1.0;
            entry.last_accessed = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            db.insert_entry(&entry)?;
            db.flush()?;
            println!("{}", entry.path);
            return Ok(());
        }
    }

    // Decay scores of stale entries that matched but don't exist
    for m in &results {
        if !processed.contains(&m.entry.alias) && !Path::new(&m.entry.path).exists() {
            let mut entry = m.entry.clone();
            entry.score *= 0.5;
            db.insert_entry(&entry)?;
            processed.insert(entry.alias.clone());
        }
    }

    db.flush()?;
    Ok(())
}

fn cmd_init(shell: &str) -> Result<(), Box<dyn std::error::Error>> {
    match shell {
        "bash" | "zsh" => {
            println!(
                r#"n() {{
  local dir
  dir="$(neshane go "$@")" && [ -n "$dir" ] && [ -d "$dir" ] && cd "$dir"
}}"#
            );
        }
        "fish" => {
            println!(
                r#"function n
  set dir (neshane go $argv)
  if test -n "$dir" && test -d "$dir"
    cd "$dir"
  end
end"#
            );
        }
        _ => {
            println!(
                r#"n() {{
  local dir
  dir="$(neshane go "$@")" && [ -n "$dir" ] && [ -d "$dir" ] && cd "$dir"
}}"#
            );
            eprintln!("warning: unknown shell '{shell}', using bash-compatible output");
        }
    }
    Ok(())
}

fn cmd_prune() -> Result<(), Box<dyn std::error::Error>> {
    let db = Database::open()?;
    let entries = db.all_entries()?;
    let mut pruned = 0;

    for entry in &entries {
        if !Path::new(&entry.path).exists() {
            db.remove_by_alias(&entry.alias)?;
            pruned += 1;
        }
    }

    db.flush()?;
    println!("pruned {pruned} stale entries");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_single_word() {
        let q = vec!["foo".to_string()];
        assert_eq!(tokenize(&q), vec!["foo"]);
    }

    #[test]
    fn test_tokenize_multiple_words() {
        let q = vec!["foo".to_string(), "bar".to_string()];
        assert_eq!(tokenize(&q), vec!["foo", "bar"]);
    }

    #[test]
    fn test_tokenize_splits_slash() {
        let q = vec!["foo/bar".to_string()];
        assert_eq!(tokenize(&q), vec!["foo", "bar"]);
    }

    #[test]
    fn test_tokenize_mixed() {
        let q = vec!["foo/bar".to_string(), "baz".to_string()];
        assert_eq!(tokenize(&q), vec!["foo", "bar", "baz"]);
    }

    #[test]
    fn test_tokenize_empty_filtered() {
        let q = vec!["".to_string()];
        let empty: Vec<String> = vec![];
        assert_eq!(tokenize(&q), empty);
    }

    #[test]
    fn test_tokenize_trailing_slash() {
        let q = vec!["foo/".to_string()];
        assert_eq!(tokenize(&q), vec!["foo"]);
    }

    #[test]
    fn test_get_segments_absolute() {
        let p = Path::new("/foo/bar/baz");
        assert_eq!(get_segments(p), vec!["foo", "bar", "baz"]);
    }

    #[test]
    fn test_get_segments_relative() {
        let p = Path::new("a/b/c");
        assert_eq!(get_segments(p), vec!["a", "b", "c"]);
    }

    #[test]
    fn test_get_segments_root() {
        let p = Path::new("/");
        let empty: Vec<String> = vec![];
        assert_eq!(get_segments(p), empty);
    }

    #[test]
    fn test_get_segments_single() {
        let p = Path::new("foo");
        assert_eq!(get_segments(p), vec!["foo"]);
    }

    #[test]
    fn test_match_segments_single_hit() {
        let segs = vec!["foo".to_string(), "bar".to_string()];
        let toks = vec!["bar".to_string()];
        assert_eq!(match_segments(&segs, &toks), Some(1));
    }

    #[test]
    fn test_match_segments_multi_hit() {
        let segs = vec!["foo".to_string(), "bar".to_string(), "baz".to_string()];
        let toks = vec!["foo".to_string(), "baz".to_string()];
        assert_eq!(match_segments(&segs, &toks), Some(2));
    }

    #[test]
    fn test_match_segments_prefix() {
        let segs = vec!["games".to_string()];
        let toks = vec!["ga".to_string()];
        assert_eq!(match_segments(&segs, &toks), Some(1));
    }

    #[test]
    fn test_match_segments_no_match() {
        let segs = vec!["foo".to_string(), "bar".to_string()];
        let toks = vec!["baz".to_string()];
        assert_eq!(match_segments(&segs, &toks), None);
    }

    #[test]
    fn test_match_segments_too_many_tokens() {
        let segs = vec!["foo".to_string()];
        let toks = vec!["foo".to_string(), "bar".to_string()];
        assert_eq!(match_segments(&segs, &toks), None);
    }

    #[test]
    fn test_match_segments_each_token_unique_segment() {
        let segs = vec!["foo".to_string(), "foo".to_string()];
        let toks = vec!["foo".to_string(), "foo".to_string()];
        assert_eq!(match_segments(&segs, &toks), Some(2));
    }

    #[test]
    fn test_match_segments_empty_tokens() {
        let segs = vec!["foo".to_string()];
        let toks: Vec<String> = vec![];
        assert_eq!(match_segments(&segs, &toks), Some(0));
    }

    #[test]
    fn test_resolve_aliases_empty() {
        let result = resolve_aliases(&[]);
        assert!(result.is_empty());
    }

    #[test]
    fn test_resolve_aliases_single() {
        let paths = vec![PathBuf::from("/foo/bar")];
        let result = resolve_aliases(&paths);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].1, "bar");
    }

    #[test]
    fn test_resolve_aliases_different_leaves() {
        let paths = vec![PathBuf::from("/foo/bar"), PathBuf::from("/baz/qux")];
        let result = resolve_aliases(&paths);
        assert_eq!(result.len(), 2);
        let aliases: Vec<&str> = result.iter().map(|(_, a)| a.as_str()).collect();
        assert!(aliases.contains(&"bar"));
        assert!(aliases.contains(&"qux"));
    }

    #[test]
    fn test_resolve_aliases_collision() {
        let paths = vec![PathBuf::from("/foo/team"), PathBuf::from("/bar/team")];
        let result = resolve_aliases(&paths);
        assert_eq!(result.len(), 2);
        let aliases: Vec<&str> = result.iter().map(|(_, a)| a.as_str()).collect();
        assert!(aliases.contains(&"foo/team"));
        assert!(aliases.contains(&"bar/team"));
    }

    #[test]
    fn test_resolve_aliases_partial_collision() {
        let paths = vec![
            PathBuf::from("/foo/team"),
            PathBuf::from("/bar/team"),
            PathBuf::from("/baz/other"),
        ];
        let result = resolve_aliases(&paths);
        assert_eq!(result.len(), 3);
        let aliases: Vec<&str> = result.iter().map(|(_, a)| a.as_str()).collect();
        assert!(aliases.contains(&"foo/team"));
        assert!(aliases.contains(&"bar/team"));
        assert!(aliases.contains(&"other"));
    }

    #[test]
    fn test_resolve_aliases_deep_collision() {
        let paths = vec![
            PathBuf::from("/a/x/team"),
            PathBuf::from("/b/x/team"),
            PathBuf::from("/c/y/team"),
        ];
        let result = resolve_aliases(&paths);
        assert_eq!(result.len(), 3);
        let aliases: Vec<&str> = result.iter().map(|(_, a)| a.as_str()).collect();
        assert!(aliases.contains(&"a/x/team"));
        assert!(aliases.contains(&"b/x/team"));
        assert!(aliases.contains(&"y/team"));
    }

    #[test]
    fn test_resolve_aliases_identical_paths() {
        let paths = vec![PathBuf::from("/foo/bar"), PathBuf::from("/foo/bar")];
        let result = resolve_aliases(&paths);
        assert_eq!(result.len(), 2);
        let aliases: Vec<&str> = result.iter().map(|(_, a)| a.as_str()).collect();
        assert_eq!(aliases[0], aliases[1]);
    }
}
