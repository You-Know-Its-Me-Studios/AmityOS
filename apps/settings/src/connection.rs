//! What Settings > Network & Wi-Fi changes besides NetworkManager's networks (design
//! screenshot 31): the proxy the user's programs go through, the firewall, and VPNs
//! added from a WireGuard configuration.
//!
//! The proxy is a file of the user's session environment, which systemd reads when the
//! session starts: programs started after the next sign-in see it (`http_proxy` and its
//! kin). The firewall is ufw's: its state is in its own configuration, and turning it
//! on or off needs an administrator, asked for by `pkexec`.

use std::{
    fs, io,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The proxy of the user's programs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Proxy {
    #[default]
    None,
    /// Through this server: "proxy.example.org:3128".
    Manual(String),
}

/// The file the proxy is kept in, beside the Developer page's variables.
pub fn proxy_file(home: &Path) -> PathBuf {
    crate::developer::config_home(home).join("environment.d/61-amityos-proxy.conf")
}

/// The proxy a file of [`proxy_file`]'s says.
pub fn parse_proxy(text: &str) -> Proxy {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("http_proxy="))
        .map(|value| {
            value
                .trim()
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_owned()
        })
        .find(|server| !server.is_empty())
        .map_or(Proxy::None, Proxy::Manual)
}

pub fn read_proxy(home: &Path) -> Proxy {
    fs::read_to_string(proxy_file(home))
        .map(|text| parse_proxy(&text))
        .unwrap_or_default()
}

/// Whether `server` names a proxy server: a host name or an address (an IPv6 address
/// in brackets), and a port.
pub fn proxy_problem(server: &str) -> Option<&'static str> {
    let server = server.trim();
    let Some((host, port)) = server.rsplit_once(':') else {
        return Some("Write the server with its port: proxy.example.org:3128.");
    };
    let named = match host.strip_prefix('[').and_then(|inner| inner.strip_suffix(']')) {
        Some(address) => address.parse::<std::net::Ipv6Addr>().is_ok(),
        None => {
            !host.is_empty()
                && host.len() <= 253
                && !host.starts_with(['.', '-'])
                && !host.ends_with(['.', '-'])
                && !host.contains("..")
                && host
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || ".-".contains(character))
        }
    };
    if !named {
        return Some("That is not a server's name or address.");
    }
    let digits =
        !port.is_empty() && port.len() <= 5 && port.chars().all(|character| character.is_ascii_digit());
    match port.parse::<u16>() {
        Ok(port) if digits && port > 0 => None,
        _ => Some("The port is a number from 1 to 65535."),
    }
}

/// The variables a proxy is given to programs with.
pub fn format_proxy(server: &str) -> String {
    let url = format!("http://{}/", server.trim());
    let mut text = String::from(
        "# Written by Settings > Network & Wi-Fi: the proxy of programs started in the session.\n",
    );
    for name in ["http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY"] {
        text.push_str(&format!("{name}={url}\n"));
    }
    for name in ["no_proxy", "NO_PROXY"] {
        text.push_str(&format!("{name}=localhost,127.0.0.1,::1\n"));
    }
    text
}

/// Keeps the proxy: the file is replaced in one step, or removed for no proxy.
pub fn save_proxy(home: &Path, proxy: &Proxy) -> io::Result<()> {
    let path = proxy_file(home);
    match proxy {
        Proxy::None => match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
        Proxy::Manual(server) => {
            if let Some(directory) = path.parent() {
                fs::create_dir_all(directory)?;
            }
            let partial = path.with_extension("conf.partial");
            fs::write(&partial, format_proxy(server))?;
            fs::rename(&partial, &path)
        }
    }
}

/// The firewall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Firewall {
    /// Whether ufw is installed.
    pub installed: bool,
    /// Whether it blocks incoming connections.
    pub enabled: bool,
}

/// Where ufw keeps whether it is on, and its program.
const UFW_CONF: &str = "/etc/ufw/ufw.conf";
const UFW: &str = "/usr/sbin/ufw";

/// Whether ufw's configuration says it is on (`ENABLED=yes`).
pub fn ufw_enabled(conf: &str) -> bool {
    conf.lines().any(|line| {
        let line = line.trim();
        !line.starts_with('#')
            && line
                .strip_prefix("ENABLED=")
                .is_some_and(|value| value.trim().trim_matches('"').eq_ignore_ascii_case("yes"))
    })
}

pub fn read_firewall() -> Firewall {
    Firewall {
        installed: Path::new(UFW).exists(),
        enabled: fs::read_to_string(UFW_CONF).is_ok_and(|conf| ufw_enabled(&conf)),
    }
}

