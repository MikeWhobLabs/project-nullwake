# M8A: Mechanical-Generation Research Design (CASE-002: Voynich Manuscript)

**Status:** Complete research design awaiting review and human authorization before M8B implementation  
**M7D Predecessor Commit:** `f5dbb53f8cb203f89feba74ac2528badb9219776` (`feat(nullwake): add held-out validation and reproducible reporting (M7D)`)  
**Non-Negotiable Principle:** **Nullwake evaluates explanations. It does not manufacture certainty.** Reproducing statistical characteristics of Voynichese is not proof of historical mechanism, authorship, meaningful decipherment, or hoax fabrication.  
**Execution Boundary:** No candidate generators are implemented in M8A; no locked M7B/M7C/M7D or CASE-001 artifacts were modified.

---

## 1. M7D Finalization & Epistemic Separation

Prior to authoring M8A, M7D was verified cleanly and committed locally (without pushing):

- **Commit SHA:** `f5dbb53f8cb203f89feba74ac2528badb9219776`
- **Commit Message:** `feat(nullwake): add held-out validation and reproducible reporting (M7D)`
- **Pre-Commit Verification:** 588 passed, 0 failed, 0 ignored; private archival CASE-001 preservation invariants verified unchanged in the authoritative development repository; `nullwake-research` and `nullwake-voynich` maintained zero dependency on `nullwake-sim`.

Throughout M8, Project Nullwake enforces strict separation between four distinct achievements that must never be conflated:

1. **Deterministic execution:** Identical code, locked parameters, and byte-identical inputs produce byte-identical output digests (`LockedExperimentDefinition` + `ExperimentReproducibilityManifest`).
2. **Reproducible measurements:** Independent software runs recompute exact counts and structural metrics from verified raw transcription bytes while ignoring volatile environment fields (`verify_held_out_bundle`).
3. **Held-out evaluation mechanics:** Data splits prevent folio, witness, bifolium, and quire leakage between model selection and evaluation (`PartitionManifest`).
4. **Confirmatory hypothesis testing:** Pre-registered numerical/structural predictions evaluated against a representative, stratified multi-quire manuscript corpus with non-weakened competing hypotheses, complexity penalties, and bootstrap uncertainty bounds.

M7D demonstrated achievements (1)–(3) on a **6-folio software-validation fixture**. Achievement (4) was not achieved in M7D and requires the M8A/M8B/M8C protocol defined below.

---

## 2. M7D Metadata Audit & Corrected Revisions

An audit of `cases/CASE-002-VOYNICH/corpus_catalog.json`, `partitions/part_m7d_6f_section_v1.json`, `experiments/exp_m7d_heldout_v1.locked.json`, and the raw IVTFF 2.0 witness headers reveals two metadata/classification issues in the 6-folio M7D validation setup.

### 2.1 Primary IVTFF Header Inspection vs. Codicological Section

Inspecting all four raw IVTFF 2.0 witness files staged in `cases/CASE-002-VOYNICH/sources/raw/*.ivtff.txt` (`ZL3b-n`, `IT2a-n`, `VT0e-n`, `CD2a-n`) confirms uniform folio metadata headers matching standard `voynich.nu` / Beinecke MS 408 / Currier (1976) / Davis (2020) codicological assignments:

| Folio | Raw IVTFF Tag Line | Quire (`$Q`) | Illustration Type (`$I`) | Currier Lang (`$L`) | Hand (`$H` / `$C`) | True Codicological Gathering / Section | M7B/M7D `corpus_catalog.json` `section` |
|---|---|---|---|---|---|---|---|
| `f1r` | `$Q=A $P=A $F=a $B=1 $I=T $L=A $H=1 $C=1 $X=V` | Quire 1 (`A`) | `T` (Text only) | `A` | `1` (Davis Hand 1) | **Quire 1 (Herbal A gathering)**; outer recto text-only opening page | `text_only` |
| `f1v` | `$Q=A $P=B $F=a $B=1 $I=H $L=A $H=1 $C=1 $X=C` | Quire 1 (`A`) | `H` (Herbal) | `A` | `1` (Davis Hand 1) | Quire 1 (Herbal A) | `herbal` |
| `f2r` | `$Q=A $P=C $F=b $B=2 $I=H $L=A $H=1 $C=1` | Quire 1 (`A`) | `H` (Herbal) | `A` | `1` (Davis Hand 1) | Quire 1 (Herbal A) | `herbal` |
| `f2v` | `$Q=A $P=D $F=b $B=2 $I=H $L=A $H=1 $C=1 $X=O` | Quire 1 (`A`) | `H` (Herbal) | `A` | `1` (Davis Hand 1) | Quire 1 (Herbal A) | `herbal` |
| `f75r` | `$Q=M $P=A $F=a $B=1 $I=B $L=B $H=2 $C=2` | Quire 13 (`M`) | `B` (Biological / Balneological) | `B` | `2` (Davis Hand 2) | Quire 13 (Biological / Balneological) | `biological` |
| `f76r` | `$Q=M $P=C $F=b $B=2 $I=T $L=B $H=2 $C=2 $X=S` | Quire 13 (`M`) | `T` (Text only) | `B` | `2` (Davis Hand 2) | **Quire 13 (Biological / Balneological gathering)**; unillustrated text-only leaf | `text_only` |

