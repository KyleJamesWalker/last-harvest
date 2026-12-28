//! The door a local agent reads and redraws the open sprite through, on 127.0.0.1 at `SPRITE_EDITOR_REMOTE`'s
//! port. Requests wait here for the window's next frame, which answers them on the main thread.

use std::io::Read;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use tiny_http::{Header, Response, Server};

pub type Reply = (u16, &'static str, Vec<u8>, Option<String>);

/// As large as a pack may be unpacked.
const MAX_BODY: u64 = 128 << 20;

pub struct Call {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
    pub reply: Sender<Reply>,
}

fn refuse(status: u16, why: &str) -> Reply {
    (
        status,
        "text/plain; charset=utf-8",
        why.as_bytes().to_vec(),
        None,
    )
}

/// How long the editor may take over a call: a large pack takes a while.
fn patience(path: &str) -> Duration {
    let files = path.starts_with("/import") || path.starts_with("/export");
    Duration::from_secs(if files { 60 } else { 10 })
}

/// The request's body, whole or not at all.
fn body(req: &mut tiny_http::Request) -> Result<Vec<u8>, Reply> {
    let too_big = || refuse(413, &format!("at most {} MB", MAX_BODY >> 20));
    let declared = req.body_length();
    if declared.is_some_and(|n| n as u64 > MAX_BODY) {
        return Err(too_big());
    }
    let mut body = Vec::new();
    let read = req.as_reader().take(MAX_BODY + 1).read_to_end(&mut body);
    if body.len() as u64 > MAX_BODY {
        Err(too_big())
    } else if read.is_err() || declared.is_some_and(|n| n != body.len()) {
        Err(refuse(400, "the body was cut short"))
    } else {
        Ok(body)
    }
}

/// Whether a request came from a local program rather than a web page: browsers send Origin on writes, and a
/// rebound DNS name shows in Host.
fn local(req: &tiny_http::Request, port: u16) -> bool {
    let header = |name: &'static str| {
        req.headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str().to_string())
    };
    let host_ok = header("Host")
        .is_none_or(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    host_ok && header("Origin").is_none()
}

pub fn listen(port: u16) -> Result<Receiver<Call>, String> {
    let server =
        Server::http(("127.0.0.1", port)).map_err(|e| format!("remote port {port}: {e}"))?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for mut req in server.incoming_requests() {
            let (status, kind, bytes, file) = if !local(&req, port) {
                refuse(403, "only local programs may drive the editor")
            } else {
                match body(&mut req) {
                    Err(refused) => refused,
                    Ok(body) => {
                        let (reply, wait) = mpsc::channel();
                        let call = Call {
                            method: req.method().as_str().to_string(),
                            path: req.url().to_string(),
                            body,
                            reply,
                        };
                        let patience = patience(&call.path);
                        if tx.send(call).is_err() {
                            break;
                        }
                        wait.recv_timeout(patience)
                            .unwrap_or_else(|_| refuse(503, "the editor didn't answer"))
                    }
                }
            };
            let kind = Header::from_bytes("Content-Type", kind).expect("a static content type");
            let mut response = Response::from_data(bytes)
                .with_status_code(status)
                .with_header(kind);
            if let Some(file) = file {
                let named = format!("attachment; filename=\"{file}\"");
                if let Ok(h) = Header::from_bytes("Content-Disposition", named) {
                    response.add_header(h);
                }
            }
            let _ = req.respond(response);
        }
    });
    Ok(rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};

    fn ask(port: u16, head: &str, body: &[u8]) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            s,
            "{head}\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        s.write_all(body).unwrap();
        s.shutdown(std::net::Shutdown::Write).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn a_body_comes_whole_or_not_at_all_and_a_file_goes_out_by_name() {
        let free = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let calls = listen(port).unwrap();
        std::thread::spawn(move || {
            for call in calls {
                let size = call.body.len().to_string().into_bytes();
                let _ = call
                    .reply
                    .send((200, "text/plain", size, Some("a b.pak".into())));
            }
        });
        let pack = vec![7; 20 << 20];
        let head = |n: u64| format!("POST /import?name=a HTTP/1.1\r\nContent-Length: {n}");
        let got = ask(port, &head(pack.len() as u64), &pack);
        assert!(
            got.starts_with("HTTP/1.1 200") && got.ends_with("20971520"),
            "{got}"
        );
        assert!(
            got.contains("Content-Disposition: attachment; filename=\"a b.pak\""),
            "{got}"
        );
        let got = ask(port, &head(MAX_BODY + 1), b"PK");
        assert!(got.starts_with("HTTP/1.1 413"), "{got}");
        let got = ask(port, &head(5000), b"PK");
        assert!(got.starts_with("HTTP/1.1 400"), "{got}");
        let web = format!("{}\r\nOrigin: http://a.example", head(2));
        assert!(ask(port, &web, b"PK").starts_with("HTTP/1.1 403"));
    }
}
