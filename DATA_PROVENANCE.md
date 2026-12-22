# Data Provenance and Redistribution Boundary

Project Nullwake distinguishes strictly between **original Apache-2.0 software**, **original documentation**, **redistributable third-party datasets**, **excluded external controls requiring separate clearance**, and **privately retained historical case archives**.

---

## 1. Asset Category Separation

| Category | Paths in Public Repository | License / Status | Owner / Custodian |
|---|---|---|---|
| **Original Software** | `crates/nullwake-research/`, `crates/nullwake-sim/`, `crates/nullwake-voynich/`, `crates/nullwake/` | `Apache-2.0` | MikeWhob Labs LLC |
| **Original Research Documentation** | `docs/`, `README.md`, `ROADMAP.md`, `M8E_EVALUATOR_INSTRUCTIONS.md` | `Apache-2.0` (software & framework docs); scientific attribution retained | MikeWhob Labs LLC |
| **Synthetic Validation Fixtures** | `configs/examples/`, `evidence/`, `fixtures/`, `cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/` | `Apache-2.0` / non-historical synthetic test data | MikeWhob Labs LLC |
| **Voynich Manuscript Catalog References** | Folio metadata citing `https://collections.library.yale.edu/catalog/2002046` | Public Domain 15th-century MS 408 (reference links only; zero scan images bundled) | Beinecke Rare Book & Manuscript Library, Yale University |
| **Voynich IVTFF Transcriptions (`ZL3b`, `IT2a`, `VT0e`, `CD2a`)** | `cases/CASE-002-VOYNICH/sources/raw/*.ivtff.txt`, `cases/CASE-002-VOYNICH/research_corpus/sources/raw/*.ivtff.txt` | **CC0 1.0 Public Domain Dedication** (`voynich.nu/roadmap.html#cop`, verified upstream) | Prepared & dedicated by René Zandbergen et al. (see `THIRD_PARTY_NOTICES.md`) |
| **Greshko (2025) Naibbe Cipher Tables** | `cases/CASE-002-VOYNICH/research_corpus/controls/naibbe_tables_greshko_2025.csv` (+ metadata JSON) | **Modified MIT License** (requires copyright notice + *Cryptologia* citation; pinned commit `5145f526...`, SHA-256 `4e7cfd54...`) — **Voynich-B prior exposure flagged** | Michael A. Greshko (`greshko/naibbe-cipher`, see `THIRD_PARTY_NOTICES.md`) |
| **Pliny *Naturalis Historia* Book 20 Latin Control** | `cases/CASE-002-VOYNICH/research_corpus/controls/pliny_nh20_latin_excerpt.txt` & embedded copy in `frozen_model_package.json` | **EXCLUDED / BLOCKED PENDING CLEARANCE** (metadata only retained in `pliny_nh20_latin_control_meta.json`) | Derived from PerseusDL / Teubner 1906 XML (`CC BY-SA 4.0` upstream repo) |
| **CASE-001 Dyatlov Pass Archival Scans & Working Logs** | Retained privately outside this repository (`cases/CASE-001-DYATLOV/`) | **PRIVATE / NOT INCLUDED** (contains third-party JPGs without cleared redistribution rights) | Various archival hosts; retained solely in private workspace |
| **Third-Party Rust Dependencies** | `Cargo.lock` (69 external crates) | Permissive OSI/FSF-approved licenses compatible with `Apache-2.0` | Respective crate authors (`THIRD_PARTY_NOTICES.md`) |

---

## 2. Upstream File-Level Audit: Voynich Transcriptions (`voynich.nu`)

Verified directly against `https://www.voynich.nu/roadmap.html#cop`:
> *"been collected from different sources and have always been in the public domain. More specifically, they are being made available at this web site in accordance with the Creative Commons CC0 licence"*

Included witnesses and lineage boundaries preserved in `cases/CASE-002-VOYNICH/`:
- `ZL3b` (`https://www.voynich.nu/data/ZL3b-n.txt`): Zandbergen–Landini transliteration, Extended EVA (`Eva-`), `IndependentPrimary`.
- `IT2a` (`https://www.voynich.nu/data/IT2a-n.txt`, from `LSI_ivtff_0d.txt`): Takeshi Takahashi transliteration (`EvaT`), `IndependentPrimary`.
- `VT0e` (`https://www.voynich.nu/data/VT0e-n.txt`): `voynichese.com` variant derived from Takahashi/IVTFF, tagged as derivative sensitivity control (`DerivedWithKnownAncestry`), never counted as independent corroboration.
- `CD2a` (`https://www.voynich.nu/data/CD2a-n.txt`): Currier transliteration (`Curr` alphabet), separate historical lineage.

---

## 3. Pliny Control Clearance & Disposition (`BLOCKED` for Direct Redistribution)

During M8C (`H2-VERBOSE-CIPHER-V1`), Nullwake used a `23,704`-byte (`3,500` words, `292` lines) normalized Latin plaintext excerpt from Pliny the Elder's *Naturalis Historia* Book XX, which was also embedded verbatim inside `frozen_model_package.json` (`17f535f7af9bc8f4fa1b4965621882d00aa58355bd51ee4d124a6e76c7b412f8`) during M8E-A.

