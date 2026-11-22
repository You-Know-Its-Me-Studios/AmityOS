//! The Editor and the shell, over the session bus: the Editor tells the shell which
//! documents have unsaved changes (`org.amityos.Shell.Unsaved` and `Saved`), so that the
//! power dialog lists them (design screenshot 14), and saves one when the shell asks
//! (`org.amityos.Document.Save`, served at `/org/amityos/Document`).

use std::sync::{Arc, Mutex};

use iced::futures::{
    channel::{mpsc, oneshot},
    SinkExt, Stream, StreamExt,
};
use zbus::interface;

/// The Editor's desktop entry and window id.
pub const APP_ID: &str = "org.amityos.Editor";
const SHELL_NAME: &str = "org.amityos.Shell";
const SHELL_PATH: &str = "/org/amityos/Shell";
const DOCUMENT_PATH: &str = "/org/amityos/Document";

/// What comes from the session bus.
#[derive(Clone, Debug)]
pub enum Event {
    /// The Editor is on the bus.
    Ready(zbus::Connection),
    /// The shell asks for a document to be saved; the answer says whether it was.
    Save(String, Answer),
}

/// The answer to a request to save, sent once.
#[derive(Clone)]
pub struct Answer(Arc<Mutex<Option<oneshot::Sender<bool>>>>);

impl Answer {
    pub fn send(&self, saved: bool) {
        if let Some(sender) = self.0.lock().ok().and_then(|mut sender| sender.take()) {
            let _ = sender.send(saved);
        }
    }
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Answer")
    }
}

struct DocumentService {
    events: mpsc::UnboundedSender<Event>,
}

#[interface(name = "org.amityos.Document")]
impl DocumentService {
    /// Saves the document of that name; true when it was saved (or had nothing unsaved).
    #[zbus(name = "Save")]
    async fn save(&self, document: String) -> bool {
        let (sender, receiver) = oneshot::channel();
        let answer = Answer(Arc::new(Mutex::new(Some(sender))));
        if self.events.unbounded_send(Event::Save(document, answer)).is_err() {
            return false;
        }
        receiver.await.unwrap_or(false)
    }
}

/// The Editor's connection to the session bus and what it is asked. Without a bus
/// nothing comes.
pub fn events() -> impl Stream<Item = Event> {
    iced::stream::channel(16, |mut output: mpsc::Sender<Event>| async move {
        let (sender, mut receiver) = mpsc::unbounded();
        let connection = async {
            zbus::connection::Builder::session()?
                .serve_at(DOCUMENT_PATH, DocumentService { events: sender })?
                .build()
                .await
        }
        .await;
        let Ok(connection) = connection else {
            return iced::futures::future::pending().await;
        };
        let _ = output.send(Event::Ready(connection)).await;
        while let Some(event) = receiver.next().await {
            let _ = output.send(event).await;
        }
    })
}

/// Tells the shell that `document` has changes that are not saved.
pub async fn unsaved(connection: zbus::Connection, document: String) {
    let _ = connection
        .call_method(
            Some(SHELL_NAME),
            SHELL_PATH,
            Some(SHELL_NAME),
            "Unsaved",
            &(APP_ID, document.as_str()),
        )
        .await;
}

/// Tells the shell that `document` has nothing unsaved any more.
pub async fn saved(connection: zbus::Connection, document: String) {
    let _ = connection
        .call_method(
            Some(SHELL_NAME),
            SHELL_PATH,
            Some(SHELL_NAME),
            "Saved",
            &(document.as_str(),),
        )
        .await;
}
