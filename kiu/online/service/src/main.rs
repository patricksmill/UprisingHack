use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::channel;

use uprising_relay::status;
use uprising_service::{config, program};

const USAGE: &str = "usage: uprising-service --config <file> [what else]

  --config <file>  see config/service-local.toml
  --check          read the config, open nothing
  --make-admin <friend code>
                   let that account moderate and appoint others, then stop
  --backup <new file>
                   copy the database, then stop
  --restore <file> put a copy back, then stop. Everybody has to sign in again
  --rotate-relay-key [--keep-old-minutes <minutes>]
                   make a new key for the relay, then stop. The old one stays good
                   for 60 minutes unless given, 0 if it leaked
  --health         ask the service running with this config how it is
  --metrics        the same for its numbers

All but --restore can be done while the service runs.

RUST_LOG sets how much is logged (info unless set). Ctrl+C stops it.";

fn main() -> ExitCode {
    uprising_relay::logging::start();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("uprising-service: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut path = None;
    let mut check = false;
    let mut admin = None;
    let (mut backup, mut restore) = (None, None);
    let (mut rotate, mut keep_old) = (false, 60);
    let mut ask = None;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--config") => path = arguments.next().map(PathBuf::from),
            Some("--check") => check = true,
            Some("--make-admin") => {
                let code = arguments.next().and_then(|code| code.into_string().ok());
                admin = Some(code.ok_or("--make-admin takes a friend code")?);
            }
            Some("--backup") => {
                let file = arguments.next().ok_or("--backup takes a file")?;
                backup = Some(PathBuf::from(file));
            }
            Some("--restore") => {
                let file = arguments.next().ok_or("--restore takes a file")?;
                restore = Some(PathBuf::from(file));
            }
            Some("--rotate-relay-key") => rotate = true,
            Some("--keep-old-minutes") => {
                let minutes = arguments.next().and_then(|it| it.to_str()?.parse().ok());
                keep_old = minutes.ok_or("--keep-old-minutes takes a number")?;
            }
            Some("--health") => ask = Some("/health"),
            Some("--metrics") => ask = Some("/metrics"),
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("unknown argument\n\n{USAGE}")),
        }
    }
    let path = path.ok_or_else(|| format!("no config given\n\n{USAGE}"))?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}, {error}", path.display()))?;
    let config = config::parse(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    if check {
        println!("config ok");
        return Ok(());
    }
    if let Some(path) = ask {
        let status = config.status.ok_or("the config has no [status]")?;
        let (works, text) = status::ask(&status, path)?;
        print!("{text}");
        return works.then_some(()).ok_or_else(|| "it is not well".into());
    }
    if let Some(to) = backup {
        program::backup(&path, &config, &to)?;
        println!("copied to {}", to.display());
        return Ok(());
    }
    if let Some(from) = restore {
        if let Some(replaced) = program::restore(&path, &config, &from)? {
            println!("the database that was there is now {}", replaced.display());
        }
        println!("restored");
        return Ok(());
    }
    if rotate {
        program::rotate_relay_key(&path, &config, keep_old)?;
        println!("done");
        return Ok(());
    }
    if let Some(code) = admin {
        program::make_admin(&path, &config, &code)?;
        println!("done");
        return Ok(());
    }
    let (stop, stopped) = channel();
    ctrlc::set_handler(move || {
        let _ = stop.send(());
    })
    .map_err(|error| format!("could not listen for Ctrl+C, {error}"))?;
    let running = program::open(&path, config)?;
    println!("ready");
    let _ = stopped.recv();
    log::info!("stopping");
    drop(running);
    Ok(())
}