### 2.2 Documented Discrepancies

1. **Discrepancy 1 — Conflation of IVTFF Illustration Type (`$I=T`) with Codicological Section:**  
   In IVTFF 2.0, `$I=T` denotes *page illustration layout* (a page lacking botanical/astronomical/balneological drawings), **not** an independent codicological section of Beinecke MS 408. Physically and paleographically:
   - `f1r` (`$I=T`) opens **Quire 1** (`$Q=A`, `B=1` conjunctive bifolium with `f1v` / `f8`), written in **Currier Language A** by **Davis Hand 1** within the opening Herbal gathering.
   - `f76r` (`$I=T`) lies inside **Quire 13** (`$Q=M`, Balneological / Biological gathering, ff. 75–84, written uniformly in **Currier Language B** by **Davis Hand 2**), merely lacking pool illustrations on that recto side while featuring the single-glyph left-margin column characteristic of Quire 13.  
   Consequently, `part_m7d_6f_section_v1.json` (`SectionLevel`: `development = herbal [f1v,f2r,f2v]`, `validation = text_only [f1r,f76r]`, `held_out = biological [f75r]`) accidentally grouped `f1r` (Currier A / Quire 1 / Hand 1) with `f76r` (Currier B / Quire 13 / Hand 2) into one synthetic `"text_only"` bucket, leaking **Quire 1** between `development` and `validation` (even splitting the single conjunctive leaf `f1r`/`f1v`!) and leaking **Quire 13** between `validation` and `held_out`.

2. **Discrepancy 2 — Overstated Evaluation Mode Tag on the 6-Folio Fixture:**  
   `exp_m7d_heldout_v1.locked.json` carries `"evaluation_mode": "confirmatory_held_out"`. Although the report conservatively emitted `OutcomeClassification::InsufficientEvidence` and flagged `is_validation_fixture_only: true`, labeling a 6-folio software fixture as `confirmatory_held_out` risks misinterpreting an infrastructure check as a scientific held-out test. Confirmatory mode must be reserved exclusively for stratified, pre-registered multi-quire corpora.

### 2.3 Non-Destructive Revisions Created (Preserving Locked M7D Artifacts)

All M7B/M7C/M7D files remain byte-for-byte untouched:
- Preserved: [`cases/CASE-002-VOYNICH/corpus_catalog.json`](../../cases/CASE-002-VOYNICH/corpus_catalog.json), [`partitions/part_m7d_6f_section_v1.json`](../../cases/CASE-002-VOYNICH/partitions/part_m7d_6f_section_v1.json), [`experiments/exp_m7d_heldout_v1.locked.json`](../../cases/CASE-002-VOYNICH/experiments/exp_m7d_heldout_v1.locked.json).
- **New Partition Revision:** [`cases/CASE-002-VOYNICH/partitions/part_m8a_6f_quire_corrected_v2.json`](../../cases/CASE-002-VOYNICH/partitions/part_m8a_6f_quire_corrected_v2.json)
  - `partition_id`: `part-m8a-6f-quire-corrected-v2`
  - `grouping_rule`: `folio_level`
  - `development`: `f1r`, `f1v`, `f2r`, `f2v` (all of **Quire 1 / Herbal A / Currier A / Hand 1**)
  - `held_out`: `f75r`, `f76r` (all of **Quire 13 / Biological B / Currier B / Hand 2**)
  - `partition_digest`: `7f470233b4d34142462596b534f7712960e42c6cea4215d578b92cd5ab710ca4`
- **New Unlocked Draft Experiment Revision:** [`cases/CASE-002-VOYNICH/experiments/exp_m8a_fixture_v2.draft.json`](../../cases/CASE-002-VOYNICH/experiments/exp_m8a_fixture_v2.draft.json)
  - `experiment_id`: `exp-m8a-fixture-v2`, `lifecycle_state`: `draft` (intentionally unlocked), `revises`: `exp-m7d-heldout-v1`, `evaluation_mode`: `exploratory` (pending `InfrastructureValidationFixture` variant in M8B).

**Impact on Evaluation Interpretation:** With only Quire 1 (`Currier A`) and Quire 13 (`Currier B`) present in the 6-folio fixture, even the corrected 2-way split cannot distinguish genuine section/language shift from development-vs.-held-out generalization, confirming that **zero scientific evaluation of H1, H2, or H3 is possible before M8B corpus expansion**.

---

## 3. Literature Review & Historical Mechanism Inventory

### 3.1 Core Physical, Paleographic, and Quantitative Sources

