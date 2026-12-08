//! Real SDK0.22 native IL publication through the minimal-preset HTTP server.
use beacon_chain::{ChainConfig, custody_context::NodeCustodyType};
use eth2::types::EventKind;
use futures::FutureExt;
use reqwest::StatusCode;
use std::time::Duration;
use types::{ChainSpec, Domain, EthSpec, ForkName, Hash256, SignedRoot, Slot, Spec};
type E = Spec;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_il_http_json_ssz_events_and_gossip_keep_real_authentication() {
    use beacon_chain::{chain_config::PqProverConfig, test_utils::HARNESS_GENESIS_TIME};
    use types::{SignedInclusionListPq022, XmssSignatureV022};
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    let keys: Vec<_> = (1..=16)
        .map(|i| xmss::v022::XmssSecretKey::from_pruned_seed(&[i + 0x60; 32], 321..=330).unwrap())
        .collect();
    let vrf = genesis::pq::VrfTree::from_seed(&[0xfa; 32]);
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: vrf.root(),
            withdrawal_credentials: Hash256::repeat_byte(4),
            balance: 32_000_000_000,
        })
        .collect();
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        HARNESS_GENESIS_TIME,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    let mut tester =
        http_api::test_utils::InteractiveTester::<E>::new_with_initializer_and_mutator(
            Some(spec.clone()),
            16,
            Some(Box::new(move |builder| {
                builder
                    .deterministic_keypairs(16)
                    .chain_config(ChainConfig {
                        pq_prover: Some(PqProverConfig::InProcess {
                            threads: 2,
                            allow_unbound_leaves: false,
                        }),
                        verify_envelope_payload_hash_on_cl: false,
                        ..ChainConfig::default()
                    })
                    .genesis_state_ephemeral_store(state)
                    .mock_execution_layer()
            })),
            None,
            http_api::Config::default(),
            false,
            NodeCustodyType::Fullnode,
        )
        .await;
    let slot = Slot::new(1);
    tester.harness.set_current_slot(slot);
    let chain = &tester.harness.chain;
    let (committee, dependent_root) = chain
        .inclusion_list_committee(chain.genesis_block_root, slot)
        .unwrap();
    let index = committee[0];
    let other = committee
        .iter()
        .copied()
        .find(|member| *member != index)
        .unwrap();
    let domain = spec.get_domain(
        slot.epoch(E::slots_per_epoch()),
        Domain::InclusionListCommittee,
        &spec.fork_at_epoch(slot.epoch(E::slots_per_epoch())),
        chain.genesis_validators_root,
    );
    let make = |index: u64, byte: u8| {
        let message = types::InclusionList {
            slot,
            validator_index: index,
            dependent_root,
            transactions: vec![vec![0x7f, byte].try_into().unwrap()]
                .try_into()
                .unwrap(),
        };
        SignedInclusionListPq022 {
            signature: keys[index as usize]
                .sign(&message.signing_root(domain).0, 321)
                .unwrap(),
            message,
        }
    };
    let signed = make(index, 1);
    let second = make(other, 2);
    let mut events = chain
        .event_handler
        .as_ref()
        .unwrap()
        .subscribe_inclusion_list();
    let mut invalid = signed.clone();
    invalid.signature = XmssSignatureV022::empty();
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_list(&invalid)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_list_ssz(&invalid)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    assert!(
        chain
            .inclusion_list_store
            .read()
            .get_native_signed_inclusion_lists(slot, dependent_root, &[index])
            .is_empty()
    );
    assert!(
        tester
            .network_rx
            .network_recv
            .recv()
            .now_or_never()
            .is_none()
    );
    tester
        .client
        .post_validator_native_inclusion_list(&signed)
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .unwrap();
    let EventKind::InclusionListPq022(event) = event else {
        panic!("native IL event required")
    };
    assert_eq!(event.data, signed);
    let network = tokio::time::timeout(
        Duration::from_secs(10),
        tester.network_rx.network_recv.recv(),
    )
    .await
    .unwrap()
    .unwrap();
    let network::NetworkMessage::Publish { messages } = network else {
        panic!("native IL publication required")
    };
    assert!(messages.iter().any(|message|matches!(message,lighthouse_network::PubsubMessage::InclusionListPq022(list) if **list==signed)));
    // An exact retry over the other encoding neither republishes nor changes auth.
    tester
        .client
        .post_validator_native_inclusion_list_ssz(&signed)
        .await
        .unwrap();
    assert!(
        tester
            .network_rx
            .network_recv
            .recv()
            .now_or_never()
            .is_none()
    );
    let mut another_signature = signed.clone();
    another_signature.signature = keys[index as usize]
        .sign(&signed.message.signing_root(domain).0, 322)
        .unwrap();
    tester
        .client
        .post_validator_native_inclusion_list_ssz(&another_signature)
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(event,EventKind::InclusionListPq022(event) if event.data==another_signature));
    let network = tokio::time::timeout(
        Duration::from_secs(10),
        tester.network_rx.network_recv.recv(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        matches!(network,network::NetworkMessage::Publish {messages} if messages.iter().any(|message|matches!(message,lighthouse_network::PubsubMessage::InclusionListPq022(list) if **list==another_signature)))
    );
    assert!(
        !chain
            .inclusion_list_store
            .read()
            .seen_twice(slot, dependent_root, index)
    );
    assert!(
        chain
            .inclusion_list_store
            .read()
            .seen_two_valid_messages(slot, dependent_root, index)
    );
    tester
        .client
        .post_validator_native_inclusion_list_ssz(&second)
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(event,EventKind::InclusionListPq022(event) if event.data==second));
    let stored = chain
        .inclusion_list_store
        .read()
        .get_native_signed_inclusion_lists(slot, dependent_root, &[index, other]);
    assert_eq!(stored.len(), 2);
    assert!(stored.contains(&signed));
    assert!(stored.contains(&second));
    assert!(
        chain
            .inclusion_list_store
            .read()
            .get_signed_inclusion_lists(slot, dependent_root, &[index, other])
            .is_empty()
    );
    let historical = types::SignedInclusionList {
        message: signed.message,
        signature: bls::Signature::empty(),
    };
    assert_eq!(
        tester
            .client
            .post_validator_inclusion_list(&historical, ForkName::Pq)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
}
