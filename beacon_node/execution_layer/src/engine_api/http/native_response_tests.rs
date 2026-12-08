//! Real TCP controls for the builder's bounded response reader.
use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};

const LIMIT: usize = 128;
fn body(length: usize) -> Vec<u8> {
    let mut bytes = br#"{"jsonrpc":"2.0","id":1,"result":true}"#.to_vec();
    assert!(bytes.len() <= length);
    bytes.resize(length, b' ');
    bytes
}
async fn response(headers: String, body: Vec<u8>) -> (reqwest::Response, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        socket
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            socket.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
            assert!(request.len() < 8192);
        }
        socket.write_all(headers.as_bytes()).unwrap();
        // Oversize declared-length clients may close before reading the body.
        let _ = socket.write_all(&body);
    });
    let response = Client::new()
        .get(format!("http://{address}/"))
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .unwrap();
    (response, server)
}
fn chunked(bytes: &[u8]) -> Vec<u8> {
    let mut wire = Vec::new();
    for chunk in bytes.chunks(7) {
        write!(wire, "{:x}\r\n", chunk.len()).unwrap();
        wire.extend_from_slice(chunk);
        wire.extend_from_slice(b"\r\n");
    }
    wire.extend_from_slice(b"0\r\n\r\n");
    wire
}

#[tokio::test]
async fn exact_and_excess_declared_unknown_and_chunked_response_lengths() {
    for length in [LIMIT, LIMIT + 1] {
        for mode in ["declared", "unknown", "chunked"] {
            let (headers, bytes) = match mode {
                "declared" => (
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                    ),
                    body(length),
                ),
                "chunked" => (
                    "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                        .into(),
                    chunked(&body(length)),
                ),
                _ => ("HTTP/1.0 200 OK\r\n\r\n".into(), body(length)),
            };
            let (response, server) = response(headers, bytes).await;
            let result = read_bounded_json_response(response, LIMIT).await;
            server.join().unwrap();
            if length == LIMIT {
                assert_eq!(result.unwrap().result, json!(true), "{mode}");
            } else {
                assert!(
                    matches!(result, Err(Error::BadResponse(_))),
                    "{mode}: {result:?}"
                );
            }
        }
    }
}

#[tokio::test]
async fn declared_oversize_refused_before_waiting_for_or_allocating_body() {
    let (response, server) = response(
        "HTTP/1.1 200 OK\r\nContent-Length: 4294967296\r\nConnection: close\r\n\r\n".into(),
        vec![],
    )
    .await;
    assert!(matches!(
        read_bounded_json_response(response, LIMIT).await,
        Err(Error::BadResponse(_))
    ));
    server.join().unwrap();
}

#[tokio::test]
async fn truncated_valid_json_does_not_become_a_successful_engine_verdict() {
    // JSON itself is complete, but the HTTP body promised one more byte.
    let (response, server) = response(
        format!("HTTP/1.1 200 OK\r\nContent-Length: {LIMIT}\r\nConnection: close\r\n\r\n"),
        body(LIMIT - 1),
    )
    .await;
    assert!(matches!(
        read_bounded_json_response(response, LIMIT).await,
        Err(Error::HttpClient(_))
    ));
    server.join().unwrap();
}

#[test]
fn bound_is_explicit_material_profile_and_does_not_limit_historical_bulk_bodies() {
    use types::ConsensusProfile;
    for profile in [
        ConsensusProfile::Historical,
        ConsensusProfile::Pq8288Genesis,
        ConsensusProfile::Dependency8288Genesis,
        ConsensusProfile::Dependency8288Pq022,
        ConsensusProfile::Dependency8288Pq022Material,
    ] {
        let api = HttpJsonRpc::new("http://127.0.0.1:1".parse().unwrap(), None)
            .unwrap()
            .with_consensus_profile(profile);
        for method in [
            ENGINE_GET_PAYLOAD_V8,
            ENGINE_GET_INCLUSION_LIST_PQ_V1,
            ENGINE_VERIFY_INCLUSION_LIST_PQ_V1,
            ENGINE_NEW_PAYLOAD_PQ_IL_V2,
            ENGINE_FORKCHOICE_UPDATED_V5,
            ENGINE_EXCHANGE_CAPABILITIES,
        ] {
            assert_eq!(
                api.native_builder_response_limit(method),
                profile
                    .requires_native_il_materials()
                    .then_some(NATIVE_BUILDER_MAX_RESPONSE_BYTES)
            );
        }
        for method in [
            ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V1,
            ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V2,
            ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V3,
            ENGINE_GET_BLOBS_V4,
            ENGINE_NEW_PAYLOAD_V1,
        ] {
            assert_eq!(api.native_builder_response_limit(method), None);
        }
    }
}

#[tokio::test]
async fn stalled_body_keeps_the_original_request_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, release) = std::sync::mpsc::channel::<()>();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        socket
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut headers = Vec::new();
        while !headers.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            socket.read_exact(&mut byte).unwrap();
            headers.push(byte[0]);
            assert!(headers.len() < 8192);
        }
        socket
            .write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Length: {LIMIT}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .unwrap();
        socket.write_all(&body(LIMIT - 1)).unwrap();
        // Keep the connection open until the client has observed its timeout.
        let _ = release.recv_timeout(Duration::from_secs(10));
    });
    let response = Client::new()
        .get(format!("http://{address}/"))
        .timeout(Duration::from_secs(2))
        .send()
        .await
        .unwrap();
    let result = read_bounded_json_response(response, LIMIT).await;
    let _ = stop.send(());
    server.join().unwrap();
    assert!(matches!(result, Err(Error::HttpClient(_))));
}
