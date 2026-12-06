use iroh::endpoint::{presets, RelayMode};
use iroh::{Endpoint, EndpointAddr, RelayUrl};
use std::time::Duration;

const ALPN: &[u8] = b"garlic-desk/transport-test/1";

async fn exchange(relay: Option<RelayUrl>) {
    let bind = || async {
        let builder = Endpoint::builder(presets::Minimal).alpns(vec![ALPN.to_vec()]);
        let builder = match std::env::var("GARLIC_DESK_TEST_PROXY_URL") {
            Ok(proxy) => builder.proxy_url(proxy.parse().unwrap()),
            Err(_) => builder,
        };
        match &relay {
            Some(url) => builder.clear_ip_transports().relay_mode(RelayMode::custom([url.clone()])),
            None => builder.relay_mode(RelayMode::Disabled).bind_addr("127.0.0.1:0").unwrap(),
        }.bind().await.unwrap()
    };
    let host = bind().await;
    let viewer = bind().await;
    let host_key = host.id();
    let viewer_key = viewer.id();
    let relay_only = relay.is_some();
    let destination = if let Some(url) = relay {
        host.online().await;
        viewer.online().await;
        EndpointAddr::from(host_key).with_relay_url(url)
    } else {
        host.addr()
    };
    let ((), ()) = tokio::join!(async {
        let session = host.accept().await.unwrap().await.unwrap();
        assert_eq!(session.remote_id(), viewer_key);
        let (mut send, mut receive) = session.accept_bi().await.unwrap();
        let mut frame = [0; 11];
        receive.read_exact(&mut frame).await.unwrap();
        assert_eq!(&frame, b"sample-ping");
        send.write_all(b"sample-pong").await.unwrap();
        send.finish().unwrap();
        let _ = send.stopped().await;
    }, async {
        let session = viewer.connect(destination, ALPN).await.unwrap();
        assert_eq!(session.remote_id(), host_key);
        if relay_only {
            assert!(session.paths().iter().any(|path| path.is_relay()));
        }
        let (mut send, mut receive) = session.open_bi().await.unwrap();
        send.write_all(b"sample-ping").await.unwrap();
        send.finish().unwrap();
        let response = receive.read_to_end(11).await.unwrap();
        assert_eq!(response, b"sample-pong");
    });
    host.close().await;
    viewer.close().await;
}

#[tokio::test]
async fn direct_connection_checks_both_peer_identities() {
    tokio::time::timeout(Duration::from_secs(20), exchange(None)).await.unwrap();
}

#[tokio::test]
#[ignore = "requires an isolated Iroh relay URL"]
async fn relay_only_connection_checks_both_peer_identities() {
    let url = std::env::var("GARLIC_DESK_TEST_RELAY").unwrap().parse().unwrap();
    tokio::time::timeout(Duration::from_secs(25), exchange(Some(url))).await.unwrap();
}
