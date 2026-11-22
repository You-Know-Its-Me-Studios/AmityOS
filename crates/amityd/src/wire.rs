//! The daemon's local socket (decision 0006): `$XDG_RUNTIME_DIR/amityd.sock`, one JSON
//! object a line each way, version 1. The same messages are the D-Bus API's arguments
//! (`org.amityos.Amity1`, see the daemon).
//!
//! ```text
//! {"v":1,"op":"status"}                          -> {"v":1,"ok":true,"status":{…}}
//! {"v":1,"op":"ask","request":{…}}               -> {"v":1,"ok":true,"reply":{…}}
//! {"v":1,"op":"explain","target":{"task":3}}     -> {"v":1,"ok":true,"reply":{…}}
//! anything that fails                            -> {"v":1,"ok":false,"error":"offline","message":"…"}
//! ```

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::{explain::Target, Error, Provider, Reply, Request, Status};

/// The version of the messages.
pub const VERSION: u32 = 1;
/// Set, callers talk to the provider themselves even when the daemon runs (the daemon
/// sets it for itself).
pub const DIRECT_ENV: &str = "AMITYD_DIRECT";

/// `$XDG_RUNTIME_DIR/amityd.sock`.
pub fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join("amityd.sock"))
}

/// What a caller asks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Question {
    Status,
    Ask {
        request: Request,
    },
    Explain {
        target: Target,
        #[serde(default)]
        folder: Option<PathBuf>,
    },
}

#[derive(Serialize, Deserialize)]
struct Envelope<T> {
    v: u32,
    #[serde(flatten)]
    body: T,
}

/// The daemon's answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Error>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Answer {
    fn of(result: Result<Reply, Error>) -> Answer {
        match result {
            Ok(reply) => Answer {
                ok: true,
                status: None,
                reply: Some(reply),
                error: None,
                message: None,
            },
            Err(error) => Answer {
                ok: false,
                status: None,
                reply: None,
                error: Some(error),
                message: Some(error.to_string()),
            },
        }
    }

    fn refused(message: String) -> Answer {
        Answer {
            ok: false,
            status: None,
            reply: None,
            error: None,
            message: Some(message),
        }
    }
}

/// Answers one line of a caller with `provider`: what the daemon does for each.
pub fn answer_line(line: &str, provider: &dyn Provider) -> String {
    let answer = match serde_json::from_str::<Envelope<Question>>(line) {
        Ok(envelope) if envelope.v == VERSION => match envelope.body {
            Question::Status => Answer {
                ok: true,
                status: Some(provider.status()),
                reply: None,
                error: None,
                message: None,
            },
            Question::Ask { request } => Answer::of(provider.ask(&request)),
            Question::Explain { target, folder } => {
                let mut request = Request::new(crate::explain::request_text(&target));
                request.folder = folder;
                Answer::of(provider.ask(&request))
            }
        },
        Ok(envelope) => Answer::refused(format!(
            "version {} is not spoken here (version {VERSION})",
            envelope.v
        )),
        Err(error) => Answer::refused(format!("not understood: {error}")),
    };
    serde_json::to_string(&Envelope {
        v: VERSION,
        body: answer,
    })
    .unwrap_or_default()
}

/// Asks the daemon one question.
pub fn call(path: &std::path::Path, question: &Question) -> std::io::Result<Answer> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(180)))?;
    let line = serde_json::to_string(&Envelope {
        v: VERSION,
        body: question,
    })?;
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    let envelope: Envelope<Answer> = serde_json::from_str(&answer).map_err(std::io::Error::other)?;
    Ok(envelope.body)
}

/// A provider that is the daemon: when it cannot be reached, the provider itself answers.
pub struct ThroughDaemon {
    pub path: PathBuf,
}

impl Provider for ThroughDaemon {
    fn status(&self) -> Status {
        match call(&self.path, &Question::Status) {
            Ok(Answer {
                status: Some(status), ..
            }) => status,
            _ => crate::direct_provider().status(),
        }
    }

    fn ask(&self, request: &Request) -> Result<Reply, Error> {
        match call(
            &self.path,
            &Question::Ask {
                request: request.clone(),
            },
        ) {
            Ok(Answer {
                reply: Some(reply), ..
            }) => Ok(reply),
            Ok(Answer {
                error: Some(error), ..
            }) => Err(error),
            _ => crate::direct_provider().ask(request),
        }
    }
}

/// Asks Amity to explain `target` (through the daemon when it runs).
pub fn explain(target: &Target, folder: Option<PathBuf>) -> Result<Reply, Error> {
    if let Some(path) = socket_path().filter(|path| path.exists()) {
        if let Ok(answer) = call(
            &path,
            &Question::Explain {
                target: target.clone(),
                folder: folder.clone(),
            },
        ) {
            if let Some(reply) = answer.reply {
                return Ok(reply);
            }
            if let Some(error) = answer.error {
                return Err(error);
            }
        }
    }
    let mut request = Request::new(crate::explain::request_text(target));
    request.folder = folder;
    crate::direct_provider().ask(&request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Link, StandIn};

    #[test]
    fn lines_are_answered_as_the_protocol_says() {
        let provider = StandIn::new(Link::Connected);
        let status: serde_json::Value =
            serde_json::from_str(&answer_line(r#"{"v":1,"op":"status"}"#, &provider)).unwrap();
        assert_eq!(status["v"], 1);
        assert_eq!(status["status"]["source"], "stand_in");
        let asked: serde_json::Value = serde_json::from_str(&answer_line(
            r#"{"v":1,"op":"ask","request":{"text":"hello"}}"#,
            &provider,
        ))
        .unwrap();
        assert!(asked["ok"].as_bool().unwrap() && asked["reply"]["text"].as_str().unwrap().contains("hello"));
        let offline = StandIn::new(Link::Offline);
        let refused: serde_json::Value = serde_json::from_str(&answer_line(
            r#"{"v":1,"op":"ask","request":{"text":"hello"}}"#,
            &offline,
        ))
        .unwrap();
        assert_eq!(
            (refused["ok"].as_bool(), refused["error"].as_str()),
            (Some(false), Some("offline"))
        );
        let old: serde_json::Value =
            serde_json::from_str(&answer_line(r#"{"v":2,"op":"status"}"#, &provider)).unwrap();
        assert!(old["message"].as_str().unwrap().contains("version 2"));
        let explained: serde_json::Value = serde_json::from_str(&answer_line(
            r#"{"v":1,"op":"explain","target":{"text":"error: x"}}"#,
            &provider,
        ))
        .unwrap();
        assert!(explained["reply"]["text"].as_str().unwrap().contains("error: x"));
    }
}
