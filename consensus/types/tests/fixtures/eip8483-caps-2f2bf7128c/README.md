# Profile-specific EIP-8483 builder request limits

Generated with unmodified official consensus-specs
`2f2bf7128c2431f947d4c605fbeda819b9301212`, minimal preset. Current EIP-8483
admits 1,024 builder registration requests; the selected older `66f143ec`
profile admits 16. Progressive list limits do not change valid commitment roots.
The generator refuses nonidentical replacements and independently verifies
that the official request-limit check rejects 1,025 records. The Rust decoders
also enforce their profile-specific resource bounds. These additive vectors
do not replace historical roots.
