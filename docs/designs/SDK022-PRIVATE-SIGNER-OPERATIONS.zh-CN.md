# 独立 PQ/8288 genesis：SDK0.22 签名器准备与恢复

适用于本网络的 SDK0.22 profile；完整 IL/builder 组合必须选择
`eip8288-7188434f-pq780d3d1f-il-v1`。原来的 `eip8288-7188434f-pq780d3d1f-v1`
签名器仍保留，不能把它的配置直接当作完整 IL 材料组合。
本节覆盖新签名器组件；完整网络发布仍须通过 CHECK.md 中 PQ IL/builder、EL 登记、整网和 CI 的后续门槛。
旧 SDK、2404 字节签名、旧缓存和历史网络不能改名后复用为这个 profile。

依据：[ERC-8517](https://eips.ethereum.org/EIPS/eip-8517)、[ERC-8519](https://eips.ethereum.org/EIPS/eip-8519)、
[固定 PQ 源码](https://github.com/ethereum/consensus-specs/tree/780d3d1f6f2d70e54adf277ae124a53b95011bc2/specs/_features/pq)。
SDK 固定为 `9d84a9bf3f07f812c6ad7b7126787defa8db61f4`，签名 1556 字节。
下面的 pruned XMSS 和零填充 VRF 前缀是显式私有 genesis 参数，不声称为规范 full-tree 密钥。

## 构建和命令自检

```bash
cargo build --locked --release -p lighthouse -p lcli --features lighthouse/portable,lcli/portable
./target/release/lcli pq022-keygen --help
./target/release/lcli pq022-init-signer --help
./target/release/lighthouse vc --help | rg 'pq022|vrf-state'
```

## 创建新密钥与公开材料

准备互相独立的 validator、material、history 和 fence 挂载。尤其 fence 必须独立保留，不与历史数据库一起回滚。
以下路径只作为本网络目录示例。主种子及密码文件须由操作者管理，不能使用仓库测试向量中的公开种子。
命令不输出种子或密码，builder 角色不派生 VRF。

```bash
umask 077
mkdir -p /srv/pq2030/{keys,history,network,material}
mkdir -p /srv/pq2030-fence
openssl rand 64 > /srv/pq2030/keys/master.seed
# 由操作者安全创建 /srv/pq2030/keys/password.txt，不在终端参数中放明文密码。
./target/release/lcli pq022-keygen \
  --master-seed-file /srv/pq2030/keys/master.seed \
  --password-file /srv/pq2030/keys/password.txt \
  --chain-id 8288 --role validator --account 0 \
  --first-leaf 0 --last-leaf 65535 \
  --private-pruned-keys --private-vrf-prefix \
  --output-dir /srv/pq2030/material/validator-0
jq '{profile,sdk_revision,chain_id,role,public_key,first_leaf,last_leaf,vrf_root,vrf_slot_limit_exclusive,signing_history_initialized}' \
  /srv/pq2030/material/validator-0/public.json
wc -c /srv/pq2030/material/validator-0/private-prefix.vrf
find /srv/pq2030/material/validator-0 -maxdepth 1 -type f -print
```

检查：`signing_history_initialized` 必须为 `false`；VRF 文件必须为 1028 字节，只包含 root、slot=0 和31个公开兄弟节点。
XMSS 生成范围最多 2²⁰ 个叶，实际网络必须按预计 duty 总量预留。范围耗尽会拒签，不能重置计数器。
公开材料的 `<public_key>.sdk022` 文件是带种子认证的加速缓存，不含签名历史；只能配合对应加密 keystore 使用。

生成 builder 时使用 `--role builder` 和独立 account，不传 `--private-vrf-prefix`。
重复创建已有输出目录会失败，不会覆盖已有材料。中断后产生的不完整目录也不会自动覆盖或修复。

## 创建 genesis 后，显式初始化从未使用的签名器

先把上述公开 XMSS key、VRF root 放进本网络的 EL/CL genesis 输入，创建真正的 genesis 文件。
`--testnet-dir` 中必须存在 SDK0.22 profile 的配置和 genesis；不能用占位 genesis root 初始化签名器。
`GENESIS_VALIDATORS_ROOT` 必须取自该 genesis，初始化命令会再次校验。

```bash
./target/release/lcli --testnet-dir /srv/pq2030/network pq022-init-signer \
  --keystore /srv/pq2030/material/validator-0/keystore.json \
  --password-file /srv/pq2030/keys/password.txt \
  --material-dir /srv/pq2030/material/validator-0 \
  --slashing-protection-db /srv/pq2030/history/slashing_protection.sqlite \
  --fence-root /srv/pq2030-fence \
  --genesis-validators-root "$GENESIS_VALIDATORS_ROOT" --confirm-unused
find /srv/pq2030-fence -name counter.json -exec cat {} \;
sqlite3 /srv/pq2030/history/slashing_protection.sqlite \
  'SELECT profile, first_leaf, last_leaf, next_leaf FROM xmss_leaf_counters_v022;'
```

检查：初始化输出的 root 必须相同，`next_leaf` 必须等于 `first_leaf`，fence 的 key、genesis、范围和计数必须匹配。
初始化只允许真正未使用的历史，支持完成中断的未使用初始化；已用 key、错误网络、禁用 key、缺失/不完整的历史都会失败。

## VC 启动参数与验证

正常的 validator 定义、beacon node 地址等仍按本网络主运维手册设置。以下是此 profile 额外必需的参数：

```text
--pq022-material-dir /srv/pq2030/material/validator-0
--pq022-fence-dir /srv/pq2030-fence
--vrf-state-url /srv/pq2030/material/validator-0/private-prefix.vrf
--pq022-private-vrf-prefix
```

每个 VC 的 material 目录应包含它管理的所有 key 的 `<public_key>.sdk022`。
多个 validator 的 VRF 公开记录需要按 ERC-8517 account 顺序组合或经已验证的 artifact 查询提供。
使用正常的完整树材料时不传 `--pq022-private-vrf-prefix`，原有 full-tree 校验保持严格。
私有前缀只能覆盖 `[0, 2²⁰)` slot；到期必须停止这个有限前缀网络。最新 PQ 激活后不会处理旧 PQ registration 来轮换 VRF 身份，不能用重复登记延长它。完整树通过同一个已登记 root 下的有效后续窗口继续出块，使用下述显式目录选项。不能把零填充分支标为完整树。

启动时会先为每个配置的原生 key 解密并验证缓存身份、完整计数历史和独立 fence，任意一项失败就拒绝启动。
不能再传旧 `--initialize-unused-pq-keys`、旧 XMSS cache URL 或历史 aggregate 传输模式。
block、attestation、aggregate、PTC、preferences、IL 和 envelope 共用同一计数器；不能为不同 duty 复制数据库。

组件检查可使用：

```bash
sqlite3 /srv/pq2030/history/slashing_protection.sqlite \
  'SELECT validator_id, next_leaf FROM xmss_leaf_counters_v022;'
find /srv/pq2030-fence -name counter.json -exec cat {} \;
```

数据库计数在 SDK 调用之前提交，fence 在其后、签名之前持久化。失败或超时仍可能烧掉叶，计数有增加不代表消息已经上链。
最终验收必须同时检查实际区块/投票/证明、Dora/API 和错误注入，不能只看计数器。

## 停机、备份与恢复

先停止所有共享该 SQLite 数据库的签名进程，确认 keystore 和 fence 的 session lock 已释放。
用 SQLite `.backup` 创建一致备份，或者在干净关闭后完整备份数据库及其 WAL/日志材料；
不能只复制仍在使用的主数据库文件。
独立 fence 要保留比数据库快照更新或相同的高水位。恢复时使用原 keystore、对应认证缓存、完整历史和原独立 fence。
VC 的恢复路径只会打开已有状态，不会创建或修复缺失的 fence；过旧数据库遇到较高 fence 会拒签。
禁止用 `--confirm-unused` 恢复已用 key，禁止降低 `counter.json`，禁止仅导入 BLS interchange 后启动原生签名。

## 完整树的后续 VRF 窗口

已有真实完整树 root 的 validator 可改用以下来源；不与 slot-zero URL 或私有前缀选项混用：

```text
--pq022-vrf-window-dir /srv/pq2030/vrf-windows
```

目录必须存在，文件必须为普通文件。每个窗口覆盖2²⁰个 slot，起点 `first` 必须整除2²⁰，且小于2³¹。
文件名为 `<registered_root_without_0x_lowercase>-<first>.vrf`，内容为 root32、first 的4字节 little endian、31个32字节 bottom-up 兄弟节点，共1028字节。
公共分支必须从该 validator 原本的真实完整 VRF 树导出，不能使用测试中的合成 upper anchor。
下面只检查公共记录布局；VC 还会用加密 keystore 派生的 VRF seed 核对整个下层窗口、完整分支和登记 root。

```bash
python3 - /srv/pq2030/vrf-windows "$REGISTERED_VRF_ROOT" "$FIRST_SLOT" <<'PY'
from pathlib import Path
import sys
root = bytes.fromhex(sys.argv[2].removeprefix("0x"))
first = int(sys.argv[3])
assert len(root) == 32 and 0 <= first < 2**31 and first % 2**20 == 0
path = Path(sys.argv[1]) / f"{root.hex()}-{first}.vrf"
assert path.is_file() and not path.is_symlink()
record = path.read_bytes()
assert len(record) == 1028 and record[:32] == root
assert int.from_bytes(record[32:36], "little") == first
print({"file": str(path), "first": first, "limit_exclusive": first + 2**20, "bytes": len(record)})
PY
```

运行时只保留当前及下一个窗口，沿用既有 CPU admission、维护任务和 proposer deadline。
每次 proposer-duty 刷新会重新检查窗口准备状态，接近边界时预热下个窗口。当前窗口缺失或验证失败会拒绝出块；后台读取也有30秒上限。
迁移/恢复时保留原始加密 keystore、VRF seed、同一登记 root 的公共窗口记录，以及原 XMSS 完整历史与独立 fence。
重开窗口不会申请、回收或重置 XMSS 叶，也不会改写登记 root。

组件测试已覆盖2²⁰边界的真实 VC producer、31-bit最后slot、分支方向、错误seed/root/window/branch、缺失/超大/非普通文件和旧 slot-zero 解码拒绝。
测试采用公开固定种子和明确的合成上层 anchor，只证明窗口打开/恢复路径，不声称完成生成整个2³¹叶树的官方 KAT。
完整自有 devnet 和最新提交的全部 CI 仍须在剩余 builder/EL 缺口完成后执行。

## 原生 IL Engine 组件状态（2026-12-08）

原生 profile 使用私有 `engine_newPayloadPqIlV1` 与 IL-aware FCU V5，要求原生
request schema、dependency proof 和本地已认证 IL 视图同时存在。EL genesis 应显式
选择 `dependency8288.inclusionLists = "eth2030-pq-il-v1"` 及
`requests = "pq780d3d1f-xmss022-v1"`。旧四参数私有网络保持原解释。
IL 服务和职责刷新已使用独立调度条件，不依赖仅选旧 schema 的 Heze 判断；读取失败
将停止该次原生构建。638项组件与真实 release 构建通过，完整整网尚未验收。
依赖 IL proof 包、外部 builder、生产登记/退出工具和配对 genesis 仍需继续完成；
不能用当前组件镜像宣告所有8288/PQC行为已覆盖。

## 登记和退出的实际生产签名工具

`pq022-sign-request` 使用本网络的实际本地 `genesis.ssz`，打开已有 keystore、种子认证
的 SDK 缓存、完整 history 和独立 fence；签名路径不调用 unused 初始化，也不创建缺失
的 history/fence。keystore 的显式 ERC-8517 路径必须与本网络 chain ID 和所选角色一致。
路径本身是 keystore 元数据；实际 public key/range 另外通过解密种子和认证材料核对。
工具采用 EL 的私有 SDK022 Keccak ownership domain，完整绑定 chain、contract role、
public key、withdrawal credentials 和 validator VRF root，输出可核验的原始 calldata。
这些地址/域不是上游已分配 ABI。

对仍在线签名的同一 key，先停止其 VC/builder 并保留完整历史，再使用此离线命令。
为新增验证者创建新 key 后，应先按前文在实际 genesis root 下显式初始化这个**从未使用**
的 key；已经使用的 key 直接恢复其完整 DB/fence，不能再运行 unused 初始化。

```bash
./target/release/lcli pq022-sign-request --help
./target/release/lcli --testnet-dir /srv/pq2030/network pq022-sign-request \
  --kind validator-preregistration \
  --keystore /srv/pq2030/material/new-validator/keystore.json \
  --password-file /srv/pq2030/keys/password.txt \
  --material-dir /srv/pq2030/material/new-validator \
  --slashing-protection-db /srv/pq2030/history/new-validator/history.sqlite \
  --fence-root /srv/pq2030-fence \
  --withdrawal-credentials "$(jq -r .withdrawal_credentials /srv/pq2030/bootstrap/new-validator.json)" \
  --vrf-root "$(jq -r .vrf_root /srv/pq2030/material/new-validator/public.json)" \
  --output /srv/pq2030/bootstrap/new-validator-preregistration.json
jq -e '
  .profile == "pq780d3d1f-xmss022-v1" and .request_tag == 7 and
  .to == "0x00000000000000000000000000000000000081b7" and
  ((.signature|length)-2)/2 == 1556 and ((.calldata|length)-2)/2 == 1652
' /srv/pq2030/bootstrap/new-validator-preregistration.json
jq '{sdk_revision,genesis_validators_root,chain_id,kind,public_key,message,leaf_index}' \
  /srv/pq2030/bootstrap/new-validator-preregistration.json
```

builder 使用独立 builder-role key、`--kind builder-preregistration`、credentials，
不传 VRF；结果 tag8、地址 `0x00000000000000000000000000000000000081b8`、calldata1620字节。
validator 退出使用其原完整历史、`--kind voluntary-exit`，不传 credentials/VRF；
结果 tag9、地址 `0x00000000000000000000000000000000000081b9`、calldata1588字节。
builder 的退出仍走其 withdrawal-address 授权的 builder exit request，不能冒用 validator exit。

每个 key 的 preregistration binding 固定：改 credentials 或 VRF root 会拒签，应生成新 key。
相同绑定的精确重试可输出同一已预留 leaf/signature，不消耗新叶，也不降低 counter。
退出、IL、bid 等不同 duty 共用同一个 key 的全局 counter；输出失败仍保留已提交的预留。
输出文件只允许新建，已存在的 JSON 不覆盖。工具不会自行提交交易；提交、fee 查询、
CL binding 入状态后再 deposit、expiry/exit eligibility 和完整整网验收仍须按后续计划完成。

## 独立原生 builder：构建、竞价与选中后揭示

这里的进程管理独立的 builder-role key。它使用实际 EL 的 `getPayloadV8`、FCU V5、
`newPayloadPqIlV2` 和原生 IL 方法，保留完整交易、dependency proof、执行请求、blob
及 cell proofs。VC 只签所提议的共识 block，不代签外部 builder 的 envelope。
本段是主网络运维手册的 builder 部分；完整 EL、CL、聚合服务、VC、Dora 仍须一起验收。

### 启动前核验

按前文创建独立 builder-role 材料，并仅对从未使用的 key 初始化一次 history/fence。
初始化、preregistration 和下面的 builder 进程必须使用同一个绝对 `--fence-root` 路径。
本例的 `/srv/pq2030-fence-builder` 须在初始化时就选定；不能从前文示例的
`/srv/pq2030-fence` 改到一个新目录以继续签名。
使用同一个 key 的完整历史完成 tag8 preregistration，等 binding 真正进入 CL 状态后，
再提交匹配的 builder deposit。`builder_index` 必须取自实际登记结果。
等登记 epoch 真正最终化后才会激活；不能改 finalized checkpoint 或把 genesis 的
未激活 builder 当作活动 builder。工具在首次绑定 journal 前也会执行这个门槛。

使用最终发布构建的 `lcli`。以下路径在节点服务环境内；keystore 所在目录需要允许
创建它旁边的排他 `.lock` 文件。material、keystore、完整 history 与独立 fence 都要保留；
不要把同一 key 交给第二个在线进程。

```bash
/usr/local/bin/lcli pq022-builder --help
test -r /srv/pq2030/network/genesis.ssz
test -r /srv/pq2030/material/builder-0/keystore.json
test -r /srv/pq2030/keys/password.txt
test -r /srv/pq2030/history/builder-0/history.sqlite
test -r /srv/pq2030/network/jwt.hex
test -d /srv/pq2030-fence-builder

PQ_BN=http://127.0.0.1:5052
PQ_BUILDER_INDEX=0 # 用实际已登记的 index 替换
PQ_BUILDER_KEY=$(jq -r .public_key /srv/pq2030/material/builder-0/public.json)
PQ_GENESIS_TIME=$(curl -fsS "$PQ_BN/eth/v1/beacon/genesis" | jq -er .data.genesis_time)
PQ_SLOT_MS=$(curl -fsS "$PQ_BN/eth/v1/config/spec" | jq -er .data.SLOT_DURATION_MS)
PQ_BUILD_SLOT=$(python3 -c 'import sys,time; print(max(0,(time.time_ns()//1000000-int(sys.argv[1])*1000)//int(sys.argv[2]))+1)' "$PQ_GENESIS_TIME" "$PQ_SLOT_MS")
curl -fsS "$PQ_BN/eth/v1/builder/native_inputs/$PQ_BUILD_SLOT/$PQ_BUILDER_INDEX/1" \
  | jq -e --arg key "$PQ_BUILDER_KEY" '
    .data | select(.consensus_profile == "eip8288-7188434f-pq780d3d1f-il-v1") |
    select(.builder_pubkey == $key and .builder_active and .can_cover_bid and
           (.parent_exits_builder|not) and (.builder_banned|not)) |
    {genesis_validators_root,fork,slot,builder_index,builder_pubkey,
     builder_execution_address,fee_recipient,parent_block_root,parent_block_hash,
     parent_is_full,parent_gas_limit,target_gas_limit,
     il_material_count:(.inclusion_list_materials|length),highest_bid}'
```

核对 genesis validators root、chain ID 与本地 genesis/keystore 一致。
`/beacon/genesis` 的 `genesis_fork_version` 对应配置中的 `GENESIS_FORK_VERSION`；
input 的 `fork.current_version` 对应已经激活的 PQ 版本，两者可以不同。
`builder_execution_address` 是 payload coinbase，`fee_recipient` 是 proposer 偏好中的
收款地址，两者独立。父 gas 来自真实保留的 payload 或配置的 genesis anchor，不能用
目标 gas 替代。缺少偏好、完整 IL、活动资格或可用状态时，上述核验必须失败。

### 启动与运行验证

`--bid-value-gwei` 是本进程的固定竞价值；不自动加价，不改变已经提交的同价候选。
真实验证和最新视图不满足时会等待或退让，不能把缺失 IL 视为成功的空列表。
首次生成 journal 需已激活；已有 journal 在远程可用性检查之前恢复，恢复失败即停止。
以下示例使用 minimal preset；主网络配置若使用 mainnet preset，必须相应修改 `--spec`。

```bash
umask 077
mkdir -p /srv/pq2030/builder-journal /srv/pq2030/logs
/usr/local/bin/lcli --spec minimal --testnet-dir /srv/pq2030/network pq022-builder \
  --beacon-node "$PQ_BN" \
  --execution-endpoint http://127.0.0.1:8551 \
  --execution-jwt /srv/pq2030/network/jwt.hex \
  --builder-index "$PQ_BUILDER_INDEX" --bid-value-gwei 1 \
  --keystore /srv/pq2030/material/builder-0/keystore.json \
  --password-file /srv/pq2030/keys/password.txt \
  --material-dir /srv/pq2030/material/builder-0 \
  --slashing-protection-db /srv/pq2030/history/builder-0/history.sqlite \
  --fence-root /srv/pq2030-fence-builder \
  --journal-dir /srv/pq2030/builder-journal \
  > /srv/pq2030/logs/native-builder.log 2>&1 &
PQ_BUILDER_PID=$!
printf '%s\n' "$PQ_BUILDER_PID" > /srv/pq2030/native-builder.pid
kill -0 "$PQ_BUILDER_PID"
rg 'Published durable native builder bid and coverage|Published builder-owned selected native envelope' \
  /srv/pq2030/logs/native-builder.log
sqlite3 -readonly /srv/pq2030/history/builder-0/history.sqlite \
  'SELECT profile,first_leaf,last_leaf,next_leaf FROM xmss_leaf_counters_v022;'
sqlite3 -readonly /srv/pq2030/history/builder-0/history.sqlite \
  'SELECT hex(substr(purpose,32,1)),count(*),min(leaf_index),max(leaf_index) FROM xmss_counter_reservations_v022 GROUP BY purpose;'
sqlite3 -readonly /srv/pq2030/history/builder-0/history.sqlite \
  'SELECT length(manifest_root),hex(manifest_root) FROM xmss_builder_journal_v022;'
```

预留 duty 的末字节：`0A` 为 builder preregistration、`05` 为 bid、`0C` 为私有 coverage、
`06` 为 envelope；全部共享同一 key 的全局叶计数。构建任务重试保持原 payload ID，
slot/parent 失效会取消任务。CPU 验证最多两份，取消异步任务也不提前释放仍工作的 CPU 许可。
bid/coverage 的提交保持前一 slot 的 PTC 截止线；fsync、签名或 HTTP 等待后跨出当前/下一
slot 的候选不会被继续发布。签名前先持久化原始候选；选中后再持久化 envelope 计划。

必须在链上核对实际包含的整个 signed bid 与本 key 的候选完全一致，并看到真实
non-optimistic block 对应的 envelope，而不只看到日志或一个无效的 REST 请求。
上面的组件测试不代替主手册中的真实 EL 验证、登记激活、整网最终化和 Dora 验收。

### 停止、完整恢复与容量

```bash
PQ_BUILDER_PID=$(cat /srv/pq2030/native-builder.pid)
kill -TERM "$PQ_BUILDER_PID"
# 由服务管理器确认进程已经退出，再关闭/备份它使用的数据库。
sqlite3 -readonly /srv/pq2030/history/builder-0/history.sqlite 'PRAGMA quick_check;'
find /srv/pq2030/builder-journal -type f -name 'manifest-*.json' -print
find /srv/pq2030-fence-builder -name counter.json -print
```

完整恢复必须包含同一 key 的整个原生 SQLite 签名历史、它引用的 journal manifest 和
所有保留的候选/envelope body，以及独立的当前 fence。恢复后使用相同 genesis、角色、
key、范围、index 和 fork 参数重启；精确重试复用已记录的 leaf/signature。历史缺失、
manifest/body 损坏、未知的已发布本 key bid、身份不匹配或 fence 比 DB 更新都会拒绝继续。
不能再运行 unused 初始化，也不能用 BLS interchange、只有 counter 的 JSON 或空 journal
替代完整历史。不要用旧 fence 快照覆盖独立保留的当前 fence。

journal 最多32条 live plan、每条64 MiB、逻辑总量256 MiB；新候选额外保留一半预算给
选中后的揭示。真实 finalized checkpoint 推进后才清理本进程的公共候选缓存，签名历史
与 fence 不随缓存清理。达到容量时等待最终化，不能删除未最终化记录或重置签名历史。
