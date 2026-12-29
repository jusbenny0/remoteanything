//! What strangers can make the agent log. Alone in this file, because the
//! log is captured for the whole program.

use std::sync::{Arc, Mutex};

use futures_util::SinkExt;
use remoteanything_client::{Client, Refused};
use remoteanything_daemon::config::Config;
use remoteanything_daemon::{app::App, files::Dirs, input::InputHandle, server};
use remoteanything_protocol::message::ErrorCode;
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Journal {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn strangers_cannot_write_into_the_journal() {
    let journal = Journal::default();
    let writer = journal.clone();
    tracing_subscriber::fmt().with_ansi(false).with_writer(move || writer.clone()).init();
    let dir = tempfile::tempdir().unwrap();
    let dirs = Dirs::new(Some(dir.path())).unwrap();
    let no_input = InputHandle::start(Box::new(|| Err("none".into())));
    let app = Arc::new(App::new(&dirs, Config::default(), no_input).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(server::accept(app, listener));

    let mut c = Client::connect(&address, None).await.unwrap();
    let evil = format!(r#"{{"type":"x\nFAKE \u001b[2J\u202e{}"}}"#, "y".repeat(5000));
    c.socket.send(Message::text(evil)).await.unwrap();
    let refused = c.receive().await.unwrap_err().downcast::<Refused>().unwrap();
    assert_eq!(refused.code, ErrorCode::BadRequest);

    let text = String::from_utf8(journal.0.lock().unwrap().clone()).unwrap();
    let line = text.lines().find(|l| l.contains("127.0.0.1: ")).expect("the refusal is logged");
    assert!(line.contains(r"x\u{a}FAKE") && line.chars().count() < 400, "{line}");
    assert!(!text.chars().any(|c| c != '\n' && c.is_control()) && !text.contains('\u{202e}'), "{text:?}");
}
