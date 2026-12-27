---
"piqit": patch
---

The macOS Python wheels now identify the CPU their Rust library supports. This prevents pip from installing the Apple Silicon library on an Intel Mac.
