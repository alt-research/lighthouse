use crate::task_spawner::TaskSpawner;
use beacon_chain::{BeaconChain, BeaconChainTypes};
use eth2::types::EndpointVersion;
use lighthouse_network::PubsubMessage;
use lighthouse_network::rpc::methods::MetaData;
use network::{AggregateDisseminationSenders, NetworkMessage, ValidatorSubscriptionMessage};
use parking_lot::RwLock;
use std::sync::Arc;
use tokio::sync::mpsc::{Sender, UnboundedSender};
use types::{ChainSpec, EthSpec, ForkName};
use warp::Rejection;
use warp::filters::BoxedFilter;

pub type ResponseFilter = BoxedFilter<(warp::reply::Response,)>;
pub type AnyVersionFilter = BoxedFilter<(EndpointVersion,)>;
pub type EthV1Filter = BoxedFilter<()>;
pub type ChainFilter<T> = BoxedFilter<(Arc<BeaconChain<T>>,)>;
pub type NotWhileSyncingFilter = BoxedFilter<(Result<(), Rejection>,)>;
pub type TaskSpawnerFilter<T> = BoxedFilter<(TaskSpawner<<T as BeaconChainTypes>::EthSpec>,)>;
pub type ValidatorSubscriptionTxFilter = BoxedFilter<(Sender<ValidatorSubscriptionMessage>,)>;
pub type NetworkTxFilter<T> =
    BoxedFilter<(UnboundedSender<NetworkMessage<<T as BeaconChainTypes>::EthSpec>>,)>;
pub type AggregateDisseminationFilter<T> =
    BoxedFilter<(AggregateDisseminationSenders<<T as BeaconChainTypes>::EthSpec>,)>;
pub type OptionalConsensusVersionHeaderFilter = BoxedFilter<(Option<ForkName>,)>;
pub type ConsensusVersionHeaderFilter = BoxedFilter<(ForkName,)>;

pub fn from_meta_data<E: EthSpec>(
    meta_data: &RwLock<MetaData<E>>,
    spec: &ChainSpec,
) -> eth2::types::MetaData {
    let meta_data = meta_data.read();
    let format_hex = |bytes: &[u8]| format!("0x{}", hex::encode(bytes));

    let seq_number = *meta_data.seq_number();
    let attnets = format_hex(&meta_data.attnets().clone().into_bytes());
    let syncnets = format_hex(
        &meta_data
            .syncnets()
            .cloned()
            .unwrap_or_default()
            .into_bytes(),
    );

    if matches!(&*meta_data, MetaData::V4(_)) {
        eth2::types::MetaData::V4(eth2::types::MetaDataV4 {
            seq_number,
            attnets,
            custody_group_count: meta_data.custody_group_count().copied().unwrap_or_default(),
        })
    } else if spec.is_peer_das_scheduled() {
        eth2::types::MetaData::V3(eth2::types::MetaDataV3 {
            seq_number,
            attnets,
            syncnets,
            custody_group_count: meta_data.custody_group_count().cloned().unwrap_or_default(),
        })
    } else {
        eth2::types::MetaData::V2(eth2::types::MetaDataV2 {
            seq_number,
            attnets,
            syncnets,
        })
    }
}

/// Publish a message to the libp2p pubsub network.
pub fn publish_pubsub_message<E: EthSpec>(
    network_tx: &UnboundedSender<NetworkMessage<E>>,
    message: PubsubMessage<E>,
) -> Result<(), warp::Rejection> {
    publish_network_message(
        network_tx,
        NetworkMessage::Publish {
            messages: vec![message],
        },
    )
}

/// Publish a message to the libp2p pubsub network.
pub fn publish_pubsub_messages<E: EthSpec>(
    network_tx: &UnboundedSender<NetworkMessage<E>>,
    messages: Vec<PubsubMessage<E>>,
) -> Result<(), warp::Rejection> {
    publish_network_message(network_tx, NetworkMessage::Publish { messages })
}

/// Publish a message to the libp2p network.
pub fn publish_network_message<E: EthSpec>(
    network_tx: &UnboundedSender<NetworkMessage<E>>,
    message: NetworkMessage<E>,
) -> Result<(), warp::Rejection> {
    network_tx
        .send(network::observe_publication(message, true))
        .map_err(|e| {
            warp_utils::reject::custom_server_error(format!(
                "unable to publish to network channel: {}",
                e
            ))
        })
}

#[cfg(test)]
mod native_metadata_tests {
    use super::*;
    use lighthouse_network::rpc::methods::{MetaDataV3, MetaDataV4};
    use types::Spec;

    #[test]
    fn native_pq_metadata_identity_json_omits_removed_syncnets() {
        let spec = Spec::default_spec();
        let native = RwLock::new(MetaData::V4(MetaDataV4::<Spec> {
            seq_number: 19,
            attnets: Default::default(),
            custody_group_count: 8,
        }));
        let output = from_meta_data(&native, &spec);
        let json = serde_json::to_value(&output).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"seq_number":"19", "attnets":"0x0000000000000000", "custody_group_count":"8"})
        );
        assert!(matches!(
            serde_json::from_value::<eth2::types::MetaData>(json).unwrap(),
            eth2::types::MetaData::V4(_)
        ));
        let old = RwLock::new(MetaData::V3(MetaDataV3::<Spec> {
            seq_number: 18,
            attnets: Default::default(),
            syncnets: Default::default(),
            custody_group_count: 8,
        }));
        assert!(
            serde_json::to_value(from_meta_data(&old, &spec))
                .unwrap()
                .get("syncnets")
                .is_some()
        );
    }
}
