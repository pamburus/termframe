//! Defers the command-line process's SIGTERM exit until an operation has cleaned up.

use std::sync::atomic::AtomicBool;

/// Runs an operation with a flag that SIGTERM sets on Unix.
///
/// The operation owns cleanup. Once it returns, the wrapper completes signal
/// termination if SIGTERM was received. Use once per CLI invocation.
pub(crate) fn with_sigterm_cleanup<T>(
    operation: impl FnOnce(&AtomicBool) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    #[cfg(unix)]
    {
        use std::sync::{Arc, atomic::Ordering};

        use anyhow::Context;
        use signal_hook::{consts::SIGTERM, flag, low_level};

        let terminated = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        // SIGTERM sets the cancellation flag before checking whether cleanup has
        // finished. It either takes the default action or reaches the check below.
        flag::register(SIGTERM, Arc::clone(&terminated))
            .context("installing the SIGTERM cancellation handler")?;
        flag::register_conditional_default(SIGTERM, Arc::clone(&finished))
            .context("installing the fallback termination handler")?;
        let result = {
            let _finish = scopeguard::guard(&finished, |finished| {
                finished.store(true, Ordering::SeqCst);
            });
            operation(&terminated)
        };
        if terminated.load(Ordering::SeqCst) {
            // Finish signal termination after cleanup without writing to stderr again.
            low_level::emulate_default_handler(SIGTERM).context("restoring SIGTERM termination")?;
        }
        result
    }

    #[cfg(not(unix))]
    operation(&AtomicBool::new(false))
}
