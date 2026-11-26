//! Network-dependent TLS check; run with `cargo test -- --ignored`.

use nakama_client::transport::{HttpMethod, HttpRequest, HttpTransport, ReqwestTransport};
use std::time::Duration;

#[tokio::test]
#[ignore = "needs network"]
async fn https_with_bundled_roots() {
    let transport = ReqwestTransport::with_default_tls().unwrap();
    let request = HttpRequest {
        method: HttpMethod::Get,
        url: "https://example.com".into(),
        headers: vec![],
        body: None,
        timeout: Duration::from_secs(10),
    };
    let response = transport.send(request).await.unwrap();
    assert!(
        (200..300).contains(&response.status),
        "status {}",
        response.status
    );
}
