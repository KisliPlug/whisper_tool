//! The proxy that the user has set up in Windows.

mod registry;

use ureq::Proxy;
use ureq::http::Uri;

use super::{has_form, usable_proxy};

pub(in crate::http) struct ProxySettings {
    http: Option<String>,
    https: Option<String>,
    /// Hosts that are asked directly.
    exceptions: Vec<String>,
}

impl ProxySettings {
    /// `None` when the proxy is switched off.
    pub(super) fn read() -> Option<Self> {
        let is_on = registry::number("ProxyEnable")? != 0;
        let servers = registry::text("ProxyServer").filter(|_| is_on)?;
        Some(Self::parse(&servers, &registry::text("ProxyOverride").unwrap_or_default()))
    }

    /// `servers` is one address for everything, or one for each protocol: `http=first:8080;https=second:8080`.
    fn parse(servers: &str, exceptions: &str) -> Self {
        let server = |protocol: &str| {
            if !servers.contains(['=', ';']) {
                return Some(servers.to_owned());
            }
            let mut entries = servers.split(';').filter_map(|entry| entry.split_once('='));
            entries.find(|(name, _)| *name == protocol).map(|(_, server)| server.to_owned())
        };
        // This one serves the protocols that have none of their own.
        let socks = server("socks").map(|server| match server.split_once("://") {
            Some(("socks", server)) => format!("socks4://{server}"),
            Some(_) => server,
            None => format!("socks4://{server}"),
        });
        let exceptions = exceptions.split(';').map(|exception| exception.trim().to_lowercase());
        Self {
            http: server("http").or_else(|| socks.clone()).filter(|server| !server.is_empty()),
            https: server("https").or(socks).filter(|server| !server.is_empty()),
            exceptions: exceptions.collect(),
        }
    }

    pub(super) fn proxy(&self, address: &Uri) -> Result<Option<Proxy>, String> {
        let host = address.host().unwrap_or_default().to_lowercase();
        if self.exceptions.iter().any(|exception| is_exception(exception, &host)) {
            return Ok(None);
        }
        let server = if address.scheme_str() == Some("https") { &self.https } else { &self.http };
        let proxy = |server| usable_proxy(server, &format!("the proxy {server} of Windows"));
        server.as_deref().map(proxy).transpose()
    }
}

/// `<local>` stands for the names without a dot.
fn is_exception(exception: &str, host: &str) -> bool {
    if exception == "<local>" { !host.contains('.') } else { has_form(host, exception) }
}

#[cfg(test)]
mod tests {
    use super::super::in_words;
    use super::*;

    fn route(settings: &ProxySettings, address: &str) -> String {
        in_words(settings.proxy(&address.parse().unwrap()))
    }

    #[test]
    fn every_form_of_the_setting_is_understood() {
        const NO_SOCKS: &str = "the proxy socks4://one:1080 of Windows: SOCKS is not supported";
        let cases = [
            ("proxy:8080", "Http proxy:8080", "Http proxy:8080"),
            ("http=first:1;https=second:2", "Http first:1", "Http second:2"),
            ("http=first:1", "Http first:1", "directly"),
            ("http=first:1;", "Http first:1", "directly"),
            ("http://127.0.0.1:2080", "Http 127.0.0.1:2080", "Http 127.0.0.1:2080"),
            ("https=http://second:2", "directly", "Http second:2"),
            ("ftp=other:3", "directly", "directly"),
            ("socks=one:1080", NO_SOCKS, NO_SOCKS),
            ("socks=socks://one:1080", NO_SOCKS, NO_SOCKS),
            ("http=first:1;socks=one:1080", "Http first:1", NO_SOCKS),
            ("", "directly", "directly"),
            ("http=;https=second:2", "directly", "Http second:2"),
        ];
        for (servers, http, https) in cases {
            let settings = ProxySettings::parse(servers, "");
            assert_eq!(route(&settings, "http://example.com/"), http, "{servers}");
            assert_eq!(route(&settings, "https://example.com/"), https, "{servers}");
        }
        let impossible = ProxySettings::parse("http://", "");
        assert!(route(&impossible, "http://example.com/").starts_with("the proxy http:// of Windows: "));
    }

    #[test]
    fn exceptions_are_asked_directly() {
        let settings = ProxySettings::parse("proxy:8080", "*.example.com; 192.168.*;LOCALHOST;a*b*c;<local>");
        let direct = [
            "www.example.com",
            "WWW.Example.com:80",
            "192.168.1.1",
            "localhost",
            "a.b.c",
            "axbxxc.b.c",
            "intranet",
            "[::1]",
        ];
        for host in direct {
            assert_eq!(route(&settings, &format!("http://{host}/")), "directly", "{host}");
        }
        for host in ["example.com", "10.192.168.1", "a.b", "www.example.com.org"] {
            assert_eq!(route(&settings, &format!("http://{host}/")), "Http proxy:8080", "{host}");
        }
        let without_exceptions = ProxySettings::parse("proxy:8080", "");
        assert_eq!(route(&without_exceptions, "http://intranet/"), "Http proxy:8080");
    }
}
