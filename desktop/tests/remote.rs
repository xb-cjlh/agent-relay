use relay_desktop::{
    api::{Api, Credential},
    local,
    model::Device,
    preview,
};
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
};

fn serve(
    responses: Vec<serde_json::Value>,
    cancel_after: Option<Arc<AtomicBool>>,
) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let total = responses.len();
        let mut requests = Vec::new();
        for (index, response) in responses.into_iter().enumerate() {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 8192];
            loop {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                request.extend_from_slice(&chunk[..n]);
                if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                    let length = headers
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length: ")
                                .and_then(|s| s.parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            requests.push(String::from_utf8_lossy(&request).into_owned());
            let body = if let Some(s) = response.as_str() {
                s.to_string()
            } else {
                response.to_string()
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
            if index + 1 == total {
                if let Some(c) = &cancel_after {
                    c.store(true, Ordering::Relaxed)
                }
            }
        }
        requests
    });
    (url, worker)
}
fn grant() -> serde_json::Value {
    json!({"id":"file_fixture","name":"hello.md","size":5,"sha256":local::sha256(b"hello"),"storage":"local","url":"/api/files/file_fixture"})
}
fn device() -> Device {
    Device {
        id: "dev_remote".into(),
        name: "remote".into(),
        online: true,
        ..Default::default()
    }
}
#[tokio::test]
async fn remote_preview_claims_job_and_verifies_original_bytes() {
    let (server, worker) = serve(
        vec![
            json!({"file":null}),
            json!({"id":"job_test","status":"succeeded","artifact_id":"file_fixture"}),
            grant(),
            json!("hello"),
        ],
        None,
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let result = Arc::new(Mutex::new(Vec::new()));
    let data = result.clone();
    let api = Api::new(&server, Credential::Sk("fixture".into())).unwrap();
    preview::watch_remote(api, device(), "/tmp/hello.md".into(), cancel, move |r| {
        let r = r.unwrap();
        assert!(!r.local);
        data.lock().unwrap().push(r.bytes);
        stop.store(true, Ordering::Relaxed);
    })
    .await;
    assert_eq!(result.lock().unwrap()[0].as_slice(), b"hello");
    let requests = worker.join().unwrap();
    assert!(requests[1].contains("\"kind\":\"file_read\""));
    assert!(requests[2].starts_with("GET /api/file-preview/file_fixture "));
}
#[tokio::test]
async fn unchanged_remote_file_uses_cached_bytes_without_second_download() {
    let cancel = Arc::new(AtomicBool::new(false));
    let (server, worker) = serve(
        vec![
            json!({"file":grant()}),
            grant(),
            json!("hello"),
            json!({"id":"job_test","status":"succeeded","artifact_id":"file_fixture"}),
        ],
        Some(cancel.clone()),
    );
    let mut updates = 0;
    let api = Api::new(&server, Credential::Sk("fixture".into())).unwrap();
    preview::watch_remote(api, device(), "/tmp/hello.md".into(), cancel, |r| {
        r.unwrap();
        updates += 1;
    })
    .await;
    assert_eq!(updates, 1);
    let requests = worker.join().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[3].contains("\"cached_artifact\":\"file_fixture\""));
}
#[tokio::test]
async fn corrupt_downloads_are_not_displayed() {
    let (server, worker) = serve(vec![grant(), json!("wrong")], None);
    let api = Api::new(&server, Credential::Sk("fixture".into())).unwrap();
    assert!(api
        .file_bytes("file_fixture")
        .await
        .unwrap_err()
        .to_string()
        .contains("校验失败"));
    worker.join().unwrap();
}
