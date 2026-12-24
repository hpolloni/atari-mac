//! `atari-mac` binary entry point. See [`atari_mac::run`].

use std::env;
use std::io::{self, Write as _};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut stdout = io::stdout().lock();
    match atari_mac::run(env::args_os().skip(1), &mut stdout) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => writeln!(io::stderr(), "atari-mac: {error}")
            .map_or(ExitCode::FAILURE, |()| ExitCode::from(error.exit_code())),
    }
}
