//! Amity's link to Amity Cloud (decision 0006).
//!
//! Amity runs in the cloud, and Amity Cloud does not exist yet. Until it does, a
//! stand-in answers in its place (owner ruling of 2026-11-21): [`StandIn`]. It lets the
//! parts of AmityOS that talk to Amity work from end to end, and it says what it is: it
//! names itself in everything it returns, understands nothing, and claims none of
//! Amity's abilities.
//!
//! [`Provider`] is what AmityOS asks of Amity Cloud. It is AmityOS's own interface, not
//! the service's protocol: the address, the protocol and the sign-in of Amity Cloud are
//! not defined, and nothing here invents them. When the service exists, a second
//! provider speaks to it behind the same questions.
//!
//! Not built yet: the daemon itself, its D-Bus and socket APIs and the permission model
//! of decision 0006. Until then callers use the provider directly, through
//! [`provider`].

use std::{fmt, path::PathBuf, time::Duration};

/// Who answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Amity Cloud itself. Nothing returns this yet.
    Cloud,
    /// The stand-in of this crate.
    StandIn,
}

/// Whether Amity can be reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Connected,
    /// The computer has no way to the service (design screenshot 15).
    Offline,
    /// Nobody is signed in.
    SignedOut,
}

/// The account that is signed in to Amity Cloud.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub user: String,
    pub plan: String,
}

/// What the interface shows about the link: Settings > Amity, Settings > About, the
/// taskbar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub source: Source,
    pub link: Link,
    /// `None` when nobody is signed in. The stand-in has no accounts.
    pub account: Option<Account>,
    /// The name of the model that answers; `None` when there is none.
    pub model: Option<String>,
    /// How long the last answer took.
    pub response_time: Option<Duration>,
    /// The use of the service in this month, in the service's own words.
    pub usage: Option<String>,
}

/// A request to Amity: the user's words, and what they are about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub text: String,
    /// The kind of workspace the user chose for it, if any ("Web app").
    pub workspace: Option<String>,
    /// The folder it is about.
    pub folder: Option<PathBuf>,
}

impl Request {
    pub fn new(text: impl Into<String>) -> Request {
        Request {
            text: text.into(),
            ..Request::default()
        }
    }
}

/// An answer to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub source: Source,
    pub text: String,
}

/// Why a request was not answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// There is nothing in the request.
    EmptyRequest,
    Offline,
    SignedOut,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Error::EmptyRequest => "There is nothing to send.",
            Error::Offline => "Amity Cloud cannot be reached.",
            Error::SignedOut => "Nobody is signed in to Amity Cloud.",
        })
    }
}

impl std::error::Error for Error {}

/// What AmityOS asks of Amity Cloud.
pub trait Provider: Send + Sync {
    fn status(&self) -> Status;

    /// Sends a request and returns the answer.
    fn ask(&self, request: &Request) -> Result<Reply, Error>;
}

/// The stand-in for Amity Cloud.
///
/// It is connected unless it is told to act otherwise, has no accounts and no model,
/// and answers every request with one sentence that says what it is and repeats the
/// request. Acting offline or signed out is for building and checking the screens
/// that show those states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandIn {
    link: Link,
}

impl StandIn {
    /// The environment variable that makes the stand-in act offline (`offline`) or
    /// signed out (`signed-out`).
    pub const ENV: &'static str = "AMITY_CLOUD_STAND_IN";

    /// How much of a request an answer repeats, in characters.
    const ECHO: usize = 200;

    pub fn new(link: Link) -> StandIn {
        StandIn { link }
    }

    /// The stand-in as [`StandIn::ENV`] asks for it.
    pub fn from_environment() -> StandIn {
        StandIn::new(link_named(std::env::var(Self::ENV).ok().as_deref()))
    }
}

/// The state a value of [`StandIn::ENV`] names. Anything else is the usual state.
fn link_named(value: Option<&str>) -> Link {
    match value.map(str::trim) {
        Some("offline") => Link::Offline,
        Some("signed-out") => Link::SignedOut,
        _ => Link::Connected,
    }
}

impl Provider for StandIn {
    fn status(&self) -> Status {
        Status {
            source: Source::StandIn,
            link: self.link,
            account: None,
            model: None,
            response_time: None,
            usage: None,
        }
    }

    fn ask(&self, request: &Request) -> Result<Reply, Error> {
        // The stand-in does nothing with what a request is about.
        let request = request.text.trim();
        if request.is_empty() {
            return Err(Error::EmptyRequest);
        }
        match self.link {
            Link::Offline => return Err(Error::Offline),
            Link::SignedOut => return Err(Error::SignedOut),
            Link::Connected => {}
        }
        let mut repeated: String = request.chars().take(Self::ECHO).collect();
        if request.chars().count() > Self::ECHO {
            repeated.push('…');
        }
        Ok(Reply {
            source: Source::StandIn,
            text: format!(
                "Amity Cloud is not available yet. This is its stand-in: it does not understand requests and \
                 does nothing with them. You asked: “{repeated}”"
            ),
        })
    }
}

/// The provider this build of AmityOS has: the stand-in, as there is no Amity Cloud.
pub fn provider() -> Box<dyn Provider> {
    Box::new(StandIn::from_environment())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stand_in_says_what_it_is() {
        let status = StandIn::new(Link::Connected).status();
        assert_eq!(status.source, Source::StandIn);
        assert_eq!(status.link, Link::Connected);
        // Nothing of the real service is made up: no account, model, timing or usage.
        assert_eq!(
            (status.account, status.model, status.response_time, status.usage),
            (None, None, None, None)
        );

        let reply = StandIn::new(Link::Connected)
            .ask(&Request::new("  Scaffold a Godot 2D platformer  "))
            .unwrap();
        assert_eq!(reply.source, Source::StandIn);
        assert!(reply.text.contains("stand-in") && reply.text.contains("not available yet"));
        assert!(reply.text.ends_with("“Scaffold a Godot 2D platformer”"));
    }

    #[test]
    fn a_long_request_is_repeated_in_part() {
        let long = "word ".repeat(100);
        let reply = StandIn::new(Link::Connected).ask(&Request::new(long)).unwrap();
        let repeated = reply.text.split('“').nth(1).unwrap();
        assert_eq!(
            repeated.chars().count(),
            StandIn::ECHO + 2,
            "200 characters, an ellipsis and the quote"
        );
        assert!(repeated.ends_with("…”"));
    }

    #[test]
    fn requests_fail_as_they_would_without_the_service() {
        let ask = |link, text: &str| StandIn::new(link).ask(&Request::new(text));
        assert_eq!(ask(Link::Connected, "   "), Err(Error::EmptyRequest));
        assert_eq!(ask(Link::Offline, "hello"), Err(Error::Offline));
        assert_eq!(ask(Link::SignedOut, "hello"), Err(Error::SignedOut));
        assert_eq!(StandIn::new(Link::Offline).status().link, Link::Offline);
        assert_eq!(Error::Offline.to_string(), "Amity Cloud cannot be reached.");
    }

    #[test]
    fn the_environment_names_the_state_to_act() {
        assert_eq!(link_named(None), Link::Connected);
        assert_eq!(link_named(Some("offline")), Link::Offline);
        assert_eq!(link_named(Some(" signed-out ")), Link::SignedOut);
        assert_eq!(link_named(Some("anything else")), Link::Connected);
        assert_eq!(provider().status().source, Source::StandIn);
    }
}
