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

/// Each table row of PARITY.md as (id, status, notes).
fn rows(parity: &str) -> Vec<(String, String, String)> {
    parity
        .lines()
        .filter(|l| l.starts_with("| "))
        .map(|l| l.split('|').map(str::trim).collect::<Vec<_>>())
        .filter(|c| c.len() >= 6 && c[1] != "Id" && !c[1].starts_with("---"))
        .map(|c| (c[1].to_string(), c[3].to_string(), c[5].to_string()))
        .collect()
}

fn parity() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join("PARITY.md")).expect("PARITY.md")
}

/// Every guide procedure the app does not do as written ends with the row it belongs to.
#[test]
fn every_open_guide_procedure_names_a_row_that_exists() {
    let rows = rows(&parity());
    let ids: HashSet<&str> = rows.iter().map(|r| r.0.as_str()).filter(|id| !id.starts_with('G')).collect();
    let mut wrong = Vec::new();
    for (id, status, note) in rows.iter().filter(|r| r.0.starts_with('G') && !["same", "done"].contains(&r.1.as_str()))
    {
        let named = note.strip_suffix(']').and_then(|n| n.rsplit_once('[')).map(|(_, r)| r);
        if !named.is_some_and(|r| ids.contains(r)) {
            wrong.push(format!("{id} ({status}): {note}"));
        }
    }
    assert!(wrong.is_empty(), "open procedures without an existing row in brackets:\n{}", wrong.join("\n"));
}

/// The counts `just parity` prints: rows, then guide procedures, by status.
#[test]
fn parity_counts() {
    let rows = rows(&parity());
    for (what, guide) in [("rows", false), ("guide procedures", true)] {
        let mut by: std::collections::BTreeMap<&str, usize> = Default::default();
        for r in rows.iter().filter(|r| r.0.starts_with('G') == guide) {
            *by.entry(r.1.as_str()).or_default() += 1;
        }
        let total: usize = by.values().sum();
        assert!(total > 100, "only {total} {what} read; is the table format still the one parsed here?");
        let list: Vec<String> = by.iter().map(|(s, n)| format!("{s} {n}")).collect();
        println!("{what}: {} (total {total})", list.join(", "));
    }
}
