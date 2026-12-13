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
                let text = std::fs::read_to_string(&p).unwrap();
                for line in text.lines() {
                    let t = line.trim_start().trim_start_matches("pub ");
                    if let Some(rest) = t.strip_prefix("fn ") {
                        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                        names.insert(name);
                    }
                }
            }
        }
    }
    names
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
            "done" => {
                rows += 1;
                let proofs: Vec<&str> =
                    proof.split("; ").map(|p| p.trim_matches('`')).filter(|p| !p.is_empty()).collect();
                assert!(!proofs.is_empty(), "{id} is done but names no test");
                missing.extend(proofs.into_iter().filter(|p| !names.contains(*p)).map(|p| format!("{id}: {p}")));
            }
            "later" | "out" => assert!(!note.is_empty(), "{id} is {status} with no reason"),
            "" | "---" => {}
            other => panic!("{id} has the status {other}; rows end done, later or out"),
        }
    }
    assert!(rows > 100, "only {rows} done rows read; is the table format still the one parsed here?");
    assert!(missing.is_empty(), "proofs that are not tests:\n{}", missing.join("\n"));
}
