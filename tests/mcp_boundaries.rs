use newsatoshi_commons::server::{spawn_server, ServerConfig};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn static_requests_never_poll_live_data_and_settlement_is_private() {
    let root = std::env::temp_dir().join(format!(
        "commons-discovery-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let node = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let seed_url = format!("http://{}/status", node.server_addr());
    let hits = Arc::new(AtomicUsize::new(0));
    let requests = hits.clone();
    let (stop, finished) = std::sync::mpsc::channel::<()>();
    let worker = std::thread::spawn(move || {
        while matches!(
            finished.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ) {
            if let Some(req) = node.recv_timeout(Duration::from_millis(50)).unwrap() {
                requests.fetch_add(1, Ordering::Relaxed);
                let _ = req.respond(tiny_http::Response::from_string("{}"));
            }
        }
    });
    let config = |token: Option<String>| ServerConfig {
        port: 0,
        state_file: root.join("ledger.json"),
        seed_url: seed_url.clone(),
        mainnet_seed_url: None,
        admin_token: token,
        verify_only: true,
        ..Default::default()
    };
    let local = spawn_server(config(Some("synthetic-test".into()))).unwrap();
    let base = local.base_url();
    let call = |body: Value| {
        ureq::post(format!("{base}/mcp"))
            .header("Content-Type", "application/json")
            .send(body.to_string().as_str())
            .unwrap()
    };
    for method in ["initialize", "ping", "tools/list", "resources/list"] {
        let response = call(json!({"jsonrpc":"2.0","id":"r","method":method,
            "params":{"name":"newsatoshi_get_backing_proof","arguments":{"refresh":true}}}))
        .body_mut()
        .read_to_string()
        .unwrap();
        let out: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(out["id"], "r");
        assert!(out["result"].is_object());
        if method == "tools/list" {
            assert_eq!(out["result"]["tools"].as_array().unwrap().len(), 54);
        }
    }
    assert_eq!(
        call(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).status(),
        202
    );
    let public: Value = serde_json::from_str(
        &ureq::get(format!("{base}/api/v2/paid/status"))
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(public["live_telemetry"].as_object().unwrap().len(), 2);
    assert!(public["live_telemetry"].get("channels").is_none());
    assert_eq!(hits.load(Ordering::Relaxed), 0);
    for name in [
        "unknown",
        "newsatoshi_get_paid_api_catalog",
        "newsatoshi_get_commons_state",
    ] {
        let _ = call(json!({"jsonrpc":"2.0","id":4,"method":"tools/call",
            "params":{"name":name,"arguments":{"refresh":true}}}));
    }
    assert_eq!(hits.load(Ordering::Relaxed), 0);
    let dynamic=call(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"newsatoshi_get_network_status","arguments":{"refresh":true}}}))
        .body_mut().read_to_string().unwrap();
    assert!(serde_json::from_str::<Value>(&dynamic).unwrap()["result"].is_object());
    assert_eq!(hits.load(Ordering::Relaxed), 1);
    let catalog=call(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"newsatoshi_get_paid_api_catalog","arguments":{}}}))
        .body_mut().read_to_string().unwrap();
    let result = serde_json::from_str::<Value>(&catalog).unwrap();
    assert_eq!(
        result["result"]["structuredContent"]["live_telemetry"],
        public["live_telemetry"]
    );
    assert!(!catalog.contains("claim_args"));
    let private = format!("{base}/api/v2/paid/settlement");
    for token in ["", "Bearer incorrect"] {
        assert!(matches!(
            ureq::get(&private).header("Authorization", token).call(),
            Err(ureq::Error::StatusCode(401))
        ));
    }
    let mut ok = ureq::get(&private)
        .header("Authorization", "Bearer synthetic-test")
        .call()
        .unwrap();
    assert_eq!(ok.headers()["cache-control"], "private, no-store");
    assert!(ok.headers().get("access-control-allow-origin").is_none());
    let result: Value = serde_json::from_str(&ok.body_mut().read_to_string().unwrap()).unwrap();
    assert!(result["channels"].is_array());
    let counters = root.join("mcp-counts-v1.json");
    if std::env::var("COMMONS_MCP_COUNTS").as_deref() == Ok("1") {
        let stored = std::fs::read_to_string(&counters).unwrap();
        let data: Value = serde_json::from_str(&stored).unwrap();
        let total = |k: &str| {
            data.as_object()
                .unwrap()
                .values()
                .map(|row| row[k][0].as_u64().unwrap_or(0))
                .sum::<u64>()
        };
        assert_eq!(total("tools/list"), 1);
        assert_eq!(total("tools/call:unknown_tool"), 1);
        assert_eq!(total("tools/call:newsatoshi_get_paid_api_catalog"), 2);
        assert!(!stored.contains("synthetic-test") && !stored.contains("arguments"));
        for (h, v) in [("DNT", "1"), ("User-Agent", "RSIO-Probe/1.0")] {
            let _ = ureq::post(format!("{base}/mcp"))
                .header(h, v)
                .send(r#"{"id":1,"method":"ping","jsonrpc":"2.0"}"#)
                .unwrap();
        }
        assert_eq!(stored, std::fs::read_to_string(counters).unwrap());
    } else {
        assert!(!counters.exists());
    }
    local.stop();
    let no_token = spawn_server(config(None)).unwrap();
    assert!(matches!(
        ureq::get(format!("{}/api/v2/paid/settlement", no_token.base_url())).call(),
        Err(ureq::Error::StatusCode(401))
    ));
    no_token.stop();
    stop.send(()).unwrap();
    worker.join().unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}
