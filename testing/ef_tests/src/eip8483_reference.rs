//! Complete source-pinned native EIP-8483 cases, separate from the older release inventory.
use crate::*;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use types::*;

fn check_roots<E: EthSpec>(path: &Path, entry: &Value) -> Result<(), Error> {
    let pre_fork: ForkName = entry["pre_fork"].as_str().unwrap().parse().unwrap();
    for (filename, fork, root) in [
        ("pre.ssz_snappy", pre_fork, &entry["pre_root"]),
        ("post.ssz_snappy", ForkName::Eip8483, &entry["post_root"]),
    ] {
        if let Some(expected) = root.as_str() {
            let mut state = crate::decode::ssz_decode_state::<E>(
                &path.join(filename),
                &testing_spec::<E>(fork),
            )?;
            let actual = state
                .canonical_root()
                .map_err(|e| Error::InternalError(format!("{e:?}")))?;
            if actual != expected.parse::<Hash256>().unwrap() {
                return Err(Error::NotEqual(format!(
                    "independent {filename} root: expected {expected}, found {actual:?}"
                )));
            }
        } else if path.join(filename).exists() {
            return Err(Error::FailedToParseTest(format!("unexpected {filename}")));
        }
    }
    Ok(())
}

pub fn run_complete_eip8483_reference<E: EthSpec + TypeName>() {
    let manifest: Value = serde_json::from_str(include_str!(
        "../source-pinned/eip8483-66f143ec/manifest.json"
    ))
    .expect("pinned EIP-8483 inventory");
    assert_eq!(
        manifest["revision"],
        "66f143ec87da07452e3059b0954584014043125e"
    );
    let preset = E::name();
    let expected = manifest["cases"][preset]
        .as_object()
        .expect("preset inventory");
    assert_eq!(expected.len(), 44);
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("consensus-spec-tests/tests")
        .join(preset)
        .join("eip8483");
    let mut results = vec![];
    for route in manifest["handlers"][preset]
        .as_object()
        .expect("handler inventory")
        .keys()
    {
        let path = corpus.join(route);
        let mut run = match route.as_str() {
            "fork/fork" => ForkHandler::<E>::default().snapshot_results(&path, ForkName::Eip8483),
            "transition/core" => {
                TransitionHandler::<E>::default().snapshot_results(&path, ForkName::Eip8483)
            }
            "sanity/blocks" => {
                SanityBlocksHandler::<E>::default().snapshot_results(&path, ForkName::Eip8483)
            }
            "operations/validator_pq_registration_request" => {
                OperationsHandler::<E, ValidatorPqRegistrationRequest>::default()
                    .snapshot_results(&path, ForkName::Eip8483)
            }
            "operations/builder_pq_registration_request" => {
                OperationsHandler::<E, BuilderPqRegistrationRequest>::default()
                    .snapshot_results(&path, ForkName::Eip8483)
            }
            "operations/builder_exit_request" => {
                OperationsHandler::<E, BuilderExitRequest>::default()
                    .snapshot_results(&path, ForkName::Eip8483)
            }
            "operations/consolidation_request" => {
                OperationsHandler::<E, ConsolidationRequest>::default()
                    .snapshot_results(&path, ForkName::Eip8483)
            }
            "operations/withdrawal_request" => OperationsHandler::<E, WithdrawalRequest>::default()
                .snapshot_results(&path, ForkName::Eip8483),
            "operations/parent_execution_payload" => {
                OperationsHandler::<E, ParentExecutionPayloadBlock<E>>::default()
                    .snapshot_results(&path, ForkName::Eip8483)
            }
            unknown => panic!("unhandled mandatory EIP-8483 route: {unknown}"),
        };
        assert_eq!(
            run.len(),
            manifest["handlers"][preset][route].as_u64().unwrap() as usize,
            "{route}"
        );
        results.append(&mut run);
    }
    let visited = results
        .iter()
        .map(|r| {
            r.path
                .strip_prefix(&corpus)
                .unwrap()
                .to_str()
                .unwrap()
                .to_string()
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(results.len(), expected.len());
    assert_eq!(visited, expected.keys().cloned().collect());
    let roots = expected
        .iter()
        .enumerate()
        .map(|(case_index, (relative, entry))| {
            let path = corpus.join(relative);
            CaseResult {
                case_index,
                desc: "independent EIP-8483 state roots".into(),
                result: check_roots::<E>(&path, entry),
                path,
            }
        })
        .collect::<Vec<_>>();
    crate::results::assert_tests_pass("eip8483/native", &corpus, &results);
    crate::results::assert_tests_pass("eip8483/independent-roots", &corpus, &roots);
    // Skips can never qualify this source-pinned consumer, in any category.
    assert!(results.iter().chain(&roots).all(|r| r.result.is_ok()));
}
