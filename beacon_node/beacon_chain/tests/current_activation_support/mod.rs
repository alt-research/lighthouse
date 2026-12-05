use eth2::lighthouse_vc::http_client::reqwest;
use execution_layer::{Config, ExecutionLayer};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use task_executor::test_utils::TestRuntime;
use types::{
    Address, ChainSpec, ExecutionPayloadHeader, ExecutionPayloadHeaderFulu, MinimalEthSpec,
};

pub struct NativeExecution {
    child: Option<Child>,
    binary: PathBuf,
    directory: tempfile::TempDir,
    rpc: String,
    engine: String,
    ports: [String; 2],
    runtime: TestRuntime,
    client: reqwest::Client,
    pub owner: Address,
    pub source: String,
    transactions: Vec<Value>,
    records: Vec<String>,
}

impl NativeExecution {
    pub async fn start(binary: PathBuf, spec: &ChainSpec, calldata: Vec<String>) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let repository = std::env::var_os("CURRENT_NATIVE_EL_REPOSITORY")
            .map(PathBuf::from)
            .expect("native pairing requires the pinned EL repository");
        let input = json!({
            "GenesisTime": beacon_chain::test_utils::HARNESS_GENESIS_TIME,
            "ActivationTime": beacon_chain::test_utils::HARNESS_GENESIS_TIME
                + spec.pq_registration_fork_epoch().unwrap().start_slot(8).as_u64() * spec.get_slot_duration().as_secs(),
            "Calldata": calldata,
        });
        let fixture_directory = directory.path().to_path_buf();
        let (source, generated) = tokio::task::spawn_blocking(move || {
            let source = Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&repository)
                .output()
                .unwrap();
            assert!(source.status.success());
            let source = String::from_utf8(source.stdout).unwrap().trim().to_owned();
            assert_eq!(source, "b4c6806913440f7b13a2dc771052513815e3c556");
            let mut generator = Command::new("go")
                .arg("run")
                .arg(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("tests/current_activation_support/genesis.go"),
                )
                .arg(&fixture_directory)
                .current_dir(repository.join("pkg"))
                .env_remove("GOROOT")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            generator
                .stdin
                .take()
                .unwrap()
                .write_all(&serde_json::to_vec(&input).unwrap())
                .unwrap();
            let generated = generator.wait_with_output().unwrap();
            assert!(
                generated.status.success(),
                "{}",
                String::from_utf8_lossy(&generated.stderr)
            );
            let generated: Value = serde_json::from_slice(&generated.stdout).unwrap();
            (source, generated)
        })
        .await
        .unwrap();
        let ports = [free_port(), free_port()];
        let mut node = Self {
            child: None,
            binary,
            directory,
            rpc: format!("http://127.0.0.1:{}", ports[0]),
            engine: format!("http://127.0.0.1:{}", ports[1]),
            ports,
            runtime: TestRuntime::default(),
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap(),
            owner: generated["owner"].as_str().unwrap().parse().unwrap(),
            source,
            transactions: vec![],
            records: vec![],
        };
        for (index, call) in calldata.into_iter().enumerate() {
            node.records.push(format!(
                "0x{}{}",
                hex::encode(node.owner.as_slice()),
                &call[..if index == 8 { 160 } else { 224 }]
            ));
        }
        std::fs::write(node.directory.path().join("jwt.hex"), "42".repeat(32)).unwrap();
        node.launch().await;
        for transaction in generated["transactions"].as_array().unwrap() {
            let hash = node
                .rpc("eth_sendRawTransaction", json!([transaction]))
                .await;
            node.transactions.push(hash);
        }
        node
    }

    async fn launch(&mut self) {
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.directory.path().join("el.log"))
            .unwrap();
        self.child = Some(
            Command::new(&self.binary)
                .arg("--datadir")
                .arg(self.directory.path().join("data"))
                .arg("--override.genesis")
                .arg(self.directory.path().join("genesis.json"))
                .args([
                    "--http.addr",
                    "127.0.0.1",
                    "--http.port",
                    &self.ports[0],
                    "--authrpc.addr",
                    "127.0.0.1",
                    "--authrpc.port",
                    &self.ports[1],
                ])
                .arg("--authrpc.jwtsecret")
                .arg(self.directory.path().join("jwt.hex"))
                .args([
                    "--port",
                    "0",
                    "--maxpeers",
                    "0",
                    "--discovery.v4=false",
                    "--discovery.v5=false",
                    "--bootnodes",
                    "",
                    "--rpc.rate_limit",
                    "0",
                ])
                .stdout(Stdio::from(log.try_clone().unwrap()))
                .stderr(Stdio::from(log))
                .spawn()
                .unwrap(),
        );
        let started = std::time::Instant::now();
        let ready = async {
            loop {
                if self
                    .client
                    .post(&self.rpc)
                    .json(&json!({"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]}))
                    .send()
                    .await
                    .is_ok()
                {
                    assert_eq!(self.rpc("eth_chainId", json!([])).await, "0x539");
                    eprintln!("native EL ready after {:?}", started.elapsed());
                    return;
                }
                assert!(
                    self.child.as_mut().unwrap().try_wait().unwrap().is_none(),
                    "native EL exited: {}",
                    std::fs::read_to_string(self.directory.path().join("el.log")).unwrap()
                );
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(120), ready)
            .await
            .expect("native EL readiness deadline exceeded while replaying persisted history");
    }

    pub async fn rpc(&self, method: &str, params: Value) -> Value {
        let response: Value = self
            .client
            .post(&self.rpc)
            .json(&json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(response.get("error").is_none(), "{method}: {response}");
        response["result"].clone()
    }

    pub async fn genesis_header(&self) -> ExecutionPayloadHeader<MinimalEthSpec> {
        let block = self
            .rpc("eth_getBlockByNumber", json!(["0x0", false]))
            .await;
        ExecutionPayloadHeader::Fulu(ExecutionPayloadHeaderFulu {
            block_hash: block["hash"].as_str().unwrap().parse().unwrap(),
            gas_limit: u64::from_str_radix(
                block["gasLimit"].as_str().unwrap().trim_start_matches("0x"),
                16,
            )
            .unwrap(),
            timestamp: beacon_chain::test_utils::HARNESS_GENESIS_TIME,
            ..Default::default()
        })
    }

    pub async fn check_registration_receipts(&self) {
        assert_eq!(self.transactions.len(), 9);
        for (index, (hash, record)) in self.transactions.iter().zip(&self.records).enumerate() {
            let target = if index == 8 {
                "8483000000000000000000000000000000000002"
            } else {
                "8483000000000000000000000000000000000001"
            };
            let receipt = self.rpc("eth_getTransactionReceipt", json!([hash])).await;
            assert_eq!(
                receipt["status"], "0x1",
                "PoP transaction failed: {receipt}"
            );
            // Amsterdam EIP-7708 places the nonzero ETH transfer before contract LOG0.
            let logs = receipt["logs"].as_array().unwrap();
            assert_eq!(logs.len(), 2, "{receipt}");
            assert_eq!(
                logs[0]["address"],
                "0xfffffffffffffffffffffffffffffffffffffffe"
            );
            assert_eq!(
                logs[0]["topics"],
                json!([
                    "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef",
                    format!("0x{}{}", "0".repeat(24), hex::encode(self.owner.as_slice())),
                    format!("0x{}{}", "0".repeat(24), target),
                ])
            );
            assert_eq!(
                logs[0]["data"],
                format!("0x{:064x}", 500_000_000_000_000_u64)
            );
            assert_eq!(logs[1]["address"], format!("0x{target}"));
            assert_eq!(logs[1]["topics"], json!([]));
            assert_eq!(logs[1]["data"], *record);
        }
    }

    pub fn capture(&self, path: &Path) {
        for name in ["genesis.json", "el.log"] {
            std::fs::copy(self.directory.path().join(name), path.join(name)).unwrap();
        }
        let binary = std::fs::read(&self.binary).unwrap();
        std::fs::write(
            path.join("el-binary-sha256.txt"),
            hex::encode(ethereum_hashing::hash(&binary)),
        )
        .unwrap();
    }

    pub fn layer(&self) -> ExecutionLayer<MinimalEthSpec> {
        ExecutionLayer::from_config(
            Config {
                execution_endpoint: Some(sensitive_url::SensitiveUrl::parse(&self.engine).unwrap()),
                secret_file: Some(self.directory.path().join("jwt.hex")),
                suggested_fee_recipient: Some(self.owner),
                default_datadir: self.directory.path().to_path_buf(),
                ..Default::default()
            },
            self.runtime.task_executor.clone(),
        )
        .unwrap()
    }

    pub async fn restart(&mut self) {
        let mut child = self.child.take().unwrap();
        assert!(
            Command::new("kill")
                .args(["-INT", &child.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        for _ in 0..300 {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success());
                self.launch().await;
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        child.kill().unwrap();
        child.wait().unwrap();
        panic!("native EL did not shut down cleanly");
    }
}

impl Drop for NativeExecution {
    fn drop(&mut self) {
        if std::thread::panicking()
            && let Ok(log) = std::fs::read_to_string(self.directory.path().join("el.log"))
        {
            eprintln!(
                "native EL log tail: {}",
                log.lines()
                    .rev()
                    .take(40)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn free_port() -> String {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string()
}
