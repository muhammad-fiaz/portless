//! Register a static alias for an already-running service.
//!
//! ```text
//! cargo run --example register_alias -- redis 6379
//! # then point a client at redis.localhost (through the running proxy)
//! ```

use portless::platform::Paths;
use portless::routing::match_::Route;
use portless::state::Registry;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "redis".to_string());
    let port: u16 = args.next().unwrap_or_else(|| "6379".to_string()).parse()?;

    let paths = Paths::open_default()?;
    let registry = Registry::open(paths).await?;
    let hostname = if name.contains('.') {
        name.clone()
    } else {
        format!("{name}.localhost")
    };
    registry
        .insert(Route::alias(hostname.clone(), port), true)
        .await?;
    println!("registered {hostname} -> 127.0.0.1:{port}");
    println!("start the proxy with `portless proxy start` if it is not running");
    Ok(())
}
