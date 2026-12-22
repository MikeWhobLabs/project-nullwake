//! Public CI-safe verification for M9B upstream Naibbe fidelity & M9A grammar.
//!
//! Runs with ZERO external Pliny control file (enabled by default in public CI).
//! Verifies `nullwake_voynich::naibbe_hybrid` directly against Greshko (2025)
//! published test vectors from `greshko/naibbe-cipher` commit
//! `5145f526b52741a6dca14201147f687e62c7162e` (Modified MIT License).

use std::path::PathBuf;

use nullwake_research::{
    HypothesisRegistry, LockedExperimentDefinition, PartitionManifest, PartitionRole,
};
use nullwake_voynich::{
    analyze_chord_wheel_state_space, default_m9a_hypothesis_registry,
    default_m9a_locked_experiment, default_m9b_hypothesis_registry, default_m9b_locked_experiment,
    encrypt_naibbe_stochastic, encrypt_naibbe_wheel_scheduled, enumerate_m9a_chord_wheel_suite,
    eval_protocol::subset_doc_for_role_partial_aware, normalize_naibbe_latin,
    normalize_naibbe_latin_words, ChordWheelGenerator, ChordWheelTier, CompactVolvelleCipherModel,
    NaibbeBigramCatalog, NaibbeCipherConfig, NaibbeTableSet, VoynichCorpusCatalog,
    WheelNaibbeConfig, EXPECTED_GRESHKO_CSV_SHA256, MAX_M9A_CANDIDATE_BUDGET,
    MIN_M9A_THEO_VOCAB_GATE,
};

fn case002_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

#[test]
fn naibbe_upstream_endofpaper_vector_exact_decrypt_and_step_encrypt() {
    let rc_dir = case002_root().join("research_corpus");
    let (meta, tables) = NaibbeTableSet::load_greshko_csv(
        &rc_dir.join("controls/naibbe_tables_greshko_2025_meta.json"),
        &rc_dir,
    )
    .unwrap();
    assert_eq!(meta.content_sha256, EXPECTED_GRESHKO_CSV_SHA256);
    assert_eq!(tables.entries.len(), 414);

    let catalog = NaibbeBigramCatalog::build(&tables).unwrap();
    let tokens: Vec<String> = "qokchy tched qokeody alar qokaiin shedy qolcheody shg ain"
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let (decoded, ambig) = catalog.decrypt_tokens(&tokens);
    assert_eq!(decoded, "gratiastibiago");
    assert_eq!(ambig, 0);

    // Verify exact forward table-lookup parity for every token given Greshko's (state, table, letters).
    let expected_steps: &[(&str, &str, &str, &str, &str)] = &[
        ("unigram", "alpha", "g", "", "qokchy"),
        ("bigram", "beta1", "r", "beta3:a", "tched"),
        ("bigram", "alpha", "t", "beta1:i", "qokeody"),
        ("bigram", "gamma2", "a", "alpha:s", "alar"),
        ("unigram", "alpha", "t", "", "qokaiin"),
        ("unigram", "alpha", "i", "", "shedy"),
        ("bigram", "beta1", "b", "beta1:i", "qolcheody"),
        ("bigram", "alpha", "a", "alpha:g", "shg"),
        ("unigram", "beta2", "o", "", "ain"),
    ];
    for &(kind, t1, l1, t2_l2, exp_tok) in expected_steps {
        let built = if kind == "unigram" {
            tables
                .glyph("unigram", t1, l1.chars().next().unwrap())
                .unwrap()
                .to_string()
        } else {
            let (t2, l2) = t2_l2.split_once(':').unwrap();
            format!(
                "{}{}",
                tables
                    .glyph("prefix", t1, l1.chars().next().unwrap())
                    .unwrap(),
                tables
                    .glyph("suffix", t2, l2.chars().next().unwrap())
                    .unwrap()
            )
        };
        assert_eq!(built, exp_tok);
    }
}

