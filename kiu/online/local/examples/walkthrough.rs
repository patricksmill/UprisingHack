//! Takes synthetic players through private and public sessions on a service that is
//! already running: `cargo run -p uprising-local --example walkthrough`.

fn main() {
    let url = std::env::args().nth(1);
    let url = url.unwrap_or_else(|| "http://127.0.0.1:24910".into());
    let client = uprising_local::client::Client::new(&url);
    uprising_local::walkthrough::run(&client, |step| println!("{step}"));
    uprising_local::public::run(&client, |step| println!("{step}"));
    println!("ok");
}
