# M6D Experiment Runbook

1. Baseline: HEAD `517cab2`, clean tree, `cargo test --workspace`, HTTP feature tests, release build.
2. Fixture: `InvestigationFixture::build()` → H1/H2 sims + CASE-SYN-H catalogs.
3. Shared eval: `compare_shared_empty()` — both empty predictions compatible.
4. Withheld: `EV-ACQ-LOG` listed in `withheld`.
5. Reveal: `compare_with_acquisition()` — H1 alloc compatible; H2 no-alloc incompatible.
6. Revision demo: `revise_prediction` after seeing log; original set retained.
7. Verify: catalog/report digests; tamper fails `verify_manifest`.
8. Gates: `cargo test -p nullwake-sim --test gates_m6d`.
9. CLI: `nullwake hypothesis validate-fixtures` / `compare-demo`.

Do not commit unless directed. Do not start M6E.
