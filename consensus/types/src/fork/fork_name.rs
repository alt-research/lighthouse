use std::{
    fmt::{self, Display, Formatter},
    str::FromStr,
};

use serde::{Deserialize, Serialize};
use ssz_derive::{Decode, Encode};

use crate::core::{ChainSpec, Epoch};

#[derive(Debug, Clone, Copy, Decode, Encode, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
#[serde(into = "String")]
#[ssz(enum_behaviour = "tag")]
pub enum ForkName {
    Base,
    Altair,
    Bellatrix,
    Capella,
    Deneb,
    Electra,
    Fulu,
    Gloas,
    Pq,
    Heze,
    // Append new persisted selectors; logical fork ordering is separate.
    Eip8483,
    HezeCurrent,
    Eip8483Current,
    PqCurrent,
    Pq022,
}

impl PartialOrd for ForkName {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ForkName {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let rank = |fork: &Self| match fork {
            Self::Base => 0,
            Self::Altair => 1,
            Self::Bellatrix => 2,
            Self::Capella => 3,
            Self::Deneb => 4,
            Self::Electra => 5,
            Self::Fulu => 6,
            Self::Gloas => 7,
            Self::Eip8483 => 8,
            Self::Pq => 9,
            Self::Heze => 10,
            Self::HezeCurrent => 11,
            Self::Eip8483Current => 12,
            Self::PqCurrent => 13,
            Self::Pq022 => 14,
        };
        rank(self).cmp(&rank(other))
    }
}

impl ForkName {
    /// Canonical public API name; the selected ChainSpec resolves its internal lineage.
    pub fn wire_name(self) -> String {
        match self {
            Self::HezeCurrent => "heze".into(),
            Self::Eip8483Current => "eip8483".into(),
            Self::PqCurrent => "pq".into(),
            Self::Pq022 => "pq".into(),
            other => other.to_string(),
        }
    }

    pub fn list_all() -> Vec<ForkName> {
        vec![
            ForkName::Base,
            ForkName::Altair,
            ForkName::Bellatrix,
            ForkName::Capella,
            ForkName::Deneb,
            ForkName::Electra,
            ForkName::Fulu,
            ForkName::Gloas,
            ForkName::Eip8483,
            ForkName::Pq,
            ForkName::Heze,
            ForkName::HezeCurrent,
            ForkName::Eip8483Current,
            ForkName::PqCurrent,
            ForkName::Pq022,
        ]
    }

    pub fn list_all_fork_epochs(spec: &ChainSpec) -> Vec<(ForkName, Option<Epoch>)> {
        ForkName::list_all()
            .into_iter()
            .map(|fork| (fork, spec.fork_epoch(fork)))
            .collect()
    }

    pub fn latest() -> ForkName {
        // This unwrap is safe as long as we have 1+ forks. It is tested below.
        *ForkName::list_all().last().unwrap()
    }

    /// Returns the fork primarily used for testing purposes.
    /// This fork serves as the baseline for many tests, and the goal
    /// is to ensure features are passing on this fork.
    pub fn latest_stable() -> ForkName {
        ForkName::Fulu
    }

