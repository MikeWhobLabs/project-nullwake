//! Domain-neutral dataset partitioning manifests with disjointness and grouping enforcement.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::case_id::CaseId;
use crate::digest::{hash_json, is_valid_sha256_hex};
use crate::error::{ResearchError, Result};
use crate::namespace::validate_safe_segment;

pub const PARTITION_MANIFEST_SCHEMA_VERSION: &str = "1.0.0";

/// Partition role assigned to each observational unit within an experiment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartitionRole {
    Development,
    Validation,
    HeldOut,
}

impl PartitionRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Validation => "validation",
            Self::HeldOut => "held_out",
        }
    }
}

/// Grouping level enforced when assigning units across partitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartitionGroupingRule {
    /// Each observational unit (e.g. folio) is kept disjoint across all partitions and witnesses.
    FolioLevel,
    /// Entire sections/groups must stay confined to a single partition role.
    SectionLevel,
}

/// Explicit codicological or statistical grouping constraints that a partition
/// manifest may enforce across roles (never treating distinct axes as interchangeable).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupingConstraint {
    Folio,
    Bifolium,
    Quire,
    Section,
    ScribalHand,
    CurrierLanguage,
}

impl GroupingConstraint {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Folio => "folio",
            Self::Bifolium => "bifolium",
            Self::Quire => "quire",
            Self::Section => "section",
            Self::ScribalHand => "scribal_hand",
            Self::CurrierLanguage => "currier_language",
        }
    }
}

/// How unknown or disputed catalog metadata affects enforced grouping constraints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownGroupPolicy {
    RejectUnknown,
    AllowExplicitUnknown,
}

/// Single observational unit assigned to a partition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionItem {
    /// Canonical unit identifier (e.g. folio id `f75r`), never witness-qualified.
    pub unit_id: String,
    /// Grouping key (for `section_level`, the section name; for `folio_level`, typically folio or group).
    pub group_key: String,
    /// Informative list of witness identifiers covering this unit.
    #[serde(default)]
    pub witness_ids: Vec<String>,
    /// Optional explicit per-axis grouping labels verified against catalog metadata.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub declared_groups: BTreeMap<GroupingConstraint, String>,
}

impl PartitionItem {
    pub fn validate(&self) -> Result<()> {
        validate_safe_segment("unit_id", &self.unit_id)?;
        if self.unit_id.contains(':') {
            return Err(ResearchError::Validation(format!(
                "partition unit_id '{}' must be a canonical folio/unit identifier without witness prefixes",
                self.unit_id
            )));
        }
        if self.group_key.trim().is_empty() {
            return Err(ResearchError::Validation(format!(
                "partition unit '{}' requires a non-empty group_key",
                self.unit_id
            )));
        }
        for w in &self.witness_ids {
            validate_safe_segment("witness_id", w)?;
        }
        Ok(())
    }
}

/// Immutable dataset partition manifest preventing cross-witness and group leakage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionManifest {
    pub schema_version: String,
    pub case_id: CaseId,
    pub partition_id: String,
    pub grouping_rule: PartitionGroupingRule,
    pub corpus_catalog_digest: String,
    pub partitions: BTreeMap<PartitionRole, Vec<PartitionItem>>,
    #[serde(default)]
    pub notes: Vec<String>,
    /// Explicit grouping constraints enforced across roles (M8B).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enforced_groupings: Vec<GroupingConstraint>,
    /// Handling policy when an enforced constraint resolves to unknown/disputed metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown_group_policy: Option<UnknownGroupPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition_digest: Option<String>,
}

impl PartitionManifest {
    pub fn effective_groupings(&self) -> Vec<GroupingConstraint> {
        if self.enforced_groupings.is_empty() {
            match self.grouping_rule {
                PartitionGroupingRule::FolioLevel => vec![GroupingConstraint::Folio],
                PartitionGroupingRule::SectionLevel => {
                    vec![GroupingConstraint::Folio, GroupingConstraint::Section]
                }
            }
        } else {
            let mut out = self.enforced_groupings.clone();
            if !out.contains(&GroupingConstraint::Folio) {
                out.insert(0, GroupingConstraint::Folio);
            }
            out
        }
    }

