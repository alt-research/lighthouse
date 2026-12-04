//! Independent Python SSZ/EIP-8529 vectors. These authenticate no gossip or STARK.
use ethereum_hashing::hash_fixed;
use serde::Deserialize;
use ssz::{Decode, Encode};
use ssz_types::VariableList;
use tree_hash::TreeHash;
use types::{
    AggregateAndProofPq, AggregateHeader, AggregateId, AggregatePiece, AttestationProof, EthSpec,
    Hash256, MainnetEthSpec, MinimalEthSpec, ProofChunk, ProofChunkMetadata, SignedAggregateHeader,
    SignedRoot, compute_proof_chunks, compute_proof_chunks_root, proof_from_chunks,
};

#[derive(Deserialize)]
struct Vectors {
    eip_revision: String,
    consensus_revision: String,
    proofs_are_real_starks: bool,
    presets: Vec<Preset>,
}
#[derive(Deserialize)]
struct Preset {
    preset: String,
    proofs: Vec<ProofVector>,
    headers: Vec<HeaderVector>,
}
#[derive(Deserialize)]
struct ProofVector {
    length: usize,
    proof_sha256: Hash256,
    root: Hash256,
    chunk_lengths: Vec<usize>,
    chunk_hashes: Vec<Hash256>,
    branches: Vec<BranchVector>,
}
#[derive(Deserialize)]
struct BranchVector {
    index: usize,
    siblings: Vec<Hash256>,
    ssz_sha256: Hash256,
}
#[derive(Deserialize)]
struct HeaderVector {
    bit_count: usize,
    proof_length: usize,
    header_ssz: String,
    header_root: Hash256,
    signing_root: Hash256,
    signed_header_ssz: String,
    aggregate_id_ssz: String,
    metadata_ssz: String,
    piece_ssz_sha256: Hash256,
    piece_length: usize,
}

fn bytes(value: &str) -> Vec<u8> {
    hex::decode(value.strip_prefix("0x").unwrap()).unwrap()
}
fn hash(value: &[u8]) -> Hash256 {
    Hash256::from(hash_fixed(value))
}
fn proof<E: EthSpec>(length: usize) -> AttestationProof<E> {
    VariableList::new(
        (0..length)
            .map(|i| (i.saturating_mul(17).saturating_add(3) % 251) as u8)
            .collect(),
    )
    .unwrap()
}

fn check<E: EthSpec>(preset: &str) {
    let vectors: Vectors =
        serde_json::from_str(include_str!("../testdata/woof-8529-d8b7046d.json")).unwrap();
    assert_eq!(
        vectors.eip_revision,
        "d8b7046df4a344907247bcc3c0c5fd82834cbf41"
    );
    assert_eq!(
        vectors.consensus_revision,
        "66f143ec87da07452e3059b0954584014043125e"
    );
    assert!(!vectors.proofs_are_real_starks);
    let selected = vectors.presets.iter().find(|v| v.preset == preset).unwrap();
    for vector in &selected.proofs {
        let proof = proof::<E>(vector.length);
        assert_eq!(hash(&proof), vector.proof_sha256);
        let chunks = compute_proof_chunks::<E>(&proof).unwrap();
        assert_eq!(chunks.len(), 64);
        assert_eq!(compute_proof_chunks_root::<E>(&proof), vector.root);
        let (with_branches, root) = ProofChunk::<E>::build_proof_chunks(&proof).unwrap();
        assert_eq!(root, vector.root);
        for (i, chunk) in chunks.iter().enumerate() {
            assert_eq!(chunk.len(), vector.chunk_lengths[i]);
            assert_eq!(hash(chunk), vector.chunk_hashes[i]);
            assert!(with_branches[i].verify_inclusion_proof(vector.root));
        }
        for branch in &vector.branches {
            let chunk = &with_branches[branch.index];
            assert_eq!(chunk.chunk_inclusion_proof.to_vec(), branch.siblings);
            assert_eq!(hash(&chunk.as_ssz_bytes()), branch.ssz_sha256);
        }
        assert_eq!(proof_from_chunks::<E>(chunks.iter()).unwrap(), proof);
    }
    for vector in &selected.headers {
        let wire = bytes(&vector.header_ssz);
        let header = AggregateHeader::<E>::from_ssz_bytes(&wire).unwrap();
        assert_eq!(header.as_ssz_bytes(), wire);
        assert_eq!(header.aggregate.aggregation_bits.len(), vector.bit_count);
        assert_eq!(header.tree_hash_root(), vector.header_root);
        assert_eq!(
            header.signing_root(Hash256::repeat_byte(0xaa)),
            vector.signing_root
        );
        let body = proof::<E>(vector.proof_length);
        let derived = AggregateHeader::from_aggregate_and_proof(&AggregateAndProofPq {
            aggregator_index: header.aggregator_index,
            aggregate: header.aggregate.clone(),
            proof: body.clone(),
        });
        assert_eq!(derived, header);
        let signed_wire = bytes(&vector.signed_header_ssz);
        let signed = SignedAggregateHeader::<E>::from_ssz_bytes(&signed_wire).unwrap();
        assert_eq!(signed.message, header);
        assert_eq!(signed.as_ssz_bytes(), signed_wire);
        let id = AggregateId::from_header(&header);
        assert_eq!(id.as_ssz_bytes(), bytes(&vector.aggregate_id_ssz));
        assert_eq!(id.as_ssz_bytes().len(), 48);
        let metadata_wire = bytes(&vector.metadata_ssz);
        let metadata = ProofChunkMetadata::<E>::from_ssz_bytes(&metadata_wire).unwrap();
        assert_eq!(metadata.as_ssz_bytes(), metadata_wire);
        assert_eq!(metadata_wire.len(), 16);
        let (chunks, _) = ProofChunk::build_proof_chunks(&body).unwrap();
        let piece = AggregatePiece::<E> {
            signed_header: VariableList::new(vec![signed]).unwrap(),
            chunk: chunks[0].clone(),
        };
        assert_eq!(piece.ssz_bytes_len(), vector.piece_length);
        assert_eq!(hash(&piece.as_ssz_bytes()), vector.piece_ssz_sha256);
    }
    let largest = selected.headers.last().unwrap();
    assert_eq!(
        bytes(&largest.signed_header_ssz).len(),
        E::max_signed_aggregate_header_size()
    );
    assert_eq!(largest.piece_length, AggregatePiece::<E>::max_ssz_len());
}

#[test]
fn mainnet_matches_independent_python() {
    check::<MainnetEthSpec>("mainnet");
}
#[test]
fn minimal_matches_independent_python() {
    check::<MinimalEthSpec>("minimal");
}

#[test]
fn authentic_chunks_with_noncanonical_boundaries_do_not_reassemble() {
    let body = proof::<MainnetEthSpec>(65);
    let mut chunks = Vec::from(compute_proof_chunks::<MainnetEthSpec>(&body).unwrap());
    let mut first = chunks[0].to_vec();
    let mut second = chunks[1].to_vec();
    first.push(second.remove(0));
    chunks[0] = VariableList::new(first).unwrap();
    chunks[1] = VariableList::new(second).unwrap();
    assert_eq!(
        chunks.iter().flatten().copied().collect::<Vec<_>>(),
        body.to_vec()
    );
    assert!(proof_from_chunks::<MainnetEthSpec>(chunks.iter()).is_err());
}