    /// Set the activation slots in the given `ChainSpec` so that the fork named by `self`
    /// is the only fork in effect from genesis.
    pub fn make_genesis_spec(&self, mut spec: ChainSpec) -> ChainSpec {
        if *self == Self::Pq022 {
            spec = Self::Gloas.make_genesis_spec(spec);
            spec.consensus_profile = crate::ConsensusProfile::Dependency8288Pq022;
            spec.heze_fork_epoch = Some(Epoch::new(0));
            spec.eip8483_fork_epoch = None;
            spec.pq_fork_epoch = Some(Epoch::new(0));
            spec.pq_fork_version = [0x82, 0x88, 0, 3];
            return spec;
        }
        if matches!(
            self,
            Self::HezeCurrent | Self::Eip8483Current | Self::PqCurrent
        ) {
            spec = Self::Gloas.make_genesis_spec(spec);
            spec.consensus_profile = crate::ConsensusProfile::Heze2f2bf712;
            spec.heze_fork_epoch = Some(Epoch::new(0));
            spec.eip8483_fork_epoch = (*self != Self::HezeCurrent).then_some(Epoch::new(0));
            spec.pq_fork_epoch = (*self == Self::PqCurrent).then_some(Epoch::new(0));
            return spec;
        }
        spec.consensus_profile = crate::ConsensusProfile::Historical;
        // Assumes GENESIS_EPOCH = 0, which is safe because it's a constant.
        match self {
            Self::HezeCurrent | Self::Eip8483Current | Self::PqCurrent | Self::Pq022 => spec,
            ForkName::Base => {
                spec.altair_fork_epoch = None;
                spec.bellatrix_fork_epoch = None;
                spec.capella_fork_epoch = None;
                spec.deneb_fork_epoch = None;
                spec.electra_fork_epoch = None;
                spec.fulu_fork_epoch = None;
                spec.gloas_fork_epoch = None;
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Altair => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = None;
                spec.capella_fork_epoch = None;
                spec.deneb_fork_epoch = None;
                spec.electra_fork_epoch = None;
                spec.fulu_fork_epoch = None;
                spec.gloas_fork_epoch = None;
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Bellatrix => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = None;
                spec.deneb_fork_epoch = None;
                spec.electra_fork_epoch = None;
                spec.fulu_fork_epoch = None;
                spec.gloas_fork_epoch = None;
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Capella => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = Some(Epoch::new(0));
                spec.deneb_fork_epoch = None;
                spec.electra_fork_epoch = None;
                spec.fulu_fork_epoch = None;
                spec.gloas_fork_epoch = None;
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Deneb => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = Some(Epoch::new(0));
                spec.deneb_fork_epoch = Some(Epoch::new(0));
                spec.electra_fork_epoch = None;
                spec.fulu_fork_epoch = None;
                spec.gloas_fork_epoch = None;
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Electra => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = Some(Epoch::new(0));
                spec.deneb_fork_epoch = Some(Epoch::new(0));
                spec.electra_fork_epoch = Some(Epoch::new(0));
                spec.fulu_fork_epoch = None;
                spec.gloas_fork_epoch = None;
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Fulu => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = Some(Epoch::new(0));
                spec.deneb_fork_epoch = Some(Epoch::new(0));
                spec.electra_fork_epoch = Some(Epoch::new(0));
                spec.fulu_fork_epoch = Some(Epoch::new(0));
                spec.gloas_fork_epoch = None;
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Gloas => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = Some(Epoch::new(0));
                spec.deneb_fork_epoch = Some(Epoch::new(0));
                spec.electra_fork_epoch = Some(Epoch::new(0));
                spec.fulu_fork_epoch = Some(Epoch::new(0));
                spec.gloas_fork_epoch = Some(Epoch::new(0));
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Eip8483 => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = Some(Epoch::new(0));
                spec.deneb_fork_epoch = Some(Epoch::new(0));
                spec.electra_fork_epoch = Some(Epoch::new(0));
                spec.fulu_fork_epoch = Some(Epoch::new(0));
                spec.gloas_fork_epoch = Some(Epoch::new(0));
                spec.eip8483_fork_epoch = Some(Epoch::new(0));
                spec.pq_fork_epoch = None;
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Pq => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = Some(Epoch::new(0));
                spec.deneb_fork_epoch = Some(Epoch::new(0));
                spec.electra_fork_epoch = Some(Epoch::new(0));
                spec.fulu_fork_epoch = Some(Epoch::new(0));
                spec.gloas_fork_epoch = Some(Epoch::new(0));
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = Some(Epoch::new(0));
                spec.heze_fork_epoch = None;
                spec
            }
            ForkName::Heze => {
                spec.altair_fork_epoch = Some(Epoch::new(0));
                spec.bellatrix_fork_epoch = Some(Epoch::new(0));
                spec.capella_fork_epoch = Some(Epoch::new(0));
                spec.deneb_fork_epoch = Some(Epoch::new(0));
                spec.electra_fork_epoch = Some(Epoch::new(0));
                spec.fulu_fork_epoch = Some(Epoch::new(0));
                spec.gloas_fork_epoch = Some(Epoch::new(0));
                spec.eip8483_fork_epoch = None;
                spec.pq_fork_epoch = Some(Epoch::new(0));
                spec.heze_fork_epoch = Some(Epoch::new(0));
                spec
            }
        }
    }

