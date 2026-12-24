//! The public builds' metrics sink: posts the opt-in batches and crash reports `metrics.rs` queues to the Last Harvest
//! metrics Worker, when the build names one.
//!
//! A build sends nothing unless it was built with `LAST_HARVEST_METRICS_URL`, the Worker's address with no path;
//! `LAST_HARVEST_METRICS_KEY`, if set, goes in each request's `x-metrics-key`. Without the address `collects()` is
//! false, the game never asks the player to share, and nothing is kept. With it, nothing goes out until the player says
//! yes, and Settings > Share stats takes that back.
//!
//! The Worker's API, which this matches field for field: `POST /events` with
//! `{"batch", "release", "platform", "events": [{"name", "fields"}]}` and `POST /crash` with
//! `{"batch", "release", "platform", "report"}`. Any `2xx` is delivered; `400`, `413` and `422` are final, so the batch
//! is dropped rather than offered forever; anything else, or no answer, is offered again.
//!
//! On the desktops, phones and handhelds one background thread posts; in a browser each batch is a `fetch`. Either
//! way the game thread never waits.

use std::collections::HashSet;
use std::fmt::Write as _;

use last_harvest_platform::{Event, Field, Metrics};

/// The Worker this build posts to, if any.
pub const URL: Option<&str> = option_env!("LAST_HARVEST_METRICS_URL");
/// The key the Worker may ask for, if any.
pub const KEY: Option<&str> = option_env!("LAST_HARVEST_METRICS_KEY");

enum Payload {
    Events(Vec<Event>),
    Crash(String),
}

struct Job {
    batch: u64,
    payload: Payload,
}

struct Outcome {
    batch: u64,
    delivered: bool,
}

/// Posts to the Worker at `endpoint` with every batch labelled `platform` (`channel::platform()`).
pub struct WorkerMetrics {
    poster: Poster,
    in_flight: HashSet<u64>,
}

impl WorkerMetrics {
    /// The sink the build names, or none for a build without `LAST_HARVEST_METRICS_URL`.
    pub fn from_build() -> Option<Self> {
        let url = URL.map(str::trim).filter(|u| !u.is_empty())?;
        Some(Self::new(url, crate::channel::platform(), KEY))
    }

    pub fn new(endpoint: &str, platform: String, key: Option<&str>) -> Self {
        let endpoint = endpoint.trim_end_matches('/').to_string();
        let key = key.filter(|k| !k.is_empty()).map(str::to_string);
        Self {
            poster: Poster::new(endpoint, platform, key),
            in_flight: HashSet::new(),
        }
    }

    fn start(&mut self, batch: u64, payload: impl FnOnce() -> Payload) {
        if !self.in_flight.insert(batch) {
            return;
        }
        let job = Job {
            batch,
            payload: payload(),
        };
        if !self.poster.post(job) {
            self.in_flight.remove(&batch);
        }
    }
}

impl Metrics for WorkerMetrics {
    fn collects(&self) -> bool {
        self.poster.alive()
    }

    fn send(&mut self, batch: u64, events: &[Event]) {
        self.start(batch, || Payload::Events(events.to_vec()));
    }

    fn send_crash(&mut self, batch: u64, report: &str) {
        self.start(batch, || Payload::Crash(report.into()));
    }

    fn poll_sent(&mut self) -> Option<u64> {
        while let Some(outcome) = self.poster.answer() {
            self.in_flight.remove(&outcome.batch);
            if outcome.delivered {
                return Some(outcome.batch);
            }
        }
        None
    }
}

/// Whether the batch may be forgotten after an answer of `status`: the Worker took it, or refused it in a way a
/// re-offer can't fix.
fn settled(status: u16) -> bool {
    (200..300).contains(&status) || matches!(status, 400 | 413 | 422)
}

