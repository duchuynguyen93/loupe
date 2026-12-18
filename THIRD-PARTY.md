# Third-party notices

## rawler (LGPL-2.1)

Loupe uses [rawler](https://github.com/dnglab/dnglab) (crate `rawler`, from the dnglab project) for full RAW
decoding, behind the `raw-decode` feature of `loupe-media`. rawler is licensed under the GNU LGPL 2.1.

Loupe's full source is public, so anyone can rebuild Loupe against a modified rawler (point the `rawler`
dependency in `crates/media/Cargo.toml` at your own copy and run `cargo build --release`).

Other dependencies keep their own licenses (MIT / Apache-2.0 / BSD / Zlib); run `cargo tree` or see `Cargo.lock`.