    /// Return the name of the fork immediately prior to the current one.
    ///
    /// If `self` is `ForkName::Base` then `None` is returned.
    pub fn previous_fork(self) -> Option<ForkName> {
        match self {
            ForkName::Base => None,
            ForkName::Altair => Some(ForkName::Base),
            ForkName::Bellatrix => Some(ForkName::Altair),
            ForkName::Capella => Some(ForkName::Bellatrix),
            ForkName::Deneb => Some(ForkName::Capella),
            ForkName::Electra => Some(ForkName::Deneb),
            ForkName::Fulu => Some(ForkName::Electra),
            ForkName::Gloas => Some(ForkName::Fulu),
            ForkName::Eip8483 => Some(ForkName::Gloas),
            ForkName::Pq => Some(ForkName::Eip8483),
            ForkName::Heze => Some(ForkName::Pq),
            Self::HezeCurrent => Some(Self::Heze),
            Self::Eip8483Current => Some(Self::HezeCurrent),
            Self::PqCurrent => Some(Self::Eip8483Current),
            Self::Pq022 => Some(Self::PqCurrent),
        }
    }

    /// Return the name of the fork immediately after the current one.
    ///
    /// If `self` is the last known fork and has no successor, `None` is returned.
    pub fn next_fork(self) -> Option<ForkName> {
        match self {
            ForkName::Base => Some(ForkName::Altair),
            ForkName::Altair => Some(ForkName::Bellatrix),
            ForkName::Bellatrix => Some(ForkName::Capella),
            ForkName::Capella => Some(ForkName::Deneb),
            ForkName::Deneb => Some(ForkName::Electra),
            ForkName::Electra => Some(ForkName::Fulu),
            ForkName::Fulu => Some(ForkName::Gloas),
            ForkName::Gloas => Some(ForkName::Eip8483),
            ForkName::Eip8483 => Some(ForkName::Pq),
            ForkName::Pq => Some(ForkName::Heze),
            ForkName::Heze => Some(Self::HezeCurrent),
            Self::HezeCurrent => Some(Self::Eip8483Current),
            Self::Eip8483Current => Some(Self::PqCurrent),
            Self::PqCurrent => Some(Self::Pq022),
            Self::Pq022 => None,
        }
    }

    pub fn altair_enabled(self) -> bool {
        self >= ForkName::Altair
    }

    pub fn bellatrix_enabled(self) -> bool {
        self >= ForkName::Bellatrix
    }

    pub fn capella_enabled(self) -> bool {
        self >= ForkName::Capella
    }

    pub fn deneb_enabled(self) -> bool {
        self >= ForkName::Deneb
    }

    pub fn electra_enabled(self) -> bool {
        self >= ForkName::Electra
    }

    pub fn fulu_enabled(self) -> bool {
        self >= ForkName::Fulu
    }

    pub fn gloas_enabled(self) -> bool {
        self >= ForkName::Gloas
    }

    pub fn is_current_profile(self) -> bool {
        matches!(
            self,
            Self::HezeCurrent | Self::Eip8483Current | Self::PqCurrent | Self::Pq022
        )
    }

    pub fn has_eth1_data(self) -> bool {
        !self.is_current_profile()
    }

    pub fn pq_enabled(self) -> bool {
        // Heze is an independent BLS upgrade from Gloas, not a PQ successor.
        matches!(self, ForkName::Pq | ForkName::PqCurrent | ForkName::Pq022)
    }

    pub fn heze_enabled(self) -> bool {
        self == ForkName::Heze
    }

    /// Inclusion-list policy for the explicitly composed private native network.
    /// Keep Heze schema activation separate: native PQ bids have no IL bitfield.
    pub fn inclusion_lists_enabled(self) -> bool {
        matches!(self, Self::Heze | Self::Pq022)
    }

