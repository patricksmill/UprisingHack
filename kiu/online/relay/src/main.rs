use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::channel;

use uprising_relay::config;
use uprising_relay::room::Room;

const USAGE: &str = "usage: uprising-relay --config <file> [--check]

  --config <file>  the rooms to open, see config/example.toml
  --check          read the config, open nothing

RUST_LOG sets how much is logged (info unless set). Ctrl+C closes the rooms.";

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("uprising-relay: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut path = None;
    let mut check = false;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--config") => path = arguments.next().map(PathBuf::from),
            Some("--check") => check = true,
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
    let rooms = config::parse(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    if check {
        println!("{} rooms, config ok", rooms.len());
        return Ok(());
    }

    let (stop, stopped) = channel();
    ctrlc::set_handler(move || {
        let _ = stop.send(());
    })
    .map_err(|error| format!("could not listen for Ctrl+C, {error}"))?;

    let mut open = Vec::new();
    for (address, settings) in rooms {
        let name = settings.name.clone();
        let room = Room::open(address, settings)
            .map_err(|error| format!("could not open {name} on {address}, {error}"))?;
        println!("{name} on {}", room.address());
        open.push(room);
    }
    println!("ready");
    let _ = stopped.recv();
    log::info!("closing {} rooms", open.len());
    Ok(())
}
