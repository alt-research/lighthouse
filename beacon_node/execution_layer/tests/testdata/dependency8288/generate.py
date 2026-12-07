"""Independent CC0 vectors for the EIP7188434f experimental keyed profile.

No client implementation is imported. Proof data here tests codec/hash semantics;
real native signature and block acceptance use the separately captured SDK proof.
"""
import json
from pathlib import Path
import rlp
from Crypto.Hash import keccak


def h(raw):
    return keccak.new(digest_bits=256, data=raw).digest()


def make(name, declarations, keys=(), proof=False, assertion=False, explicit=False):
    message = b'\x33' * 32 if explicit else bytes(32)
    declaration = bytes(31) + b'\x10' + message + b'\x42' * 32
    frames = []
    if proof:
        frames.append([3, 0, b'\x44' * 20, [1000, 0], 0, b'\x01' * 32 + bytes(32) + bytes(5)])
    frames.extend([[5, 0, b'', [3000 * declarations, 0], 0, declaration * declarations],
                   [1, 3, b'', [10000, 0], 0, b'']])
    if assertion:
        frames.append([4, 0, b'', [1000, 0], 0, bytes(80)])
    fields = [1337, list(keys), 3, b'\x11' * 20, frames, [10**12, 1], []]
    raw = b'\x06' + rlp.encode(fields)
    projected = []
    proof_digests = []
    for frame in frames:
        if frame[0] != 3:
            projected.append(frame)
        else:
            data = frame[5]
            projected.append(frame[:5] + [[data[:64], len(data) - 64]])
            proof_digests.append(h(data[64:]))
    sig_hash = h(b'\x06' + rlp.encode(fields[:4] + [projected] + fields[5:]))
    resolved = message if explicit else sig_hash
    return dict(name=name, raw='0x' + raw.hex(), signature_hash='0x' + sig_hash.hex(),
                transaction_hash='0x' + h(b'\x06' + rlp.encode([sig_hash, h(b''.join(proof_digests))])).hex(),
                dependencies=[dict(message='0x' + resolved.hex(), key='0x' + (b'\x42' * 32).hex())],
                native_digest='0x' + h(b'\x42' * 32 + resolved).hex())


vectors = [make('zero-message', 1), make('explicit-message', 1, explicit=True),
           make('duplicate-declarations-17', 17), make('duplicate-declarations-256', 256),
           make('keyed-assert-long-zero-data', 1, keys=[1, 257], assertion=True),
           make('leading-proof-and-keyed-mode5', 1, keys=[1], proof=True),
           make('proof-dependency-and-assert', 2, keys=[1, 257], proof=True, assertion=True)]
pairs = [(b'\x22' * 32, b'\x11' * 32), (b'\x11' * 32, b'\x22' * 32), (b'\x11' * 32, b'\x22' * 32)]
data = b''.join(bytes(31) + b'\x10' + message + key for message, key in pairs)
fields = [1337, [], 3, b'\x11' * 20, [[5, 0, b'', [9000, 0], 0, data], [1, 3, b'', [10000, 0], 0, b'']], [10**12, 1], []]
raw = b'\x06' + rlp.encode(fields)
sig_hash = h(raw)
vectors.append(dict(name='native-key-order-differs-from-eip-message-order', raw='0x' + raw.hex(), signature_hash='0x' + sig_hash.hex(), transaction_hash='0x' + h(b'\x06' + rlp.encode([sig_hash, h(b'')])).hex(), dependencies=[dict(message='0x' + message.hex(), key='0x' + key.hex()) for message, key in sorted(set(pairs))], native_digest='0x' + h(b''.join(key + message for key, message in sorted({(key, message) for message, key in pairs}))).hex()))
Path(__file__).with_name('vectors.json').write_text(json.dumps(dict(eip='7188434ff8a816c192663fb8b150ae344ad52fa3', profile='eip8288-7188434f-leanvm022-v1', vectors=vectors), indent=2) + '\n')