/// What `pkexec` ending with `code` means, in the page's words.
pub fn pkexec_problem(code: Option<i32>, said: &str) -> String {
    match code {
        Some(126) => "Nothing was changed: the administrator's password was not given.".to_owned(),
        Some(127) if said.contains("authentication agent") => {
            "Changing the firewall needs an administrator's password, which cannot be asked for yet."
                .to_owned()
        }
        Some(127) => {
            "Nothing was changed: the password was not accepted, or this account may not change the firewall."
                .to_owned()
        }
        _ => {
            let line = said
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("")
                .trim();
            if line.is_empty() {
                "The firewall could not be changed.".to_owned()
            } else {
                format!("The firewall could not be changed: {line}")
            }
        }
    }
}

/// Turns the firewall on or off, as an administrator.
pub fn switch_firewall(on: bool) -> Result<(), String> {
    let output = Command::new("pkexec")
        .args([UFW, if on { "enable" } else { "disable" }])
        .stdin(Stdio::null())
        .env("LC_ALL", "C")
        .output()
        .map_err(|error| format!("The firewall could not be changed: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(pkexec_problem(
            output.status.code(),
            &String::from_utf8_lossy(&output.stderr),
        ))
    }
}

/// Whether `name` can name a WireGuard connection: NetworkManager names its device
/// after it, and a device's name has 15 characters at most.
pub fn vpn_name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        Some("Give the VPN a name.")
    } else if name.len() > 15 {
        Some("A VPN's name has 15 characters at most.")
    } else if !name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "_=+.-".contains(character))
    {
        Some("A VPN's name has letters, digits and _ = + . - only.")
    } else {
        None
    }
}

/// Whether `text` looks like a WireGuard configuration: an interface with a private key
/// and at least one peer.
pub fn wireguard_problem(text: &str) -> Option<&'static str> {
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.trim().to_ascii_lowercase())
        .collect();
    let has = |what: &str| lines.iter().any(|line| line.starts_with(what));
    if !has("[interface]") || !has("privatekey") {
        Some("That is not a WireGuard configuration: it has no [Interface] with a PrivateKey.")
    } else if !has("[peer]") {
        Some("The configuration has no [Peer].")
    } else {
        None
    }
}

/// Adds a VPN from a WireGuard configuration: the text is handed to NetworkManager in a
/// file of the session's runtime folder that only the user can read (it holds a private
/// key), removed as soon as NetworkManager has it.
pub fn add_wireguard(
    tool: &dyn amity_net::Tool,
    name: &str,
    configuration: &str,
    runtime: &Path,
) -> Result<(), String> {
    if let Some(problem) = vpn_name_problem(name).or_else(|| wireguard_problem(configuration)) {
        return Err(problem.to_owned());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let folder = runtime.join(format!("amity-vpn-{}-{stamp}", std::process::id()));
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&folder)
            .map_err(|error| format!("The VPN could not be added: {error}"))?;
    }
    // Removed whatever happens next, also when the worker that runs this dies.
    let guard = Handover(folder.clone());
    let file = folder.join(format!("{name}.conf"));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .and_then(|mut handle| handle.write_all(configuration.as_bytes()))
        .map_err(|error| format!("The VPN could not be added: {error}"))?;
    let path = file.to_string_lossy().into_owned();
    let result = tool
        .run(&["connection", "import", "type", "wireguard", "file", &path])
        .map(drop)
        .map_err(|problem| {
            format!(
                "The VPN could not be added: {}",
                without_secrets(&problem, configuration)
            )
        });
    drop(guard);
    result
}

/// A folder with a file for NetworkManager in it, removed when this is dropped.
struct Handover(PathBuf);