### Upstream File-Level Audit Findings
1. **Upstream TEI Header (`phi0978.phi001.perseus-lat2.xml`):** Records Karl Friedrich Theodor Mayhoff (Lipsiae: Teubner, 1906) as print source, Perseus Project / Tufts University & Annette Gessner (Universität Leipzig) as digital editors, funded by Google Digital Humanities Awards Program, and `<publicationStmt><p>Unpublished electronic edition</p></publicationStmt>`.
2. **Upstream Repository README (`PerseusDL/canonical-latinLit/README.md`):** Declares: *"Unless otherwise indicated, all contents of this repository are licensed under a Creative Commons Attribution-ShareAlike 4.0 International License. You must offer Perseus any modifications you make."* and notes *"varying copyright status"* across repository contents.
3. **Specific Unresolved Compliance Requirements for Public Bundling:** The upstream license does **not** prohibit redistribution outright when its conditions are met. Direct bundling inside the primary `Apache-2.0` software distribution (and inside the single-file JSON `frozen_model_package.json`) is withheld in `v0.1.0` solely pending resolution of three compliance requirements: (a) reconciling `CC BY-SA 4.0` ShareAlike obligations across an `Apache-2.0` distribution boundary, (b) fulfilling PerseusDL's stated condition to offer modifications back to Perseus, and (c) confirming clearance under the file's `<publicationStmt><p>Unpublished electronic edition</p></publicationStmt>` and *"varying copyright status"* notices.

### Reproducibility Boundary & Resolution Pathways
- **Public Software Reproducibility (`v0.1.0` Out of the Box):** The core framework, simulation kernels, research locking/partitioning, synthetic fixtures, `CC0 1.0` Voynich corpus tooling, and M8E-A exposure/binding/eligibility enforcement compile and pass offline in `v0.1.0` without any external files.
- **Full M8E-A Experimental Reproducibility (Requires External Control Reconstruction):** Both `pliny_nh20_latin_excerpt.txt` and `frozen_model_package.json` are excluded from the public `v0.1.0` archive (`BLOCKED` for bundled redistribution; only metadata `pliny_nh20_latin_control_meta.json` ships in-tree).
- **No Silent Substitution:** Nullwake will **never** replace Pliny silently inside M8E-A (`17f535f7...`). Any alternative plaintext control defines a new versioned experiment revision, not M8E-A.
- **Pathway 1 (Cleared Separate Data Packaging):** Ship the exact control/package separately once `CC BY-SA 4.0` attribution, ShareAlike boundaries, and modification-offer compliance are verified.
- **Pathway 2 (Deterministic Standalone Reconstruction):** Users and M8E evaluators operating under upstream PerseusDL terms can reproduce the exact Pliny control and exact M8E-A `frozen_model_package.json` from this public repository with zero access to the private workspace:
  - **Immutable Commit:** `669d3657637ee44fb0aed2c37dd0f95c2b062193` (`2026-08-28T18:27:28Z`)
  - **Pinned URL:** `https://raw.githubusercontent.com/PerseusDL/canonical-latinLit/669d3657637ee44fb0aed2c37dd0f95c2b062193/data/phi0978/phi001/phi0978.phi001.perseus-lat2.xml`
  - **Expected Upstream XML SHA-256:** `113b3df1fa7efe9fbb337fac01aec07cee474ca533386c1b6f3332fd34251c37`
  - **6-Step Deterministic Normalization (`cases/CASE-002-VOYNICH/research_corpus/controls/pliny_nh20_latin_excerpt.txt`):**
    1. Parse TEI XML and select `<div type="textpart" subtype="book" n="20">`.
    2. Extract descendant text recursively while excluding `<note>` subtrees (preserving element tail text).
    3. Split on whitespace; lowercase, normalize classical orthography (`j -> i`, `v -> u`), and strip non-`[a-z]` characters.
    4. Discard empty tokens and standalone Roman numeral tokens matching `^[ivxlcdm]+$`.
    5. Take the first `3,500` tokens wrapped at `12` words per line (`291 × 12 + 8 = 3,500`, `292` lines) joined by `\n` with a single trailing `\n`.
    6. Verify size == `23,704` bytes and SHA-256 == `8b77da9b09fca7e645ad74ec65fbd674c35dc996d2ca37b63f4310dc7ff61884`.
  - **Standalone Two-Command Reconstruction (Added in `v0.1.1`):**
    1. Run `python scripts/reconstruct_pliny_control.py --fetch --out cases/CASE-002-VOYNICH/research_corpus/controls/pliny_nh20_latin_excerpt.txt` (stdlib-only helper; verifies upstream XML SHA-256 `113b3df1...` and output SHA-256 `8b77da9b...`). You may also pass `--xml-file <PATH>` for offline verification.
    2. Run `cargo run -p nullwake --locked -- voynich build-m8e-package --research-dir cases/CASE-002-VOYNICH/research_corpus --output cases/CASE-002-VOYNICH/m8e_evaluator_package/frozen_model_package.json --expected-package-digest 17f535f7af9bc8f4fa1b4965621882d00aa58355bd51ee4d124a6e76c7b412f8` (verifies `package_digest == 17f535f7...`, file SHA-256 `b603d2ea2bde24d6e583c48132cd8c0595ab2405b93fdd3211e3dee1f8ca35ef`), then optionally run `cargo test --workspace --locked --features pliny-external-control`.