#[test]
fn naibbe_upstream_gallic_vector_exact_decrypt_and_ambiguity_parity() {
    let rc_dir = case002_root().join("research_corpus");
    let (_, tables) = NaibbeTableSet::load_greshko_csv(
        &rc_dir.join("controls/naibbe_tables_greshko_2025_meta.json"),
        &rc_dir,
    )
    .unwrap();
    let catalog = NaibbeBigramCatalog::build(&tables).unwrap();

    // Verbatim encrypted/examples/gallic_naibbe.txt & decrypted/examples/gallic_decrypted.txt
    // from greshko/naibbe-cipher @ 5145f526b52741a6dca14201147f687e62c7162e
    let enc_text = "\
p solchaiin olkal ypchdy qol char qokaiin ltody dam
kedal chor ykedor shedy lkdal shey opchy oteedy
dshedal qoky yteedy qokaiin okeed qotol ckhaiin okeedy
opdain qotain kchair solar keod shckhy redair olkain
aiiram sheckhy lshes okchy shain ol ypchdy ol qed
qokol peor qokaiin shd shedy aredy oteedy oddy ol
sealy qokain saleody qoty chcthor sheol olkdain qokal
koiin qokchy olkair chey qoeesy qokaiin shdar dam
odyar okaiin qopdal okchy shedol qotal olsheol qoty
dchey saiin cthaiin dy areey okeedy
p qotcheody y aiiineees chedy soledair shedy aiiriir
otain lseody daiin lky qokedy qokeal okaiin ycheed
qokal chg shedy qolcheey qokeey kal qokaiin oleedy
oteey cha otedy lyiiin chedy otcheo dam odeols
qol schdaly aiin ytched doleol qokol olkeody
okaiin shal shedy lkeeam cheol teo qokar kched
okchey ykcheey sain lsheees ol dorain qokal
solcheor qokeey aiiinair qotaiin teeedy dam olchedy
otaiin lkear otol oted dal cheol ood qokey
saloly shedy qokaiin
p qokchedy ltdam pdor al qokar oseor qokain qotar
shckhor sheol odo qokeey oreody qokar qokedy chctheo
dy okaiin olkchdy qoes qokchy shdar qoky tdair qoky
sorol qokeedy or eseeol aiin oeol chey opeedaiin otaiin
sheedy ytom esee chedy qocheey qokar sheod qotedy
odaiin qotaiin chedy chcpheedy ain dady daiin lchdy
qol dar ykcheos daiin solcheody qokeey oro okar
chair qokchdy chctheedain dain qokaiin";

    let dec_text = "\
[?] ga l li a es t om n
is d iv i sa i nt r
es p ar t es q ua r
um u na ss in c ol u
nt b el g y a li a ma
q ui t an i te r ti a
mq u ii p so r um l
in g ua c el t ae n
os t ra g al l ia p
pe l la n tu r
[?] hi o mn e sl i ng
u ai n st i tu t is
l eg i bu s in t er
s ed i ff e ru n tg
a ll o sa ba q ui
t f i sg a ru m na
f lu m en a be l
gi s ma t ro n ae
t se q ua n a di v
id i t
[?] h or um o m ni u m
fo r (df|ti) s si m i su
n t b el g ae p ro p
te r a qu o da c ul t
u at qu e hu m an i
(dr|ta) t e pr o (mz|vi) n ci
a e lo n gi s si m
ea b su n t";

    let mut ambig_tokens = Vec::new();
    for (el, dl) in enc_text.lines().zip(dec_text.lines()) {
        let etoks: Vec<&str> = el.split_whitespace().collect();
        let dtoks: Vec<&str> = dl.split_whitespace().collect();
        assert_eq!(etoks.len(), dtoks.len());
        for (et, dt) in etoks.into_iter().zip(dtoks.into_iter()) {
            let got = if let Some(&ch) = catalog.unigram_decode.get(et) {
                ch.to_string()
            } else {
                let mut opts: Vec<String> = Vec::new();
                for i in 1..et.len() {
                    if !et.is_char_boundary(i) {
                        continue;
                    }
                    let pre = &et[..i];
                    let suf = &et[i..];
                    if let (Some(&l1), Some(&l2)) = (
                        catalog.prefix_decode.get(pre),
                        catalog.suffix_decode.get(suf),
                    ) {
                        let pair = format!("{l1}{l2}");
                        if !opts.contains(&pair) {
                            opts.push(pair);
                        }
                    }
                }
                if opts.is_empty() {
                    "[?]".into()
                } else if opts.len() == 1 {
                    opts.remove(0)
                } else {
                    let s = format!("({})", opts.join("|"));
                    ambig_tokens.push((et.to_string(), s.clone()));
                    s
                }
            };
            assert_eq!(got, dt, "mismatch on upstream token '{et}'");
        }
    }

    assert_eq!(
        ambig_tokens,
        vec![
            ("odo".to_string(), "(df|ti)".to_string()),
            ("odaiin".to_string(), "(dr|ta)".to_string()),
            ("dady".to_string(), "(mz|vi)".to_string()),
        ]
    );
}

