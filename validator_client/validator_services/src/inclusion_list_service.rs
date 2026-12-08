use crate::duties_service::DutiesService;
use crate::pq_duty::PqDuty;
use eth2::types::InclusionListDuty;
use futures::future::join_all;
use slot_clock::SlotClock;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, sleep, timeout_at};
use tracing::warn;
use types::{ForkName, Hash256, Slot};
use validator_store::{DutyValidity, ValidatorStore};

pub fn start<S: ValidatorStore + 'static, T: SlotClock + 'static>(
    duties: Arc<DutiesService<S, T>>,
) {
    if !duties.spec.inclusion_lists_scheduled() {
        return;
    }
    duties.executor.clone().spawn(
        async move {
            let clock = &duties.slot_clock;
            let mut last_slot = clock.now();
            loop {
                sleep(
                    clock
                        .duration_to_next_slot()
                        .unwrap_or_else(|| clock.slot_duration()),
                )
                .await;
                let Some(slot) = clock.now() else { continue };
                if last_slot.is_some_and(|previous| previous >= slot) {
                    continue;
                }
                last_slot = Some(slot);
                let fork = duties.spec.fork_name_at_slot::<S::E>(slot);
                if !fork.inclusion_lists_enabled() {
                    continue;
                }
                let Some(remaining) =
                    remaining_until_due(clock, slot, duties.spec.get_inclusion_list_due())
                else {
                    continue;
                };
                let deadline = Instant::now() + remaining;
                // Give the BN time to import the current slot's block while reserving time
                // for the Engine request, signing and publication.
                if !duties.spec.consensus_profile.requires_native_il_materials() {
                    sleep(remaining / 2).await;
                }
                let Some((dependent_root, assignments)) = duties.get_il_duties_for_slot(slot)
                else {
                    continue;
                };
                if timeout_at(
                    deadline,
                    join_all(
                        assignments
                            .into_iter()
                            .map(|duty| publish(&duties, fork, dependent_root, duty)),
                    ),
                )
                .await
                .is_err()
                {
                    warn!(%slot, "Inclusion list publication deadline elapsed");
                }
            }
        },
        "inclusion_list_service",
    );
}

fn remaining_until_due(clock: &impl SlotClock, slot: Slot, due: Duration) -> Option<Duration> {
    clock
        .start_of(slot)?
        .checked_add(due)?
        .checked_sub(clock.now_duration()?)
}

async fn publish<S: ValidatorStore + 'static, T: SlotClock + 'static>(
    duties: &DutiesService<S, T>,
    fork: ForkName,
    dependent_root: Hash256,
    duty: InclusionListDuty,
) {
    let slot = duty.slot;
    let validator_index = duty.validator_index;
    let mut freshness = PqDuty::new(
        fork == ForkName::Pq022,
        DutyValidity::CurrentSlot(slot),
        &duties.slot_clock,
        "inclusion_list",
    );
    if fork == ForkName::Pq022 {
        let Some(deadline) = duties
            .slot_clock
            .start_of(slot)
            .and_then(|start| start.checked_add(duties.spec.get_inclusion_list_due()))
        else {
            return;
        };
        freshness = freshness.with_wall_deadline(deadline, &duties.slot_clock);
    }
    if freshness.check(&duties.slot_clock).is_err() {
        return;
    }
    if duties.spec.consensus_profile.requires_native_il_materials() {
        if fork == ForkName::Pq022 {
            publish_complete(duties, dependent_root, duty, freshness).await;
        }
        return;
    }
    let candidate = freshness
        .wait(
            &duties.slot_clock,
            duties.beacon_nodes.first_success(|beacon_node| {
                let freshness = &freshness;
                async move {
                    freshness
                        .check(&duties.slot_clock)
                        .map_err(|e| format!("{e:?}"))?;
                    let list = beacon_node
                        .get_validator_inclusion_list(slot, validator_index, dependent_root)
                        .await
                        .map_err(|error| format!("{error:?}"))?
                        .data;
                    if list.slot != slot
                        || list.validator_index != validator_index
                        || list.dependent_root != dependent_root
                    {
                        return Err("Beacon node returned a mismatched inclusion list duty".into());
                    }
                    Ok::<_, String>(list)
                }
            }),
        )
        .await
        .map_err(|error| format!("{error:?}"))
        .and_then(|result| result.map_err(|error| error.to_string()));
    let candidate = match candidate {
        Ok(candidate) if !candidate.transactions.is_empty() => candidate,
        Ok(_) => return,
        Err(error) => {
            warn!(%slot, validator_index, %error, "Unable to retrieve inclusion list");
            return;
        }
    };
    if fork == ForkName::Pq022 {
        let signed = match freshness
            .wait(
                &duties.slot_clock,
                duties
                    .validator_store
                    .sign_pq022_inclusion_list(duty.pubkey, candidate),
            )
            .await
        {
            Ok(Ok(list)) => list,
            error => {
                warn!(%slot,validator_index,?error,"Unable to sign native inclusion list");
                return;
            }
        };
        if let Err(error) = duties
            .beacon_nodes
            .broadcast(|node| {
                let signed = &signed;
                let freshness = &freshness;
                async move {
                    freshness
                        .check(&duties.slot_clock)
                        .map_err(|error| format!("{error:?}"))?;
                    node.post_validator_native_inclusion_list_ssz(signed)
                        .await
                        .map_err(|error| format!("{error:?}"))
                }
            })
            .await
        {
            warn!(%slot,validator_index,%error,"Unable to publish native inclusion list to all beacon nodes");
        }
        return;
    }
    let signed = match duties
        .validator_store
        .sign_inclusion_list(duty.pubkey, candidate)
        .await
    {
        Ok(list) => list,
        Err(error) => {
            warn!(%slot, validator_index, ?error, "Unable to sign inclusion list");
            return;
        }
    };
    if let Err(error) = duties
        .beacon_nodes
        .broadcast(|beacon_node| {
            let signed = &signed;
            async move {
                beacon_node
                    .post_validator_inclusion_list(signed, fork)
                    .await
            }
        })
        .await
    {
        warn!(%slot, validator_index, %error, "Unable to publish inclusion list to all beacon nodes");
    }
}

