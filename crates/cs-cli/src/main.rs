#![forbid(unsafe_code)]
mod cli;

use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

fn main() -> ExitCode {
    let mut output = io::stdout().lock();
    let result = cli::run(env::args_os().skip(1), &mut output)
        .and_then(|()| output.flush().map_err(cli::Error::Output));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(cli::Error::Output(e)) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "contextsqueeze: {error}");
            ExitCode::from(if matches!(error, cli::Error::Usage) {
                2
            } else {
                1
            })
        }
    }
}
