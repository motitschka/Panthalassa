//! Cores that share their work out with OpenMP: bsnes draws a frame's lines on every processor, and
//! suyu is built with it too.
//!
//! OpenMP's threads wait for more work by asking for it over and over, for milliseconds, before they go
//! to sleep. A frame at 60 fps leaves them nothing but such waits: an SNES Game kept five processors
//! busy, where its own work takes a third of one. Asleep between frames, they are woken in time.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

/// The environment variable the OpenMP library reads once, as the first Core that needs it loads.
const POLICY: &str = "OMP_WAIT_POLICY";

/// Whether [`let_threads_sleep`] set it, rather than the player.
static OURS: AtomicBool = AtomicBool::new(false);

/// Has OpenMP's threads sleep while they wait, in every Core loaded from now on. What the player's own
/// environment says about it stays.
///
/// # Safety
/// No other thread reads or changes the environment meanwhile: call it before any is started.
pub unsafe fn let_threads_sleep() {
    if std::env::var_os(POLICY).is_none() {
        // SAFETY: the caller's contract.
        unsafe { std::env::set_var(POLICY, "passive") };
        OURS.store(true, Ordering::Relaxed);
    }
}

/// Keeps it from a program about to start, such as a Standalone Emulator or the file manager: it is meant
/// for Cores.
pub fn keep_from(program: &mut Command) -> &mut Command {
    if OURS.load(Ordering::Relaxed) {
        program.env_remove(POLICY);
    }
    program
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In processes of their own, since the environment is the whole process's.
    #[test]
    fn cores_get_the_policy_unless_the_player_has_one_and_emulators_never_get_ours() {
        const CHILD: &str = "PANTHALASSA_TEST_OPENMP_CHILD";
        let of_a_program = || {
            let mut sh = Command::new("sh");
            sh.args(["-c", "printf %s \"${OMP_WAIT_POLICY-none}\""]);
            let out = keep_from(&mut sh).output().unwrap();
            String::from_utf8(out.stdout).unwrap()
        };
        if let Some(players) = std::env::var_os(CHILD) {
            // SAFETY: this process runs this test alone, on the one thread that is at work.
            unsafe { let_threads_sleep() };
            let policy = std::env::var(POLICY).unwrap();
            if players.is_empty() {
                assert_eq!((policy.as_str(), of_a_program().as_str()), ("passive", "none"));
            } else {
                assert_eq!((policy.as_str(), of_a_program().as_str()), ("active", "active"));
            }
            return;
        }
        let name = std::thread::current().name().expect("the test's name").to_owned();
        for players in ["", "active"] {
            let mut child = Command::new(std::env::current_exe().unwrap());
            child
                .args(["--exact", &name])
                .env(CHILD, players)
                .env_remove(POLICY);
            if !players.is_empty() {
                child.env(POLICY, players);
            }
            let child = child.output().unwrap();
            let out = String::from_utf8_lossy(&child.stdout);
            assert!(child.status.success() && out.contains("1 passed"), "{out}");
        }
    }
}
