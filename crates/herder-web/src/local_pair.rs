//! Signing in from the herder-ck launcher: `herder open` opens the web app at
//! `#pair=CODE&fp=FINGERPRINT&addr=ws://127.0.0.1:7448`, a one-time code the daemon minted for
//! the window opened on its own machine. The app pairs with it once, unless it is signed in to
//! that machine already, and takes the code out of the address either way.

/// A one-time pairing the address carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalPairing {
    pub code: String,
    pub fingerprint: String,
    pub address: String,
}

/// The pairing in an address's fragment (`#pair=…&fp=…&addr=…`, with or without the `#`), if
/// it names all three, the address being a loopback `ws://` one.
pub fn read(fragment: &str) -> Option<LocalPairing> {
    let fragment = fragment.strip_prefix('#').unwrap_or(fragment);
    let mut code = None;
    let mut fingerprint = None;
    let mut address = None;
    for part in fragment.split('&') {
        let (key, value) = part.split_once('=')?;
        let value = value.trim();
        match key {
            "pair" if !value.is_empty() => code = Some(value.to_owned()),
            "fp" if value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit()) => {
                fingerprint = Some(value.to_ascii_lowercase());
            }
            "addr" => {
                let host = value.strip_prefix("ws://")?;
                let loopback = ["127.0.0.1:", "localhost:", "[::1]:"].iter().any(|p| host.starts_with(p));
                if loopback {
                    address = Some(value.to_owned());
                }
            }
            _ => {}
        }
    }
    Some(LocalPairing {
        code: code?,
        fingerprint: fingerprint?,
        address: address?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FP: &str = "5cdf6cf49545a65732f037a1160552d4103a49bf6a5d3e0b50f0c453b33e7d2a";

    #[test]
    fn reads_the_launchers_pairing() {
        let pairing = read(&format!("#pair=ABCDE-FGHIJ&fp={FP}&addr=ws://127.0.0.1:7448")).unwrap();
        assert_eq!(pairing.code, "ABCDE-FGHIJ");
        assert_eq!(pairing.fingerprint, FP);
        assert_eq!(pairing.address, "ws://127.0.0.1:7448");
    }

    #[test]
    fn refuses_what_is_not_one() {
        assert_eq!(read(""), None);
        assert_eq!(read("#board"), None);
        assert_eq!(read(&format!("#pair=X&fp={FP}")), None);
        assert_eq!(read("#pair=X&fp=abc&addr=ws://127.0.0.1:7448"), None);
        assert_eq!(read(&format!("#pair=X&fp={FP}&addr=ws://example.com:7448")), None);
        assert_eq!(read(&format!("#pair=X&fp={FP}&addr=wss://127.0.0.1:7448")), None);
    }
}
