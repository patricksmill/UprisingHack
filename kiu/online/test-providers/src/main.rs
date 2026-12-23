use std::net::SocketAddr;

/// Takes an address to listen on, for containers. Made-up accounts are all it has.
fn main() -> std::io::Result<()> {
    let address = std::env::args().nth(1);
    let address = address.map_or(Ok(SocketAddr::from(([127, 0, 0, 1], 24911))), |text| {
        text.parse().map_err(std::io::Error::other)
    });
    let running = uprising_test_providers::open_on(address?)?;
    println!(
        "test sign-ins on {}, made-up accounts only\nready",
        running.url
    );
    loop {
        std::thread::park();
    }
}
