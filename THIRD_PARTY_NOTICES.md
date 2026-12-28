# Third-party notices

## virtax host module interface

`crates/ug-abi` declares the layouts and request numbers of three ioctls of `/dev/virtax-control`, and
`crates/ug-mem/src/map.rs` the split of guest memory around 3 GiB. The layouts are those of virtax's
`worker/kernel/zig/abi.zig`, which is licensed GPL-2.0-only OR MIT. Underglass takes it under MIT.
No other code of virtax is in this repository; the parts of virtax under its own licence were read to
learn how a machine is laid out, not copied.

    MIT License
    
    Copyright (c) 2026 Azin Tech Operating Company B.V.
    
    Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
    associated documentation files (the "Software"), to deal in the Software without restriction, including
    without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the
    following conditions:
    
    The above copyright notice and this permission notice shall be included in all copies or substantial
    portions of the Software.
    
    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
    LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO
    EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
    IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE
    USE OR OTHER DEALINGS IN THE SOFTWARE.

## Linux kernel

No kernel code is in this repository. The layouts of the symbol tables, the printk ring and the serial
transmit ring, the ORC unwind tables, maple trees, slabs, mount paths and the lists of modules, BPF
programs and requests are read the way the kernel's sources describe them (Linux 6.18.66, GPL-2.0). The profile in
`profiles/` holds names, addresses and structure offsets of the guest kernel virtax publishes.

## Rust crates, used unmodified as dependencies

| Crate | Licence |
|---|---|
| clap | MIT OR Apache-2.0 |
| iced-x86 (the x86 instruction decoder of `underglass crash`) | MIT |
| flate2 | MIT OR Apache-2.0 |
| libc | MIT OR Apache-2.0 |
| serde, serde_json | MIT OR Apache-2.0 |
| sha2 | MIT OR Apache-2.0 |
| thiserror | MIT OR Apache-2.0 |
| clap_complete, clap_mangen, roff | MIT OR Apache-2.0 |
| toml | MIT OR Apache-2.0 |
| seccompiler (Linux only) | Apache-2.0 OR BSD-3-Clause |

## Typefaces in the pictures and the film

`brand/*.png`, `docs/pictures/*.png` and `media/underglass.mp4` are set in Inter and JetBrains Mono,
both under the SIL Open Font License 1.1. The font files are not in this repository:
`media/lib/fonts.mjs` fetches them from npm (`@fontsource-variable/inter@5.3.2`,
`@fontsource/jetbrains-mono@5.3.1`) when the pictures are drawn.