    pub fn fork_ascii(self) {
        if self == ForkName::Fulu {
            println!(
                r#"
                                  ╔═══════════════════════════════════════╗
                                  ║                                       ║
                                  ║    TO FULU, MOAR BLOBS TO ETHEREUM    ║
                                  ║                                       ║
                                  ║          III DECEMBER MMXXV           ║
                                  ║                                       ║
                                  ╚═══════════════════════════════════════╝
            
                =============================================================================
                ||||                                                                     ||||
                |---------------------------------------------------------------------------|
                |___-----___-----___-----___-----___-----___-----___-----___-----___-----___|
                / _ \===/ _ \   / _ \===/ _ \                   / _ \===/ _ \   / _ \===/ _ \
               ( (.\ oOo /.) ) ( (.\ oOo /.) )                 ( (.\ oOo /.) ) ( (.\ oOo /.) )
                \__/=====\__/   \__/=====\__/                   \__/=====\__/   \__/=====\__/
                   |||||||         |||||||                         |||||||         |||||||
                   |||||||         |||||||     \\/),               |||||||         |||||||
                   |||||||         |||||||    ,'.' /,              |||||||         |||||||
                   |||||||         |||||||   (_)- / /,             |||||||         |||||||
                   |||||||         |||||||      /\_/ |__..--,  *   |||||||         |||||||
                   |||||||         |||||||     (\___/\ \ \ / ).'   |||||||         |||||||
                   |||||||         |||||||      \____/ / (_ //     |||||||         |||||||
                   |||||||         |||||||       \\_ ,'--'\_(      |||||||         |||||||
                   (oOoOo)         (oOoOo)       )_)_/ )_/ )_)     (oOoOo)         (oOoOo)
                   J%%%%%L         J%%%%%L      (_(_.'(_.'(_.'     J%%%%%L         J%%%%%L
                  ZZZZZZZZZ       ZZZZZZZZZ                       ZZZZZZZZZ       ZZZZZZZZZ
                ===========================================================================
                |_________________________________________________________________________|
               |___________________________________________________________________________|
              |_____________________________________________________________________________|
             |_______________________________________________________________________________|
            "#
            );
        }
    }
}

impl FromStr for ForkName {
    type Err = String;

    fn from_str(fork_name: &str) -> Result<Self, String> {
        Ok(match fork_name.to_lowercase().as_ref() {
            "phase0" | "base" => ForkName::Base,
            "altair" => ForkName::Altair,
            "bellatrix" | "merge" => ForkName::Bellatrix,
            "capella" => ForkName::Capella,
            "deneb" => ForkName::Deneb,
            "electra" => ForkName::Electra,
            "fulu" => ForkName::Fulu,
            "gloas" => ForkName::Gloas,
            "heze-current" => Self::HezeCurrent,
            "eip8483-current" => Self::Eip8483Current,
            "pq-current" => Self::PqCurrent,
            "pq-022" => Self::Pq022,
            "eip8483" => ForkName::Eip8483,
            "pq" => ForkName::Pq,
            "heze" => ForkName::Heze,
            _ => return Err(format!("unknown fork name: {}", fork_name)),
        })
    }
}

impl Display for ForkName {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), fmt::Error> {
        match self {
            ForkName::Base => "phase0".fmt(f),
            ForkName::Altair => "altair".fmt(f),
            ForkName::Bellatrix => "bellatrix".fmt(f),
            ForkName::Capella => "capella".fmt(f),
            ForkName::Deneb => "deneb".fmt(f),
            ForkName::Electra => "electra".fmt(f),
            ForkName::Fulu => "fulu".fmt(f),
            ForkName::Gloas => "gloas".fmt(f),
            Self::HezeCurrent => "heze-current".fmt(f),
            Self::Eip8483Current => "eip8483-current".fmt(f),
            Self::PqCurrent => "pq-current".fmt(f),
            Self::Pq022 => "pq-022".fmt(f),
            ForkName::Eip8483 => "eip8483".fmt(f),
            ForkName::Pq => "pq".fmt(f),
            ForkName::Heze => "heze".fmt(f),
        }
    }
}

impl From<ForkName> for String {
    fn from(fork: ForkName) -> String {
        fork.wire_name()
    }
}