1. **Radiocarbon Dating (Physical Chronological Anchor):**
   - **Source:** Hodgins, G. / NSF Arizona Accelerator Mass Spectrometry Laboratory (2009–2011), Yale Beinecke MS 408 parchment sampling (4 leaves). Reported via University of Arizona / Yale Beinecke (see [voynich.nu chronology summary](https://www.voynich.nu/intro.html)).
   - **Finding:** Calibrated parchment date **1404–1438 CE** (95% confidence). Establishes a *terminus post quem* for the organic parchment substrate (not directly the ink, though expensive calfskin vellum was rarely warehoused for decades). Any hypothesized physical device used at composition time must be plausible in **early 15th-century Europe (c. 1404–1450)**.

2. **Codicology & Digital Paleography:**
   - **Currier, P. H. (1976).** *"New Research on the Voynich Manuscript: Proceedings of a Seminar"* (see [voynich.nu](https://www.voynich.nu/)). Identified macroscopic statistical division between **Currier Language A** and **Currier Language B**, plus the critical observation that the **manuscript line functions as a quasi-autonomous compositional unit** (strong initial/final character and word-length effects at line boundaries).
   - **Davis, L. F. (2020).** *"How Many Glyphs and How Many Scribes? Digital Paleography and the Voynich Manuscript."* *Manuscript Studies*, 5(1), 164–180. DOI: [10.1353/mns.2020.0011](https://doi.org/10.1353/mns.2020.0011). Established **five distinct scribal hands** (`Hands 1–5`) and demonstrated **bifolium unity** (all four pages of almost every surviving bifolium were copied by the same single hand).

3. **Quantitative & Information-Theoretic Structure:**
   - **Bennett, W. R., Jr. (1976) & Stolfi, J. (2000).** Measured abnormally low second-order conditional character entropy ($h_2$, far below standard Latin/European prose) and rigid positional word structure (**prefix–midfix–suffix / "word template"** morphology).
   - **Reddy, S., & Knight, K. (2011).** *"What We Know About the Voynich Manuscript."* Proceedings of the 5th ACL-HLT Workshop on Language Technology for Cultural Heritage, Social Sciences, and Humanities (LaTeCH), 78–86. Documented non-random cross-page lexical distributions, high token-internal regularity, and structural separation across Currier A/B.
   - **Montemurro, M. A., & Zanette, D. H. (2013).** *"Keywords and Co-Occurrence Patterns in the Voynich Manuscript: An Information-Theoretic Analysis."* *PLOS ONE*, 8(7), e66344. DOI: [10.1371/journal.pone.0066344](https://doi.org/10.1371/journal.pone.0066344). Demonstrated long-range uneven spatial distribution of high-frequency content-like terms correlated with thematic sections, characteristic of topically structured texts rather than stationary i.i.d. gibberish.
   - **Bowern, C. L., & Lindemann, L. (2021).** *"The Linguistics of the Voynich Manuscript."* *Annual Review of Linguistics*, 7, 285–308. DOI: [10.1146/annurev-linguistics-011619-030613](https://doi.org/10.1146/annurev-linguistics-011619-030613). Comprehensive synthesis contrasting natural-language, cipher, and algorithmic-hoax accounts across phonology/orthography, word structure, Zipfian scaling, and conditional entropy.

4. **Algorithmic / Meaningless Text-Generation Hypotheses:**
   - **Rugg, G. (2004).** *"An Elegant Hoax? A Possible Solution to the Voynich Manuscript."* *Cryptologia*, 28(1), 31–46. DOI: [10.1080/0161-110491892755](https://doi.org/10.1080/0161-110491892755). Proposed a **table-and-Cardano-grille** procedure generating prefix–midfix–suffix pseudo-words rapidly without underlying natural language. (Critiqued on historical dating and failure to natively produce Montemurro-Zanette topic structure or Currier line-position effects.)
   - **Schinner, A. (2007).** *"The Voynich Manuscript: Evidence of the Hoax Hypothesis."* *Cryptologia*, 31(2), 95–107. DOI: [10.1080/01611190601133539](https://doi.org/10.1080/01611190601133539). Investigated random-walk and Markov/positional token generation signatures.
   - **Timm, T., & Schinner, A. (2020; online 2019).** *"A Possible Generating Algorithm of the Voynich Manuscript."* *Cryptologia*, 44(1), 1–19. DOI: [10.1080/01611194.2019.1596999](https://doi.org/10.1080/01611194.2019.1596999). Proposed a **self-citation / copy-and-modify process** where scribes look back at recently written nearby words and copy them with small glyph edits, reproducing high neighbor similarity, Zipfian frequency scaling, and cluster repetitions without dedicated hardware.

5. **Andy Funke / Vibe Coding Anti-Club Working Hypothesis:**
   - *Provenance Status:* **Unpublished community proposal / working hypothesis.** A literature search across academic venues and indexed web archives returned **no peer-reviewed publication, preprint, or canonical public archival specification** linking Andy Funke or the Vibe Coding Anti-Club to a finalized rotating-wheel Voynich specification.
   - *Treatment in Nullwake:* Classified strictly as **Speculative Analogy / Unverified Proposal** until an explicit wheel/arithmetic formal specification is supplied and pre-registered prior to M8C coding.

---

### 3.2 Historical Mechanism Inventory & Chronological Plausibility Boundary (1404–1438 CE)

| Mechanism / Artifact | Historical Date | Domain & Material Form | Relationship to 1404–1438 CE Horizon | Epistemic Category |
|---|---|---|---|---|
| **Campanus of Novara, *Theorica Planetarum* equatorium** | c. 1261–1264 | Nested brass/wood/parchment graduated disks calculating planetary longitudes (Benjamin & Toomer, 1971) | **Pre-Voynich (well established)** | Documented historical mechanism (astronomical, non-textual) |
| **Ramon Llull, *Ars Magna* paper volvelles** | c. 1305 | Concentric rotating parchment/paper letter wheels with strings/pins permuting philosophical/theological concepts (*ars combinatoria*) | **Pre-Voynich (well established across medieval Europe)** | Documented historical mechanism (combinatorial/conceptual, closest extant text-adjacent wheel device) |
| **Richard of Wallingford, *Albion* (Treatise)** | c. 1326 | Multi-disk universal astronomical equatorium & eclipse calculator | **Pre-Voynich** | Documented historical mechanism (astronomical geometry) |
| **Giovanni Dondi, *Astrarium* (*Tractatus Astrarii*)** | c. 1364 | Brass weight-driven 7-dial planetary clockwork (>100 gears) built in Padua | **Pre-Voynich (Italian Veneto milieu)** | Documented historical mechanism (clockwork astronomy) |
| **Geoffrey Chaucer, *Treatise on the Astrolabe* (1391) & *Equatorie of the Planetis* (c. 1392)** | 1391–1392 | Parchment/metal pointers, rete, concentric climate/planetary disks & threads | **Pre-Voynich** | Documented historical mechanism (astronomy) |
| **Late-14th-c. Italian *naibbe* playing cards & six-sided dice** | Late 1300s (Bolognese/Tuscan inventories) | Hand-painted suits + court cards + bone/wood dice | **Contemporaneous with Voynich parchment** | Documented historical artifacts (repurposed in Greshko 2025 reconstruction) |
| **Nomenclators & medieval diplomatic homophonic ciphers** | Late 14th – early 15th c. (Milan, Venice, Papal chanceries) | Handwritten substitution tables + null symbols + syllable codes | **Contemporaneous** | Documented historical cryptographic mechanism |
| **Leon Battista Alberti cipher disk (*De componendis cyfris*)** | c. 1466–1467 (printed later) | Two concentric brass/copper cipher disks for polyalphabetic substitution | **Post-Voynich (+28 to +63 yrs)** — first documented European cryptographic disk | Documented historical mechanism (**anachronistic** for c. 1420 unless an undocumented precursor existed) |
| **Peter Apian, *Astronomicum Caesareum*** | 1540 | Up to 6 stacked rotating paper volvelles with silk threads & seed pearls | **Post-Voynich (+102 to +136 yrs)** | Documented historical mechanism (**anachronistic** multi-disk paper peak) |
| **Girolamo Cardano grille (*Cardan grille*)** | 1550 | Cut-out mask overlaid on sheet/table | **Post-Voynich (+112 to +146 yrs)** | Documented historical mechanism (**anachronistic** as first documented in 1550) |
| **Rugg (2004) grille-table syllable generator** | 2004 | Cut grille over fixed syllable/morpheme matrix | **Modern reconstruction** borrowing 1550 grille | Modern reconstruction & computationally demonstrated mechanism |
| **Timm & Schinner (2020) self-citation generator** | 2020 | Human scribe copies & mutates nearby previously written glyphs | **Requires zero hardware (historically trivial)** | Modern reconstruction & computationally demonstrated mechanism |
| **Greshko (2025) Naibbe verbose homophonic cipher** | 2025 | Dice + playing-card selection of 6 verbose substitution tables over Latin/Italian | **Uses c. 1400 materials**; specific table construction is modern | Modern reconstruction & computationally demonstrated mechanism |
| **Funke-inspired astronomical/rotating-wheel Voynich generator** | 2025–2026 | Stacked rotating symbol wheels / modular arithmetic steps generating Stolfi-like tokens | **Mechanical analogy to Llullian volvelles / equatoria**, *not* historically attested as a Voynich text generator | **Speculative analogy** (not yet computationally tested) |

---

## 4. Detailed Analysis of the Naibbe Cipher Proposal (H2 Benchmark)

- **Reference:** Greshko, M. A. (2025). *"The Naibbe cipher: a substitution cipher that encrypts Latin and Italian as Voynich Manuscript-like ciphertext."* *Cryptologia*. DOI: [10.1080/01611194.2025.2566408](https://doi.org/10.1080/01611194.2025.2566408).
- **Operational Architecture:**
  1. Meaningful Latin or Italian plaintext is partitioned probabilistically into **unigram and bigram chunks** driven by physical dice rolls.
  2. Each chunk selects one of **six weighted substitution tables** governed by draws from a medieval Italian *naibbe* playing-card deck (replicating card-count ratios).
  3. **Verbose prefix–suffix mapping:** Plaintext unigrams expand into whole Voynich-like tokens, while plaintext bigrams map systematically into prefix + suffix pairs, inducing strong character predictability and Zipf-like token statistics.
- **Demonstrated Statistical Fit:** Under EVA-like mappings, Naibbe outputs closely reproduce key global Voynich signatures—specifically unigram character entropy ($h_1 \approx 3.9$ bits), low conditional second-order character entropy ($h_2 \approx 2.3$ bits), token-length distributions, and Herdan/Heaps vocabulary growth curves—while remaining **fully reversible to Latin/Italian plaintext**.
- **Documented Shortcomings:**
  1. **No physical line-position effects:** Naibbe generates a continuous linearized ciphertext stream that ignores manuscript line breaks; it does **not** explain Currier's line-initial/line-final glyph shifts or special line behavior without adding secondary formatting rules.
  2. **Incomplete token-type diversity:** Type diversity and fine-grained morphological co-occurrence remain only partially matched across the full manuscript lexicon.
- **Methodological Role in M8:** Naibbe proves that **low $h_2$ and repetitive token morphology do not rule out meaningful enciphered language (H2)**—falsifying the assumption that any generator reproducing low $h_2$ demonstrates a meaningless hoax. Any `H1` wheel model in M8 must compete fairly against `H2-Naibbe` under identical metrics, held-out splits, and complexity accounting.

---

## 5. Competing Model Specifications (Fair & Non-Weakened)

To prevent strawman comparisons, every hypothesis family is paired with serious domain implementations, formal null baselines, and unencoded historical prose controls:

| Family / Code | Model Class | Core Mechanism | Meaning Preserved? | Adjustable Components to Budget |
|---|---|---|---|---|
| **`H1a` (Funke-family)** | Rotating-Wheel / Volvelle Arithmetic Generator | Concentric/indexed glyph-slot rings stepping via deterministic modular arithmetic or wheel-advance rules per token/line | **No** (aseismic / non-semantic) | Ring count $W$, ring circumferences $S_k$, symbol/cluster weights per ring, advance rules, line-reset rule |
| **`H1b` (Rugg-family)** | Grille-and-Table Generator | Fixed prefix/midfix/suffix syllable lattice sampled through perforated grille aperture shifts | **No** | Table dimensions, cell inventory, grille aperture count, step rule |
| **`H1c` (Timm-Schinner)** | Self-Citation / Copy-and-Mutate | Memory buffer of $L$ recent words; pick prior word by recency kernel and apply $\le k$ edit substitutions/insertions | **No** | Lookback window, copy vs. fresh draw rate, glyph substitution probabilities |
| **`H2a` (Naibbe-family)** | Verbose Homophonic Card/Dice Cipher | Dice unigram/bigram chunking + 6-table weighted prefix/suffix substitution on Latin/Italian plaintext | **Yes** (recoverable) | Table count (6), dice chunking threshold, 6 verbose lookup mappings |
| **`H2b` (Nomenclator / Abbrev.)** | Deterministic Prefix-Root-Suffix Cipher or Tironian Abbrev. | Bijective/near-bijective medieval shorthand, vocalic omission, or syllable-codebook substitution on Latin/Italian | **Yes** | Syllable/abbreviation codebook, root/affix mapping |
| **`H3a` (Section/Scribe Regime)** | Piecewise Heterogeneous Model | Distinct parameterization or model class conditioned on Currier A vs. B / Davis Hands 1–5 / codicological section | **Mixed / Section-dependent** | Per-regime transition parameterizations across scribes/sections |
| **`H3b` (Hybrid Mechanical + Semantic)** | Meaningful Input + Mechanical Wheel/Volvelle Permutation or Nulls | Meaningful enciphered/abbreviated stems combined with deterministic mechanical wheel affixes, null tokens, or line-padding | **Partial** | Core encoder + mechanical wheel/affix ring + null insertion rate |
| **`N0`, `N1`, `N2` (Nulls)** | Non-mechanistic statistical nulls | `N0`: unigram character i.i.d. + space; `N1`: order-$k$ ($k=1,2,3$) empirical char Markov within line; `N2`: line/token-shuffled corpus permutation | **No** | Alphabet probabilities / $k$-gram transition matrix estimated on dev only |
| **`C1`, `C2`, `C3` (Controls)** | Unencoded Medieval Natural Prose | Unencrypted Latin (`C1`), early Italian (`C2`), Middle High German (`C3`) botanical/medical prose of comparable token length | **Yes** (unencrypted) | Zero generator parameters; serves as linguistic reference floor |

---

## 6. Proposed Measurable Predictions Matrix

No numeric acceptance thresholds are fabricated in M8A. Every prediction is categorized by discriminative power before any M8C execution:

| Observable | `H1a` (Rotating Wheels) | `H1c` (Self-Citation) | `H2a` (Naibbe) | `N1` ($k$-gram Markov) | `C1`/`C2` (Natural Prose) | Epistemic Classification |
|---|---|---|---|---|---|---|
| **1. Symbol-position distributions** (initial/medial/final word slots) | Strong positional segregation fixed directly by ring order (prefix ring $\to$ core $\to$ suffix) | Emerges indirectly via templated initial mutations | Strong segregation encoded explicitly in bigram prefix/suffix tables | Order-$2$ captures local transitions but drifts on long tokens | Weak/phonotactic compared to Voynich | **Shared by multiple models** (`H1a`, `H1b`, `H2a`) |
| **2. Token-length distribution** | Tightly bounded & unimodal by wheel count + optional stop slots | Broadens via edit indels unless length-capped | Tightly controlled by unigram/bigram expansion length | Geometric tail unless word-boundary constrained | Right-skewed wider tail | **Non-discriminating** alone (easy to tune in all families) |
| **3. Token-frequency (Zipf scaling & hapax ratio)** | Multi-wheel independence tends toward flatter/combinatorial tails unless ring weights are skewed or coupled | Matches Zipf rank-frequency naturally via preferential copying | Matches Zipf & hapax curves via source natural language statistics + homophony | Over-produces hapax legomena vs. Voynichese at matched token count | Canonical Zipfian law + rich hapax growth | **Shared by H1c / H2 / C**; weak **Falsifier for unweighted `H1a`** |
| **4. Character n-grams & conditional entropy ($h_1, h_2$)** | Very low $h_2$ determined by adjacent wheel-transition constraints | Low $h_2$ preserved from copied templates | Matches Voynich $h_1 \approx 3.9$, $h_2 \approx 2.3$ | Matches empirical $h_2$ directly if $k \ge 2$ (by construction) | Higher $h_2$ (~3.0–3.5 bits) | **Shared** across `H1a`, `H1c`, `H2a`, `N1`; strongly separates **Voynich vs. unencoded Prose `C`** |
| **5. Within-line & adjacent repetition / edit-distance-1 chains** | Cyclic periodicity or bounded state shifts between consecutive tokens unless wheel states reset asymmetrically | High local edit-distance-1 clustering within 1–3 lines; decays smoothly over long distance | Reflects plaintext repetition modulated by random table draws (no forced edit-1 neighbor bursts) | Zero long-range lookback memory beyond $k$ characters | Low adjacent edit-1 chaining; topical clustering only | **Mechanism-specific** discriminator between **local copy memory (`H1c`)**, **deterministic state cycling (`H1a`)**, and **memoryless card tables (`H2a`)** |
| **6. Line-position effects** (Currier line-initial/final & length drift) | **Unexplained** unless an explicit line-reset or end-of-line rule is built into wheel operation | **Unexplained** unless scribe alters edit rules at margins | **Absent** in baseline continuous-stream Naibbe | Absent unless line-position states are conditioned | Essentially absent in prose wrapping | **Mechanism-specific** test (**key falsifier** unless explicitly modeled) |
| **7. Cross-section / Cross-scribe variation** (Currier A vs. B, Hands 1–5) | Requires either re-keyed wheel settings (`H3a`) or smooth continuous drift | Spontaneous dialect drift across long sequences without hard re-keying | Explained cleanly if plaintext dialect/topic shifts or table weights change across sections | Fails out-of-domain across Currier A $\to$ B without refitting | Topic/author style shift | **Shared by `H2`/`H3a`**; **falsifier for single fixed-parameter global `H1a`** |
| **8. Cross-quire held-out prediction & long-range keyword mutual information (Montemurro–Zanette)** | Stationary wheel output yields zero long-range topic/section mutual information beyond fixed parameter shifts | Pure local self-citation weakens on global folio-level keyword bursts without topic anchoring | Preserves genuine Montemurro–Zanette semantic keyword clustering directly from plaintext | Near-zero long-range mutual information | High long-range thematic keyword mutual information | **Mechanism-specific** discriminator between **pure stochastic/local generation (`H1`)** and **content-bearing / topic-structured systems (`H2`/`H3`)** |

*Note:* Line-position effects and section-level Montemurro–Zanette metrics remain **`not_yet_testable`** in Nullwake M7D because M7C/M7D only implemented line-agnostic unigram/bigram/trigram/token baselines on 6 folios. Implementing them is assigned to M8B.

---

## 7. Historically Informed Mechanical Complexity Framework

Fewer computer-code parameters do **not** entail higher 15th-century plausibility. For example, a 3-parameter modular PRNG can compress tokens trivially in Rust while being impossible for a c. 1420 scribe to compute at quill speed; conversely, a medieval scribe memorizing 25 spelling rules performs tasks with high nominal parameter count seamlessly. Therefore, Nullwake separates **formal description complexity** from **historical fabrication & ergonomic feasibility**:

### 7.1 Two-Part Minimum Description Length (MDL) Comparison Axis
Grounded in **Grünwald, P. D. (2007), *The Minimum Description Length Principle* (MIT Press)**:
$$\mathrm{DL}_{\text{total}}(M, D) = L(M) + L(D_{\text{held-out}} \mid M)$$
- **$L(M)$ (Model Description Length in bits):** Explicit coding cost of all wheels/tables/codebooks, glyph inventories, initial indices, state transition rules, and per-section parameters **learned exclusively on Development partitions**. High-capacity lookup tables (e.g., 6 full Naibbe tables) pay full $L(M)$ bits.
- **$L(D_{\text{held-out}} \mid M)$ (Data Cost / Held-out Cross-Entropy):** Unseen test data loss scored strictly on **Validation** (for model iteration) and once on **Held-Out** quires using fixed frozen parameters.

### 7.2 Multi-Axis Physical & Ergonomic Budget (C. 1404–1438 Constraint Sheet)

Every candidate `H1`/`H2`/`H3` model submitted in M8C must declare a pre-registered specification table across all 9 dimensions **before fitting**:

1. **Number of rotating elements / wheels ($W$):** Compare against Llullian disks ($2\text{–}4$ rings) vs. Apian's 1540 peak ($6$ stacked paper disks). Stacked concentric parchment volvelles $> 4\text{–}5$ layers jam and drift without machined brass pins.
2. **Symbols per wheel / cells per table ($S_k$):** Legibility radius constraints on a folio-sized ($16 \times 22\text{ cm}$ Voynich-scale) or benchtop disk; $> 30\text{–}40$ distinct compound cells per ring degrades alignment.
3. **Deterministic state-transition operations per token:** Count physical manual motions (spin ring, move silk thread, consult grid cell, roll dice, draw *naibbe* card, count lines backward).
4. **Free operator choices / stochastic decisions per token:** Distinguishes deterministic machines from unstated human improvisation (an "algorithm" requiring continuous arbitrary human choices transfers unexplained complexity into the unlisted human operator!).
5. **Adjustable continuous/discrete parameter count ($|\theta|$):** Fixed invariants vs. section-specific re-keyings.
6. **Physical construction feasibility c. 1404–1438:** Required craft (vellum/cardboard pin volvelle = 14th-c. monastery scriptorium; cut parchment mask + grid = plausible though Cardano 1550; geared differential escapement = major clockmaker workshop like Dondi).
7. **Estimated throughput / operating time for MS 408 (~38,000 tokens):** Seconds per token $\implies$ total scribal hours vs. known labor of ~5 scribes copying ~240 folios.
8. **Working memory & reference artifacts required:** Could a single scribe operate while holding a quill, or does it require turning 2–6 desk tables / flipping prior quires?
9. **Historical attestation grade:** Explicitly scored **1 (attested pre-1438 for this use)** to **4 (modern synthetic mechanism with pre-1438 parts)**.

---

## 8. Corpus Expansion Recommendations & Experimental Protocol

### 8.1 Why M7D's 6-Folio Corpus Cannot Be Used for Scientific Evaluation
- Covers `< 3%` of MS 408 folios; omits Astronomical, Cosmological, Pharmaceutical, and Stars/Recipes sections; mixes only 2 quires (`Q1` and `Q13`) and 2 hands (`Hand 1` and `Hand 2`). Using 6 folios for hypothesis testing would induce extreme variance and section confounding.

### 8.2 Stratified Multi-Quire Corpus Expansion Plan (for M8B)

Target **60–90 folios (~10,000–15,000 tokens)** drawn directly from **CC0 `voynich.nu` IVTFF 2.0 repositories** (`ZL3b-n` and `IT2a-n` as primary independent EVA witnesses; `CD2a-n` where covered as independent Currier-lineage control; `VT0e-n` retained strictly as derivative negative control):

| Partition Role | Splitting Unit (Contiguous Whole Quires & Complete Bifolia) | Covered Codicological Sections | Currier Langs & Davis Hands Covered |
|---|---|---|---|
| **Development** (~50%) | Selected whole Herbal A quires (e.g., Q2, Q4), Astronomical/Cosmological sample quire, partial Recipes quire (selected *pre-analysis* with zero test inspection) | Herbal, Astronomical, Cosmological, Stars/Recipes | Currier A & B; Davis Hands 1, 3, 4, 5 |
| **Validation** (~25%) | Distinct held-back whole quires across Herbal A/B & Pharmaceutical | Herbal, Pharmaceutical | Currier A & B; Davis Hands 1, 2, 3 |
| **Held-Out Evaluation** (~25%) | **Sealed unseen whole quires:** e.g., **Quire 13** (Balneological/Biological, `Hand 2`, `Lang B`), plus 1 unseen Herbal A quire (`Hand 1`, `Lang A`) and 1 unseen Stars/Recipes quire (`Hand 3`, `Lang B`) | Biological, Herbal, Stars/Recipes | Both Currier A & B and multiple Davis hands represented *inside* Held-Out |

*Mandatory Leakage Protections:* No bifolium, no quire, and no alternate transcription witness (`ZL3b-n`, `IT2a-n`, `CD2a-n`) of any folio may cross partition boundaries. Unlisted `inspect-held-out` locks prohibit running M8C tuning against Held-Out until specs are frozen in `PredictionsLocked` (`ConfirmatoryHeldOut`).

### 8.3 Evaluation Protocol, Uncertainty & Pre-Registered Failure Conditions

1. **Pre-Registration & Lock (`ConfirmatoryHeldOut`):** Every candidate model (`H1a`, `H1b`, `H1c`, `H2a`, `N0`, `N1`, `C1`, `C2`) locks its mathematical transition rules, complexity budget, fixed random seed (`seed = 0` or pre-registered seed vector), and directional predictions **before** computing metrics on Validation/Held-Out.
2. **Normalization Dual-Pass:** Run all evaluations under both `norm-eva-conservative-v1` (preserving `,`) and `norm-eva-split-uncertain-space-v1` (splitting `,`) plus `norm-currier-conservative-v1` where `CD2a-n` overlaps; any model claim that flips sign solely due to uncertain-space conventions must be flagged as **transcription/normalization-sensitive**.
3. **Statistical Uncertainty (Block Bootstrap):** Because consecutive lines and adjacent folios exhibit strong autocorrelation (especially under `H1c` or topic shifts), uncertainty bounds **must use block/folio-level or quire-level bootstrap resampling** (never naive i.i.d. token resampling!).
4. **Model Selection Criteria (Strict Hierarchy):**
   - Step A: Must outperform `N0` and `N1` ($k=2$ character Markov) on **unseen held-out metrics** *not trivially fixed by parameter memorization* (line-position divergence, token-frequency rank/hapax fit, adjacent edit-1 structure, section/topic mutual information).
   - Step B: Two-part MDL / penalized likelihood must account for full codebook/wheel/table bits learned on Development.
   - Step C: Witness-robustness check across independent `ZL3b-n` and `IT2a-n` (never averaging `IT2a-n` and derivative `VT0e-n` as 2 votes!).
5. **Explicit Failure Conditions (Pre-Committed):**
   - Tuning parameters directly on Held-Out invalidates confirmatory status (`InvalidExperiment`).
   - Reproducing Development statistics while degrading on Held-Out quires triggers explicit rejection (`ContradictedWithinTestedConstraints`).
   - Exceeding pre-registered mechanical complexity budget disqualifies a generator from its `compact mechanical` class.

---

## 9. Scientific Interpretation Ladder, Known Limitations & Open Human Questions

### 9.1 The Four-Level Evidentiary Ladder (Non-Collapsible)

| Level | Evidentiary Claim | What Establishes It | What It Explicitly Does **NOT** Establish |
|---|---|---|---|
| **Level 1** | *Statistical similarity* | Generator matches summary distributions on training folios | Does **not** show generalization, historical feasibility, or authorship |
| **Level 2** | *Predictive generalization on unseen folios* | Frozen pre-registered model predicts held-out quires better than controls & nulls under MDL | Does **not** prove the historical scribe used this exact device (multiple distinct generative families can tie statistically: **model non-identifiability**) |
| **Level 3** | *Historical feasibility (c. 1404–1438)* | Primary craft/instrument evidence shows materials, precision, and throughput fit early 15th-century Europe | Does **not** prove an attested historical workshop actually constructed or used it for MS 408 |
| **Level 4** | *Historical authorship / hoax proof* | Independent archival, material (ink/underdrawing), or verifiable recovered plaintext evidence | **Computational text generation alone can NEVER reach Level 4 or prove the manuscript is a hoax.** |

### 9.2 Known Limitations of This Research Architecture

1. Transcription uncertainty (`?`, `[alt:alt]`, `,`) varies substantially across witnesses (`ZL3b-n` vs. `IT2a-n` vs. `CD2a-n`), bounding maximum precision of exact glyph/bigram counts.
2. Computational simulation suffers from **generative equivalence (non-identifiability)**: a sufficiently tuned H1 mechanical generator and an H2 Naibbe-like cipher can yield overlapping 1-gram/2-gram/length marginals.
3. No local scan-image paleographic feature extraction exists in Nullwake; scribal-hand tags (`$H`, `$L`) come from scholarly IVTFF metadata.
4. No historical medieval-Latin/Italian corpus is staged yet for `H2`/`C1`/`C2` controls.

### 9.3 Unresolved Questions Requiring Human Judgment Before M8B/M8C

1. **Concrete Andy Funke Wheel Specification:** What exact ring count, slot grammar, step increment, reset trigger (line vs. folio vs. continuous), and historical arithmetic inspiration (specific equatorium/volvelle rule) should be formalized as `H1a`?
2. **Corpus Expansion Scope & Selection:** Which exact whole quires (targets above suggest ~60–90 folios from CC0 `voynich.nu`) should be staged in M8B, and should Currier `CD2a-n` (limited folio coverage) remain restricted to Currier-capable subset comparisons?
3. **Control Plaintext Corpus Licensing:** Which public-domain medieval Latin (e.g., *Circa Instans* / botanical herbals) and early Italian texts should be curated for `C1`, `C2`, and `H2a` Naibbe inputs?
4. **MDL vs. Historical-Plausibility Weighting:** Should model ranking treat historical-plausibility grade as a hard pre-screen gate (excluding post-1438 mechanisms from `primary historical candidate` status) while reporting modern reconstructions (Rugg 2004, Naibbe 2025) as structural benchmarks?

---

## 10. Proposed M8B Implementation Scope (Deferred Pending Approval)

No implementation changes were made during M8A. If approved, **M8B (Expanded Corpus, Codicological Schema & Discriminative Metrics)** should focus strictly on infrastructure and observables **before** coding candidate generators in M8C:

1. **Schema Corrections (`nullwake-research` & `nullwake-voynich`):**
   - Separate `FolioMetadata.illustration_type` (`$I`) from `codicological_section` / `quire` (`$Q`) and add explicit `davis_hand` + `bifolium_id` fields so `PartitionGroupingRule::QuireLevel` and `BifoliumLevel` prevent cross-folio/cross-leaf leakage by construction.
   - Add `EvaluationMode::InfrastructureValidationFixture` cleanly in `nullwake-research` (`locked_experiment.rs`) and formalize `exp-m8a-fixture-v2`.
2. **Stratified Multi-Quire Corpus Ingestion & Partitioning:**
   - Acquire documented CC0 subsets (~60–90 folios) across Herbal, Astronomical, Biological, Pharmaceutical, and Stars/Recipes quires; lock a canonical quire-level 3-way `PartitionManifest`.
3. **Additional Deterministic Observables & Null/Bootstrap Suite (`nullwake-voynich`):**
   - Implement line-position glyph/token shift profiles (Currier line-effect metrics).
   - Implement rational/fixed-precision or float-free integer/rational-scaled conditional entropy ($h_1, h_2$), adjacent token edit-distance-1 clustering, and folio/quire block-bootstrap uncertainty intervals.
   - Keep generated candidate text engines (`H1a/H1b/H1c`, `H2a/H2b`, `N0/N1`) deferred to **M8C** once M8B metrics and expanded held-out locks pass verification.