#[cfg(not(target_arch = "wasm32"))]
use native::Poster;
#[cfg(target_arch = "wasm32")]
use web::Poster;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread;
    use std::time::Duration;

    use super::{Job, Outcome, body, settled};

    const TIMEOUT: Duration = Duration::from_secs(20);

    pub struct Poster {
        jobs: Option<Sender<Job>>,
        outcomes: Receiver<Outcome>,
    }

    impl Poster {
        pub fn new(endpoint: String, platform: String, key: Option<String>) -> Self {
            let tls = ureq::tls::TlsConfig::builder()
                .unversioned_rustls_crypto_provider(last_harvest_net::tls_provider())
                .build();
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(TIMEOUT))
                .tls_config(tls)
                .build()
                .into();
            let (jobs, queue) = mpsc::channel();
            let (answers, outcomes) = mpsc::channel();
            let spawned = thread::Builder::new()
                .name("metrics".into())
                .spawn(move || {
                    for job in queue {
                        let (path, json) = body(&job, &platform);
                        let delivered =
                            post(&agent, &format!("{endpoint}{path}"), key.as_deref(), &json);
                        if answers
                            .send(Outcome {
                                batch: job.batch,
                                delivered,
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                });
            Self {
                jobs: spawned.is_ok().then_some(jobs),
                outcomes,
            }
        }

        pub fn alive(&self) -> bool {
            self.jobs.is_some()
        }

        pub fn post(&mut self, job: Job) -> bool {
            self.jobs.as_ref().is_some_and(|j| j.send(job).is_ok())
        }

        pub fn answer(&mut self) -> Option<Outcome> {
            self.outcomes.try_recv().ok()
        }
    }

    fn post(agent: &ureq::Agent, url: &str, key: Option<&str>, json: &str) -> bool {
        let mut request = agent.post(url).header("content-type", "application/json");
        if let Some(key) = key {
            request = request.header("x-metrics-key", key);
        }
        match request.send(json) {
            Ok(r) => settled(r.status().as_u16()),
            Err(ureq::Error::StatusCode(status)) => settled(status),
            Err(_) => false,
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{Headers, RequestInit, Response};

    use super::{Job, Outcome, body, settled};

    pub struct Poster {
        endpoint: String,
        platform: String,
        key: Option<String>,
        outcomes: Rc<RefCell<VecDeque<Outcome>>>,
    }

    impl Poster {
        pub fn new(endpoint: String, platform: String, key: Option<String>) -> Self {
            Self {
                endpoint,
                platform,
                key,
                outcomes: Rc::default(),
            }
        }

        pub fn alive(&self) -> bool {
            web_sys::window().is_some()
        }

        pub fn post(&mut self, job: Job) -> bool {
            let Some(window) = web_sys::window() else {
                return false;
            };
            let (path, json) = body(&job, &self.platform);
            let Ok(headers) = Headers::new() else {
                return false;
            };
            let _ = headers.set("content-type", "application/json");
            if let Some(key) = &self.key {
                let _ = headers.set("x-metrics-key", key);
            }
            let init = RequestInit::new();
            init.set_method("POST");
            init.set_headers(&headers);
            init.set_body(&JsValue::from_str(&json));
            // Lets the request finish after the page closes; web-sys has no setter for it.
            let _ = js_sys::Reflect::set(&init, &"keepalive".into(), &JsValue::TRUE);
            let promise =
                window.fetch_with_str_and_init(&format!("{}{path}", self.endpoint), &init);
            let outcomes = self.outcomes.clone();
            let batch = job.batch;
            spawn_local(async move {
                let delivered = match JsFuture::from(promise).await {
                    Ok(r) => r.dyn_into::<Response>().is_ok_and(|r| settled(r.status())),
                    Err(_) => false,
                };
                outcomes
                    .borrow_mut()
                    .push_back(Outcome { batch, delivered });
            });
            true
        }

        pub fn answer(&mut self) -> Option<Outcome> {
            self.outcomes.borrow_mut().pop_front()
        }
    }
}

/// The route and JSON body for `job`.
fn body(job: &Job, platform: &str) -> (&'static str, String) {
    let mut out = String::with_capacity(256);
    let _ = write!(out, "{{\"batch\":{},\"release\":", job.batch);
    string(&mut out, release(&job.payload).unwrap_or("unknown"));
    out.push_str(",\"platform\":");
    string(&mut out, platform);
    let path = match &job.payload {
        Payload::Events(events) => {
            out.push_str(",\"events\":[");
            for (i, e) in events.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str("{\"name\":");
                string(&mut out, &e.name);
                out.push_str(",\"fields\":{");
                for (j, (k, f)) in e.fields.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    string(&mut out, k);
                    out.push(':');
                    match f {
                        Field::Text(t) => string(&mut out, t),
                        Field::Number(n) if n.is_finite() => {
                            let _ = write!(out, "{n}");
                        }
                        Field::Number(_) => out.push_str("null"),
                    }
                }
                out.push_str("}}");
            }
            out.push(']');
            "/events"
        }
        Payload::Crash(report) => {
            out.push_str(",\"report\":");
            string(&mut out, report);
            "/crash"
        }
    };
    out.push('}');
    (path, out)
}

/// `s` as a JSON string.
fn string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The release the game stamped on the payload: the events' `version` field, or a crash's `version=` line.
fn release(payload: &Payload) -> Option<&str> {
    match payload {
        Payload::Events(events) => events.iter().find_map(|e| match e.field("version") {
            Some(Field::Text(v)) => Some(v.as_str()),
            _ => None,
        }),
        Payload::Crash(report) => report.lines().find_map(|l| l.strip_prefix("version=")),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{self, Receiver};
    use std::time::{Duration, Instant};

    fn event(name: &str, fields: Vec<(&str, Field)>) -> Event {
        Event {
            name: name.into(),
            fields: fields.into_iter().map(|(k, f)| (k.into(), f)).collect(),
        }
    }

    #[test]
    fn a_batch_is_the_workers_json_with_the_release_and_platform() {
        let job = Job {
            batch: 7,
            payload: Payload::Events(vec![event(
                "run_end",
                vec![
                    ("version", Field::Text("v0.4.0".into())),
                    ("build", Field::Text("scythe:5 \"odd\"\n".into())),
                    ("secs", Field::Number(900.0)),
                    ("dps", Field::Number(12.5)),
                    ("bad", Field::Number(f64::NAN)),
                ],
            )]),
        };
        let (path, json) = body(&job, "itch-web");
        assert_eq!(path, "/events");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["batch"], 7);
        assert_eq!(v["release"], "v0.4.0");
        assert_eq!(v["platform"], "itch-web");
        let fields = &v["events"][0]["fields"];
        assert_eq!(v["events"][0]["name"], "run_end");
        assert_eq!(fields["build"], "scythe:5 \"odd\"\n");
        assert_eq!(fields["secs"], 900.0);
        assert_eq!(fields["dps"], 12.5);
        assert!(fields["bad"].is_null());
    }

    #[test]
    fn a_crash_goes_to_its_own_route_with_its_release() {
        let job = Job {
            batch: 8,
            payload: Payload::Crash("version=v0.4.0\ndevice=linux-x86_64\npanicked\u{1}".into()),
        };
        let (path, json) = body(&job, "github-linux");
        assert_eq!(path, "/crash");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["release"], "v0.4.0");
        assert_eq!(
            v["report"],
            "version=v0.4.0\ndevice=linux-x86_64\npanicked\u{1}"
        );
    }

    struct Request {
        path: String,
        key: Option<String>,
        body: serde_json::Value,
    }

    /// A Worker stand-in that answers each request with the next status, the last one repeating.
    fn serve(statuses: &[u16]) -> (String, Receiver<Request>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let statuses = statuses.to_vec();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for (i, stream) in listener.incoming().enumerate() {
                let Ok(mut stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                let (mut len, mut key) = (0, None);
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    let h = h.trim_end();
                    if h.is_empty() {
                        break;
                    }
                    let (name, value) = h.split_once(':').unwrap();
                    match name.to_ascii_lowercase().as_str() {
                        "content-length" => len = value.trim().parse().unwrap(),
                        "x-metrics-key" => key = Some(value.trim().to_string()),
                        _ => {}
                    }
                }
                let mut buf = vec![0; len];
                reader.read_exact(&mut buf).unwrap();
                let status = statuses[i.min(statuses.len() - 1)];
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}"
                );
                let body = serde_json::from_slice(&buf).unwrap();
                if tx.send(Request { path, key, body }).is_err() {
                    return;
                }
            }
        });
        (url, rx)
    }

    fn answer(m: &mut WorkerMetrics) -> Option<u64> {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if let Some(b) = m.poll_sent() {
                return Some(b);
            }
            if m.in_flight.is_empty() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    #[test]
    fn a_delivered_batch_is_answered_with_the_key_and_platform() {
        let (url, requests) = serve(&[200]);
        let mut m = WorkerMetrics::new(&url, "github-linux".into(), Some("k3y"));
        assert!(m.collects());
        m.send(
            3,
            &[event(
                "install",
                vec![("version", Field::Text("v1".into()))],
            )],
        );
        assert_eq!(answer(&mut m), Some(3));
        let r = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(r.path, "/events");
        assert_eq!(r.key.as_deref(), Some("k3y"));
        assert_eq!(r.body["platform"], "github-linux");
    }

    #[test]
    fn a_server_error_is_offered_again_and_a_bad_request_is_dropped() {
        let (url, requests) = serve(&[500, 400]);
        let mut m = WorkerMetrics::new(&url, "dev-linux".into(), None);
        m.send(1, &[event("install", vec![])]);
        assert_eq!(answer(&mut m), None, "a 500 is not delivered");
        assert!(
            requests
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .key
                .is_none()
        );
        m.send(1, &[event("install", vec![])]);
        assert_eq!(answer(&mut m), Some(1), "a 400 is final");
    }

    #[test]
    fn nobody_listening_is_not_delivered() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut m = WorkerMetrics::new(
            &format!("http://127.0.0.1:{port}"),
            "dev-linux".into(),
            None,
        );
        m.send_crash(2, "version=v1\npanicked");
        assert_eq!(answer(&mut m), None);
    }
}
