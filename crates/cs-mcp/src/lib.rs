//! Local MCP stdio integration over the existing ContextSqueeze project.
#![forbid(unsafe_code)]
mod handoff;
mod session;
mod tools;
mod wire;

use cs_core::project::Project;
use std::io::{self, Write};
use std::sync::mpsc;
use std::thread;

/// Serve one checkout on standard input and the supplied protocol output.
pub fn serve(project: Project, out: &mut impl Write) -> io::Result<()> {
    let (sender, receiver) = mpsc::sync_channel(8);
    let input_sender = sender.clone();
    // A blocking stdin read cannot be interrupted portably. On a writer failure
    // the executable exits after joining repository work, releasing the reader.
    let _input = thread::Builder::new()
        .name("mcp-stdin".into())
        .spawn(move || {
            let mut stdin = io::stdin().lock();
            loop {
                match wire::read(&mut stdin) {
                    Ok(Some(frame)) => {
                        if input_sender.send(session::Event::Frame(frame)).is_err() {
                            return;
                        }
                    }
                    Ok(None) => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        let _ = input_sender.send(session::Event::Close(Some(e)));
                        return;
                    }
                }
            }
            let _ = input_sender.send(session::Event::Close(None));
        })?;
    session::Session::new(project, sender).run(receiver, out)
}