impl Drop for Handover {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What NetworkManager said, without any key of the configuration in it: an error about
/// a key may repeat the key.
fn without_secrets(said: &str, configuration: &str) -> String {
    let mut said = said.to_owned();
    for line in configuration.lines() {
        if let Some((name, value)) = line.split_once('=') {
            let value = value.trim();
            if name.trim().to_ascii_lowercase().ends_with("key") && value.len() >= 8 {
                said = said.replace(value, "…");
            }
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn the_proxy_is_kept_and_read() {
        assert_eq!(parse_proxy(""), Proxy::None);
        let text = format_proxy("proxy.example.org:3128");
        assert!(text.contains("https_proxy=http://proxy.example.org:3128/\n"));
        assert!(text.contains("NO_PROXY=localhost,127.0.0.1,::1\n"));
        assert_eq!(
            parse_proxy(&text),
            Proxy::Manual("proxy.example.org:3128".to_owned())
        );

        let home = std::env::temp_dir().join(format!("amity-proxy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        // The file is below the home's configuration folder whatever the invoker's is.
        let path = proxy_file(&home);
        assert!(path.ends_with("environment.d/61-amityos-proxy.conf"));
        if std::env::var_os("XDG_CONFIG_HOME").is_none() {
            assert!(path.starts_with(&home));
            save_proxy(&home, &Proxy::Manual("10.0.0.1:8080".to_owned())).unwrap();
            assert_eq!(read_proxy(&home), Proxy::Manual("10.0.0.1:8080".to_owned()));
            save_proxy(&home, &Proxy::None).unwrap();
            assert!(!path.exists());
            // No file and no proxy again: nothing to remove is no error.
            save_proxy(&home, &Proxy::None).unwrap();
        }
        let _ = fs::remove_dir_all(&home);

        assert_eq!(proxy_problem("proxy.example.org:3128"), None);
        assert_eq!(proxy_problem("[::1]:8080"), None);
        assert!(proxy_problem("proxy.example.org").is_some());
        assert!(proxy_problem("proxy example:80").is_some());
        assert!(proxy_problem("proxy:0").is_some());
        assert!(proxy_problem("proxy:99999").is_some());
        assert!(proxy_problem("proxy.example.org:+3128").is_some());
        assert!(proxy_problem("a:b:80").is_some());
        assert!(proxy_problem("::1:8080").is_some());
        assert!(proxy_problem("[not an address]:8080").is_some());
        assert!(
            proxy_problem("-:80").is_some()
                && proxy_problem("..:80").is_some()
                && proxy_problem("a.:80").is_some()
        );
    }

    #[test]
    fn the_firewall_as_ufw_has_it() {
        assert!(ufw_enabled("# a comment\nENABLED=yes\nLOGLEVEL=low\n"));
        assert!(ufw_enabled("ENABLED=\"YES\"\n"));
        assert!(!ufw_enabled("ENABLED=no\n"));
        assert!(!ufw_enabled("#ENABLED=yes\n"));
        assert!(!ufw_enabled(""));
        assert!(pkexec_problem(
            Some(127),
            "Error executing command as another user: No authentication agent found."
        )
        .contains("cannot be asked for yet"));
        assert!(pkexec_problem(Some(126), "").contains("not given"));
        assert_eq!(
            pkexec_problem(Some(1), "ERROR: problem running\n"),
            "The firewall could not be changed: ERROR: problem running"
        );
    }

    /// NetworkManager's tool, standing in: it keeps what it was asked and what the file
    /// it was given held while it was asked.
    struct Recorder {
        asked: RefCell<Vec<String>>,
        held: RefCell<Option<(String, u32)>>,
    }

    impl amity_net::Tool for Recorder {
        fn run(&self, arguments: &[&str]) -> Result<String, String> {
            use std::os::unix::fs::PermissionsExt;
            self.asked.borrow_mut().push(arguments.join(" "));
            let file = arguments.last().unwrap();
            let mode = fs::metadata(file).unwrap().permissions().mode() & 0o777;
            *self.held.borrow_mut() = Some((fs::read_to_string(file).unwrap(), mode));
            Ok(String::new())
        }
    }

    #[test]
    fn a_wireguard_vpn_is_handed_over_in_a_private_file() {
        let configuration = "[Interface]\nPrivateKey = abc=\nAddress = 10.8.0.2/32\n\n[Peer]\nPublicKey = def=\nEndpoint = vpn.example.org:51820\nAllowedIPs = 0.0.0.0/0\n";
        let runtime = std::env::temp_dir().join(format!("amity-vpn-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&runtime);
        fs::create_dir_all(&runtime).unwrap();
        let tool = Recorder {
            asked: RefCell::new(Vec::new()),
            held: RefCell::new(None),
        };
        assert_eq!(add_wireguard(&tool, "office", configuration, &runtime), Ok(()));
        let asked = tool.asked.borrow();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].starts_with("connection import type wireguard file "));
        assert!(asked[0].ends_with("/office.conf"));
        assert_eq!(
            tool.held.borrow().clone(),
            Some((configuration.to_owned(), 0o600))
        );
        // Nothing is left behind.
        assert_eq!(fs::read_dir(&runtime).unwrap().count(), 0);

        assert!(add_wireguard(&tool, "a name with spaces", configuration, &runtime).is_err());
        assert!(add_wireguard(&tool, "sixteen-letters!", configuration, &runtime).is_err());
        assert!(add_wireguard(&tool, "office", "[Interface]\nAddress = 1\n", &runtime).is_err());
        assert!(add_wireguard(&tool, "office", "[Interface]\nPrivateKey = a\n", &runtime).is_err());
        assert_eq!(tool.asked.borrow().len(), 1);
        // A key in what NetworkManager says is not passed on.
        assert_eq!(
            without_secrets(
                "invalid key 'abcdefghij='",
                "PrivateKey = abcdefghij=\nAddress = 1"
            ),
            "invalid key '…'"
        );
        let _ = fs::remove_dir_all(&runtime);
    }
}
