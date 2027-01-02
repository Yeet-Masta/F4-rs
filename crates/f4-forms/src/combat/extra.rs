//! What a combat style says, as text for people who look for errors.

use super::CombatStyle;

impl CombatStyle {
    /// The flag of somebody who stands and fights, and does not go around their enemy.
    pub const DUELS: u32 = 1;

    /// Writes down all that it says, in three columns. The middle one only has empty lines. `name` is that of its form.
    pub fn describe(&self, name: &str) -> [Vec<String>; 3] {
        let Self { general, melee, close, far, flight, .. } = self;
        let mut left = vec![format!("COMBAT STYLE: {name}"), String::new()];
        let mut right = vec![String::new(); 2];
        add_section(
            &mut left,
            "General:",
            &[
                ("Offensive Mult", general.offensive),
                ("Defensive Mult", general.defensive),
                ("Group Offensive Mult", general.group_offensive),
                ("Avoid Threat Chance", general.avoid_threat_chance),
                ("Dodge Threat Chance", general.dodge_threat_chance),
                ("Evade Threat Chance", general.evade_threat_chance),
                ("Melee Score Mult", general.melee),
                ("Ranged Score Mult", general.ranged),
                ("Magic Score Mult", general.magic),
                ("Staff Score Mult", general.staff),
                ("Shout Score Mult", general.shout),
                ("Unarmed Score Mult", general.unarmed),
            ],
        );
        add_section(
            &mut left,
            "Melee:",
            &[
                ("Attack Incapacitated Mult", melee.attack_incapacitated),
                ("Attack When Incapacitated Mult", melee.attack_when_incapacitated),
                ("Power Attack Incapacitated Mult", melee.power_attack_incapacitated),
                ("Power Attack Blocking Mult", melee.power_attack_blocking),
                ("Bash Mult", melee.bash),
                ("Bash Recoiled Mult", melee.bash_recoiled),
                ("Bash Attack Mult", melee.bash_attack),
                ("Bash Power Attack Mult", melee.bash_power_attack),
                ("Block When Incapacitated Mult", melee.block_when_incapacitated),
                ("Special Attack Mult", melee.special_attack),
            ],
        );
        add_section(&mut left, "Ranged:", &[("Accuracy Mult", self.accuracy), ("Range Mult", far.range)]);
        let manner = if self.flags & Self::DUELS != 0 { "Dueling" } else { "Flanking" };
        add_section(
            &mut right,
            &format!("Close Range( {manner} ):"),
            &[
                ("Circle Mult", close.circle),
                ("Fallback Mult", close.fallback),
                ("Flank Distance Mult", close.flank_distance),
                ("Flank Variance Mult", close.flank_variance),
                ("Stalk Time Mult", close.stalk_time),
            ],
        );
        add_section(
            &mut right,
            "Long Range:",
            &[
                ("Strafe Mult", far.strafe),
                ("Adjust Range Mult", far.adjust_range),
                ("Crouch Mult", far.crouch),
                ("Wait Mult", far.wait),
                ("Range Mult", far.range),
            ],
        );
        add_section(&mut right, "Cover:", &[("Cover Search Distance Mult", self.cover_distance)]);
        add_section(
            &mut right,
            "Flight:",
            &[
                ("Dive Bomb Chance", flight.dive_bomb_chance),
                ("Hover Chance", flight.hover_chance),
                ("Hover Time Mult", flight.hover_time),
                ("Ground Attack Chance", flight.ground_attack_chance),
                ("Ground Attack Time Mult", flight.ground_attack_time),
                ("Perch Attack Chance", flight.perch_attack_chance),
                ("Perch Attack Time Mult", flight.perch_attack_time),
                ("Flying Attack Chance", flight.flying_attack_chance),
            ],
        );
        [left, vec![String::new(); 2], right]
    }
}

/// Adds lines with a title, the numbers, and an empty line behind them.
fn add_section(lines: &mut Vec<String>, title: &str, numbers: &[(&str, f32)]) {
    lines.push(title.to_owned());
    lines.extend(numbers.iter().map(|(name, number)| format!("{name}: {number:.2}")));
    lines.push(String::new());
}
