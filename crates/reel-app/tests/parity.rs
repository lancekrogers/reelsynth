use std::collections::HashSet;
use std::path::Path;

fn test_names(root: &Path) -> HashSet<String> {
    let mut names = HashSet::new();
    let crates = std::fs::read_dir(root.join("crates")).expect("the crates folder");
    for krate in crates.flatten() {
        let Ok(files) = std::fs::read_dir(krate.path().join("tests")) else { continue };
        let mut stack: Vec<_> = files.flatten().map(|e| e.path()).collect();
        while let Some(p) = stack.pop() {
            if p.is_dir() {
                stack.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()));
                continue;
            }
            if p.extension().is_some_and(|e| e == "rs") {
                tests_in(&std::fs::read_to_string(&p).unwrap(), &mut names);
            }
        }
    }
    names
}

/// Functions marked `#[test]` and not ignored, and the names listed in an `on_both_stores!`
/// call, which makes a test of each.
fn tests_in(text: &str, names: &mut HashSet<String>) {
    let ident = |s: &str| s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>();
    let (mut test, mut ignored, mut listing) = (false, false, false);
    for line in text.lines().map(str::trim) {
        if listing {
            if line.starts_with(')') {
                listing = false;
            } else if !ident(line).is_empty() {
                names.insert(ident(line));
            }
            continue;
        }
        if line.starts_with("on_both_stores!(") {
            listing = true;
        } else if line == "#[test]" {
            test = true;
        } else if line.starts_with("#[ignore") {
            ignored = true;
        } else if let Some(rest) = line.strip_prefix("fn ") {
            if test && !ignored {
                names.insert(ident(rest));
            }
            (test, ignored) = (false, false);
        } else if !line.starts_with("#[") && !line.starts_with("//") {
            (test, ignored) = (false, false);
        }
    }
}

#[test]
fn every_done_row_names_tests_that_exist() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let names = test_names(&root);
    let parity = std::fs::read_to_string(root.join("PARITY.md")).expect("PARITY.md");
    let (mut rows, mut missing) = (0, Vec::new());
    for line in parity.lines().filter(|l| l.starts_with("| ") && !l.starts_with("| Id") && !l.starts_with("| Status")) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() < 6 {
            continue;
        }
        let (id, status, proof, note) = (cells[1], cells[3], cells[4], cells[5]);
        match status {
            "done" | "same" => {
                rows += 1;
                let proofs: Vec<&str> =
                    proof.split("; ").map(|p| p.trim_matches('`')).filter(|p| !p.is_empty()).collect();
                assert!(!proofs.is_empty(), "{id} is done but names no test");
                missing.extend(proofs.into_iter().filter(|p| !names.contains(*p)).map(|p| format!("{id}: {p}")));
            }
            "later" | "out" | "differs" | "not built" | "unconfirmed" => {
                assert!(!note.is_empty(), "{id} is {status} with no reason");
                let proofs = proof.split("; ").map(|p| p.trim_matches('`')).filter(|p| !p.is_empty());
                missing.extend(proofs.filter(|p| !names.contains(*p)).map(|p| format!("{id}: {p}")));
            }
            "" | "---" => {}
            other => panic!(
                "{id} has the status {other}; rows end done, later, out, same, differs, not built or unconfirmed"
            ),
        }
    }
    assert!(rows > 100, "only {rows} done rows read; is the table format still the one parsed here?");
    assert!(missing.is_empty(), "proofs that are not tests:\n{}", missing.join("\n"));
}

#[test]
fn the_counts_tables_match_the_rows() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let parity = std::fs::read_to_string(root.join("PARITY.md")).expect("PARITY.md");
    let mut rows: std::collections::HashMap<String, usize> = Default::default();
    let mut tables: Vec<(String, usize)> = Vec::new();
    for line in parity.lines().filter(|l| l.starts_with("| ")) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() == 4 {
            let n = cells[2].trim_matches('*').parse::<usize>();
            if let Ok(n) = n {
                tables.push((cells[1].trim_matches('*').to_string(), n));
            }
        } else if cells.len() >= 6 && cells[1] != "Id" && !cells[1].starts_with("---") {
            *rows.entry(cells[3].to_string()).or_default() += 1;
        }
    }
    assert!(!tables.is_empty(), "the counts tables are read");
    for (status, n) in &tables {
        if status == "total" {
            continue;
        }
        assert_eq!(rows.get(status).copied().unwrap_or(0), *n, "PARITY.md counts {n} rows {status}");
    }
    let totals: Vec<usize> = tables.iter().filter(|t| t.0 == "total").map(|t| t.1).collect();
    let groups = [["done", "later", "out", ""], ["same", "differs", "not built", "unconfirmed"]];
    for (total, group) in totals.iter().zip(groups) {
        let sum: usize = group.iter().map(|s| rows.get(*s).copied().unwrap_or(0)).sum();
        assert_eq!(sum, *total, "PARITY.md's total for {group:?}");
    }
}
