use super::{Errno, Pid, may_restore_terminal};

#[test]
fn terminal_restoration_respects_foreground_ownership() {
    let host = Pid::from_raw(42);
    assert!(may_restore_terminal(Ok(host), host, true));
    assert!(!may_restore_terminal(Ok(Pid::from_raw(43)), host, true));
    assert!(may_restore_terminal(Err(Errno::ENOTTY), host, false));
    assert!(!may_restore_terminal(Err(Errno::ENOTTY), host, true));
    assert!(!may_restore_terminal(Err(Errno::EIO), host, false));
}