async fn publish_complete<S: ValidatorStore + 'static, T: SlotClock + 'static>(
    duties: &DutiesService<S, T>,
    dependent_root: Hash256,
    duty: InclusionListDuty,
    freshness: PqDuty,
) {
    let slot = duty.slot;
    let index = duty.validator_index;
    let candidate = freshness
        .wait(
            &duties.slot_clock,
            duties.beacon_nodes.first_success(|node| {
                let freshness = &freshness;
                async move {
                    freshness
                        .check(&duties.slot_clock)
                        .map_err(|error| format!("{error:?}"))?;
                    let remaining = remaining_until_due(
                        &duties.slot_clock,
                        slot,
                        duties.spec.get_inclusion_list_due(),
                    )
                    .ok_or_else(|| "native IL candidate duty expired".to_string())?;
                    let candidate = node
                        .get_validator_native_inclusion_candidate(
                            slot,
                            index,
                            dependent_root,
                            remaining,
                        )
                        .await
                        .map_err(|error| format!("{error:?}"))?
                        .data;
                    let list = &candidate.inclusion_list;
                    if list.slot != slot
                        || list.validator_index != index
                        || list.dependent_root != dependent_root
                    {
                        return Err("Beacon node returned a mismatched complete IL duty".into());
                    }
                    candidate.validate_scope()?;
                    Ok::<_, String>(candidate)
                }
            }),
        )
        .await
        .map_err(|error| format!("{error:?}"))
        .and_then(|result| result.map_err(|error| error.to_string()));
    let candidate = match candidate {
        Ok(candidate) if !candidate.inclusion_list.transactions.is_empty() => candidate,
        Ok(_) => return,
        error => {
            warn!(%slot, index, ?error, "Unable to retrieve complete native IL candidate");
            return;
        }
    };
    let signed = match freshness
        .wait(
            &duties.slot_clock,
            duties
                .validator_store
                .sign_pq022_inclusion_list(duty.pubkey, candidate.inclusion_list),
        )
        .await
    {
        Ok(Ok(signed)) => signed,
        error => {
            warn!(%slot, index, ?error, "Unable to sign complete native IL");
            return;
        }
    };
    let package = match types::NativeInclusionPackage8288::new(signed, candidate.material) {
        Ok(package) => package,
        Err(error) => {
            warn!(%slot, index, %error, "Signed native IL scope changed");
            return;
        }
    };
    let result = freshness
        .wait(
            &duties.slot_clock,
            duties.beacon_nodes.broadcast(|node| {
                let package = &package;
                let freshness = &freshness;
                async move {
                    freshness
                        .check(&duties.slot_clock)
                        .map_err(|error| format!("{error:?}"))?;
                    let remaining = remaining_until_due(
                        &duties.slot_clock,
                        slot,
                        duties.spec.get_inclusion_list_due(),
                    )
                    .ok_or_else(|| "native IL publication duty expired".to_string())?;
                    node.post_validator_native_inclusion_package_ssz(package, remaining)
                        .await
                        .map_err(|error| format!("{error:?}"))
                }
            }),
        )
        .await
        .map_err(|error| format!("{error:?}"))
        .and_then(|result| result.map_err(|error| error.to_string()));
    if let Err(error) = result {
        warn!(%slot, index, %error, "Unable to publish complete native IL to all beacon nodes");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duties_service::DutiesServiceBuilder;
    use types::{InclusionList, SignedInclusionListPq022, XmssSignatureV022};
    use validator_test_rig::{
        mock_validator_store::MockValidatorStore, validator_client_harness::ValidatorClientHarness,
    };

    async fn run_publication(mismatch: bool, expire_after_sign: bool) {
        let mut harness = ValidatorClientHarness::new(1).await;
        harness.spec = Arc::new(ForkName::Pq022.make_genesis_spec((*harness.spec).clone()));
        harness.slot_clock.set_slot(1);
        let slot = Slot::new(1);
        let root = Hash256::with_last_byte(9);
        let message = InclusionList {
            slot,
            validator_index: 0,
            dependent_root: root,
            transactions: vec![vec![0x7f, 1].try_into().unwrap()].try_into().unwrap(),
        };
        let mut candidate = message.clone();
        if mismatch {
            candidate.dependent_root = Hash256::with_last_byte(10);
        }
        let clock = harness.slot_clock.clone();
        let store = Arc::new(MockValidatorStore::with_native_il(move |_, message| {
            let clock = clock.clone();
            async move {
                assert!(!mismatch, "a mismatched candidate must not reach signing");
                if expire_after_sign {
                    clock.advance_slot();
                }
                Ok(SignedInclusionListPq022 {
                    message,
                    signature: XmssSignatureV022::empty(),
                })
            }
        }));
        let duties = DutiesServiceBuilder::new()
            .validator_store(store)
            .slot_clock(harness.slot_clock.clone())
            .beacon_nodes(harness.beacon_nodes.clone())
            .executor(harness.test_runtime.task_executor.clone())
            .spec(harness.spec.clone())
            .build()
            .unwrap();
        let get1 = harness
            .mock_beacon_node_1
            .mock_il_candidate(slot, 0, root, &candidate);
        let get2 = harness
            .mock_beacon_node_2
            .mock_il_candidate(slot, 0, root, &candidate);
        let post1 = harness
            .mock_beacon_node_1
            .mock_native_il_publication(message.clone());
        let post2 = harness
            .mock_beacon_node_2
            .mock_native_il_publication(message);
        publish(
            &duties,
            ForkName::Pq022,
            root,
            InclusionListDuty {
                pubkey: harness.pubkeys[0],
                validator_index: 0,
                slot,
            },
        )
        .await;
        // first_success performs its documented second pass only after all candidates fail.
        get1.expect(if mismatch { 2 } else { 1 }).assert();
        get2.expect(if mismatch { 2 } else { 0 }).assert();
        let expected = usize::from(!mismatch && !expire_after_sign);
        post1.expect(expected).assert();
        post2.expect(expected).assert();
    }
    #[tokio::test]
    async fn native_il_publishes_exact_ssz_to_all_configured_nodes() {
        run_publication(false, false).await;
    }
    #[tokio::test]
    async fn native_il_mismatched_candidate_never_reaches_signing() {
        run_publication(true, false).await;
    }
    #[tokio::test]
    async fn native_il_expiry_after_signing_never_publishes() {
        run_publication(false, true).await;
    }
}

#[cfg(test)]
mod complete_tests {
    use super::*;
    use crate::duties_service::DutiesServiceBuilder;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use types::{
        InclusionList, NativeInclusionCandidate8288, NativeInclusionMaterial8288,
        SignedInclusionListPq022, XmssSignatureV022,
    };
    use validator_test_rig::{
        mock_validator_store::MockValidatorStore, validator_client_harness::ValidatorClientHarness,
    };

    async fn run_publication(case: &str) {
        let mut harness = ValidatorClientHarness::new(1).await;
        let mut spec = ForkName::Pq022.make_genesis_spec((*harness.spec).clone());
        spec.consensus_profile = types::ConsensusProfile::Dependency8288Pq022Material;
        spec.pq_fork_version = [0x82, 0x88, 0, 4];
        harness.spec = Arc::new(spec);
        harness.slot_clock.set_slot(1);
        let slot = Slot::new(1);
        let root = Hash256::with_last_byte(9);
        let vectors: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../consensus/types/tests/fixtures/native-il-material/codec.json"
        )))
        .unwrap();
        // These opaque proofs and the mock signer isolate VC routing/scope and
        // deadline behavior; they do not qualify crypto or durable fencing.
        let mut material: NativeInclusionMaterial8288 =
            serde_json::from_value(vectors[1]["material"].clone()).unwrap();
        if case == "empty" {
            material = NativeInclusionMaterial8288::from_parts(
                &types::ProgressiveTransactions::empty(),
                Hash256::ZERO,
                &types::DependencyProof8288::empty(),
            )
            .unwrap();
        }
        let message = InclusionList {
            slot,
            validator_index: 0,
            dependent_root: root,
            transactions: material.decode().unwrap().transactions,
        };
        let original = NativeInclusionCandidate8288 {
            inclusion_list: message.clone(),
            material,
        };
        let mut candidate = original.clone();
        if case == "scope" {
            candidate.inclusion_list.transactions = types::ProgressiveTransactions::empty();
        }
        if case == "duty" {
            candidate.inclusion_list.dependent_root = Hash256::with_last_byte(10);
        }
        let invalid = matches!(case, "scope" | "duty" | "oversize");
        let expire = case == "expire";
        let should_sign = !invalid && case != "empty";
        let clock = harness.slot_clock.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let signed_message = message.clone();
        let store = Arc::new(MockValidatorStore::with_native_il(move |_, message| {
            let clock = clock.clone();
            let calls = calls.clone();
            let expected = signed_message.clone();
            async move {
                assert!(
                    should_sign,
                    "invalid/empty complete candidate reached signing"
                );
                assert_eq!(message, expected);
                calls.fetch_add(1, Ordering::SeqCst);
                if expire {
                    clock.advance_slot();
                }
                Ok(SignedInclusionListPq022 {
                    message,
                    signature: XmssSignatureV022::empty(),
                })
            }
        }));
        let duties = DutiesServiceBuilder::new()
            .validator_store(store)
            .slot_clock(harness.slot_clock.clone())
            .beacon_nodes(harness.beacon_nodes.clone())
            .executor(harness.test_runtime.task_executor.clone())
            .spec(harness.spec.clone())
            .build()
            .unwrap();
        let response = if case == "oversize" {
            " ".repeat(types::MAX_NATIVE_IL_PACKAGE_JSON_BYTES + 1)
        } else {
            serde_json::to_string(&serde_json::json!({"data": candidate})).unwrap()
        };
        let get1 = harness
            .mock_beacon_node_1
            .mock_complete_il_candidate_response(slot, 0, root, response.clone());
        let get2 = harness
            .mock_beacon_node_2
            .mock_complete_il_candidate_response(slot, 0, root, response);
        let post1 = harness
            .mock_beacon_node_1
            .mock_complete_il_publication(original.clone());
        let post2 = harness
            .mock_beacon_node_2
            .mock_complete_il_publication(original);
        let bare_get = harness
            .mock_beacon_node_1
            .mock_il_candidate(slot, 0, root, &message);
        let bare_post = harness
            .mock_beacon_node_1
            .mock_native_il_publication(message);
        publish(
            &duties,
            ForkName::Pq022,
            root,
            InclusionListDuty {
                pubkey: harness.pubkeys[0],
                validator_index: 0,
                slot,
            },
        )
        .await;
        assert_eq!(observed.load(Ordering::SeqCst), usize::from(should_sign));
        get1.expect(if invalid { 2 } else { 1 }).assert();
        get2.expect(if invalid { 2 } else { 0 }).assert();
        let expected = usize::from(should_sign && !expire);
        post1.expect(expected).assert();
        post2.expect(expected).assert();
        bare_get.expect(0).assert();
        bare_post.expect(0).assert();
    }
    #[tokio::test]
    async fn complete_native_il_preserves_original_material_on_all_nodes() {
        run_publication("valid").await;
    }
    #[tokio::test]
    async fn complete_native_il_detached_scope_never_reaches_signing() {
        run_publication("scope").await;
    }
    #[tokio::test]
    async fn complete_native_il_wrong_duty_never_reaches_signing() {
        run_publication("duty").await;
    }
    #[tokio::test]
    async fn complete_native_il_oversize_candidate_never_reaches_signing() {
        run_publication("oversize").await;
    }
    #[tokio::test]
    async fn complete_native_il_available_empty_never_reaches_signing() {
        run_publication("empty").await;
    }
    #[tokio::test]
    async fn complete_native_il_expiry_after_signing_never_publishes() {
        run_publication("expire").await;
    }
}
