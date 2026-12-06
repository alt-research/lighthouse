# PQ fork recovery status

The retained three-node PQ devnet exposed reciprocal peer bans after long EL maintenance. DEBUG logs identify repeated `waggle_ineligible_aggregator` score deductions while both sides use fork-dependent head-state aggregation committees. Each side still validates its own branch, but cannot download the other branch after score isolation. The observed finalized checkpoint remains epoch 757.

The implementation will continue to reject every ineligible announcement before tracking, requesting or verifying a header. During prolonged nonfinality, only the optional peer-score consequence of this head-dependent check will be suppressed. Other rejection penalties, cryptographic checks, resource limits and existing tests remain in force. Finality recovery will automatically restore this penalty policy. This is local peer policy under EIP-8529's SHOULD language, not a change to consensus, roots or wire formats.

The original signing clients have never been stopped or reinitialized. Retained-state CL restarts and logging-only CL recreations are explicitly recorded in campaign captures. No trusted-peer exceptions or disabled validation were used. Implementation and qualification are in progress.
