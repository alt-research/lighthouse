//go:build ignore

// Run from the pinned ETH2030 pkg module. Only public disposable test material is read.
package main

import (
	"encoding/hex"
	"encoding/json"
	"fmt"
	"math/big"
	"os"
	"path/filepath"

	"github.com/eth2030/eth2030/core/config"
	"github.com/eth2030/eth2030/core/eips"
	"github.com/eth2030/eth2030/core/types"
	gethcommon "github.com/ethereum/go-ethereum/common"
	gethtypes "github.com/ethereum/go-ethereum/core/types"
	gethcrypto "github.com/ethereum/go-ethereum/crypto"
)

func main() {
	if err := run(); err != nil {
		panic(err)
	}
}

func run() error {
	var input struct {
		GenesisTime, ActivationTime uint64
		Calldata                    []string
	}
	if err := json.NewDecoder(os.Stdin).Decode(&input); err != nil {
		return err
	}
	validator := types.HexToAddress("0x8483000000000000000000000000000000000001")
	builder := types.HexToAddress("0x8483000000000000000000000000000000000002")
	forks := map[string]any{"chainId": 1337, "terminalTotalDifficulty": "0x0", "pqRegistration": &config.PQRegistrationConfig{Profile: config.PQRegistrationHeze2f, Time: &input.ActivationTime, ValidatorAddress: validator, BuilderAddress: builder}}
	for _, name := range []string{"homesteadBlock", "eip155Block", "eip158Block", "byzantiumBlock", "constantinopleBlock", "petersburgBlock", "istanbulBlock", "berlinBlock", "londonBlock", "shanghaiTime", "cancunTime", "pragueTime", "osakaTime", "amsterdamTime"} {
		forks[name] = 0
	}
	alloc := map[string]any{}
	for address, code := range map[types.Address][]byte{types.BuilderDepositRequestAddress: eips.BuilderDepositRuntime(), types.BuilderExitRequestAddress: eips.BuilderExitRuntime(), validator: eips.PQValidatorRegistrationRuntime(), builder: eips.PQBuilderRegistrationRuntime()} {
		account := map[string]any{"balance": "0", "nonce": "0x1", "code": "0x" + hex.EncodeToString(code)}
		var excess *big.Int
		if address == types.BuilderExitRequestAddress {
			excess = new(big.Int).Sub(new(big.Int).Lsh(big.NewInt(1), 256), big.NewInt(1))
		}
		if address == validator || address == builder {
			excess = new(big.Int).Sub(new(big.Int).Lsh(big.NewInt(1), 256), big.NewInt(2))
		}
		if excess != nil {
			account["storage"] = map[string]string{(types.Hash{}).Hex(): types.BytesToHash(excess.Bytes()).Hex()}
		}
		alloc[address.Hex()] = account
	}
	key, err := gethcrypto.HexToECDSA(fmt.Sprintf("%064x", 1))
	if err != nil {
		return err
	}
	sender := gethcrypto.PubkeyToAddress(key.PublicKey)
	alloc[sender.Hex()] = map[string]string{"balance": "100000000000000000000"}
	genesis := map[string]any{"config": forks, "nonce": "0x0", "timestamp": fmt.Sprintf("0x%x", input.GenesisTime), "extraData": "0x", "gasLimit": "0x1c9c380", "difficulty": "0x0", "alloc": alloc}
	raw, err := json.Marshal(genesis)
	if err != nil {
		return err
	}
	if err = os.WriteFile(filepath.Join(os.Args[1], "genesis.json"), raw, 0600); err != nil {
		return err
	}
	txs := []string{}
	for index, calldata := range input.Calldata {
		data, err := hex.DecodeString(calldata)
		if err != nil {
			return err
		}
		target := gethcommon.Address(validator)
		expected := 2516
		if index == 8 {
			target = gethcommon.Address(builder)
			expected = 2484
		}
		if index > 8 || len(data) != expected {
			return fmt.Errorf("invalid registration calldata at %d: length %d", index, len(data))
		}
		tx, err := gethtypes.SignTx(gethtypes.NewTx(&gethtypes.DynamicFeeTx{ChainID: big.NewInt(1337), Nonce: uint64(index), Gas: 2_000_000, GasFeeCap: big.NewInt(2_000_000_000), GasTipCap: big.NewInt(1), To: &target, Value: big.NewInt(500000000000000), Data: data}), gethtypes.LatestSignerForChainID(big.NewInt(1337)), key)
		if err != nil {
			return err
		}
		raw, err := tx.MarshalBinary()
		if err != nil {
			return err
		}
		txs = append(txs, "0x"+hex.EncodeToString(raw))
	}
	return json.NewEncoder(os.Stdout).Encode(map[string]any{"owner": sender.Hex(), "transactions": txs})
}
