# Guitar body

`guitar-body.step` was modelled by the maintainer of FluutCAM and is part of this repository, under its licence (MIT OR Apache-2.0). It is a large real part: one solid with rounded edges that run out on walls, pockets and holes.

`crates/fluut-cli/tests/guitar_body.rs` calculates every toolpath in `guitar-body.fluut` and simulates every Setup, so a toolpath that is added to the project is tested without a change to the code. The test takes many minutes and is not part of the usual run:

```bash
cargo test --release -p fluut-cli --test guitar_body -- --ignored --nocapture
```
