use std::io;

use anyhow::Result;
use portable_pty::{Child, CommandBuilder, ExitStatus, PtyPair};

use super::{PtyIo, StartedPty};

pub(super) fn start(pair: PtyPair, cmd: CommandBuilder) -> Result<StartedPty> {
    let io = PtyIo::start(&pair, cmd)?;
    Ok(StartedPty {
        io,
        release: Release(pair),
    })
}

pub(super) struct Release(PtyPair);

impl Release {
    pub(super) fn finish(self) {
        log::debug!("drop pty pair");
        drop(self.0);
    }
}

pub(super) fn poll_child_exit(child: &mut dyn Child) -> io::Result<Option<ExitStatus>> {
    use windows_sys::Win32::{
        Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::WaitForSingleObject,
    };

    let Some(handle) = child.as_raw_handle() else {
        return child.try_wait();
    };
    // The child owns the process handle throughout this call. A zero timeout polls its
    // signaled state without interpreting the exit code (which can be STILL_ACTIVE).
    match unsafe { WaitForSingleObject(handle, 0) } {
        WAIT_OBJECT_0 => child.wait().map(Some),
        WAIT_TIMEOUT => Ok(None),
        _ => Err(io::Error::last_os_error()),
    }
}
