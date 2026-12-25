//! The proxies of the system.

mod environment;
#[cfg(windows)]
mod windows;

use std::env;

use ureq::http::Uri;
use ureq::{Proxy, ProxyProtocol};

use self::environment::ProxyVariables;

/// Where the proxies are set up.
pub(super) enum Proxies {
    None,
    Environment(ProxyVariables),
    #[cfg(windows)]
    Windows(windows::ProxySettings),
}

impl Proxies {
    /// The variables of the environment win over the settings of Windows.
    pub(super) fn of_the_system() -> Self {
        if let Some(variables) = ProxyVariables::read(|name| env::var_os(name)) {
            return Self::Environment(variables);
        }
        #[cfg(windows)]
        if let Some(settings) = windows::ProxySettings::read() {
            return Self::Windows(settings);
        }
        Self::None
    }

    /// `None` when the server is asked directly.
    pub(super) fn for_address(&self, address: &Uri) -> Result<Option<Proxy>, String> {
        match self {
            Self::None => Ok(None),
            Self::Environment(variables) => variables.proxy(address),
            #[cfg(windows)]
            Self::Windows(settings) => settings.proxy(address),
        }
    }
}

/// `name` tells the user which proxy the error is about.
fn usable_proxy(server: &str, name: &str) -> Result<Proxy, String> {
    let proxy = Proxy::new(server).map_err(|error| format!("{name}: {error}"))?;
    match proxy.protocol() {
        ProxyProtocol::Http | ProxyProtocol::Https => Ok(proxy),
        // The library would panic.
        _ => Err(format!("{name}: SOCKS is not supported")),
    }
}

/// Whether `host` has this form. `*` stands for any text.
fn has_form(host: &str, form: &str) -> bool {
    let mut parts = form.split('*');
    let Some(mut rest) = host.strip_prefix(parts.next().unwrap_or_default()) else { return false };
    let Some(end) = parts.next_back() else { return rest.is_empty() };
    for part in parts {
        let Some(position) = rest.find(part) else { return false };
        rest = &rest[position + part.len()..];
    }
    rest.ends_with(end)
}

/// The proxy as an address, `directly` or the error.
#[cfg(test)]
fn in_words(proxy: Result<Option<Proxy>, String>) -> String {
    match proxy {
        Ok(None) => "directly".to_owned(),
        Ok(Some(proxy)) => format!("{:?} {}:{}", proxy.protocol(), proxy.host(), proxy.port()),
        Err(error) => error,
    }
}
