//! What breaks when it is hit.

pub mod extra;

use crate::{
    Forms, Link, combat::DamageType, effect::Debris, explosion::Explosion, model::SwappedModel, record::Field,
};

/// How something breaks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Destructible {
    /// How much damage it takes.
    pub health: u32,
    /// The first bit is that of what can be aimed at in V.A.T.S.
    pub flags: u8,
    /// How well it withstands kinds of damage.
    pub resistances: Vec<(Link<DamageType>, u32)>,
    /// What happens on the way, each when less health is left than before.
    pub stages: Vec<DestructionStage>,
    /// The stage whose fields are read.
    open_stage: Option<usize>,
}

/// What happens to something that is broken so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DestructionStage {
    /// How much health is left, in percent.
    pub health: u8,
    /// The number of the damage in the model that is shown.
    pub model_stage: u8,
    /// What nothing is known to use yet.
    pub flags: u8,
    /// How much damage it does to itself in each second.
    pub self_damage: u32,
    /// How it explodes.
    pub explosion: Option<Link<Explosion>>,
    /// The pieces that fly off.
    pub debris: Option<Link<Debris>>,
    /// How many pieces fly off.
    pub debris_count: u32,
    /// What it looks like from then on.
    pub model: Option<SwappedModel>,
    /// The movement of the model that is shown.
    pub sequence: Option<String>,
}

impl Destructible {
    /// The flag of what hurts others when it breaks. The game finds that out when all plugins are read.
    pub const EXPLODES: u8 = 1 << 7;

    /// Leaves out kinds of damage that do not exist, and notes whether it explodes.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.resistances.retain(|&(kind, _)| forms.exists(kind));
        let hurts = |stage: &DestructionStage| {
            stage.explosion.and_then(|link| forms.get(link)).is_some_and(|explosion| explosion.data.damage > 0.0)
        };
        self.flags &= !Self::EXPLODES;
        if self.stages.iter().any(hurts) {
            self.flags |= Self::EXPLODES;
        }
    }

    /// Takes what a field says if it is about how something breaks, and says whether it is.
    ///
    /// All fields after the start of a stage count as its own up to its end, whatever they are.
    pub fn read(this: &mut Option<Self>, field: &mut Field<'_>) -> bool {
        if let Some(open) = this.as_mut().and_then(|this| this.open_stage.take()) {
            let this = this.get_or_insert_default();
            if field.tag.0 == *b"DSTF" {
                field.skip();
            } else {
                this.stages[open].read(field);
                this.open_stage = Some(open);
            }
            return true;
        }
        match &field.tag.0 {
            b"DEST" => {
                *this = Self::read_new(field);
            }
            b"DAMC" => this.get_or_insert_default().resistances = field.links_with_numbers(),
            b"DSTD" => this.get_or_insert_default().open(field),
            _ => return false,
        }
        true
    }

    fn read_new(field: &mut Field<'_>) -> Option<Self> {
        /// The only size that the original reads.
        const SIZE: usize = 8;
        if field.left() != SIZE {
            field.skip();
            return None;
        }
        let health = field.number()?;
        let [count, flags, ..]: [u8; 4] = field.number()?;
        Some(Self { health, flags, stages: vec![DestructionStage::default(); count.into()], ..Self::default() })
    }

    fn open(&mut self, field: &mut Field<'_>) {
        let [health, index, model_stage, flags]: [u8; 4] = field.number().unwrap_or_default();
        let index = usize::from(index);
        // The original ignores a stage that there is no place for, but not what it looks like: fields of the
        // stage are then fields of the form.
        let Some(stage) = self.stages.get_mut(index) else { return };
        stage.health = health;
        stage.model_stage = model_stage;
        stage.flags = flags;
        stage.self_damage = field.number().unwrap_or(0);
        stage.explosion = field.link();
        stage.debris = field.link();
        stage.debris_count = field.number().unwrap_or(0);
        self.open_stage = Some(index);
    }
}

impl DestructionStage {
    fn read(&mut self, field: &mut Field<'_>) {
        // The fields of the model, with their names in other forms.
        let name = match &field.tag.0 {
            b"DMDL" => b"MODL",
            b"DMDT" => b"MODT",
            b"DMDS" => b"MODS",
            b"DMDC" => b"MODC",
            b"DSTA" => {
                self.sequence = Some(field.text());
                return;
            }
            _ => return,
        };
        field.tag.0 = *name;
        self.model.get_or_insert_default().read(field);
    }
}
