//! Actual TCP/JSON/JWT/method orchestration with controlled Engine verdicts.
//! This does not replace genuine EL proof/IL interoperability qualification.
use super::*;
use execution_layer::{auth::JwtKey, json_structures::JsonExecutionPayloadGloas};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};
type E = MinimalEthSpec;

#[tokio::test]
async fn selected_native_envelope_needs_exact_whole_bid_and_nonoptimistic_imported_block() {
    use eth2_keystore::PqRole;
    use slashing_protection::xmss_builder_journal_v022::Identity;
    use ssz::Decode;
    // The beacon API responses are controlled here, not a consensus proof or
    // registration qualification. The builder bid/envelope signatures are real.
    for scenario in 0..3 {
        let (_directory, paths, genesis) =
            super::super::tests::setup_with_genesis(PqRole::Builder, |_| {
                Hash256::repeat_byte(0x97)
            });
        let journal_dir = paths
            .material
            .parent()
            .unwrap()
            .join("selected-public-plans");
        let mut session = open_session(&paths, genesis, 1337, Kind::Builder).unwrap();
        let key = session.signer.public_key();
        let (spec, input, contents) = super::tests::fixture(key, genesis);
        let plan = Plan::from_engine(&input, contents, &spec).unwrap();
        let identity = Identity {
            profile: spec.consensus_profile,
            genesis_validators_root: genesis,
            public_key: key,
            chain_id: 1337,
            builder_index: input.builder_index,
            fork_version: spec.pq_fork_version,
        };
        let mut journal =
            BuilderJournal::open(&journal_dir, identity, &mut session.signer).unwrap();
        let candidate = plan.commit(&mut journal, None).unwrap();
        let bid = plan.signed_bid(&journal, &candidate, &spec).unwrap();
        let mut message = BeaconBlock::<E>::empty(&spec);
        *message.slot_mut() = plan.bid.slot;
        *message.parent_root_mut() = plan.bid.parent_block_root;
        let BeaconBlock::Pq022(block) = &mut message else {
            panic!("native fixture block required");
        };
        block.body.signed_execution_payload_bid = bid;
        if scenario == 1 {
            block.body.signed_execution_payload_bid.signature = XmssSignatureV022::empty();
        }
        let signed = SignedBeaconBlock::from_block(message, XmssSignatureV022::empty()).unwrap();
        let root = signed.canonical_root();
        let optimistic = scenario == 2;
        let header = json!({"execution_optimistic":optimistic,"finalized":false,"data":{
            "root":root,"canonical":true,"header":{"message":signed.message().block_header(),
            "signature":format!("0x{}",hex::encode(XmssSignatureV022::empty().as_bytes()))}}});
        let block =
            json!({"version":"pq","execution_optimistic":false,"finalized":false,"data":signed});
        let expected_calls = match scenario {
            0 => 3,
            1 => 2,
            _ => 1,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let domain = spec.get_domain(
            plan.bid.slot.epoch(E::slots_per_epoch()),
            Domain::BeaconBuilder,
            &plan.fork,
            genesis,
        );
        let server = thread::spawn(move || {
            for call in 0..expected_calls {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(socket) => break socket,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                std::time::Instant::now() < deadline,
                                "missing builder reveal request {call}"
                            );
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("native reveal accept: {error:?}"),
                    }
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut bytes = Vec::new();
                while !bytes.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    bytes.push(byte[0]);
                    assert!(bytes.len() < 8192);
                }
                let request = String::from_utf8(bytes).unwrap().to_ascii_lowercase();
                let response = match call {
                    0 => {
                        assert!(request.starts_with("get /eth/v1/beacon/headers/7 "));
                        header.clone()
                    }
                    1 => {
                        assert!(
                            request.starts_with(&format!("get /eth/v2/beacon/blocks/{root:#x} "))
                        );
                        block.clone()
                    }
                    2 => {
                        assert!(request.starts_with("post /eth/v1/beacon/execution_payload_envelopes?broadcast_validation=consensus "));
                        let length: usize = request
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: "))
                            .unwrap()
                            .parse()
                            .unwrap();
                        assert!(length < 64 * 1024);
                        let mut body = vec![0; length];
                        stream.read_exact(&mut body).unwrap();
                        let contents =
                            eth2::types::Pq022SignedEnvelopeContents::<E>::from_ssz_bytes(&body)
                                .unwrap();
                        let envelope = contents.signed_execution_payload_envelope;
                        assert_eq!(envelope.message.beacon_block_root, root);
                        assert_eq!(envelope.message.builder_index, 3);
                        assert_eq!(envelope.signature.leaf_index(), 43);
                        assert!(xmss::v022::verify(
                            &key,
                            &envelope.message.signing_root(domain).0,
                            &envelope.signature
                        ));
                        json!({})
                    }
                    _ => unreachable!(),
                };
                let body = serde_json::to_vec(&response).unwrap();
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
                stream.write_all(&body).unwrap();
            }
        });
        let bn = BeaconNodeHttpClient::new(
            format!("http://{address}").parse().unwrap(),
            Timeouts::set_all(Duration::from_secs(5)),
        )
        .with_consensus_profile(spec.consensus_profile);
        let mut revealed = HashMap::new();
        reveal::<E>(&bn, &spec, &mut journal, &mut revealed)
            .await
            .unwrap();
        assert_eq!(revealed.contains_key(&root), scenario == 0);
        assert_eq!(
            journal
                .plans()
                .filter(|(_, metadata)| metadata.kind == PlanKind::SelectedEnvelope)
                .count(),
            usize::from(scenario == 0)
        );
        server.join().unwrap();
    }
}

