//! HTTP transport only; native authentication is exercised by node gateways.
use crate::{BeaconNodeHttpClient, Timeouts};
use ssz::Encode;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
    time::Duration,
};
use types::{
    ConsensusProfile, ForkName, Hash256, NativeILCoverage8288, SignedNativeILCoverage8288, Slot,
    XmssSignatureV022,
};

#[tokio::test]
async fn native_coverage_client_preserves_exact_ssz_profile_and_content_length() {
    let profile = ConsensusProfile::Dependency8288Pq022Material;
    let signed = SignedNativeILCoverage8288 {
        message: NativeILCoverage8288 {
            slot: Slot::new(7),
            proposer_index: 2,
            builder_index: 3,
            parent_block_root: Hash256::repeat_byte(6),
            bid_root: Hash256::repeat_byte(7),
            inclusion_list_slot: Slot::new(6),
            dependent_root: Hash256::repeat_byte(8),
            committee_bits: Default::default(),
            inclusion_list_roots: Default::default(),
        },
        signature: XmssSignatureV022::empty(),
    };
    let expected = signed.as_ssz_bytes();
    assert_eq!(expected.len(), 2198);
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
        let mut headers = Vec::new();
        while !headers.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            socket.read_exact(&mut byte).unwrap();
            headers.push(byte[0]);
            assert!(headers.len() < 8192);
        }
        let headers = String::from_utf8(headers).unwrap().to_ascii_lowercase();
        assert!(headers.starts_with("post /api-key/eth/v1/validator/inclusion_list_coverage "));
        assert!(headers.contains("content-type: application/octet-stream\r\n"));
        assert!(headers.contains(&format!(
            "eth-consensus-version: {}\r\n",
            profile.wire_fork(ForkName::Pq022).wire_name()
        )));
        let length: usize = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(length, expected.len());
        let mut body = vec![0; length];
        socket.read_exact(&mut body).unwrap();
        assert_eq!(body, expected);
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}").unwrap();
    });
    let client = BeaconNodeHttpClient::new(
        format!("http://{address}/api-key/").parse().unwrap(),
        Timeouts::set_all(Duration::from_secs(5)),
    )
    .with_consensus_profile(profile);
    client.post_native_il_coverage_8288(&signed).await.unwrap();
    server.join().unwrap();
}
