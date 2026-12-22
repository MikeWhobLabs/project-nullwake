# Third-Party Notices

This document lists third-party software dependencies and public-domain / Creative Commons research datasets distributed with or referenced by Project Nullwake.

---

## 1. Third-Party Voynich Manuscript Sources & Scholarly Attribution

- **Yale Beinecke Rare Book and Manuscript Library — MS 408 (Voynich Manuscript):** Folio catalog metadata references the public-domain 15th-century manuscript (`https://collections.library.yale.edu/catalog/2002046`). Zero folio scan images are redistributed in this repository.
- **Voynich Transcription Excerpts (`ZL3b`, `IT2a`, `VT0e`, `CD2a`) — CC0 1.0 Public Domain Dedication:** Redistributed from `https://www.voynich.nu/` in accordance with the Creative Commons CC0 license stated at `https://www.voynich.nu/roadmap.html#cop`.
  - Scholarly acknowledgements: **René Zandbergen** and **Gabriel Landini** (Zandbergen–Landini `ZL3b` Extended EVA), **Takeshi Takahashi** (`IT2a` transliteration), `VT0e` (`voynichese.com` variant derivative), and **Prescott Currier** / **Mary D'Imperio** (`CD2a` Currier alphabet transliteration).
- **Perseus Digital Library — Pliny *Naturalis Historia* Book 20:** Metadata provenance (`controls/pliny_nh20_latin_control_meta.json`) cites Karl Friedrich Theodor Mayhoff (Teubner, 1906) and PerseusDL `canonical-latinLit` (`phi0978.phi001.perseus-lat2.xml`, Tufts University / Annette Gessner, repository license `CC BY-SA 4.0`). Raw text and `frozen_model_package.json` are excluded from `v0.1.0` pending clearance (`DATA_PROVENANCE.md`).
- **Research Hypothesis Attribution:** The CASE-002 rotating-wheel / astronomical-arithmetic mechanical generation hypothesis evaluated in M8A–M9A was proposed by **Andy Funke** (`NOTICE`).
- **Greshko (2025) Naibbe Cipher Tables (`cases/CASE-002-VOYNICH/research_corpus/controls/naibbe_tables_greshko_2025.csv`) — Modified MIT License:**
  - Pinned verbatim from `https://github.com/greshko/naibbe-cipher` commit `5145f526b52741a6dca14201147f687e62c7162e` (`references/naibbe_tables.csv`, SHA-256 `4e7cfd54b7ec66515d39a51e11ec97e8e19b643b0b189124eebc3982e707dcec`).
  - Required citation: **Greshko, Michael A. (2025). *The Naibbe cipher: a substitution cipher that encrypts Latin and Italian as Voynich Manuscript-like ciphertext.* Cryptologia. https://doi.org/10.1080/01611194.2025.2566408**
  - *Modified MIT License Notice (verbatim):* Copyright (c) 2025, Michael A. Greshko. Permission is hereby granted, free of charge, to any person obtaining a copy of this software, datasets, and associated documentation files (the "Software and Datasets"), to deal in the Software and Datasets without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software and Datasets, and to permit persons to whom the Software and Datasets is furnished to do so, subject to the following conditions: (1) The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software and Datasets. (2) Any publications making use of the Software and Datasets, or any substantial portions thereof, shall cite the original *Cryptologia* publication listed above. THE SOFTWARE AND DATASETS ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE AND DATASETS.

---

## 2. Third-Party Rust Crate Dependencies (`Cargo.lock`, 69 External Crates)

All 69 resolved dependencies in `Cargo.lock` carry permissive licenses compatible with `Apache-2.0`. Notice for `(MIT OR Apache-2.0) AND Unicode-3.0` (`unicode-ident`) and `BSD-2-Clause` (`zerocopy`, `zerocopy-derive`) is retained below:

| Crate | Version | SPDX License | Repository |
|---|---|---|---|
| `anstream` | `1.0.0` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `anstyle` | `1.0.14` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `anstyle-parse` | `1.0.0` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `anstyle-query` | `1.1.5` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `anstyle-wincon` | `3.0.11` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `bitflags` | `2.13.2` | `MIT OR Apache-2.0` | https://github.com/bitflags/bitflags |
| `block-buffer` | `0.10.4` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cfg-if |
| `clap` | `4.6.8` | `MIT OR Apache-2.0` | https://github.com/clap-rs/clap |
| `clap_builder` | `4.6.7` | `MIT OR Apache-2.0` | https://github.com/clap-rs/clap |
| `clap_derive` | `4.6.8` | `MIT OR Apache-2.0` | https://github.com/clap-rs/clap |
| `clap_lex` | `1.1.2` | `MIT OR Apache-2.0` | https://github.com/clap-rs/clap |
| `colorchoice` | `1.0.5` | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle.git |
| `cpufeatures` | `0.2.17` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `crypto-common` | `0.1.7` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `digest` | `0.10.7` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/equivalent |
| `errno` | `0.3.15` | `MIT OR Apache-2.0` | https://github.com/lambda-fairy/rust-errno |
| `fastrand` | `2.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/fastrand |
| `generic-array` | `0.14.7` | `MIT` | https://github.com/fizyk20/generic-array.git |
| `getrandom` | `0.4.3` | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `getrandom` | `0.2.17` | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `hashbrown` | `0.17.1` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `heck` | `0.5.0` | `MIT OR Apache-2.0` | https://github.com/withoutboats/heck |
| `hex` | `0.4.3` | `MIT OR Apache-2.0` | https://github.com/KokaKiwi/rust-hex |
| `indexmap` | `2.14.2` | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/indexmap |
| `is_terminal_polyfill` | `1.70.2` | `MIT OR Apache-2.0` | https://github.com/polyfill-rs/is_terminal_polyfill |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | https://github.com/dtolnay/itoa |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` | https://github.com/rust-lang/libc |
| `libm` | `0.2.16` | `MIT` | https://github.com/rust-lang/compiler-builtins |
| `linux-raw-sys` | `0.12.1` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/sunfishcode/linux-raw-sys |
| `memchr` | `2.8.3` | `Unlicense OR MIT` | https://github.com/BurntSushi/memchr |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` | https://github.com/matklad/once_cell |
| `once_cell_polyfill` | `1.70.2` | `MIT OR Apache-2.0` | https://github.com/polyfill-rs/once_cell_polyfill |
| `ppv-lite86` | `0.2.21` | `MIT OR Apache-2.0` | https://github.com/cryptocorrosion/cryptocorrosion |
| `proc-macro2` | `1.0.107` | `MIT OR Apache-2.0` | https://github.com/dtolnay/proc-macro2 |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | https://github.com/dtolnay/quote |
| `rand` | `0.8.8` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_chacha` | `0.3.1` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_core` | `0.6.4` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `r-efi` | `6.0.0` | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | https://github.com/r-efi/r-efi |
| `rustix` | `1.1.6` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/rustix |
| `serde` | `1.0.229` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_core` | `1.0.229` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive` | `1.0.229` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.154` | `MIT OR Apache-2.0` | https://github.com/serde-rs/json |
| `serde_spanned` | `0.6.9` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `sha2` | `0.10.9` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `strsim` | `0.11.1` | `MIT` | https://github.com/rapidfuzz/strsim-rs |
| `syn` | `3.0.10` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `tempfile` | `3.27.0` | `MIT OR Apache-2.0` | https://github.com/Stebalien/tempfile |
| `thiserror` | `2.0.21` | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | `2.0.21` | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `toml` | `0.8.23` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_datetime` | `0.6.11` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_edit` | `0.22.27` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_write` | `0.1.2` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `typenum` | `1.20.1` | `MIT OR Apache-2.0` | https://github.com/paholg/typenum |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | https://github.com/dtolnay/unicode-ident |
| `utf8parse` | `0.2.2` | `Apache-2.0 OR MIT` | https://github.com/alacritty/vte |
| `version_check` | `0.9.5` | `MIT/Apache-2.0` | https://github.com/SergioBenitez/version_check |
| `wasi` | `0.11.1+wasi-snapshot-preview1` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/wasi |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `winnow` | `0.7.15` | `MIT` | https://github.com/winnow-rs/winnow |
| `zerocopy` | `0.8.63` | `BSD-2-Clause OR Apache-2.0 OR MIT` | https://github.com/google/zerocopy |
| `zerocopy-derive` | `0.8.63` | `BSD-2-Clause OR Apache-2.0 OR MIT` | https://github.com/google/zerocopy |
| `zmij` | `1.0.23` | `MIT` | https://github.com/dtolnay/zmij |