#[tokio::test]
async fn native_engine_job_keeps_one_payload_id_and_requires_exact_valid_il_verdict() {
    let kzg = Arc::new(
        kzg::Kzg::new_from_trusted_setup_no_precomp(&kzg::trusted_setup::get_trusted_setup())
            .unwrap(),
    );
    for (status, satisfied, accepted) in [
        ("VALID", Some(true), true),
        ("VALID", Some(false), false),
        ("VALID", None, false),
        ("ACCEPTED", None, false),
    ] {
        let (spec, input, contents) =
            super::tests::fixture(XmssPublicKey::from([0x31; 32]), Hash256::repeat_byte(0x97));
        let hash = contents.payload.block_hash;
        let payload: JsonExecutionPayloadGloas<E> = contents.payload.try_into().unwrap();
        let get_payload = json!({"executionPayload":payload,"blockValue":"0x1",
            "blobsBundle":{"commitments":[],"proofs":[],"blobs":[]},
            "shouldOverrideBuilder":false,"executionRequests":[]});
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let server = thread::spawn(move || {
            let mut methods = Vec::new();
            for index in 0..5 {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(socket) => break socket,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                std::time::Instant::now() < deadline,
                                "missing Engine request {index}"
                            );
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("Engine test accept: {error:?}"),
                    }
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut headers = Vec::new();
                while !headers.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    headers.push(byte[0]);
                    assert!(headers.len() < 8192);
                }
                let headers = String::from_utf8(headers).unwrap().to_ascii_lowercase();
                assert!(headers.contains("authorization: bearer "));
                let length: usize = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                assert!(length < 64 * 1024);
                let mut body = vec![0; length];
                stream.read_exact(&mut body).unwrap();
                let request: Value = serde_json::from_slice(&body).unwrap();
                let method = request["method"].as_str().unwrap();
                methods.push(method.to_string());
                let mut response = json!({"jsonrpc":"2.0","id":request["id"]});
                match index {
                    0 => {
                        assert_eq!(method, "engine_exchangeCapabilities");
                        response["result"] = json!([
                            "engine_getPayloadV8",
                            "engine_forkchoiceUpdatedV5",
                            "engine_newPayloadPqIlV2",
                            "engine_getInclusionListPqV1",
                            "engine_verifyInclusionListPqV1"
                        ]);
                    }
                    1 => {
                        assert_eq!(method, "engine_forkchoiceUpdatedV5");
                        assert_eq!(
                            request["params"][1]["dependencyInclusionMaterials"],
                            json!([])
                        );
                        assert_eq!(
                            request["params"][1]["suggestedFeeRecipient"],
                            json!(Address::repeat_byte(0x45))
                        );
                        response["result"] = json!({"payloadStatus":{"status":"VALID","latestValidHash":null,
                            "validationError":null,"inclusionListSatisfied":true},"payloadId":"0x0102030405060708"});
                    }
                    2 => {
                        assert_eq!(method, "engine_getPayloadV8");
                        assert_eq!(request["params"], json!(["0x0102030405060708"]));
                        response["error"] =
                            json!({"code":-38001,"message":"payload proof job not ready"});
                    }
                    3 => {
                        assert_eq!(method, "engine_getPayloadV8");
                        assert_eq!(request["params"], json!(["0x0102030405060708"]));
                        response["result"] = get_payload.clone();
                    }
                    4 => {
                        assert_eq!(method, "engine_newPayloadPqIlV2");
                        assert_eq!(request["params"].as_array().unwrap().len(), 6);
                        assert_eq!(request["params"][4], json!([]));
                        assert_eq!(request["params"][5], json!([]));
                        response["result"] =
                            json!({"status":status,"latestValidHash":hash,"validationError":null});
                        if let Some(value) = satisfied {
                            response["result"]["inclusionListSatisfied"] = json!(value);
                        }
                    }
                    _ => unreachable!(),
                }
                let body = serde_json::to_vec(&response).unwrap();
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
                stream.write_all(&body).unwrap();
            }
            assert_eq!(
                methods
                    .iter()
                    .filter(|method| *method == "engine_forkchoiceUpdatedV5")
                    .count(),
                1
            );
        });
        let engine = Arc::new(
            HttpJsonRpc::new_with_auth(
                format!("http://{address}").parse().unwrap(),
                Auth::new(JwtKey::from_slice(&[0x51; 32]).unwrap(), None, None).unwrap(),
                None,
            )
            .unwrap()
            .with_consensus_profile(spec.consensus_profile),
        );
        let result = tokio::time::timeout(
            Duration::from_secs(15),
            build::<E>(engine, kzg.clone(), Arc::new(spec), input),
        )
        .await
        .unwrap();
        assert_eq!(
            result.is_ok(),
            accepted,
            "{status}/{satisfied:?}: {:?}",
            result.err()
        );
        server.join().unwrap();
    }
}
