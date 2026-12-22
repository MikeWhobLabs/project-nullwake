# Nullwake M8E-B Evaluator Instructions (Public Repository Edition)

**Frozen Source Provenance:** Private M8E-A freeze commit `ae6b4264c37afcacf17fd8a5cf4d7bc23925fc76` (see `docs/releases/SOURCE_PROVENANCE_MANIFEST.json`).

> **Important Redistribution Notice (`frozen_model_package.json` Pending Clearance):**  
> `cases/CASE-002-VOYNICH/m8e_evaluator_package/frozen_model_package.json` embeds the normalized 23,704-byte Pliny *Naturalis Historia* Book 20 Latin control extracted from PerseusDL (`CC BY-SA 4.0` repo). Accordingly, `frozen_model_package.json` is excluded from the public `v0.1.0` repository pending legal/licensing clearance (`DATA_PROVENANCE.md`).

---

## 1. Included M8E-A Artifacts in `cases/CASE-002-VOYNICH/m8e_evaluator_package/`

- `evidence_exposure_inventory.json` (`inventory_digest`: `b01633b6b341a9a04064a6d9851b98e5f9525e613e94e8c2078436c10b2959bb`) — machine-enforced exclusion list of all **80** exposed folios across `{Q1, Q6, Q11, Q13, Q17, Q19}`.
- `exp_m8e_independent_eval_v1.locked.json` (`lock_digest`: `38f585ed67184b6617ee88d0f8036047923f0b7e3962b46d4714311504cd45fb`) — locked pre-corpus protocol template.
- `synthetic_fixture/` — non-historical 6-folio / 3-quire (`SYNTH-Q1..Q3`) smoke fixture + `exp_m8e_synth_val_v1.locked.json` (`lock_digest`: `21a276f77a48bf90e7eaa1012fe837aae61a01a83a4bbd936af0c13e558ec4e9`).

---

## 2. Publicly Executable Checks (No Restricted Control Required)

From the repository root, any user can immediately verify corpus eligibility, exposure exclusion enforcement, and protocol binding using the public CLI:

```bash
cargo run -p nullwake -- voynich check-m8e-corpus \
  --catalog cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/corpus_catalog_synth_v1.json \
  --partition cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/part_synth_6f_3q_v1.json \
  --exposure-inventory cases/CASE-002-VOYNICH/m8e_evaluator_package/evidence_exposure_inventory.json \
  --primary-witness W-SYNTH-P1 \
  --allow-synthetic-fixture
```

Confirm exposure rejection on the M8B 80-folio corpus (must exit non-zero):

```bash
cargo run -p nullwake -- voynich check-m8e-corpus \
  --catalog cases/CASE-002-VOYNICH/research_corpus/corpus_catalog_m8b_v1.json \
  --partition cases/CASE-002-VOYNICH/research_corpus/partitions/part_m8b_80f_quire_section_v1.json \
  --exposure-inventory cases/CASE-002-VOYNICH/m8e_evaluator_package/evidence_exposure_inventory.json \
  --primary-witness W-ZL3B
```

---

## 3. Full M8E Evaluation Once `frozen_model_package.json` Is Cleared or Reconstructed

Evaluators can obtain the separately cleared M8E evaluator bundle (`package_digest = 17f535f7af9bc8f4fa1b4965621882d00aa58355bd51ee4d124a6e76c7b412f8`) OR deterministically reconstruct it locally in two commands (`v0.1.1+`):

```bash
python scripts/reconstruct_pliny_control.py --fetch \
  --out cases/CASE-002-VOYNICH/research_corpus/controls/pliny_nh20_latin_excerpt.txt

cargo run -p nullwake --locked -- voynich build-m8e-package \
  --research-dir cases/CASE-002-VOYNICH/research_corpus \
  --output cases/CASE-002-VOYNICH/m8e_evaluator_package/frozen_model_package.json \
  --expected-package-digest 17f535f7af9bc8f4fa1b4965621882d00aa58355bd51ee4d124a6e76c7b412f8
```

The Python helper (stdlib-only; also accepts `--xml-file <PATH>`) pins PerseusDL commit `669d3657637ee44fb0aed2c37dd0f95c2b062193`, verifies upstream XML SHA-256 `113b3df1...`, and writes `pliny_nh20_latin_excerpt.txt` (`8b77da9b09fca7e645ad74ec65fbd674c35dc996d2ca37b63f4310dc7ff61884`). `build-m8e-package` refuses to overwrite existing files without `--overwrite`, checks the canonical `package_digest`, and prints `file_sha256=b603d2ea2bde24d6e583c48132cd8c0595ab2405b93fdd3211e3dee1f8ca35ef`. See `DATA_PROVENANCE.md` for full licensing notes.

Once `frozen_model_package.json` is in place, run and independently verify the synthetic fixture evaluation:

```bash
cargo run -p nullwake -- voynich run-m8e-eval \
  --package <PATH_TO_FROZEN_MODEL_PACKAGE_JSON> \
  --exposure-inventory cases/CASE-002-VOYNICH/m8e_evaluator_package/evidence_exposure_inventory.json \
  --spec cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/exp_m8e_synth_val_v1.locked.json \
  --catalog cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/corpus_catalog_synth_v1.json \
  --partition cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/part_synth_6f_3q_v1.json \
  --primary-witness W-SYNTH-P1 \
  --allow-synthetic-fixture \
  --report-out runs/m8e_synth_report.json \
  --manifest-out runs/m8e_synth_manifest.json \
  --timestamp-utc 2026-12-16T21:35:00Z

cargo run -p nullwake -- voynich verify-m8e-eval \
  --package <PATH_TO_FROZEN_MODEL_PACKAGE_JSON> \
  --exposure-inventory cases/CASE-002-VOYNICH/m8e_evaluator_package/evidence_exposure_inventory.json \
  --spec cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/exp_m8e_synth_val_v1.locked.json \
  --catalog cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/corpus_catalog_synth_v1.json \
  --partition cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/part_synth_6f_3q_v1.json \
  --primary-witness W-SYNTH-P1 \
  --allow-synthetic-fixture \
  --report runs/m8e_synth_report.json \
  --manifest runs/m8e_synth_manifest.json
```

Expected deterministic digests:
- `report_digest`: `3b11e9f259976be3fdc49b5e3686e4dbf9996c5358d14ec538b7ce9ad89e8e82`
- `manifest_deterministic_digest`: `1ee27f579e2d609e8830a88d6afc275cac8322ee6ad4facd25a00b813800f8f4`

Do **not** modify any frozen model digest, metric weight, or folio exclusion list, and do **not** run M8E-B on real manuscript material until authorized.
