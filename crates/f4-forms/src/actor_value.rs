//! Actor values: what actors have a number for, such as health, strength or how brave they are.

use f4_core::name::Name;
use f4_formats::plugin::Tag;

use crate::{Form, FormId, FormType, Link, record::Field};

/// Something that actors have a number for.
#[derive(Clone, Debug, PartialEq)]
pub struct ActorValue {
    /// The name that players see.
    pub title: Option<String>,
    /// What players read about it.
    pub description: Option<String>,
    /// A short form of the title.
    pub abbreviation: Option<String>,
    /// What sort of value it is.
    pub kind: ActorValueKind,
    /// The value of actors that have no other, unless the flags say what it is.
    pub default: f32,
    /// Its place among others when they are shown.
    pub order: u32,
    /// Bits such as [`Self::BUILT_IN`]. Those without a name here are not understood yet.
    pub flags: u32,
}

/// What sort of value an actor value is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the original has only these names")]
#[repr(u32)]
pub enum ActorValueKind {
    /// It is calculated from others.
    Derived,
    Attribute,
    Skill,
    Ai,
    Resistance,
    Condition,
    Charge,
    Integer,
    #[default]
    Variable,
    Resource,
}

impl ActorValueKind {
    const ALL: [Self; 10] = [
        Self::Derived,
        Self::Attribute,
        Self::Skill,
        Self::Ai,
        Self::Resistance,
        Self::Condition,
        Self::Charge,
        Self::Integer,
        Self::Variable,
        Self::Resource,
    ];
}

/// The place of values that have none.
const UNSORTED: u32 = 99;

impl Default for ActorValue {
    fn default() -> Self {
        Self {
            title: None,
            description: None,
            abbreviation: None,
            kind: ActorValueKind::default(),
            default: 0.0,
            order: UNSORTED,
            flags: 0,
        }
    }
}

impl ActorValue {
    /// The game no longer uses it.
    pub const DISABLED: u32 = 1 << 1;
    /// Actors have 0 if nothing else is known.
    pub const STARTS_AT_0: u32 = 1 << 10;
    /// Actors have 1 if nothing else is known.
    pub const STARTS_AT_1: u32 = 1 << 11;
    /// Actors have 100 if nothing else is known.
    pub const STARTS_AT_100: u32 = 1 << 12;
    /// The game itself defines it. Plugins cannot change its flags.
    pub const BUILT_IN: u32 = 1 << 31;

    /// The first version of the editor's format whose records say actor values as forms.
    pub const FORMS: u16 = 0x4e;
    /// The form of the first built-in value. The others follow by their [old numbers](Self::from_old_number).
    const FIRST: u32 = 700;
    /// Before this version of the editor's format, the flags decided about `default` too.
    const DEFAULTS_WITHOUT_FLAGS: u16 = 0x51;

    /// The values that the game has without any plugin.
    pub(crate) fn built_in() -> impl Iterator<Item = Form<Self>> {
        BUILT_IN.iter().map(|&(number, name, kind, order, flags)| Form {
            id: FormId(Self::FIRST + number),
            name: Some(Name::new(name)),
            data: Self { kind, order, flags: flags | Self::BUILT_IN, ..Self::default() },
            ..Form::default()
        })
    }

    /// The value that had this number before values were forms. Old records still have these numbers.
    pub fn from_old_number(number: u32) -> Option<Link<Self>> {
        BUILT_IN
            .iter()
            .any(|value| value.0 == number && value.4 & Self::DISABLED == 0)
            .then(|| Link::new(FormId(Self::FIRST + number)))
    }
}

impl FormType for ActorValue {
    const TAG: Tag = Tag(*b"AVIF");

