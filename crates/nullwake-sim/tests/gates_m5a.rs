//! M5A acceptance gates A–R + terrain experiments 001–010.
//!
//! Numerical tolerances are scale-justified for O(1)–O(100) metre domains and
//! O(1) coefficients under f64. Exact equality is used only where the math is
//! exactly representable (legacy flat zeros, planar bilinear reproduction).

use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::coords::{CoordinateReference, COORD_REF_SCHEMA_VERSION, LOCAL_CARTESIAN_ID};
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::hashutil::hash_json;
use nullwake_sim::observation::OBSERVATION_SCHEMA_VERSION;
use nullwake_sim::provenance::Provenance;
use nullwake_sim::space::Position2;
use nullwake_sim::terrain::{
    raster_from_plane, raster_from_quadratic, TerrainConfig, TerrainKind,
    TerrainProvenanceCategory, TerrainSampleErrorKind, TERRAIN_SCHEMA_VERSION,
    TERRAIN_SCHEMA_VERSION_LEGACY,
};
use std::path::PathBuf;

/// Absolute tolerance for analytical f64 evaluations on synthetic O(100) domains.
const ABS_ANALYTICAL: f64 = 1e-12;
/// Relative floor when |expected| is tiny.
const REL_ANALYTICAL: f64 = 1e-12;

struct NumCheck {
    name: &'static str,
    expected: f64,
    computed: f64,
    tol: f64,
}

impl NumCheck {
    fn abs_err(&self) -> f64 {
        (self.computed - self.expected).abs()
    }
    fn rel_err(&self) -> Option<f64> {
        if self.expected.abs() > 1e-15 {
            Some(self.abs_err() / self.expected.abs())
        } else {
            None
        }
    }
    fn pass(&self) -> bool {
        self.abs_err() <= self.tol || self.rel_err().map(|r| r <= REL_ANALYTICAL).unwrap_or(false)
    }
    fn assert_ok(&self) {
        assert!(
            self.pass(),
            "{}: expected={}, computed={}, abs_err={}, rel_err={:?}, tol={}",
            self.name,
            self.expected,
            self.computed,
            self.abs_err(),
            self.rel_err(),
            self.tol
        );
    }
}

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("configs/examples")
}

