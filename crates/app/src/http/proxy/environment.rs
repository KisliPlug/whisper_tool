//! The proxies that the environment variables name.

use std::ffi::OsString;

use ureq::Proxy;
use ureq::http::Uri;

use super::{has_form, usable_proxy};

pub(in crate::http) struct ProxyVariables {
    http: Option<String>,
    https: Option<String>,
    /// For addresses whose scheme has no proxy of its own.
    all: Option<String>,
    /// Hosts and domains that are asked directly: in lower case, without a dot at the beginning.
    exceptions: Vec<String>,
}

impl ProxyVariables {
    /// `None` when no variable is set.
    pub(super) fn read(variable: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let value = |name: &str| {
            // An empty variable counts as not set. In lower case it hides the one in upper case all the same.
            let value = variable(name).or_else(|| variable(&name.to_uppercase()))?;
            Some(value.to_string_lossy().into_owned()).filter(|value| !value.is_empty())
        };
        let values = ["http_proxy", "https_proxy", "all_proxy", "no_proxy"].map(value);
        if values.iter().all(Option::is_none) {
            return None;
        }
        let [http, https, all, exceptions] = values;
        let exceptions = exceptions.unwrap_or_default().to_lowercase();
        let names = exceptions.split(',').map(|name| name.trim().trim_start_matches('.'));
        let exceptions = names.filter(|name| !name.is_empty()).map(str::to_owned).collect();
        Some(Self { http, https, all, exceptions })
    }

    pub(super) fn proxy(&self, address: &Uri) -> Result<Option<Proxy>, String> {
        let host = address.host().unwrap_or_default().to_lowercase();
        // An exception may contain a port. Then it is only about this one.
        let with_port = address.port().map_or_else(|| host.clone(), |port| format!("{host}:{port}"));
        if self.exceptions.iter().any(|name| is_exception(name, &host) || is_exception(name, &with_port)) {
            return Ok(None);
        }
        let is_https = address.scheme_str() == Some("https");
        let own = if is_https { ("HTTPS_PROXY", &self.https) } else { ("HTTP_PROXY", &self.http) };
        let proxy = [own, ("ALL_PROXY", &self.all)].into_iter().find_map(|(variable, server)| {
            // The address may contain a password. So an error names only the variable.
            Some(usable_proxy(server.as_deref()?, &format!("the proxy in the variable {variable}")))
        });
        proxy.transpose()
    }
}

/// A name also stands for everything below this domain.
fn is_exception(name: &str, host: &str) -> bool {
    has_form(host, name) || host.strip_suffix(name).is_some_and(|rest| rest.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::super::in_words;
    use super::*;

    type Variables<'a> = &'a [(&'a str, &'a str)];

    fn route(variables: Variables<'_>, address: &str) -> String {
        let value = |name: &str| {
            let (_, value) = variables.iter().find(|(set, _)| *set == name)?;
            Some(OsString::from(value))
        };
        in_words(ProxyVariables::read(value).unwrap().proxy(&address.parse().unwrap()))
    }

    #[test]
    fn the_variable_of_the_scheme_comes_before_the_common_one() {
        const NO_SOCKS: &str = "the proxy in the variable ALL_PROXY: SOCKS is not supported";
        let cases: [(Variables<'_>, &str, &str); 7] = [
            (&[("https_proxy", "http://one:1"), ("all_proxy", "socks5://two:2")], NO_SOCKS, "Http one:1"),
            (&[("HTTP_PROXY", "one:1"), ("ALL_PROXY", "two:2")], "Http one:1", "Http two:2"),
            (&[("https_proxy", "one:1")], "directly", "Http one:1"),
            (&[("all_proxy", "socks5h://one:1")], NO_SOCKS, NO_SOCKS),
            // Lower case wins, also when it is empty.
            (&[("http_proxy", "one:1"), ("HTTP_PROXY", "two:2")], "Http one:1", "directly"),
            (
                &[("http_proxy", ""), ("HTTP_PROXY", "one:1"), ("all_proxy", "two:2")],
                "Http two:2",
                "Http two:2",
            ),
            (&[("no_proxy", "example.org")], "directly", "directly"),
        ];
        for (variables, http, https) in cases {
            assert_eq!(route(variables, "http://example.com/"), http, "{variables:?}");
            assert_eq!(route(variables, "https://example.com/"), https, "{variables:?}");
        }
    }

    #[test]
    fn without_a_value_nothing_is_set() {
        assert!(ProxyVariables::read(|_| None).is_none());
        assert!(ProxyVariables::read(|_| Some(OsString::new())).is_none());
    }

    #[test]
    fn exceptions_are_asked_directly() {
        let exceptions = "localhost, 127.0.0.1,.corp.example ,Host:81,,[::1],*.lab.example,192.168.*";
        let variables = [("http_proxy", "proxy:8080"), ("no_proxy", exceptions)];
        let direct = [
            "localhost",
            "LOCALHOST:3000",
            "127.0.0.1",
            "corp.example",
            "www.corp.example:8000",
            "host:81",
            "[::1]:5000",
            "www.lab.example",
            "192.168.1.5:3000",
        ];
        for host in direct {
            assert_eq!(route(&variables, &format!("http://{host}/")), "directly", "{host}");
        }
        let through_it = [
            "host",
            "host:82",
            "corp.example.org",
            "mycorp.example",
            "127.0.0.10",
            "lab.example",
            "10.192.168.1",
        ];
        for host in through_it {
            assert_eq!(route(&variables, &format!("http://{host}/")), "Http proxy:8080", "{host}");
        }
        let nothing_goes_through_it = [("http_proxy", "proxy:8080"), ("NO_PROXY", "*")];
        assert_eq!(route(&nothing_goes_through_it, "http://example.com/"), "directly");
    }

    /// The log and the popup show the error.
    #[test]
    fn an_error_does_not_show_a_password() {
        let error = route(&[("https_proxy", "socks5://name:secret@one:1")], "https://example.com/");
        assert_eq!(error, "the proxy in the variable HTTPS_PROXY: SOCKS is not supported");
        let error = route(&[("https_proxy", "ftp://name:secret@one:1")], "https://example.com/");
        assert_eq!(error, "the proxy in the variable HTTPS_PROXY: invalid proxy url");
    }
}