impl TryFrom<String> for ForkName {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::from_str(&s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InconsistentFork {
    pub fork_at_slot: ForkName,
    pub object_fork: ForkName,
}

#[cfg(test)]
mod test {
    use super::*;
    use itertools::Itertools;

    #[test]
    fn persisted_fork_selectors_remain_stable() {
        use ssz::{Decode, Encode};
        for (fork, selector) in [
            (ForkName::Base, 0),
            (ForkName::Altair, 1),
            (ForkName::Bellatrix, 2),
            (ForkName::Capella, 3),
            (ForkName::Deneb, 4),
            (ForkName::Electra, 5),
            (ForkName::Fulu, 6),
            (ForkName::Gloas, 7),
            (ForkName::Pq, 8),
            (ForkName::Heze, 9),
            (ForkName::Eip8483, 10),
            (ForkName::HezeCurrent, 11),
            (ForkName::Eip8483Current, 12),
            (ForkName::PqCurrent, 13),
            (ForkName::Pq022, 14),
        ] {
            assert_eq!(fork.as_ssz_bytes(), vec![selector]);
            assert_eq!(ForkName::from_ssz_bytes(&[selector]), Ok(fork));
        }
    }

    #[test]
    fn heze_retains_bls_registry_and_gloas_features() {
        assert!(ForkName::Pq.pq_enabled());
        assert!(!ForkName::Gloas.pq_enabled());
        assert!(!ForkName::Heze.pq_enabled());
        assert!(ForkName::Heze.gloas_enabled());
    }

    #[test]
    fn previous_and_next_fork_consistent() {
        assert_eq!(ForkName::latest().next_fork(), None);
        assert_eq!(ForkName::Base.previous_fork(), None);

        for (prev_fork, fork) in ForkName::list_all().into_iter().tuple_windows() {
            assert_eq!(prev_fork.next_fork(), Some(fork));
            assert_eq!(fork.previous_fork(), Some(prev_fork));
        }
    }

    #[test]
    fn fork_name_case_insensitive_match() {
        assert_eq!(ForkName::from_str("BASE"), Ok(ForkName::Base));
        assert_eq!(ForkName::from_str("BaSe"), Ok(ForkName::Base));
        assert_eq!(ForkName::from_str("base"), Ok(ForkName::Base));

        assert_eq!(ForkName::from_str("PHASE0"), Ok(ForkName::Base));
        assert_eq!(ForkName::from_str("PhAsE0"), Ok(ForkName::Base));
        assert_eq!(ForkName::from_str("phase0"), Ok(ForkName::Base));

        assert_eq!(ForkName::from_str("ALTAIR"), Ok(ForkName::Altair));
        assert_eq!(ForkName::from_str("AlTaIr"), Ok(ForkName::Altair));
        assert_eq!(ForkName::from_str("altair"), Ok(ForkName::Altair));

        assert!(ForkName::from_str("NO_NAME").is_err());
        assert!(ForkName::from_str("no_name").is_err());
    }

    #[test]
    fn fork_name_bellatrix_or_merge() {
        assert_eq!(ForkName::from_str("bellatrix"), Ok(ForkName::Bellatrix));
        assert_eq!(ForkName::from_str("merge"), Ok(ForkName::Bellatrix));
        assert_eq!(ForkName::Bellatrix.to_string(), "bellatrix");
    }

    #[test]
    fn fork_name_latest() {
        assert_eq!(ForkName::latest(), *ForkName::list_all().last().unwrap());

        let mut fork = ForkName::Base;
        while let Some(next_fork) = fork.next_fork() {
            fork = next_fork;
        }
        assert_eq!(ForkName::latest(), fork);
    }

    #[test]
    fn fork_ord_consistent() {
        for (prev_fork, fork) in ForkName::list_all().into_iter().tuple_windows() {
            assert_eq!(prev_fork.next_fork(), Some(fork));
            assert_eq!(fork.previous_fork(), Some(prev_fork));
            assert!(prev_fork < fork);
        }
    }
}

#[cfg(test)]
mod native_il_policy_tests {
    use super::ForkName;

    #[test]
    fn native_il_policy_does_not_reinterpret_historical_fork_schemas() {
        for fork in ForkName::list_all() {
            assert_eq!(fork.heze_enabled(), fork == ForkName::Heze);
            assert_eq!(
                fork.inclusion_lists_enabled(),
                matches!(fork, ForkName::Heze | ForkName::Pq022)
            );
        }
    }
}