    pub fn effective_unknown_policy(&self) -> UnknownGroupPolicy {
        self.unknown_group_policy
            .unwrap_or(UnknownGroupPolicy::RejectUnknown)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != PARTITION_MANIFEST_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported partition manifest schema_version '{}'; expected '{}'",
                self.schema_version, PARTITION_MANIFEST_SCHEMA_VERSION
            )));
        }
        validate_safe_segment("partition_id", &self.partition_id)?;
        if !is_valid_sha256_hex(&self.corpus_catalog_digest) {
            return Err(ResearchError::Validation(
                "corpus_catalog_digest must be a 64-char lowercase SHA-256 hex digest".into(),
            ));
        }

        let dev_empty = self
            .partitions
            .get(&PartitionRole::Development)
            .map(|v| v.is_empty())
            .unwrap_or(true);
        let held_empty = self
            .partitions
            .get(&PartitionRole::HeldOut)
            .map(|v| v.is_empty())
            .unwrap_or(true);
        if dev_empty || held_empty {
            return Err(ResearchError::Validation(format!(
                "partition '{}' requires non-empty development and held_out partitions",
                self.partition_id
            )));
        }

        let mut seen_constraints = BTreeSet::new();
        for c in &self.enforced_groupings {
            if !seen_constraints.insert(*c) {
                return Err(ResearchError::Validation(format!(
                    "partition '{}' duplicates enforced grouping constraint '{}'",
                    self.partition_id,
                    c.as_str()
                )));
            }
        }

        let effective = self.effective_groupings();
        let mut seen_units: BTreeMap<String, PartitionRole> = BTreeMap::new();
        let mut group_roles: BTreeMap<String, PartitionRole> = BTreeMap::new();
        let mut declared_axis_roles: BTreeMap<(GroupingConstraint, String), PartitionRole> =
            BTreeMap::new();

        for (role, items) in &self.partitions {
            let mut local_units: BTreeSet<String> = BTreeSet::new();
            for item in items {
                item.validate()?;
                if !local_units.insert(item.unit_id.clone()) {
                    return Err(ResearchError::Validation(format!(
                        "partition '{}' duplicates unit '{}' within role '{}'",
                        self.partition_id,
                        item.unit_id,
                        role.as_str()
                    )));
                }
                if let Some(prev_role) = seen_units.insert(item.unit_id.clone(), *role) {
                    return Err(ResearchError::Validation(format!(
                        "partition '{}' assigns unit '{}' to multiple roles ('{}' and '{}')",
                        self.partition_id,
                        item.unit_id,
                        prev_role.as_str(),
                        role.as_str()
                    )));
                }
                if self.grouping_rule == PartitionGroupingRule::SectionLevel {
                    if let Some(prev_role) = group_roles.get(&item.group_key) {
                        if prev_role != role {
                            return Err(ResearchError::Validation(format!(
                                "partition '{}' violates section_level grouping: group '{}' appears in both '{}' and '{}'",
                                self.partition_id,
                                item.group_key,
                                prev_role.as_str(),
                                role.as_str()
                            )));
                        }
                    } else {
                        group_roles.insert(item.group_key.clone(), *role);
                    }
                }
                for c in &effective {
                    if *c == GroupingConstraint::Folio {
                        continue;
                    }
                    if let Some(val) = item.declared_groups.get(c) {
                        let norm = val.trim().to_ascii_lowercase();
                        if norm == "unknown" || norm == "?" || norm == "disputed" {
                            continue;
                        }
                        let key = (*c, val.clone());
                        if let Some(prev_role) = declared_axis_roles.get(&key) {
                            if prev_role != role {
                                return Err(ResearchError::Validation(format!(
                                    "partition '{}' violates declared grouping constraint '{}' for group '{}' across roles '{}' and '{}'",
                                    self.partition_id,
                                    c.as_str(),
                                    val,
                                    prev_role.as_str(),
                                    role.as_str()
                                )));
                            }
                        } else {
                            declared_axis_roles.insert(key, *role);
                        }
                    }
                }
            }
        }

        if let Some(embedded) = &self.partition_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(ResearchError::IntegrityMismatch(format!(
                    "partition '{}' digest mismatch: embedded={}, computed={}",
                    self.partition_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.partition_digest = None;
        hash_json(&copy)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.partition_digest = None;
        self.validate()?;
        self.partition_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let embedded = self.partition_digest.as_ref().ok_or_else(|| {
            ResearchError::Validation(format!(
                "partition '{}' is missing partition_digest",
                self.partition_id
            ))
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(ResearchError::IntegrityMismatch(format!(
                "partition '{}' digest mismatch: embedded={}, computed={}",
                self.partition_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn unit_role(&self, unit_id: &str) -> Option<PartitionRole> {
        for (role, items) in &self.partitions {
            if items.iter().any(|i| i.unit_id == unit_id) {
                return Some(*role);
            }
        }
        None
    }

    pub fn units_for(&self, role: PartitionRole) -> Vec<&PartitionItem> {
        self.partitions
            .get(&role)
            .map(|items| items.iter().collect())
            .unwrap_or_default()
    }

    pub fn all_unit_ids(&self) -> Vec<String> {
        self.partitions
            .values()
            .flat_map(|items| items.iter().map(|i| i.unit_id.clone()))
            .collect()
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let manifest: Self = serde_json::from_slice(&bytes)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        std::fs::write(path, bytes)?;
        Ok(())
    }
}
