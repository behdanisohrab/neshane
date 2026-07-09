use std::path::PathBuf;
use std::process::Command;
use std::str;

fn neshane_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_neshane"))
}

fn tmpdir(label: &str) -> String {
    std::env::temp_dir()
        .join(format!("neshane-{}-{}", label, std::process::id()))
        .to_string_lossy()
        .to_string()
}

fn run(args: &[&str], xdg_config: &str) -> (String, String, bool) {
    let output = Command::new(neshane_bin())
        .args(args)
        .env("XDG_CONFIG_HOME", xdg_config)
        .output()
        .expect("failed to run neshane");
    let stdout = str::from_utf8(&output.stdout).unwrap().to_string();
    let stderr = str::from_utf8(&output.stderr).unwrap().to_string();
    (stdout, stderr, output.status.success())
}

fn clean(path: &str) {
    let _ = std::fs::remove_dir_all(path);
}

#[test]
fn test_help() {
    let (stdout, stderr, ok) = run(&["--help"], &tmpdir("help"));
    assert!(ok);
    assert!(stdout.contains("neshane"));
    assert!(stderr.is_empty());
    clean(&tmpdir("help"));
}

#[test]
fn test_init_bash() {
    let (stdout, _, ok) = run(&["init", "bash"], &tmpdir("ibash"));
    assert!(ok);
    assert!(stdout.contains("neshane go"));
    assert!(stdout.contains("cd \"$dir\""));
    clean(&tmpdir("ibash"));
}

#[test]
fn test_init_zsh() {
    let (stdout, _, ok) = run(&["init", "zsh"], &tmpdir("izsh"));
    assert!(ok);
    assert!(stdout.contains("neshane go"));
    clean(&tmpdir("izsh"));
}

#[test]
fn test_init_fish() {
    let (stdout, _, ok) = run(&["init", "fish"], &tmpdir("ifish"));
    assert!(ok);
    assert!(stdout.contains("function n"));
    assert!(stdout.contains("cd \"$dir\""));
    clean(&tmpdir("ifish"));
}

#[test]
fn test_list_empty() {
    let xdg = tmpdir("listempty");
    let (stdout, _, ok) = run(&["list"], &xdg);
    assert!(ok);
    assert!(stdout.contains("no entries"));
    clean(&xdg);
}

#[test]
fn test_add_and_list() {
    let xdg = tmpdir("addlist");
    let dir = tmpdir("addlistdir");
    std::fs::create_dir_all(&dir).unwrap();

    let (out, _, ok) = run(&["add", &dir], &xdg);
    assert!(ok, "add failed: {out}");

    let (out, _, ok) = run(&["list"], &xdg);
    assert!(ok);
    assert!(out.contains("neshane"));

    clean(&xdg);
    clean(&dir);
}

#[test]
fn test_add_twice_fails() {
    let xdg = tmpdir("add2");
    let dir = tmpdir("add2dir");
    std::fs::create_dir_all(&dir).unwrap();

    let (_, _, ok) = run(&["add", &dir], &xdg);
    assert!(ok);
    let (_, _, ok) = run(&["add", &dir], &xdg);
    assert!(!ok);

    clean(&xdg);
    clean(&dir);
}

