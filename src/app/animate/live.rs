//! Live recording notices and recovery.

use std::{
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use crate::{
    cast::{self, Recorded, Recording},
    error::{Error, Result},
    output::Output,
};

type NoticeWriter = dyn Fn(&str) + Send + Sync;

/// How a live session reports its progress.
#[derive(Clone)]
pub enum Notices {
    /// Discard session notices.
    Ignore,
    /// Receive each notice on a recorder or notice worker thread.
    ///
    /// Delivery is best effort. Calls may overlap or complete after rendering returns,
    /// so notices from separate sessions can arrive out of order. Messages arrive
    /// without a trailing newline.
    Write(Arc<NoticeWriter>),
}

impl Notices {
    /// Sends notices to a caller-provided writer.
    pub fn write(writer: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self::Write(Arc::new(writer))
    }
}

/// A live recorder with an explicit choice of how to handle session notices.
pub struct LiveRecorder<R> {
    record: R,
    notices: Notices,
    backend: Option<String>,
}

impl<R> LiveRecorder<R>
where
    R: FnOnce(Option<&str>, Box<dyn FnOnce() + Send>) -> anyhow::Result<Recorded>,
{
    /// Configures a recorder and its notice destination.
    pub fn new(record: R, notices: Notices) -> Self {
        Self {
            record,
            notices,
            backend: None,
        }
    }

    /// Includes the backend name in session notices.
    pub fn with_backend(mut self, name: impl Into<String>) -> Self {
        self.backend = Some(name.into());
        self
    }

    pub(super) fn run(
        self,
        command: Option<&str>,
        output: &Output,
        render: impl FnOnce(&Recording) -> Result<()>,
    ) -> Result<()> {
        let backend_suffix = self
            .backend
            .map_or_else(String::new, |name| format!(" with {name}"));
        let started: Box<dyn FnOnce() + Send> = match &self.notices {
            Notices::Ignore => Box::new(|| {}),
            Notices::Write(write) => Box::new(make_start_callback(
                command,
                output,
                backend_suffix.clone(),
                write.clone(),
            )),
        };
        let cast::Recorded { recording, cast } = (self.record)(command, started)?;
        let completion = match self.notices {
            Notices::Ignore => None,
            Notices::Write(write) => spawn_completion_worker(output, backend_suffix, write),
        };
        let result = recording
            .map_err(Error::from)
            .and_then(|recording| render(&recording));
        if let Some((written, wait_for_notice)) = completion {
            if result.is_ok() {
                let _ = written.send(());
            }
            drop(written);
            let _ = wait_for_notice.recv_timeout(Duration::from_millis(50));
        }
        match result {
            Err(error) if !cast.is_empty() => Err(rescue(error, &cast)),
            result => result,
        }
    }
}

/// Returns the notice printed once the recording session has started.
fn make_start_callback(
    command: Option<&str>,
    output: &Output,
    backend_suffix: String,
    write: Arc<NoticeWriter>,
) -> impl FnOnce() + Send + 'static {
    let output = output.to_string();
    let instructions = if command.is_some() {
        "The SVG will be rendered when the command exits"
    } else {
        "The SVG will be rendered when the session ends; in a shell, press Ctrl+D or type 'exit'"
    };
    move || {
        write_notice(
            &*write,
            &[
                &format!("Started termframe recording session{backend_suffix}"),
                &format!("SVG output: {output}"),
                instructions,
            ],
        );
    }
}

/// Starts the completion worker before rendering and returns its reply channels.
fn spawn_completion_worker(
    output: &Output,
    backend_suffix: String,
    write: Arc<NoticeWriter>,
) -> Option<(mpsc::Sender<()>, mpsc::Receiver<()>)> {
    let (written, wait_for_result) = mpsc::channel();
    let (done, wait_for_notice) = mpsc::channel();
    let output = output.to_string();
    // Keep notice writes off the render path, since a reader can stop draining it.
    thread::Builder::new()
        .spawn(move || {
            write_notice(
                &*write,
                &[&format!(
                    "Ended termframe recording session{backend_suffix}"
                )],
            );
            if wait_for_result.recv().is_ok() {
                write_notice(&*write, &[&format!("SVG written to {output}")]);
            }
            let _ = done.send(());
        })
        .ok()
        .map(|_| (written, wait_for_notice))
}

fn write_notice(write: &NoticeWriter, lines: &[&str]) {
    let mut message = String::new();
    for line in lines {
        if !message.is_empty() {
            message.push('\n');
        }
        message.push_str("::: ");
        message.push_str(line);
    }
    write(&message);
}

/// Saves the recorded session, so that it can be rendered again, and reports it with the error.
fn rescue(error: Error, cast: &[u8]) -> Error {
    match cast::save(cast) {
        Ok(saved) => Error::RecordingNotRendered {
            error: Box::new(error),
            saved,
        },
        Err(save_error) => {
            log::warn!("failed to save the recording: {save_error:#}");
            error
        }
    }
}
