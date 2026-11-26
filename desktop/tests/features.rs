use relay_desktop::{
    api::Filter,
    cache::Cache,
    local,
    model::{Conversation, FileMetadata, History},
    uploads,
};
use serde_json::json;

#[test]
fn image_compression_bounds_dimensions_and_payload() {
    let original = image::DynamicImage::new_rgba8(4096, 3072);
    let mut input = std::io::Cursor::new(Vec::new());
    original
        .write_to(&mut input, image::ImageFormat::Png)
        .unwrap();
    let (bytes, mime) = uploads::compress_image(input.get_ref()).unwrap();
    let output = image::load_from_memory(&bytes).unwrap();
    assert_eq!(mime, "image/jpeg");
    assert!(output.width() <= 2048 && output.height() <= 2048);
    assert!(bytes.len() <= 1024 * 1024);
    assert!(uploads::compress_image(b"not-an-image").is_err());
}
#[test]
fn cache_is_scoped_verified_and_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let first = Cache::at(dir.path().join("first"));
    let second = Cache::at(dir.path().join("second"));
    let bytes = b"private-file";
    let meta = FileMetadata {
        id: "file_demo".into(),
        name: "file.txt".into(),
        sha256: local::sha256(bytes),
        size: bytes.len() as u64,
    };
    first.put(&meta, bytes);
    assert_eq!(first.get(&meta.id).unwrap().1, bytes);
    assert!(second.get(&meta.id).is_none());
    let file = std::fs::read_dir(dir.path().join("first"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "data"))
        .unwrap();
    std::fs::write(file, b"tampered-file").unwrap();
    assert!(first.get(&meta.id).is_none());
    first.clear();
    assert!(!dir.path().join("first").exists());
}
#[test]
fn all_directories_and_directory_filter_do_not_collapse_each_other() {
    assert!(!Filter::default().path().contains("organization=directory"));
    let f = Filter {
        cwd: "/tmp/a b".into(),
        directory_device: "dev_one".into(),
        ..Default::default()
    };
    assert!(f.path().contains("organization=directory"));
    assert!(f.path().contains("directory_device=dev_one"));
    assert!(f.path().contains("cwd=%2Ftmp%2Fa+b"));
}
#[test]
fn older_page_does_not_replace_live_approval_or_job_state() {
    let mut history = History::default();
    let current:Conversation=serde_json::from_value(json!({"agent":{"id":"a","device_id":"d","kind":"codex","name":"a","cwd":"/"},"messages":[{"id":"m1","role":"user","content":"latest","created_at":2}],"has_more":true,"active_jobs":[{"id":"running","status":"running"}],"approvals":[{"id":"approval","job_id":"running","method":"command","details":{}}]})).unwrap();
    history.merge(current, false);
    let older:Conversation=serde_json::from_value(json!({"agent":{"id":"a","device_id":"d","kind":"codex","name":"a","cwd":"/"},"messages":[{"id":"m0","role":"user","content":"earlier","created_at":1}],"has_more":false,"active_jobs":[],"approvals":[]})).unwrap();
    history.merge(older, true);
    assert_eq!(history.jobs[0].id, "running");
    assert_eq!(history.approvals.len(), 1);
    assert!(!history.has_more);
    assert_eq!(history.timeline()[0].text, "earlier");
}