#[test]
fn test_go_exact_alias() {
    let xdg = tmpdir("goexact");
    let root = tmpdir("goexactdir");
    let games = format!("{root}/foo/bar/games");
    let team = format!("{root}/baz/team");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::create_dir_all(&team).unwrap();

    let (_, _, ok) = run(&["add", &games], &xdg);
    assert!(ok);
    let (_, _, ok) = run(&["add", &team], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["go", "games"], &xdg);
    assert!(ok);
    assert_eq!(out.trim(), games);

    let (out, _, ok) = run(&["go", "team"], &xdg);
    assert!(ok);
    assert_eq!(out.trim(), team);

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_go_segment_match() {
    let xdg = tmpdir("goseg");
    let root = tmpdir("gosegdir");
    let games = format!("{root}/foo/bar/games");
    let src = format!("{root}/foo/var/cli/src");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::create_dir_all(&src).unwrap();

    let (_, _, ok) = run(&["add", &games], &xdg);
    assert!(ok);
    let (_, _, ok) = run(&["add", &src], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["go", "foo", "games"], &xdg);
    assert!(ok);
    assert_eq!(out.trim(), games);

    let (out, _, ok) = run(&["go", "cli", "src"], &xdg);
    assert!(ok);
    assert_eq!(out.trim(), src);

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_go_no_match() {
    let xdg = tmpdir("gonomatch");
    let (out, _, ok) = run(&["go", "nonexistent"], &xdg);
    assert!(ok);
    assert!(out.is_empty());
    clean(&xdg);
}

#[test]
fn test_go_empty_query() {
    let xdg = tmpdir("goempty");
    let (out, _, ok) = run(&["go"], &xdg);
    assert!(ok);
    assert!(out.is_empty());
    clean(&xdg);
}

#[test]
fn test_rm_by_alias() {
    let xdg = tmpdir("rmalias");
    let root = tmpdir("rmaliasdir");
    let games = format!("{root}/foo/bar/games");
    std::fs::create_dir_all(&games).unwrap();

    let (_, _, ok) = run(&["add", &games], &xdg);
    assert!(ok);
    let (_, _, ok) = run(&["rm", "games"], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["list"], &xdg);
    assert!(ok);
    assert!(!out.contains("games"));

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_rm_multiple_matches() {
    let xdg = tmpdir("rmmulti");
    let root = tmpdir("rmmultidir");
    let games = format!("{root}/foo/bar/games");
    let team = format!("{root}/baz/team");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::create_dir_all(&team).unwrap();

    let (_, _, ok) = run(&["add", &games], &xdg);
    assert!(ok);
    let (_, _, ok) = run(&["add", &team], &xdg);
    assert!(ok);

    // "t" matches "tmp" segment in both entries -> multiple matches
    let (_, stderr, ok) = run(&["rm", "t"], &xdg);
    assert!(!ok);
    assert!(stderr.contains("narrow"));

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_rm_no_match() {
    let xdg = tmpdir("rmnomatch");
    let (_, stderr, ok) = run(&["rm", "nothing"], &xdg);
    assert!(!ok);
    assert!(stderr.contains("no match"));
    clean(&xdg);
}

#[test]
fn test_prune_none_stale() {
    let xdg = tmpdir("prune0");
    let root = tmpdir("prune0dir");
    let games = format!("{root}/foo/bar/games");
    std::fs::create_dir_all(&games).unwrap();

    let (_, _, ok) = run(&["add", &games], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["prune"], &xdg);
    assert!(ok);
    assert!(out.contains("pruned 0"));

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_prune_stale() {
    let xdg = tmpdir("prune1");
    let dir = tmpdir("prune1dir");
    std::fs::create_dir_all(&dir).unwrap();

    let (_, _, ok) = run(&["add", &dir], &xdg);
    assert!(ok);
    std::fs::remove_dir_all(&dir).unwrap();

    let (out, _, ok) = run(&["prune"], &xdg);
    assert!(ok);
    assert!(out.contains("pruned 1"));

    clean(&xdg);
}

fn list_entries(out: &str) -> Vec<&str> {
    out.lines().skip(1).collect()
}

#[test]
fn test_scan_root() {
    let xdg = tmpdir("scanroot");
    let root = tmpdir("scanrootdir");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(format!("{root}/foo/bar/games")).unwrap();
    std::fs::create_dir_all(format!("{root}/foo/var/cli/src")).unwrap();
    std::fs::create_dir_all(format!("{root}/baz/team")).unwrap();

    let (_, _, ok) = run(&["scan", &root, "4"], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["list"], &xdg);
    assert!(ok);
    let entries = list_entries(&out);
    assert!(entries.iter().any(|l| l.contains("games")));
    assert!(entries.iter().any(|l| l.contains("src")));
    assert!(entries.iter().any(|l| l.contains("team")));

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_scan_ignores_node_modules() {
    let xdg = tmpdir("scanig");
    let root = tmpdir("scanigdir");
    std::fs::create_dir_all(format!("{root}/src")).unwrap();
    std::fs::create_dir_all(format!("{root}/node_modules/pkg")).unwrap();
    std::fs::create_dir_all(format!("{root}/target/debug")).unwrap();

    let (_, _, ok) = run(&["scan", &root, "3"], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["list"], &xdg);
    assert!(ok);
    assert!(out.contains("src"));
    assert!(!out.contains("node_modules"));
    assert!(!out.contains("target"));

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_scan_depth_limit() {
    let xdg = tmpdir("scandp");
    let root = tmpdir("scandpdir");
    std::fs::create_dir_all(format!("{root}/a/b/c/d/e")).unwrap();

    let (_, _, ok) = run(&["scan", &root, "2"], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["list"], &xdg);
    assert!(ok);
    let entries = list_entries(&out);
    assert!(entries.iter().any(|l| l.starts_with("a ")));
    assert!(entries.iter().any(|l| l.starts_with("b ")));
    assert!(!entries.iter().any(|l| l.starts_with("c ")));

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_add_collision_resolution() {
    let xdg = tmpdir("collision");
    let root = tmpdir("collisiondir");
    let a = format!("{root}/alpha/team");
    let b = format!("{root}/beta/team");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();

    let (_, _, ok) = run(&["add", &a], &xdg);
    assert!(ok);
    let (_, _, ok) = run(&["add", &b], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["list"], &xdg);
    assert!(ok);
    assert!(out.contains("alpha/team"));
    assert!(out.contains("beta/team"));

    clean(&xdg);
    clean(&root);
}

#[test]
fn test_go_prefix_query() {
    let xdg = tmpdir("goprefix");
    let root = tmpdir("goprefixdir");
    let games = format!("{root}/foo/bar/games");
    std::fs::create_dir_all(&games).unwrap();

    let (_, _, ok) = run(&["add", &games], &xdg);
    assert!(ok);

    let (out, _, ok) = run(&["go", "ga"], &xdg);
    assert!(ok);
    assert_eq!(out.trim(), games);

    clean(&xdg);
    clean(&root);
}
