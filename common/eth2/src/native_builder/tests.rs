use super::*;
use crate::{BeaconNodeHttpClient, Timeouts};
use sensitive_url::SensitiveUrl;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
    time::Duration,
};

fn inputs() -> NativeBuilderInputs8288 {
    NativeBuilderInputs8288 {
        consensus_profile: ConsensusProfile::Dependency8288Pq022Material,
        genesis_validators_root: Hash256::repeat_byte(1),
        fork: Fork {
            previous_version: [0x82, 0x88, 0, 4],
            current_version: [0x82, 0x88, 0, 4],
            epoch: types::Epoch::new(0),
        },
        slot: Slot::new(7),
        proposer_index: 2,
        builder_index: 3,
        builder_pubkey: XmssPublicKey::from([0x44; 32]),
        builder_execution_address: Address::repeat_byte(0x45),
        builder_active: true,
        builder_balance_gwei: 32_000_000_000,
        bid_value_gwei: 11,
        can_cover_bid: true,
        parent_exits_builder: false,
        builder_banned: false,
        highest_bid: Some(NativeBuilderObservedBid8288 {
            builder_index: 4,
            value_gwei: 10,
            bid_root: Hash256::repeat_byte(5),
        }),
        parent_block_root: Hash256::repeat_byte(6),
        parent_block_hash: ExecutionBlockHash::zero(),
        parent_is_full: false,
        parent_gas_limit: 30_000_000,
        safe_block_hash: ExecutionBlockHash::zero(),
        finalized_block_hash: ExecutionBlockHash::zero(),
        timestamp: 1234,
        prev_randao: Hash256::repeat_byte(7),
        fee_recipient: Address::ZERO,
        target_gas_limit: 30_000_000,
        withdrawals: vec![],
        inclusion_list_slot: Slot::new(6),
        dependent_root: Hash256::repeat_byte(8),
        committee_bits: Default::default(),
        inclusion_list_roots: Default::default(),
        inclusion_list_transactions: ProgressiveTransactions::empty(),
        inclusion_list_materials: Default::default(),
    }
}

fn server(body: Option<Vec<u8>>) -> (BeaconNodeHttpClient, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let thread = thread::spawn(move || {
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
            assert_eq!(socket.read(&mut byte).unwrap(), 1);
            request.push(byte[0]);
            assert!(request.len() < 8192);
        }
        let request = String::from_utf8(request).unwrap();
        assert!(
            request.starts_with(
                "GET /api-key/eth/v1/builder/native_inputs/7/3/11?parent_root=0x060606"
            )
        );
        if let Some(body) = body {
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
            socket.write_all(&body).unwrap();
        } else {
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
            let chunk = vec![b'x'; 1024 * 1024];
            for _ in 0..65 {
                if socket
                    .write_all(b"100000\r\n")
                    .and_then(|_| socket.write_all(&chunk))
                    .and_then(|_| socket.write_all(b"\r\n"))
                    .is_err()
                {
                    return; // The bounded client is allowed to close early.
                }
            }
            let _ = socket.write_all(b"0\r\n\r\n");
        }
    });
    let client = BeaconNodeHttpClient::new(
        SensitiveUrl::parse(&format!("http://{address}/api-key/")).unwrap(),
        Timeouts::set_all(Duration::from_secs(10)),
    );
    (client, thread)
}

#[tokio::test]
async fn native_builder_client_scopes_response_and_keeps_original_material_json() {
    let mut expected = inputs();
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../consensus/types/tests/fixtures/native-il-material/codec.json"
    ))
    .unwrap();
    let material: NativeInclusionMaterial8288 =
        serde_json::from_value(fixtures[1]["material"].clone()).unwrap();
    expected.inclusion_list_transactions = material.decode().unwrap().transactions;
    expected.inclusion_list_materials = vec![material.clone()].try_into().unwrap();
    let body = serde_json::to_vec(&serde_json::json!({"data":expected})).unwrap();
    let (client, handle) = server(Some(body));
    let actual = client
        .get_native_builder_inputs(
            expected.slot,
            expected.builder_index,
            expected.bid_value_gwei,
            Some(expected.parent_block_root),
        )
        .await
        .unwrap();
    handle.join().unwrap();
    assert_eq!(actual.inclusion_list_materials.as_ref(), &[material]);
    assert_eq!(
        actual.inclusion_list_transactions,
        expected.inclusion_list_transactions
    );
    assert_eq!(
        actual.highest_bid.as_ref().unwrap().bid_root,
        expected.highest_bid.as_ref().unwrap().bid_root
    );
    assert!(actual.builder_eligible());
    for field in 0..4 {
        let mut altered = inputs();
        match field {
            0 => altered.slot += 1,
            1 => altered.builder_index += 1,
            2 => altered.bid_value_gwei += 1,
            _ => altered.parent_block_root = Hash256::ZERO,
        }
        let body = serde_json::to_vec(&serde_json::json!({"data":altered})).unwrap();
        let (client, handle) = server(Some(body));
        let error = client
            .get_native_builder_inputs(
                expected.slot,
                expected.builder_index,
                expected.bid_value_gwei,
                Some(expected.parent_block_root),
            )
            .await
            .unwrap_err();
        handle.join().unwrap();
        assert!(
            error.to_string().contains("request scope differs"),
            "{error:?}"
        );
    }
}

#[tokio::test]
async fn native_builder_client_bounds_unknown_length_before_json_allocation() {
    let expected = inputs();
    let (client, handle) = server(None);
    let error = client
        .get_native_builder_inputs(
            expected.slot,
            expected.builder_index,
            expected.bid_value_gwei,
            Some(expected.parent_block_root),
        )
        .await
        .unwrap_err();
    handle.join().unwrap();
    assert!(
        error.to_string().contains("response too large"),
        "{error:?}"
    );
}
