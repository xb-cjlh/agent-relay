use relay_desktop::{
    api::{normalize_server, Api, Credential, Filter},
    local::{self, LocalFiles},
    model::{Conversation, Device, History},
};
use serde_json::json;
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

fn device(machine: &str) -> Device {
    Device {
        id: "device".into(),
        name: "MacBook".into(),
        machine_id: Some(machine.into()),
        ..Default::default()
    }
}
fn files(home: &std::path::Path) -> LocalFiles {
    LocalFiles {
        machine: "a".repeat(64),
        home: home.into(),
    }
}

#[test]
fn machine_identity_matches_go_and_does_not_trust_names() {
    assert_eq!(
        local::identity_hash("fixture-hardware-UUID", 501),
        local::sha256(b"relay-machine-v1:fixture-hardware-UUID:501:physical")
    );
    let machine = "a".repeat(64);
    let real = device(&machine);
    let remote = device(&"b".repeat(64));
    assert!(local::is_local(&real, Some(&machine)));
    assert!(!local::is_local(&remote, Some(&machine)));
    assert!(!local::is_local(&real, None));
    assert_ne!(
        local::identity_hash("uuid", 501),
        local::identity_hash("uuid", 502)
    );
}
#[test]
fn local_reads_are_byte_exact_bounded_and_reject_remote_devices() {
    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let device = device(&files.machine);
    let content = "你好，世界 🌍\n".as_bytes();
    fs::write(dir.path().join("a.md"), content).unwrap();
    assert_eq!(
        files.read(&device, "~/a.md").unwrap().bytes.as_slice(),
        content
    );
    assert_eq!(
        files.read(&device, "a.md").unwrap().sha256,
        local::sha256(content)
    );
    assert!(files
        .read(
            &Device {
                machine_id: Some("remote".into()),
                ..device.clone()
            },
            "a.md"
        )
        .is_err());
    assert!(files.read(&device, ".").is_err());
    std::os::unix::fs::symlink("a.md", dir.path().join("link.md")).unwrap();
    assert_eq!(
        files.read(&device, "link.md").unwrap().bytes.as_slice(),
        content
    );
    fs::File::create(dir.path().join("huge"))
        .unwrap()
        .set_len(local::MAX_FILE as u64 + 1)
        .unwrap();
    assert!(files
        .read(&device, "huge")
        .unwrap_err()
        .to_string()
        .contains("16 MiB"));
    let pipe = std::ffi::CString::new(dir.path().join("pipe").to_str().unwrap()).unwrap();
    unsafe { assert_eq!(libc::mkfifo(pipe.as_ptr(), 0o600), 0) };
    assert!(files.read(&device, "pipe").is_err());
}
#[test]
fn filesystem_watch_handles_atomic_saves_identical_sizes_and_stop() {
    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let device = device(&files.machine);
    fs::write(dir.path().join("a.md"), "first").unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        files
            .watch(device, "a.md".into(), worker_cancel, move |r| {
                tx.send(
                    r.map(|v| v.bytes.as_ref().clone())
                        .map_err(|e| e.to_string()),
                )
                .unwrap();
            })
            .unwrap()
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(),
        b"first"
    );
    fs::write(dir.path().join("save.tmp"), "other").unwrap();
    fs::rename(dir.path().join("save.tmp"), dir.path().join("a.md")).unwrap();
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(),
        b"other"
    );
    fs::write(dir.path().join("a.md"), "third").unwrap();
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(),
        b"third"
    );
    assert!(rx.recv_timeout(Duration::from_millis(350)).is_err());
    cancel.store(true, Ordering::Relaxed);
    worker.join().unwrap();
}
#[test]
fn links_resolve_source_device_paths_and_reject_active_schemes() {
    let linked = local::file_link("src/main.rs:12:3#L15", "/work", None).unwrap();
    assert_eq!(linked.path, "/work/src/main.rs");
    assert_eq!(linked.line, 15);
    assert_eq!(
        local::file_link("file:///Users/me/hello%20world.md#L24", "", None)
            .unwrap()
            .path,
        "/Users/me/hello world.md"
    );
    let link = local::file_link("../docs/a.md:12", "/Users/me/app", None).unwrap();
    assert_eq!(link.line, 12);
    assert_eq!(link.path, "/Users/me/app/../docs/a.md");
    assert_eq!(
        local::file_link("#L3", "", Some("/tmp/a.md")).unwrap().line,
        3
    );
    for bad in [
        "file://other-host/etc/passwd",
        "javascript:alert(1)",
        "https://example.com/a.md",
        "//other/etc",
        "%00a",
        "a\\b",
    ] {
        assert!(local::file_link(bad, "/tmp", None).is_none(), "{bad}");
    }
}
#[test]
fn timeline_preserves_chinese_emoji_segments_order_and_suppression() {
    let page:Conversation=serde_json::from_value(json!({"agent":{"id":"a","device_id":"d","name":"test","kind":"codex","cwd":"/tmp","title":"原生标题"},"messages":[
        {"id":"reply","role":"assistant","content":"你好🌍后续","created_at":1.,"segments":[{"start":0,"end":4,"created_at":1.},{"start":4,"end":6,"created_at":3.}]},
        {"id":"user","role":"user","content":"补充","created_at":2.}
    ],"has_more":true,"active_jobs":[],"suppressed_message_ids":[]})).unwrap();
    assert_eq!(page.agent.title(), "原生标题");
    let mut h = History::default();
    h.merge(page, false);
    let rows = h.timeline();
    assert_eq!(
        rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(),
        ["你好🌍", "补充", "后续"]
    );
    let page = Conversation {
        suppressed_message_ids: vec!["reply".into()],
        ..Default::default()
    };
    h.merge(page, false);
    assert_eq!(h.timeline().len(), 1);
    assert!(h.has_more);
}
#[test]
fn previews_decode_unicode_and_reject_binary() {
    assert_eq!(
        local::preview_text("中文\n代码".as_bytes()).unwrap(),
        "中文\n代码"
    );
    assert_eq!(local::preview_text(&[255, 254, 45, 78]).unwrap(), "中");
    assert!(local::preview_text(&[0, 1, 2]).is_none());
}
#[test]
fn validates_server_origins_and_encodes_filters() {
    assert_eq!(relay_desktop::api::segment("agt_abc-12"), "agt_abc-12");
    for bad in [
        "https://user:secret@example.com",
        "https://example.com/?token=secret",
        "https://example.com/#secret",
        "file:///tmp",
        "http://example.com",
    ] {
        assert!(normalize_server(bad).is_err());
    }
    assert_eq!(
        normalize_server("https://example.com/").unwrap(),
        "https://example.com"
    );
    assert!(normalize_server("http://127.0.0.1:1234").is_ok());
    let path = Filter {
        query: "a&device=wrong".into(),
        ..Default::default()
    }
    .path();
    assert!(path.contains("a%26device%3Dwrong"));
}
fn mock(response: &str) -> (String, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let response = response.to_string();
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut bytes = [0; 16384];
        let size = stream.read(&mut bytes).unwrap();
        stream.write_all(response.as_bytes()).unwrap();
        String::from_utf8_lossy(&bytes[..size]).into_owned()
    });
    (url, worker)
}
#[tokio::test]
async fn http_sends_auth_to_server_without_following_redirects() {
    let (server,worker)=mock("HTTP/1.1 302 Found\r\nLocation: https://example.com/stolen\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
    let api = Api::new(&server, Credential::Sk("fixture-private-token".into())).unwrap();
    assert!(api.get::<serde_json::Value>("/api/state").await.is_err());
    let request = worker.join().unwrap();
    assert!(request
        .to_ascii_lowercase()
        .contains("authorization: bearer fixture-private-token"));
}
#[tokio::test]
async fn native_login_parses_session_cookie_and_sends_csrf_header() {
    let cookie = "a".repeat(43);
    let body = r#"{"authenticated":true,"user":{"id":"u"}}"#;
    let (server,worker)=mock(&format!("HTTP/1.1 200 OK\r\nSet-Cookie: relay_session={cookie}; Path=/; HttpOnly\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()));
    let (_, _, user) = Api::login(&server, "me@example.com", "not-real")
        .await
        .unwrap();
    assert_eq!(user["id"], "u");
    assert!(worker
        .join()
        .unwrap()
        .to_ascii_lowercase()
        .contains("x-relay-request: 1"));
}