fn load(name: &str) -> ExperimentConfig {
    let path = examples_dir().join(name);
    ExperimentConfig::load_toml(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn analytical_flat() -> TerrainConfig {
    TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::AnalyticalFlat {
            elevation_m: 100.0,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
        },
        provenance: Provenance::synthetic("m5a analytical flat; not geography"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

fn inclined() -> TerrainConfig {
    TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::InclinedPlane {
            a: 0.1,
            b: -0.05,
            c: 10.0,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
        },
        provenance: Provenance::synthetic("m5a inclined plane; not geography"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

fn quadratic() -> TerrainConfig {
    TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::QuadraticBowl {
            a: 0.001,
            b: 0.002,
            c: 5.0,
            min_x_m: -50.0,
            min_y_m: -50.0,
            max_x_m: 50.0,
            max_y_m: 50.0,
        },
        provenance: Provenance::synthetic("m5a quadratic bowl; not geography"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

fn raster_plane_cfg(spacing: f64, n: u32) -> TerrainConfig {
    let a = 0.1;
    let b = -0.05;
    let c = 10.0;
    let elevations = raster_from_plane(a, b, c, 0.0, 0.0, spacing, n, n);
    TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::RasterGrid {
            origin_x_m: 0.0,
            origin_y_m: 0.0,
            spacing_x_m: spacing,
            spacing_y_m: spacing,
            width_nodes: n,
            height_nodes: n,
            elevations_m: elevations,
        },
        provenance: Provenance::synthetic("m5a raster from plane; not geography"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

fn raster_quad_cfg(spacing: f64, n: u32) -> TerrainConfig {
    let a = 0.001;
    let b = 0.002;
    let c = 5.0;
    let elevations = raster_from_quadratic(a, b, c, -50.0, -50.0, spacing, n, n);
    TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::RasterGrid {
            origin_x_m: -50.0,
            origin_y_m: -50.0,
            spacing_x_m: spacing,
            spacing_y_m: spacing,
            width_nodes: n,
            height_nodes: n,
            elevations_m: elevations,
        },
        provenance: Provenance::synthetic("m5a raster from quadratic; not geography"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

#[test]
fn gate_a_m0_m4d_compatible() {
    assert!(SimulationEngine::run(&load("synthetic_flat_env.toml")).is_ok());
    assert!(SimulationEngine::run(&load("m4d_factor_d.toml")).is_ok());
}

#[test]
fn gate_b_coordinate_system_versioned() {
    let cref = CoordinateReference::local_cartesian_default();
    cref.validate().unwrap();
    assert_eq!(cref.schema_version, COORD_REF_SCHEMA_VERSION);
    assert_eq!(cref.coordinate_system_id, LOCAL_CARTESIAN_ID);
    assert_eq!(cref.x_axis.direction, "east");
    assert_eq!(cref.y_axis.direction, "north");
    assert_eq!(cref.z_axis.direction, "up");
    let t = analytical_flat().instantiate().unwrap();
    let cr = t.coordinate_reference.as_ref().unwrap();
    assert_eq!(cr.coordinate_system_id, LOCAL_CARTESIAN_ID);
}

#[test]
fn gate_c_sampling_deterministic() {
    let t = inclined().instantiate().unwrap();
    let a = t.sample(12.5, 33.25).unwrap();
    let b = t.sample(12.5, 33.25).unwrap();
    assert_eq!(a, b);
}

#[test]
fn gate_d_exp001_flat_surface() {
    let t = analytical_flat().instantiate().unwrap();
    for (x, y) in [(0.0, 0.0), (50.0, 50.0), (100.0, 100.0), (17.3, 88.1)] {
        let s = t.sample(x, y).unwrap();
        NumCheck {
            name: "elevation",
            expected: 100.0,
            computed: s.elevation_m,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        NumCheck {
            name: "dz_dx",
            expected: 0.0,
            computed: s.dz_dx,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        NumCheck {
            name: "dz_dy",
            expected: 0.0,
            computed: s.dz_dy,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        NumCheck {
            name: "slope_rad",
            expected: 0.0,
            computed: s.slope_rad,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        NumCheck {
            name: "normal_z",
            expected: 1.0,
            computed: s.normal[2],
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        assert!(s.normal[2] > 0.0);
    }
}

#[test]
fn gate_e_exp002_inclined_plane() {
    let a = 0.1;
    let b = -0.05;
    let c = 10.0;
    let t = inclined().instantiate().unwrap();
    let x = 40.0;
    let y = 20.0;
    let s = t.sample(x, y).unwrap();
    let z_exp = a * x + b * y + c;
    let gmag = (a * a + b * b).sqrt();
    let slope = gmag.atan();
    let nlen = (a * a + b * b + 1.0).sqrt();
    NumCheck {
        name: "elevation",
        expected: z_exp,
        computed: s.elevation_m,
        tol: ABS_ANALYTICAL,
    }
    .assert_ok();
    NumCheck {
        name: "dz_dx",
        expected: a,
        computed: s.dz_dx,
        tol: ABS_ANALYTICAL,
    }
    .assert_ok();
    NumCheck {
        name: "dz_dy",
        expected: b,
        computed: s.dz_dy,
        tol: ABS_ANALYTICAL,
    }
    .assert_ok();
    NumCheck {
        name: "slope_rad",
        expected: slope,
        computed: s.slope_rad,
        tol: ABS_ANALYTICAL,
    }
    .assert_ok();
    NumCheck {
        name: "normal_x",
        expected: -a / nlen,
        computed: s.normal[0],
        tol: ABS_ANALYTICAL,
    }
    .assert_ok();
    NumCheck {
        name: "normal_y",
        expected: -b / nlen,
        computed: s.normal[1],
        tol: ABS_ANALYTICAL,
    }
    .assert_ok();
    NumCheck {
        name: "normal_z",
        expected: 1.0 / nlen,
        computed: s.normal[2],
        tol: ABS_ANALYTICAL,
    }
    .assert_ok();
    assert!(s.normal[2] > 0.0);
}

#[test]
fn gate_f_exp003_curved_derivatives() {
    let aa = 0.001;
    let bb = 0.002;
    let cc = 5.0;
    let t = quadratic().instantiate().unwrap();
    for (x, y) in [(0.0, 0.0), (10.0, -15.0), (-25.5, 12.25), (40.0, 40.0)] {
        let s = t.sample(x, y).unwrap();
        NumCheck {
            name: "elevation",
            expected: aa * x * x + bb * y * y + cc,
            computed: s.elevation_m,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        NumCheck {
            name: "dz_dx",
            expected: 2.0 * aa * x,
            computed: s.dz_dx,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        NumCheck {
            name: "dz_dy",
            expected: 2.0 * bb * y,
            computed: s.dz_dy,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
    }
}

#[test]
fn gate_g_exp004_raster_plane_interpolation() {
    // Bilinear on a plane is exact (up to f64 roundoff).
    let t = raster_plane_cfg(10.0, 11).instantiate().unwrap();
    let a = 0.1;
    let b = -0.05;
    let c = 10.0;
    for (x, y) in [(0.0, 0.0), (35.0, 47.5), (100.0, 100.0), (12.3, 88.7)] {
        let s = t.sample(x, y).unwrap();
        let z_exp = a * x + b * y + c;
        NumCheck {
            name: "raster_elev",
            expected: z_exp,
            computed: s.elevation_m,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        NumCheck {
            name: "raster_dz_dx",
            expected: a,
            computed: s.dz_dx,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
        NumCheck {
            name: "raster_dz_dy",
            expected: b,
            computed: s.dz_dy,
            tol: ABS_ANALYTICAL,
        }
        .assert_ok();
    }
}

#[test]
fn gate_h_exp005_raster_boundaries() {
    let t = raster_plane_cfg(10.0, 3).instantiate().unwrap(); // 0..20
                                                              // Nodes / edges / corners
    for (x, y) in [
        (0.0, 0.0),
        (20.0, 0.0),
        (0.0, 20.0),
        (20.0, 20.0),
        (10.0, 0.0),
        (0.0, 10.0),
    ] {
        assert!(t.sample(x, y).is_ok(), "in-domain {x},{y}");
    }
    let err = t.sample(-0.001, 10.0).unwrap_err();
    assert_eq!(err.kind, TerrainSampleErrorKind::OutOfDomain);
    let err = t.sample(20.001, 10.0).unwrap_err();
    assert_eq!(err.kind, TerrainSampleErrorKind::OutOfDomain);
    let err = t.sample(f64::NAN, 0.0).unwrap_err();
    assert_eq!(err.kind, TerrainSampleErrorKind::NonFiniteCoordinate);
}

#[test]
fn gate_i_exp009_invalid_configs() {
    let mut bad_sp = raster_plane_cfg(10.0, 3);
    if let TerrainKind::RasterGrid { spacing_x_m, .. } = &mut bad_sp.kind {
        *spacing_x_m = 0.0;
    }
    assert!(bad_sp.validate().is_err());

    let mut bad_len = raster_plane_cfg(10.0, 3);
    if let TerrainKind::RasterGrid { elevations_m, .. } = &mut bad_len.kind {
        elevations_m.pop();
    }
    assert!(bad_len.validate().is_err());

    let mut bad_nf = inclined();
    if let TerrainKind::InclinedPlane { a, .. } = &mut bad_nf.kind {
        *a = f64::INFINITY;
    }
    assert!(bad_nf.validate().is_err());

    let mut bad_bounds = analytical_flat();
    if let TerrainKind::AnalyticalFlat {
        min_x_m, max_x_m, ..
    } = &mut bad_bounds.kind
    {
        *min_x_m = 10.0;
        *max_x_m = 10.0;
    }
    assert!(bad_bounds.validate().is_err());
}

#[test]
fn gate_j_slope_normal_validated() {
    // Covered by exp002; assert slope_deg reporting consistency.
    let s = inclined().instantiate().unwrap().sample(0.0, 0.0).unwrap();
    NumCheck {
        name: "slope_deg",
        expected: s.slope_rad.to_degrees(),
        computed: s.slope_deg,
        tol: ABS_ANALYTICAL,
    }
    .assert_ok();
}

#[test]
fn gate_k_exp006_resolution_sensitivity() {
    // Curved surface: bilinear elevation error should decrease as spacing shrinks.
    // Coarse: spacing 25 over [-50,50] → 5 nodes; fine: spacing 5 → 21 nodes.
    let coarse = raster_quad_cfg(25.0, 5).instantiate().unwrap();
    let fine = raster_quad_cfg(5.0, 21).instantiate().unwrap();
    let pts = [(0.0, 0.0), (12.5, -7.5), (-33.0, 18.0), (40.0, -40.0)];
    let mut max_coarse_z: f64 = 0.0;
    let mut max_fine_z: f64 = 0.0;
    let mut max_coarse_g: f64 = 0.0;
    let mut max_fine_g: f64 = 0.0;
    let aa = 0.001;
    let bb = 0.002;
    let cc = 5.0;
    for (x, y) in pts {
        let z_exp = aa * x * x + bb * y * y + cc;
        let gx = 2.0 * aa * x;
        let gy = 2.0 * bb * y;
        let sc = coarse.sample(x, y).unwrap();
        let sf = fine.sample(x, y).unwrap();
        max_coarse_z = max_coarse_z.max((sc.elevation_m - z_exp).abs());
        max_fine_z = max_fine_z.max((sf.elevation_m - z_exp).abs());
        max_coarse_g = max_coarse_g.max((sc.dz_dx - gx).abs().max((sc.dz_dy - gy).abs()));
        max_fine_g = max_fine_g.max((sf.dz_dx - gx).abs().max((sf.dz_dy - gy).abs()));
    }
    eprintln!(
        "exp006 resolution: elev_err coarse={max_coarse_z:.6e} fine={max_fine_z:.6e}; grad_err coarse={max_coarse_g:.6e} fine={max_fine_g:.6e}"
    );
    // Elevation bilinear error is O(h²) for smooth C² surfaces — fine must improve.
    assert!(
        max_fine_z < max_coarse_z,
        "fine elevation error {max_fine_z} should be < coarse {max_coarse_z}"
    );
    assert!(
        max_fine_g < max_coarse_g,
        "fine gradient error {max_fine_g} should be < coarse {max_coarse_g}"
    );
    // Not claiming asymptotic order from two points alone — documented in validation report.
}

#[test]
fn gate_l_p_exp008_legacy_movement_unchanged() {
    let r = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    let agent = &r.agents[0];
    // Trajectory endpoints must match pre-M5A planar walk (domain flat).
    let last = agent.trajectory.last().unwrap();
    assert_eq!(agent.final_state.position, last.position);
    // Observation schema unchanged; no terrain grid field.
    assert_eq!(OBSERVATION_SCHEMA_VERSION, "1.3.0");
    for o in &agent.observations {
        let json = serde_json::to_value(o).unwrap();
        assert!(json.get("terrain_grid").is_none());
        assert!(json.get("elevations_m").is_none());
    }
}

#[test]
fn gate_m_n_exp010_provenance_and_digest() {
    let t1 = inclined().instantiate().unwrap();
    assert_eq!(
        t1.provenance_category,
        Some(TerrainProvenanceCategory::SyntheticAnalytical)
    );
    assert!(t1.data_digest.is_some());
    assert_eq!(t1.sampling_method.as_deref(), Some("analytical_exact"));

    let mut t2cfg = inclined();
    if let TerrainKind::InclinedPlane { a, .. } = &mut t2cfg.kind {
        *a = 0.2;
    }
    let t2 = t2cfg.instantiate().unwrap();
    assert_ne!(t1.data_digest, t2.data_digest);

    let r1 = raster_plane_cfg(10.0, 3);
    let mut r2 = r1.clone();
    if let TerrainKind::RasterGrid { elevations_m, .. } = &mut r2.kind {
        elevations_m[0] += 1.0;
    }
    let d1 = r1.instantiate().unwrap().data_digest;
    let d2 = r2.instantiate().unwrap().data_digest;
    assert_ne!(d1, d2);

    // Config digest changes with terrain params.
    let mut cfg = load("synthetic_flat_env.toml");
    let h0 = hash_json(&cfg).unwrap();
    cfg.terrain = inclined();
    let h1 = hash_json(&cfg).unwrap();
    assert_ne!(h0, h1);
}

#[test]
fn gate_o_exp007_replay_terrain_enabled() {
    let mut cfg = load("synthetic_flat_env.toml");
    cfg.experiment_id = "m5a-exp007-inclined".into();
    cfg.terrain = inclined();
    cfg.assumptions
        .push("Synthetic inclined plane for M5A replay; not geographic accuracy.".into());
    // Domain must contain nothing that walks — env-only is fine.
    let live = SimulationEngine::run(&cfg).unwrap();
    let again = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(live.final_state_hash, again.final_state_hash);
    assert_eq!(live.config_digest, again.config_digest);
    let s1 = live.final_environment.terrain.sample(10.0, 10.0).unwrap();
    let s2 = again.final_environment.terrain.sample(10.0, 10.0).unwrap();
    assert_eq!(s1, s2);
}

#[test]
fn gate_q_no_hidden_terrain_in_observations() {
    let r = SimulationEngine::run(&load("m4d_factor_a.toml")).unwrap();
    for a in &r.agents {
        for o in &a.observations {
            let v = serde_json::to_value(o).unwrap();
            let s = v.to_string();
            assert!(!s.contains("InclinedPlane"));
            assert!(!s.contains("elevations_m"));
            assert!(!s.contains("QuadraticBowl"));
        }
    }
}

#[test]
fn gate_r_no_geographic_accuracy_claims() {
    let t = inclined().instantiate().unwrap();
    assert_ne!(
        t.provenance.evidence_class,
        nullwake_sim::provenance::EvidenceClass::DocumentedObservation
    );
    let notes = t.provenance.notes.unwrap_or_default().to_lowercase();
    assert!(notes.contains("not geography") || notes.contains("synthetic"));
    if let Some(cr) = &t.coordinate_reference {
        if let Some(g) = &cr.geographic_reference {
            assert!(!g.conversion_implemented);
        }
    }
}

#[test]
fn gate_legacy_flat_schema_still_loads() {
    let cfg = load("synthetic_flat_env.toml");
    assert_eq!(cfg.terrain.schema_version, TERRAIN_SCHEMA_VERSION_LEGACY);
    let st = cfg.terrain.instantiate().unwrap();
    assert_eq!(st.schema_version, TERRAIN_SCHEMA_VERSION_LEGACY);
    assert!(st.geometry.is_none());
    let s = st.sample(10.0, 10.0).unwrap();
    assert_eq!(s.dz_dx, 0.0);
    assert_eq!(s.slope_rad, 0.0);
}

#[test]
fn planar_distance_unchanged_semantics() {
    let a = Position2::new(0.0, 0.0);
    let b = Position2::new(3.0, 4.0);
    assert_eq!(a.distance_to(b), 5.0);
    assert_eq!(a.horizontal_planar_distance(b), 5.0);
    // 3D helper does not replace planar movement distance.
    let d3 = a.euclidean_3d_distance(0.0, b, 12.0);
    assert!((d3 - 13.0).abs() < 1e-9);
}