#[test]
fn naibbe_catalog_structure_and_synthetic_roundtrip_without_pliny() {
    let rc_dir = case002_root().join("research_corpus");
    let (_, g_tables) = NaibbeTableSet::load_greshko_csv(
        &rc_dir.join("controls/naibbe_tables_greshko_2025_meta.json"),
        &rc_dir,
    )
    .unwrap();
    let g_cat = NaibbeBigramCatalog::build(&g_tables).unwrap();
    // Upstream table has 137 distinct unigrams because unigram_beta2_e == unigram_beta3_e == "dar".
    assert_eq!(g_cat.unigram_glyphs.len(), 137);
    assert_eq!(g_tables.glyph("unigram", "beta2", 'e').unwrap(), "dar");
    assert_eq!(g_tables.glyph("unigram", "beta3", 'e').unwrap(), "dar");
    let total_pairs: usize = g_cat.combined_pairs.values().map(Vec::len).sum();
    assert_eq!(total_pairs, 138 * 138);

    let catalog =
        VoynichCorpusCatalog::load_json(&rc_dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let partition =
        PartitionManifest::load_json(&rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();
    let full_zl = catalog
        .normalize_witness(&rc_dir, "W-ZL3B", "norm-eva-conservative-v1")
        .unwrap();
    let dev_doc =
        subset_doc_for_role_partial_aware(&full_zl, &partition, PartitionRole::Development)
            .unwrap()
            .unwrap()
            .doc;

    let d_tables = NaibbeTableSet::fit_strictly_on_dev(&dev_doc).unwrap();
    let d_cat = NaibbeBigramCatalog::build(&d_tables).unwrap();
    let synth_latin =
        "Gratias tibi ago pro epistola tua de natura plantarum et stellarum caeli observata.";
    let cleaned = normalize_naibbe_latin(synth_latin);
    let words = normalize_naibbe_latin_words(synth_latin);
    let ll = vec![8usize, 7, 9, 6];

    let (_, s_pub) = encrypt_naibbe_stochastic(
        &cleaned,
        &g_tables,
        &g_cat,
        &NaibbeCipherConfig::greshko_78_card(),
        0,
    )
    .unwrap();
    assert!(s_pub.lossless_roundtrip_verified);

    let (_, s_dev) = encrypt_naibbe_stochastic(
        &cleaned,
        &d_tables,
        &d_cat,
        &NaibbeCipherConfig::dev_fit_78_card(),
        0,
    )
    .unwrap();
    assert!(s_dev.lossless_roundtrip_verified);

    let (_, s_h3a) = encrypt_naibbe_wheel_scheduled(
        &cleaned,
        &g_tables,
        &g_cat,
        &WheelNaibbeConfig::h3a_published(),
        &ll,
    )
    .unwrap();
    assert!(s_h3a.lossless_roundtrip_verified);

    let (_, s_h3b) = encrypt_naibbe_wheel_scheduled(
        &cleaned,
        &d_tables,
        &d_cat,
        &WheelNaibbeConfig::h3b_dev_fit(),
        &ll,
    )
    .unwrap();
    assert!(s_h3b.lossless_roundtrip_verified);

    let h3c = CompactVolvelleCipherModel::fit_on_dev(&dev_doc).unwrap();
    let enc_lines = h3c.encode_words_to_lines(&words, &ll, 0).unwrap();
    assert_eq!(h3c.decode_lines_to_words(&enc_lines, 0).unwrap(), words);
}

#[test]
fn m9a_36_device_grammar_dof_ceiling_and_locked_protocols() {
    let case_dir = case002_root();
    let rc_dir = case_dir.join("research_corpus");
    let catalog =
        VoynichCorpusCatalog::load_json(&rc_dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let partition =
        PartitionManifest::load_json(&rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();
    let full_zl = catalog
        .normalize_witness(&rc_dir, "W-ZL3B", "norm-eva-conservative-v1")
        .unwrap();
    let dev_doc =
        subset_doc_for_role_partial_aware(&full_zl, &partition, PartitionRole::Development)
            .unwrap()
            .unwrap()
            .doc;

    let suite = enumerate_m9a_chord_wheel_suite(&dev_doc).unwrap();
    assert_eq!(suite.len(), MAX_M9A_CANDIDATE_BUDGET);
    let (mut t1, mut t2, mut t3) = (0usize, 0usize, 0usize);
    for cw in &suite {
        cw.validate_budget().unwrap();
        let ss = analyze_chord_wheel_state_space(cw, 0).unwrap();
        match cw.tier {
            ChordWheelTier::Tier1SingleMask => {
                t1 += 1;
                assert!(ss.distinct_producible_tokens_theoretical <= 64);
                assert!(!ss.passes_state_space_gate);
            }
            ChordWheelTier::Tier2DualDisk => {
                t2 += 1;
                assert!(ss.distinct_producible_tokens_theoretical <= 176);
                assert!(!ss.passes_state_space_gate);
            }
            ChordWheelTier::Tier3TripleDiskWindowed => {
                t3 += 1;
                assert!(ss.distinct_producible_tokens_theoretical >= MIN_M9A_THEO_VOCAB_GATE);
            }
        }
    }
    assert_eq!((t1, t2, t3), (12, 12, 12));

    let mut g1 = ChordWheelGenerator::new(suite[24].clone(), 0).unwrap();
    let mut g2 = ChordWheelGenerator::new(suite[24].clone(), 0).unwrap();
    assert_eq!(
        g1.generate_corpus(&[8, 7], 8, 2).unwrap().doc.folios,
        g2.generate_corpus(&[8, 7], 8, 2).unwrap().doc.folios
    );

    // Locked M9B & M9A protocol parity checks
    let hb_disk =
        HypothesisRegistry::load_json(&case_dir.join("hypotheses/hypothesis_registry_m9b_v4.json"))
            .unwrap();
    assert_eq!(
        hb_disk.verify_embedded_digest().unwrap(),
        default_m9b_hypothesis_registry()
            .unwrap()
            .verify_embedded_digest()
            .unwrap()
    );
    let sb_disk = LockedExperimentDefinition::load_json(
        &rc_dir.join("experiments/exp_m9b_naibbe_hybrid_v1.locked.json"),
    )
    .unwrap();
    assert_eq!(
        sb_disk.verify_lock_digest().unwrap(),
        default_m9b_locked_experiment(&catalog, &partition, &hb_disk)
            .unwrap()
            .verify_lock_digest()
            .unwrap()
    );

    let ha_disk =
        HypothesisRegistry::load_json(&case_dir.join("hypotheses/hypothesis_registry_m9a_v5.json"))
            .unwrap();
    assert_eq!(
        ha_disk.verify_embedded_digest().unwrap(),
        default_m9a_hypothesis_registry()
            .unwrap()
            .verify_embedded_digest()
            .unwrap()
    );
    let sa_disk = LockedExperimentDefinition::load_json(
        &rc_dir.join("experiments/exp_m9a_chord_wheel_enum_v1.locked.json"),
    )
    .unwrap();
    assert_eq!(
        sa_disk.verify_lock_digest().unwrap(),
        default_m9a_locked_experiment(&catalog, &partition, &ha_disk)
            .unwrap()
            .verify_lock_digest()
            .unwrap()
    );
}
