//! This module provides various HTTP(S) request utilities, everything is based on 
//! async reqwest with tokio.

use std::time::Duration;

use once_cell::sync::OnceCell;
use reqwest::{Client, ClientBuilder};


/// The user agent to be used on each HTTP request.
pub const USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

/// Warden: how long to wait for a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Warden: how long a request can wait without receiving any data. Not a limit on the whole
/// download, so a slow but alive connection still works.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Warden: a shorter limit without receiving data, see [`shorten_read_timeout`].
static SHORT_READ_TIMEOUT: OnceCell<Duration> = OnceCell::new();

/// Warden: replace, before the first request of this process, how long a request can wait
/// without receiving any data. This only exists for the automated tests, which can't wait for
/// the real limit: the launcher never calls it. Later calls are ignored.
pub fn shorten_read_timeout(limit: Duration) {
    let _ = SHORT_READ_TIMEOUT.set(limit);
}

/// Get a new client builder for async HTTP(S) requests.
pub fn builder() -> ClientBuilder {
    Client::builder()
        .user_agent(USER_AGENT)
        // Warden: without these limits, a server that goes silent blocks the caller forever.
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(SHORT_READ_TIMEOUT.get().copied().unwrap_or(READ_TIMEOUT))
}

/// Return the singleton instance for the HTTP client to be used internally by PMC.
pub fn client() -> reqwest::Result<Client> {
    static INSTANCE: OnceCell<Client> = OnceCell::new();
    let inst = INSTANCE.get_or_try_init(|| {
        builder().build()
    })?;
    Ok(inst.clone())
}
