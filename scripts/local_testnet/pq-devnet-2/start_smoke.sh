#!/usr/bin/env bash

# Start the pq-devnet-2 local smoke network described by `smoke.yaml`.
#
# Requires `docker` and `kurtosis`. Build the image first, from the repository root:
#
#   docker build --build-arg FEATURES=spec-minimal -t lighthouse:pq-devnet-2-minimal .

set -Eeuo pipefail

SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
PQ_AGGREGATE_TRANSPORT=${PQ_AGGREGATE_TRANSPORT:-gossipsub}
case "$PQ_AGGREGATE_TRANSPORT" in
    gossipsub) profile_file=smoke.yaml ;;
    waggle) profile_file=waggle.yaml ;;
    announce-pull) profile_file=announce-pull.yaml ;;
    *) echo "PQ_AGGREGATE_TRANSPORT must be gossipsub, waggle or announce-pull" >&2; exit 1 ;;
esac
ENCLAVE_NAME=${ENCLAVE_NAME:-pq-devnet-2-$PQ_AGGREGATE_TRANSPORT-smoke}
NETWORK_PARAMS_FILE=${NETWORK_PARAMS_FILE:-$SCRIPT_DIR/$profile_file}
ETHEREUM_PACKAGE=github.com/ethpandaops/ethereum-package@85627e652359da1fb019c4a71861c4b5eb2a3bb6
LH_IMAGE_NAME=lighthouse:pq-devnet-2-minimal

for tool in docker kurtosis; do
    if ! command -v "$tool" &> /dev/null; then
        echo "$tool command not found. Please install $tool and try again."
        exit 1
    fi
done

if ! docker image inspect "$LH_IMAGE_NAME" &> /dev/null; then
    echo "Image $LH_IMAGE_NAME not found. Build it with:"
    echo "  docker build --build-arg FEATURES=spec-minimal -t $LH_IMAGE_NAME ."
    exit 1
fi

for client in bn vc; do
    image_help=$(docker run --rm --entrypoint lighthouse "$LH_IMAGE_NAME" "$client" --help)
    if [[ "$image_help" != *"--pq-aggregate-transport"* ]]; then
        echo "Image $LH_IMAGE_NAME lacks the consolidated $client transport selector; rebuild it." >&2
        exit 1
    fi
done

kurtosis run --enclave "$ENCLAVE_NAME" "$ETHEREUM_PACKAGE" --args-file "$NETWORK_PARAMS_FILE"

echo "Started. Inspect with: kurtosis enclave inspect $ENCLAVE_NAME"
echo "Stop with: kurtosis enclave rm -f $ENCLAVE_NAME"