    fn again(&self) -> Self {
        Self { title: None, description: None, ..self.clone() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DESC" => self.description = Some(field.description()),
            b"ANAM" => self.abbreviation = Some(field.translated()),
            b"NAM1" => {
                let kind = field.number::<u32>().unwrap_or(0);
                self.kind = ActorValueKind::ALL.get(kind as usize).copied().unwrap_or_default();
            }
            b"AVFL" => {
                let flags = field.number().unwrap_or(0);
                if self.flags & Self::BUILT_IN == 0 {
                    self.flags = flags;
                }
            }
            b"NAM0" => {
                field.set(&mut self.default);
                if field.version < Self::DEFAULTS_WITHOUT_FLAGS {
                    let starts = [(Self::STARTS_AT_0, 0.0), (Self::STARTS_AT_1, 1.0), (Self::STARTS_AT_100, 100.0)];
                    if let Some((_, value)) = starts.into_iter().find(|(flag, _)| self.flags & flag != 0) {
                        self.default = value;
                    }
                }
            }
            _ => {}
        }
    }
}

/// The values that the game itself defines: old number, name, kind, order and flags.
#[rustfmt::skip]
const BUILT_IN: &[(u32, &str, ActorValueKind, u32, u32)] = &[
    (0, "Aggression", ActorValueKind::Ai, UNSORTED, 0x1c),
    (1, "Confidence", ActorValueKind::Ai, UNSORTED, 0xc),
    (2, "Energy", ActorValueKind::Ai, UNSORTED, 0x0),
    (3, "Morality", ActorValueKind::Ai, UNSORTED, 0x1c),
    (5, "Assistance", ActorValueKind::Ai, UNSORTED, 0x1c),
    (148, "FatigueAPMax", ActorValueKind::Derived, UNSORTED, 0x8000),
    (50, "RadHealthMax", ActorValueKind::Derived, UNSORTED, 0x8000),
    (24, "Health", ActorValueKind::Derived, 7, 0x8018030),
    (25, "ActionPoints", ActorValueKind::Derived, UNSORTED, 0xa018030),
    (26, "UnusedStamina", ActorValueKind::Derived, UNSORTED, 0x2),
    (27, "HealRate", ActorValueKind::Derived, UNSORTED, 0x8010),
    (28, "ActionPointsRate", ActorValueKind::Derived, UNSORTED, 0x8010),
    (29, "ConditionRate", ActorValueKind::Derived, UNSORTED, 0x8010),
    (31, "RadsRate", ActorValueKind::Derived, UNSORTED, 0x8010),
    (149, "FatigueRate", ActorValueKind::Derived, UNSORTED, 0x8010),
    (30, "SpeedMult", ActorValueKind::Derived, UNSORTED, 0x10),
    (32, "CarryWeight", ActorValueKind::Derived, UNSORTED, 0x8010),
    (33, "CritChance", ActorValueKind::Derived, UNSORTED, 0x8000),
    (34, "MeleeDamage", ActorValueKind::Derived, UNSORTED, 0x8000),
    (35, "UnarmedDamage", ActorValueKind::Derived, UNSORTED, 0x8000),
    (36, "Mass", ActorValueKind::Derived, UNSORTED, 0x8000),
    (147, "Fatigue", ActorValueKind::Derived, UNSORTED, 0x4000030),
    (37, "Rads", ActorValueKind::Derived, UNSORTED, 0x4000030),
    (38, "VoiceRate", ActorValueKind::Derived, UNSORTED, 0x8010),
    (6, "Strength", ActorValueKind::Attribute, 0, 0x2100040),
    (7, "Perception", ActorValueKind::Attribute, 1, 0x2100040),
    (8, "Endurance", ActorValueKind::Attribute, 2, 0x2100040),
    (9, "Charisma", ActorValueKind::Attribute, 3, 0x2100040),
    (10, "Intelligence", ActorValueKind::Attribute, 4, 0x2100040),
    (11, "Agility", ActorValueKind::Attribute, 5, 0x2100040),
    (12, "Luck", ActorValueKind::Attribute, 6, 0x2100040),
    (39, "DamageResist", ActorValueKind::Resistance, 9, 0x8000),
    (40, "PoisonResist", ActorValueKind::Resistance, 10, 0x430),
    (41, "FireResist", ActorValueKind::Resistance, 11, 0x430),
    (42, "ElectricResist", ActorValueKind::Resistance, 12, 0x430),
    (43, "FrostResist", ActorValueKind::Resistance, 13, 0x430),
    (44, "MagicResist", ActorValueKind::Resistance, UNSORTED, 0x1000430),
    (45, "RadResistIngestion", ActorValueKind::Resistance, 14, 0x430),
    (46, "RadResistExposure", ActorValueKind::Resistance, 15, 0x430),
    (47, "EnergyResist", ActorValueKind::Resistance, 16, 0x400),
    (186, "One Handed Weapons", ActorValueKind::Skill, UNSORTED, 0x400002),
    (187, "Two Handed Weapons", ActorValueKind::Skill, UNSORTED, 0x400002),
    (188, "Marksman", ActorValueKind::Skill, UNSORTED, 0x400002),
    (193, "PickPocket", ActorValueKind::Skill, UNSORTED, 0x400002),
    (194, "Lockpicking", ActorValueKind::Skill, UNSORTED, 0x400002),
    (195, "Sneak", ActorValueKind::Skill, UNSORTED, 0x400002),
    (190, "Smithing", ActorValueKind::Skill, UNSORTED, 0x400002),
    (191, "Heavy Armor", ActorValueKind::Skill, UNSORTED, 0x400002),
    (192, "Light Armor", ActorValueKind::Skill, UNSORTED, 0x400002),
    (189, "Block", ActorValueKind::Skill, UNSORTED, 0x400002),
    (196, "Alchemy", ActorValueKind::Skill, UNSORTED, 0x400002),
    (197, "Speechcraft", ActorValueKind::Skill, UNSORTED, 0x400002),
    (198, "Alteration", ActorValueKind::Skill, UNSORTED, 0x400002),
    (199, "Conjuration", ActorValueKind::Skill, UNSORTED, 0x400002),
    (200, "Destruction", ActorValueKind::Skill, UNSORTED, 0x400002),
    (201, "Illusion", ActorValueKind::Skill, UNSORTED, 0x400002),
    (202, "Restoration", ActorValueKind::Skill, UNSORTED, 0x400002),
    (203, "Enchanting", ActorValueKind::Skill, UNSORTED, 0x400002),
    (13, "Experience", ActorValueKind::Integer, UNSORTED, 0x400),
    (49, "BloodyMess", ActorValueKind::Integer, UNSORTED, 0x400),
    (54, "Paralysis", ActorValueKind::Integer, UNSORTED, 0x410),
    (55, "Invisibility", ActorValueKind::Integer, UNSORTED, 0x410),
    (56, "NightEye", ActorValueKind::Integer, UNSORTED, 0x400),
    (57, "DetectLifeRange", ActorValueKind::Integer, UNSORTED, 0x400),
    (58, "WaterBreathing", ActorValueKind::Integer, UNSORTED, 0x400),
    (59, "WaterWalking", ActorValueKind::Integer, UNSORTED, 0x400),
    (16, "IdleChatterTimeMin", ActorValueKind::Variable, UNSORTED, 0x400),
    (17, "IdleChatterTimeMax", ActorValueKind::Variable, UNSORTED, 0x400),
    (60, "IgnoreCrippledLimbs", ActorValueKind::Variable, UNSORTED, 0x400),
    (89, "Telekinesis", ActorValueKind::Variable, UNSORTED, 0x400),
    (61, "Fame", ActorValueKind::Variable, UNSORTED, 0x400),
    (62, "Infamy", ActorValueKind::Variable, UNSORTED, 0x400),
    (63, "JumpingBonus", ActorValueKind::Variable, UNSORTED, 0x400),
    (64, "WardPower", ActorValueKind::Variable, UNSORTED, 0x410),
    (68, "WardDeflection", ActorValueKind::Variable, UNSORTED, 0x410),
    (65, "RightItemCharge", ActorValueKind::Variable, UNSORTED, 0x8000010),
    (83, "LeftItemCharge", ActorValueKind::Variable, UNSORTED, 0x8000010),
    (66, "ArmorPerks", ActorValueKind::Variable, UNSORTED, 0x400),
    (67, "ShieldPerks", ActorValueKind::Variable, UNSORTED, 0x400),
    (79, "BowSpeedBonus", ActorValueKind::Variable, UNSORTED, 0x8000),
    (88, "BowStaggerBonus", ActorValueKind::Variable, UNSORTED, 0x420),
    (80, "FavorActive", ActorValueKind::Variable, UNSORTED, 0x400),
    (81, "FavorsPerDay", ActorValueKind::Variable, UNSORTED, 0x400),
    (82, "FavorsPerDayTimer", ActorValueKind::Variable, UNSORTED, 0x400),
    (84, "AbsorbChance", ActorValueKind::Variable, UNSORTED, 0x410),
    (85, "Blindness", ActorValueKind::Variable, UNSORTED, 0x400),
    (113, "Deafness", ActorValueKind::Variable, UNSORTED, 0x400),
    (86, "WeaponSpeedMult", ActorValueKind::Variable, UNSORTED, 0x410),
    (23, "WeapReloadSpeedMult", ActorValueKind::Variable, UNSORTED, 0x410),
    (133, "LeftWeaponSpeedMult", ActorValueKind::Variable, UNSORTED, 0x410),
    (87, "ShoutRecoveryMult", ActorValueKind::Variable, UNSORTED, 0x4000800),
    (90, "FavorPointsBonus", ActorValueKind::Variable, UNSORTED, 0x400),
    (91, "LastBribedIntimidated", ActorValueKind::Variable, UNSORTED, 0x400),
    (92, "LastFlattered", ActorValueKind::Variable, UNSORTED, 0x400),
    (93, "MovementNoiseMult", ActorValueKind::Variable, UNSORTED, 0x4000800),
    (94, "BypassVendorStolenCheck", ActorValueKind::Variable, UNSORTED, 0x400),
    (95, "BypassVendorKeywordCheck", ActorValueKind::Variable, UNSORTED, 0x400),
    (96, "WaitingForPlayer", ActorValueKind::Variable, UNSORTED, 0x400),
    (48, "Suspicious", ActorValueKind::Variable, UNSORTED, 0x400),
    (69, "Variable01", ActorValueKind::Variable, UNSORTED, 0x0),
    (70, "Variable02", ActorValueKind::Variable, UNSORTED, 0x0),
    (71, "Variable03", ActorValueKind::Variable, UNSORTED, 0x0),
    (72, "Variable04", ActorValueKind::Variable, UNSORTED, 0x0),
    (73, "Variable05", ActorValueKind::Variable, UNSORTED, 0x0),
    (74, "Variable06", ActorValueKind::Variable, UNSORTED, 0x0),
    (75, "Variable07", ActorValueKind::Variable, UNSORTED, 0x0),
    (76, "Variable08", ActorValueKind::Variable, UNSORTED, 0x0),
    (77, "Variable09", ActorValueKind::Variable, UNSORTED, 0x0),
    (78, "Variable10", ActorValueKind::Variable, UNSORTED, 0x0),
    (97, "SkillMagAV01", ActorValueKind::Variable, UNSORTED, 0x400),
    (98, "SkillMagAV02", ActorValueKind::Variable, UNSORTED, 0x400),
    (99, "SkillMagAV03", ActorValueKind::Variable, UNSORTED, 0x400),
    (100, "SkillMagAV04", ActorValueKind::Variable, UNSORTED, 0x400),
    (101, "SkillMagAV05", ActorValueKind::Variable, UNSORTED, 0x400),
    (102, "SkillMagAV06", ActorValueKind::Variable, UNSORTED, 0x400),
    (103, "SkillMagAV07", ActorValueKind::Variable, UNSORTED, 0x400),
    (104, "SkillMagAV08", ActorValueKind::Variable, UNSORTED, 0x400),
    (105, "SkillMagAV09", ActorValueKind::Variable, UNSORTED, 0x400),
    (106, "SkillMagAV10", ActorValueKind::Variable, UNSORTED, 0x400),
    (107, "SkillMagAV11", ActorValueKind::Variable, UNSORTED, 0x400),
    (108, "SkillMagAV12", ActorValueKind::Variable, UNSORTED, 0x400),
    (109, "SkillMagAV13", ActorValueKind::Variable, UNSORTED, 0x400),
    (110, "SkillMagAV14", ActorValueKind::Variable, UNSORTED, 0x400),
    (111, "SkillMagAV15", ActorValueKind::Variable, UNSORTED, 0x400),
    (134, "DragonSouls", ActorValueKind::Variable, UNSORTED, 0x402),
    (135, "CombatHealthRegenMult", ActorValueKind::Variable, UNSORTED, 0x800410),
    (154, "DragonRend", ActorValueKind::Variable, UNSORTED, 0x402),
    (136, "FollowerState", ActorValueKind::Variable, UNSORTED, 0x800),
    (137, "FollowerDistance", ActorValueKind::Variable, UNSORTED, 0x800),
    (138, "FollowerStance", ActorValueKind::Variable, UNSORTED, 0x400),
    (139, "FollowerStanceAllowCombatOverride", ActorValueKind::Variable, UNSORTED, 0x400),
    (155, "AttackDamageMult", ActorValueKind::Variable, UNSORTED, 0x810),
    (156, "HealRateMult", ActorValueKind::Variable, UNSORTED, 0x1010),
    (157, "ActionPointsRateMult", ActorValueKind::Variable, UNSORTED, 0x1010),
    (158, "ConditionRateMult", ActorValueKind::Variable, UNSORTED, 0x1010),
    (150, "FatigueRateMult", ActorValueKind::Variable, UNSORTED, 0x1010),
    (153, "RadsRateMult", ActorValueKind::Variable, UNSORTED, 0x1010),
    (159, "AimStability", ActorValueKind::Variable, UNSORTED, 0x2000),
    (160, "PowerArmorBattery", ActorValueKind::Variable, UNSORTED, 0x2000030),
    (163, "ReflectDamage", ActorValueKind::Variable, UNSORTED, 0x400),
    (51, "PowerArmorHeadCondition", ActorValueKind::Condition, UNSORTED, 0x1a001000),
    (52, "PowerArmorTorsoCondition", ActorValueKind::Condition, UNSORTED, 0x1a001000),
    (53, "PowerArmorLeftArmCondition", ActorValueKind::Condition, UNSORTED, 0x1a001000),
    (161, "PowerArmorRightArmCondition", ActorValueKind::Condition, UNSORTED, 0x1a001000),
    (162, "PowerArmorLeftLegCondition", ActorValueKind::Condition, UNSORTED, 0x1a001000),
    (204, "PowerArmorRightLegCondition", ActorValueKind::Condition, UNSORTED, 0x1a001000),
    (164, "CraftingAbilityGeneral", ActorValueKind::Variable, UNSORTED, 0x400),
    (165, "CraftingAbilityExplosives", ActorValueKind::Variable, UNSORTED, 0x400),
    (166, "CraftingAbilityGuns", ActorValueKind::Variable, UNSORTED, 0x400),
    (167, "CraftingAbilityMechanics", ActorValueKind::Variable, UNSORTED, 0x400),
    (168, "CraftingAbilityMedicine", ActorValueKind::Variable, UNSORTED, 0x400),
    (169, "CraftingAbilityMelee", ActorValueKind::Variable, UNSORTED, 0x400),
    (170, "CraftingAbilityScience", ActorValueKind::Variable, UNSORTED, 0x400),
    (171, "CraftingAbilitySurvival", ActorValueKind::Variable, UNSORTED, 0x400),
    (172, "ComponentUsageMultChemical", ActorValueKind::Variable, UNSORTED, 0x800),
    (173, "ComponentUsageMultMetallic", ActorValueKind::Variable, UNSORTED, 0x800),
    (174, "ComponentUsageMultOrganic", ActorValueKind::Variable, UNSORTED, 0x800),
    (175, "ComponentUsageMultTechnical", ActorValueKind::Variable, UNSORTED, 0x800),
    (176, "PerceptionCondition", ActorValueKind::Condition, UNSORTED, 0xa009000),
    (177, "EnduranceCondition", ActorValueKind::Condition, UNSORTED, 0xa009000),
    (178, "LeftAttackCondition", ActorValueKind::Condition, UNSORTED, 0xa009000),
    (179, "RightAttackCondition", ActorValueKind::Condition, UNSORTED, 0xa009000),
    (180, "LeftMobilityCondition", ActorValueKind::Condition, UNSORTED, 0xa009010),
    (181, "RightMobilityCondition", ActorValueKind::Condition, UNSORTED, 0xa009010),
    (18, "RotationSpeedCondition", ActorValueKind::Condition, UNSORTED, 0xa009000),
    (182, "BrainCondition", ActorValueKind::Condition, UNSORTED, 0xa009000),
    (183, "AvailableCondition1", ActorValueKind::Condition, UNSORTED, 0x2009000),
    (184, "AvailableCondition2", ActorValueKind::Condition, UNSORTED, 0x2009000),
    (185, "AvailableCondition3", ActorValueKind::Condition, UNSORTED, 0x2009000),
    (14, "AttackConditionAlt1", ActorValueKind::Condition, UNSORTED, 0x2009000),
    (15, "AttackConditionAlt2", ActorValueKind::Condition, UNSORTED, 0x2009000),
    (19, "AttackConditionAlt3", ActorValueKind::Condition, UNSORTED, 0x2009000),
    (21, "WorkshopID", ActorValueKind::Variable, UNSORTED, 0x400),
    (22, "AnimationMult", ActorValueKind::Variable, UNSORTED, 0x1010),
    (205, "VANSPerk", ActorValueKind::Variable, UNSORTED, 0x10),
    (112, "KARMA", ActorValueKind::Variable, UNSORTED, 0x402),
    (115, "PowerRadiation", ActorValueKind::Resource, UNSORTED, 0x400),
    (114, "PowerGenerated", ActorValueKind::Resource, UNSORTED, 0x400),
    (116, "PowerRequired", ActorValueKind::Variable, UNSORTED, 0x400),
    (117, "Food", ActorValueKind::Resource, UNSORTED, 0x400),
    (118, "Water", ActorValueKind::Resource, UNSORTED, 0x400),
    (119, "Safety", ActorValueKind::Resource, UNSORTED, 0x400),
    (120, "Bed", ActorValueKind::Resource, UNSORTED, 0x400),
    (121, "Happiness", ActorValueKind::Resource, UNSORTED, 0x400),
    (122, "Artillery", ActorValueKind::Resource, UNSORTED, 0x400),
    (123, "WorkshopItemOverlap", ActorValueKind::Integer, UNSORTED, 0x400),
    (125, "WorkshopItemClampDirection", ActorValueKind::Integer, UNSORTED, 0x400),
    (126, "WorkshopItemZOffset", ActorValueKind::Integer, UNSORTED, 0x400),
    (127, "WorkshopActorWounded", ActorValueKind::Integer, UNSORTED, 0x400),
    (128, "WorkshopPlayerOwned", ActorValueKind::Integer, UNSORTED, 0x400),
    (129, "WorkshopStackableItem", ActorValueKind::Integer, UNSORTED, 0x400),
    (130, "WorkshopSnapPointRadius", ActorValueKind::Integer, UNSORTED, 0x400),
    (131, "WorkshopAnythingIsGround", ActorValueKind::Integer, UNSORTED, 0x400),
    (141, "WorkshopMaxTriangles", ActorValueKind::Integer, UNSORTED, 0x400),
    (143, "WorkshopMaxDraws", ActorValueKind::Integer, UNSORTED, 0x400),
    (140, "WorkshopCurrentTriangles", ActorValueKind::Integer, UNSORTED, 0x400),
    (142, "WorkshopCurrentDraws", ActorValueKind::Integer, UNSORTED, 0x400),
    (145, "WorkshopIgnoreSimpleIntersections", ActorValueKind::Integer, UNSORTED, 0x400),
    (146, "WorkshopAllowUnsupportedStacking", ActorValueKind::Integer, UNSORTED, 0x400),
    (152, "WorkshopSnapTransmitsPower", ActorValueKind::Integer, UNSORTED, 0x400),
    (20, "WorkshopPowerConnection", ActorValueKind::Variable, UNSORTED, 0x400),
    (124, "LogicOperation", ActorValueKind::Integer, UNSORTED, 0xc),
    (151, "LogicOutput", ActorValueKind::Integer, UNSORTED, 0x400),
    (132, "IgnorePlayerWhileFrenzied", ActorValueKind::Integer, UNSORTED, 0x400),
];
