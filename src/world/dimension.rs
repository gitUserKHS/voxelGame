use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum DimensionId {
    #[default]
    Overworld = 0,
    EmberDepths = 1,
    AetherIsles = 2,
}

impl DimensionId {
    pub const ALL: [DimensionId; 3] = [
        DimensionId::Overworld,
        DimensionId::EmberDepths,
        DimensionId::AetherIsles,
    ];

    pub fn name_ko(self) -> &'static str {
        match self {
            DimensionId::Overworld => "지상 세계",
            DimensionId::EmberDepths => "심연 화산 차원",
            DimensionId::AetherIsles => "천공 별빛 차원",
        }
    }

    pub fn name_en(self) -> &'static str {
        match self {
            DimensionId::Overworld => "Overworld",
            DimensionId::EmberDepths => "Ember Depths",
            DimensionId::AetherIsles => "Aether Isles",
        }
    }

    pub fn region_subdir(self) -> &'static str {
        match self {
            DimensionId::Overworld => "regions",
            DimensionId::EmberDepths => "regions_ember",
            DimensionId::AetherIsles => "regions_aether",
        }
    }

    #[inline]
    pub fn gravity_scale(self) -> f64 {
        match self {
            DimensionId::Overworld | DimensionId::EmberDepths => 1.0,
            DimensionId::AetherIsles => 0.65,
        }
    }
}
