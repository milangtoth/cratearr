//! Which image hosts Cratearr loads from. The browser only ever sees
//! `/imageproxy?url=…`, so listeners' addresses stay private and images keep
//! working when a provider is down.

use reqwest::Url;

const HOSTS: [&str; 1] = ["images.lidarr.audio"];
/// The CDNs of Deezer and Apple use numbered hosts.
const DOMAINS: [&str; 2] = [".dzcdn.net", ".mzstatic.com"];

/// `None` unless the image comes from a provider, so the proxy cannot be used
/// to reach other servers.
pub fn allowed(url: &str) -> Option<Url> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?;
    let known = HOSTS.contains(&host) || DOMAINS.iter().any(|domain| host.ends_with(domain));
    let plain = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    (known && plain).then_some(url)
}

/// The path the browser loads this image from.
pub(crate) fn proxied(url: &str) -> Option<String> {
    let url = allowed(url)?;
    // A query parameter, because proxies such as nginx merge the double slashes
    // that Lidarr's image addresses have in their path.
    let path = Url::parse_with_params("http://x/imageproxy", [("url", url.as_str())]).ok()?;
    Some(format!("{}?{}", path.path(), path.query()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loads_from_the_providers() {
        assert_eq!(
            proxied("https://images.lidarr.audio/cache/https://assets.fanart.tv/a.jpg").unwrap(),
            "/imageproxy?url=https%3A%2F%2Fimages.lidarr.audio%2Fcache%2Fhttps%3A%2F%2Fassets.fanart.tv%2Fa.jpg"
        );
        assert!(allowed("https://cdn-images.dzcdn.net/images/cover/x/500x500.jpg").is_some());
        for url in [
            "http://cdn-images.dzcdn.net/a.jpg",
            "https://cdn-images.dzcdn.net:8443/a.jpg",
            "https://user@cdn-images.dzcdn.net/a.jpg",
            "https://dzcdn.net.example.com/a.jpg",
            "https://evildzcdn.net/a.jpg",
            "https://127.0.0.1/a.jpg",
            "https://musicbrainz.org/a.jpg",
            "file:///etc/passwd",
        ] {
            assert!(allowed(url).is_none(), "{url}");
        }
    }
}
