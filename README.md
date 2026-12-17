# attributed-string

An attributed string library for Rust, currently in development.

## Development

The initial baseline uses Rust 1.90.0 (edition 2024). Run:

```sh
cargo +1.90 check
cargo +1.90 test
```

The crate is licensed under Apache-2.0. The BigString design references
`textkit-rs` revision `b7831616de52a0f56eccdde4146173c211f73b4d` for
behavioral study; its implementation has not been copied. Source rights and
any required attribution must be resolved before adapting code from it.
The planned `gpui_sum_tree` 0.3.0 dependency declares Apache-2.0 and edition
2024, but does not declare an MSRV. Verify its toolchain and dependency
requirements before adding it. Unicode segmentation is not selected yet.
