//! The desktop portal for AmityOS's applications: asking which file to open or where to
//! save one (design screenshot 21). Through `org.freedesktop.portal.FileChooser` when the
//! portal runs, else straight to the shell's own chooser
//! (`org.freedesktop.impl.portal.FileChooser`), which answers the same way.

use futures_util::StreamExt;

/// What the file chooser is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choose {
    /// Files to open, starting in a folder.
    Open { folder: Option<std::path::PathBuf> },
    /// Where to save a document, its name suggested.
    SaveAs {
        name: String,
        folder: Option<std::path::PathBuf>,
    },
}

const PORTAL_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.portal.FileChooser";
/// AmityOS's file chooser itself (the shell), asked when no portal runs.
const AMITY_CHOOSER: &str = "org.freedesktop.impl.portal.desktop.amity";
const AMITY_INTERFACE: &str = "org.freedesktop.impl.portal.FileChooser";

/// A path as the portal takes it: its bytes and a zero.
fn path_bytes(path: &std::path::Path) -> Vec<u8> {
    let mut bytes = path.as_os_str().as_encoded_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// A `file://` address back to a path.
fn path_of(uri: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut path = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
            path.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            path.push(bytes[index]);
            index += 1;
        }
    }
    Some(std::path::PathBuf::from(std::ffi::OsString::from_vec(path)))
}

/// The kinds of file an application offers: their names and their patterns (0 a glob,
/// 1 a MIME type), as the portal takes them (`a(sa(us))`).
pub type Filters = Vec<(String, Vec<(u32, String)>)>;

/// Asks which file to open or where to save: through the desktop portal when it runs,
/// else AmityOS's chooser directly. `app_id` is the application's, `current` the index of
/// the kind of file chosen first. `None` when the user cancelled.
pub async fn choose(
    connection: zbus::Connection,
    app_id: &str,
    what: Choose,
    filters: Filters,
    current: Option<usize>,
) -> Result<Option<Vec<std::path::PathBuf>>, String> {
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};
    let value = |value: Value<'_>| OwnedValue::try_from(value).map_err(|error| error.to_string());
    let mut options: HashMap<&str, OwnedValue> = HashMap::new();
    if let Some(chosen) = current.and_then(|index| filters.get(index)).cloned() {
        options.insert("current_filter", value(Value::from(chosen))?);
    }
    if !filters.is_empty() {
        options.insert("filters", value(Value::from(filters))?);
    }
    let (method, title) = match &what {
        Choose::Open { folder } => {
            if let Some(folder) = folder {
                options.insert("current_folder", value(Value::from(path_bytes(folder)))?);
            }
            ("OpenFile", "Open")
        }
        Choose::SaveAs { name, folder } => {
            options.insert("current_name", value(Value::from(name.as_str()))?);
            if let Some(folder) = folder {
                options.insert("current_folder", value(Value::from(path_bytes(folder)))?);
            }
            ("SaveFile", "Save as")
        }
    };
    let portal = zbus::fdo::DBusProxy::new(&connection)
        .await
        .map_err(|error| error.to_string())?
        .name_has_owner(zbus::names::BusName::try_from(PORTAL_NAME).map_err(|error| error.to_string())?)
        .await
        .unwrap_or(false);
    let (code, results): (u32, HashMap<String, OwnedValue>) = if portal {
        // The portal answers with a request whose Response signal brings the result: the
        // signal is listened for before the call.
        let token = format!("amity_{}", std::process::id());
        options.insert("handle_token", value(Value::from(token.as_str()))?);
        let sender = connection
            .unique_name()
            .map(|name| name.trim_start_matches(':').replace('.', "_"))
            .unwrap_or_default();
        let path = format!("{PORTAL_PATH}/request/{sender}/{token}");
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .map_err(|error| error.to_string())?
            .member("Response")
            .map_err(|error| error.to_string())?
            .path(path.as_str())
            .map_err(|error| error.to_string())?
            .build();
        let mut responses = zbus::MessageStream::for_match_rule(rule, &connection, Some(1))
            .await
            .map_err(|error| error.to_string())?;
        connection
            .call_method(
                Some(PORTAL_NAME),
                PORTAL_PATH,
                Some(CHOOSER),
                method,
                &("", title, options),
            )
            .await
            .map_err(|error| error.to_string())?;
        let message = responses
            .next()
            .await
            .ok_or("The portal did not answer.")?
            .map_err(|error| error.to_string())?;
        message.body().deserialize().map_err(|error| error.to_string())?
    } else {
        let handle = zbus::zvariant::ObjectPath::try_from(format!(
            "{PORTAL_PATH}/request/amity/{}",
            std::process::id()
        ))
        .map_err(|error| error.to_string())?;
        let reply = connection
            .call_method(
                Some(AMITY_CHOOSER),
                PORTAL_PATH,
                Some(AMITY_INTERFACE),
                method,
                &(handle, app_id, "", title, options),
            )
            .await
            .map_err(|error| error.to_string())?;
        reply.body().deserialize().map_err(|error| error.to_string())?
    };
    match code {
        0 => {
            let uris: Vec<String> = results
                .get("uris")
                .and_then(|uris| uris.try_clone().ok())
                .and_then(|uris| Vec::<String>::try_from(uris).ok())
                .unwrap_or_default();
            Ok(Some(uris.iter().filter_map(|uri| path_of(uri)).collect()))
        }
        1 => Ok(None),
        _ => Err("The file chooser could not be shown.".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_become_paths() {
        assert_eq!(
            path_of("file:///home/a/My%20notes/%C3%BCn.md"),
            Some(std::path::PathBuf::from("/home/a/My notes/ün.md"))
        );
        assert_eq!(path_of("https://example.org/a"), None);
        assert_eq!(path_bytes(std::path::Path::new("/a")), b"/a\0".to_vec());
    }
}
