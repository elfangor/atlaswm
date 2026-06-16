//! Built-in auto-lock: the pure decision of whether the idle auto-lock command
//! should fire on a given 1 Hz tick. The surrounding state mutation (activity
//! reset, inhibitor handling, spawning the locker) lives in `state.rs`; this is
//! the testable gate.

/// Whether the idle auto-lock command should fire this tick.
///
/// - `elapsed_secs`: seconds since the last input activity.
/// - `timeout_secs`: the configured idle timeout (`idle { timeout }`); `<= 0` = off.
/// - `locked`: the session is already locked (any locker) — never re-fire.
/// - `already_fired`: auto-lock already fired this idle stretch — don't re-spawn.
/// - `no_command`: the configured command is empty (disabled).
///
/// The caller handles idle inhibition (a held inhibitor keeps the clock fresh,
/// so this is only consulted on a non-inhibited tick).
pub fn should_autolock(
    elapsed_secs: u64,
    timeout_secs: i32,
    locked: bool,
    already_fired: bool,
    no_command: bool,
) -> bool {
    if no_command || timeout_secs <= 0 || locked || already_fired {
        return false;
    }
    elapsed_secs >= timeout_secs as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_at_or_past_timeout() {
        assert!(should_autolock(300, 300, false, false, false));
        assert!(should_autolock(301, 300, false, false, false));
    }

    #[test]
    fn waits_below_timeout() {
        assert!(!should_autolock(299, 300, false, false, false));
        assert!(!should_autolock(0, 300, false, false, false));
    }

    #[test]
    fn off_when_no_command() {
        assert!(!should_autolock(9999, 300, false, false, true));
    }

    #[test]
    fn off_when_timeout_zero_or_negative() {
        assert!(!should_autolock(9999, 0, false, false, false));
        assert!(!should_autolock(9999, -1, false, false, false));
    }

    #[test]
    fn skips_when_already_locked() {
        assert!(!should_autolock(9999, 300, true, false, false));
    }

    #[test]
    fn skips_when_already_fired() {
        assert!(!should_autolock(9999, 300, false, true, false));
    }
}
