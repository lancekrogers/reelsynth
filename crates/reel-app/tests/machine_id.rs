//! The number that makes each machine's bit patterns its own.

use reel_app::machine_id::number;
use reel_dsp::bits::DEFAULT_MACHINE;

fn some(t: &str) -> Option<String> {
    Some(t.to_string())
}

#[test]
fn the_machine_number_is_stable_and_can_be_given() {
    let here = number(None, || some("machine-a\n"));
    assert_eq!(here, number(None, || some("machine-a")), "the same machine, the same number");
    assert_ne!(here, number(None, || some("machine-b")), "another machine, another number");
    assert_eq!(number(some("machine-b"), || some("machine-a")), number(None, || some("machine-b")), "a given one wins");
    assert_eq!(number(some(" "), || some("machine-a")), here, "an empty one does not");
    assert_eq!(number(None, || None), DEFAULT_MACHINE, "a machine with no identifier still plays");
}
