//! Static game data: units, keywords and rules, loaded from `data/*.toml`.

use serde::Deserialize;
use std::fmt;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
pub enum Archetype {
    /// Ténacité: enduring creatures (formerly Croissance, "Growth").
    #[serde(alias = "Growth")]
    Tenacity,
    /// Formerly "Cycle"; still read under that name.
    #[serde(alias = "Cycle")]
    Zombie,
    Gamble,
    Control,
    Underdog,
    /// Élan: units and synergies that feed on streaks of wins or defeats.
    Streak,
    /// Secret: every unit of the Great Old Ones counts for it, without it being one of its
    /// archetypes (never listed, never shown in a tooltip).
    Ancient,
    /// Small archetypes ("roles"): a unit has at most one, on top of its main ones.
    Protector,
    Warrior,
    Healer,
}

impl Archetype {
    /// The small archetypes a unit can carry as its `role`.
    pub const ROLES: [Archetype; 3] = [Archetype::Protector, Archetype::Warrior, Archetype::Healer];

    pub const ALL: [Archetype; 6] = [
        Archetype::Tenacity,
        Archetype::Zombie,
        Archetype::Gamble,
        Archetype::Control,
        Archetype::Underdog,
        Archetype::Streak,
    ];

    pub fn emoji(self) -> &'static str {
        match self {
            Archetype::Tenacity => "🌳",
            Archetype::Zombie => "💀",
            Archetype::Gamble => "🎲",
            Archetype::Control => "🔒",
            Archetype::Underdog => "🐺",
            Archetype::Streak => "🌀",
            Archetype::Ancient => "🌌",
            Archetype::Protector => "🏰",
            Archetype::Warrior => "🗡️",
            Archetype::Healer => "🩹",
        }
    }
}

impl fmt::Display for Archetype {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Archetype::Tenacity => "Ténacité",
            Archetype::Zombie => "Zombie",
            Archetype::Gamble => "Chance",
            Archetype::Control => "Contrôle",
            Archetype::Underdog => "Revanche",
            Archetype::Streak => "Élan",
            Archetype::Ancient => "Grands Anciens",
            Archetype::Protector => "Protecteur",
            Archetype::Warrior => "Guerrier",
            Archetype::Healer => "Soigneur",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
pub enum Pantheon {
    GrecoRoman,
    Norse,
    Egyptian,
    Gaulish,
    /// Outside the four mythologies (the Great Old Ones).
    Elder,
}

impl fmt::Display for Pantheon {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Pantheon::GrecoRoman => "Gréco-Romain",
            Pantheon::Norse => "Scandinave",
            Pantheon::Egyptian => "Égyptien",
            Pantheon::Gaulish => "Gaulois",
            Pantheon::Elder => "Grands Anciens",
        })
    }
}

/// A behaviour attached to a unit. Triggers are documented in the README.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(tag = "kind")]
pub enum Keyword {
    /// End of shop: this unit gains the stats permanently. Not doubled on a ⭐ unit (the merge
    /// already keeps the best bonus of its copies).
    Grow {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        #[serde(default)]
        def: i32,
    },
    /// End of shop: the ally on its left (or every ally, itself included, with `all`) gains the
    /// stats permanently. With `all` it is shown as "Vigueur collective".
    Bless {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        #[serde(default)]
        all: bool,
    },
    /// Each time it dies in a fight (even when it comes back): gives its current ATK to the ally
    /// on its right for this fight.
    Legacy,
    /// Start of fight: gains the stats once per ally sharing its ATK, once per ally sharing its
    /// PV and once per ally sharing its DEF (an ally matching two stats counts twice).
    Phalanx {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
    },
    /// When sold: a random ally gains the stats permanently.
    Escort {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
    },
    /// On death: comes back with 1 PV and loses the power for the rest of the fight (Festin can
    /// give it back).
    Rebirth,
    /// The first time it dies in a fight: it comes back with 1 PV, and so does every ally dead
    /// so far in this fight (or falling at the same time). Counts as a Rebirth for Salvage.
    Resurrect,
    /// When sold: +1 favor per Rebirth it triggered, up to `max`.
    Salvage { max: u32 },
    /// On attack: deals `dmg` to a random unit on either side (not itself), ignoring DEF.
    Chaos { dmg: i32 },
    /// Start of fight: eats a random unit of the field (ally or enemy, not itself) and gains twice
    /// its stats for this fight. The prey is out of the fight (not a death) until the eater dies,
    /// or until the prey's whole team is dead; then it comes back as it was eaten.
    Devour,
    /// On attack: coin flip; heads, the damage of this hit becomes favors for the next round
    /// instead of hurting the target, up to `max` favors per fight (the rest still hurts).
    Senet { max: i32 },
    /// Before each attack: its target loses `amount` ATK for the fight.
    Chill { amount: i32 },
    /// Start of fight: the enemy's next attack is cancelled.
    Petrify,
    /// On attack: takes `amount` ATK from the target ("Fascination").
    Steal { amount: i32 },
    /// Each defeat (or draw) whose losing streak pays favors: gains the stats for good. Each win
    /// whose winning streak pays a bonus: loses them again, never below its base stats.
    Grudge {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        #[serde(default)]
        def: i32,
    },
    /// Fight lost: +favors next round.
    Plunder { favors: i32 },
    /// End of shop, coin flip: heads, becomes a copy of the ally on its left (which can complete
    /// a merge); tails, nothing happens.
    Changeling,
    /// Fight lost: favors added straight to the shop investment.
    Toil { favors: i32 },
    /// Favors are no longer capped, and each income adds 1 per `per` favors saved.
    Hoard { per: i32 },
    /// Fight lost: `essence` less divine essence lost, but never less than `floor`. Doesn't stack.
    Endure {
        essence: i32,
        #[serde(default)]
        floor: i32,
    },
    /// Before each attack, coin flip: heads, its ATK doubles; tails, it is halved (rounded up).
    /// Either way for the rest of the fight.
    Hubris,
    /// Enemy attacks must target a unit with Taunt while one is alive (abilities ignore it).
    Taunt,
    /// When attacked by an enemy (not by abilities) and still on the field after it (alive, or
    /// about to come back): deals the damage it took to the attacker, ignoring DEF. Not doubled
    /// on a ⭐ unit ("Représailles").
    Thorns,
    /// On attack: heals the most wounded living ally (lowest PV, itself included) by the
    /// damage it dealt, up to its max PV.
    Lifelink,
    /// Synergy: after its attack, a surviving attacker heals `heal` PV (up to its max) and gains
    /// `atk` ATK for the fight ("Sève", "Cœur de chêne").
    Sap {
        #[serde(default)]
        heal: i32,
        #[serde(default)]
        atk: i32,
    },
    /// Synergy: once per fight, the first ally that dies for good comes back with 1 PV.
    Recurrence,
    /// Synergy: every failed coin flip (Hubris, Changeling, Senet, Raise) is flipped again once,
    /// and a Chaos or Devour that lands on an ally is drawn again once.
    Fortune,
    /// Synergy: start of fight, every enemy loses `atk` ATK, never below 1.
    Grip { atk: i32 },
    /// Synergy: after its attack, a surviving attacker has `pct` % chance to gain +1 in a random
    /// stat (ATK, PV or DEF) for the fight; with `retry`, failed coin flips are flipped again once
    /// (Fortune) ("Coup de chance", "Fortune").
    Luck {
        pct: u32,
        #[serde(default)]
        retry: bool,
    },
    /// Synergy: each time an ally dies (even one that comes back), a random living ally gains
    /// `atk` ATK for the fight ("Danse macabre").
    Macabre { atk: i32 },
    /// Synergy: start of fight, every ally gains the stats for this fight ("Rempart", "Cri de
    /// guerre", "Vitalité").
    Rally {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        #[serde(default)]
        def: i32,
    },
    /// Quest: once it has died `deaths` times over the game (a ⭐ death counts double), its
    /// player is healed `essence` divine essence, once.
    Offering { deaths: u32, essence: i32 },
    /// On attack: 50 % chance (75 % for a ⭐ unit) to bring back a random dead ally with 1 PV.
    Raise,
    /// Start of fight: every ally gains the stats once per defeat in a row of its player (💔,
    /// draws count), up to `max` times, for this fight only. The best one on the board applies.
    Unleash {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        max: i32,
    },
    /// A unit it kills (attacking or striking back) is destroyed: it can't come back in this
    /// fight and its death powers don't trigger. Lost for good if its owner loses the fight.
    Annihilate,
    /// On attack: the target loses all its powers for the rest of the fight ("Regard de pierre").
    Silence,
    /// When attacked by an enemy (not by abilities): the attacker loses `atk` ATK for the rest of
    /// the fight, after the blow ("Effroi").
    Dread { atk: i32 },
    /// When it kills a unit (attacking or striking back), it dies too ("Châtiment").
    Vengeance,
    /// Start of fight: it gains the stats once per ⭐ ally on its board, itself included, for
    /// this fight ("Bonne étoile").
    LuckyStar {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
    },
    /// Each day: `favors` per ⭐ unit on its board, with the income, if it took part in its
    /// player's last fight of the day ("Pot d'or").
    PotOfGold { favors: i32 },
    /// Before each of its attacks: itself and the ally on its right gain the stats for this fight
    /// ("Forge").
    Forge {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        #[serde(default)]
        def: i32,
    },
    /// Each blow it takes (attack or riposte) deals at most `max` damage, one less for a ⭐
    /// unit, never below 1 ("Peau dure").
    Tough { max: i32 },
    /// Start of fight: the ally on its left (every ally, itself included, with `all`) gains `hp`
    /// for this fight ("Souffle de vie", "Corps du monde"). Without `all`, if both are still
    /// standing at the end, the ally keeps `keep` PV of it for good (once a day; all of it when
    /// `keep` is absent).
    Vitality {
        hp: i32,
        #[serde(default)]
        all: bool,
        #[serde(default)]
        keep: Option<i32>,
    },
    /// Before each of its attacks: heals the most wounded living ally (itself included) by `hp`
    /// ("Remède").
    Mend { hp: i32 },
    /// Each time a blow wounds it and it survives: gains `atk` for this fight ("Têtes
    /// repoussantes").
    Regrow { atk: i32 },
    /// Each time it dies (even when it comes back): Renaissance to a random living ally that
    /// hasn't got it, two for a ⭐ unit ("Festin").
    Feast,
    /// Each time another ally dies: gains `hp` for this fight ("Gardien").
    Warden { hp: i32 },
    /// Each time another ally dies: gains `atk` and `def` for this fight; a ⭐ unit doubles the
    /// ATK only ("Profanation").
    Desecrate {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        def: i32,
    },
    /// Each time it dies (even when it comes back): its player gains `favors` ("Cendres").
    Ashes { favors: i32 },
    /// Start of fight: the stats once per win in a row of its player (🔥), up to `max` times,
    /// for this fight ("Lancée"). With `steps`, once per streak step reached (the thresholds
    /// of `streak_steps`: 3rd win, 6th win…) instead of once per win.
    Rush {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        #[serde(default)]
        def: i32,
        max: i32,
        #[serde(default)]
        steps: bool,
    },
    /// Start of fight: the stats once per defeat in a row of its player (💔), up to `max` times
    /// ("Acharnement").
    Spite {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        #[serde(default)]
        def: i32,
        max: i32,
    },
    /// Start of fight: the stats once per fight of its player's current streak, wins or
    /// defeats, up to `max` times ("Persévérance").
    Persist {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
        #[serde(default)]
        def: i32,
        max: i32,
    },
    /// Each win of its player while it is on the board pays `favors` more ("Bonne chasse").
    Bounty { favors: i32 },
    /// After each attack: Chaos (damage ignoring DEF to a random unit, not itself) equal to its
    /// player's wins in a row, up to `max` ("Chaos solaire").
    StreakChaos { max: i32 },
    /// End of fight: if it is still standing, its player is healed `essence` divine essence, up
    /// to the starting essence ("Clé d'argent").
    SilverKey { essence: i32 },
    /// Synergy: start of fight, every ally gains the stats for this fight (the secret "Les
    /// astres sont propices").
    Stars {
        #[serde(default)]
        atk: i32,
        #[serde(default)]
        hp: i32,
    },
    /// Synergy: each fight whose streak pays a bonus pays `favors` more ("Ferveur").
    Fervor { favors: i32 },
    /// Synergy: a streak of 2 or more needs two opposite results in a row to break ("Inertie").
    Inertia,
}

pub fn bonus(atk: i32, hp: i32, def: i32) -> String {
    let mut parts = Vec::new();
    if atk != 0 {
        parts.push(format!("{atk:+}⚔"));
    }
    if hp != 0 {
        parts.push(format!("{hp:+}❤"));
    }
    if def != 0 {
        parts.push(format!("{def:+}🛡"));
    }
    parts.join(" ")
}

impl Keyword {
    /// The keyword as a unit with keyword multiplier `m` (⭐) applies it: its numbers times `m`.
    pub fn scaled(&self, m: i32) -> Keyword {
        match *self {
            Keyword::Bless { atk, hp, all } => Keyword::Bless { atk: atk * m, hp: hp * m, all },
            Keyword::Phalanx { atk, hp } => Keyword::Phalanx { atk: atk * m, hp: hp * m },
            Keyword::Escort { atk, hp } => Keyword::Escort { atk: atk * m, hp: hp * m },
            Keyword::Salvage { max } => Keyword::Salvage { max: max * m as u32 },
            Keyword::Chaos { dmg } => Keyword::Chaos { dmg: dmg * m },
            Keyword::Senet { max } => Keyword::Senet { max: max * m },
            Keyword::Chill { amount } => Keyword::Chill { amount: amount * m },
            Keyword::Steal { amount } => Keyword::Steal { amount: amount * m },
            Keyword::Grudge { atk, hp, def } => Keyword::Grudge { atk: atk * m, hp: hp * m, def: def * m },
            Keyword::Plunder { favors } => Keyword::Plunder { favors: favors * m },
            Keyword::Toil { favors } => Keyword::Toil { favors: favors * m },
            Keyword::Endure { essence, floor } => Keyword::Endure { essence: essence * m, floor },
            Keyword::Unleash { atk, hp, max } => Keyword::Unleash { atk: atk * m, hp: hp * m, max },
            Keyword::Dread { atk } => Keyword::Dread { atk: atk * m },
            Keyword::LuckyStar { atk, hp } => Keyword::LuckyStar { atk: atk * m, hp: hp * m },
            Keyword::PotOfGold { favors } => Keyword::PotOfGold { favors: favors * m },
            Keyword::Forge { atk, hp, def } => Keyword::Forge { atk: atk * m, hp: hp * m, def: def * m },
            Keyword::Tough { max } => Keyword::Tough { max: (max - (m - 1)).max(1) },
            Keyword::Vitality { hp, all, keep } => Keyword::Vitality { hp: hp * m, all, keep: keep.map(|k| k * m) },
            Keyword::Mend { hp } => Keyword::Mend { hp: hp * m },
            Keyword::Regrow { atk } => Keyword::Regrow { atk: atk * m },
            Keyword::Warden { hp } => Keyword::Warden { hp: hp * m },
            Keyword::Desecrate { atk, def } => Keyword::Desecrate { atk: atk * m, def },
            Keyword::Ashes { favors } => Keyword::Ashes { favors: favors * m },
            Keyword::Rush { atk, hp, def, max, steps } => Keyword::Rush { atk: atk * m, hp: hp * m, def: def * m, max, steps },
            Keyword::Bounty { favors } => Keyword::Bounty { favors: favors * m },
            Keyword::SilverKey { essence } => Keyword::SilverKey { essence: essence * m },
            Keyword::Spite { atk, hp, def, max } => Keyword::Spite { atk: atk * m, hp: hp * m, def: def * m, max },
            Keyword::Persist { atk, hp, def, max } => Keyword::Persist { atk: atk * m, hp: hp * m, def: def * m, max },
            k => k,
        }
    }

    /// When the keyword acts and what it does, in plain French, with the numbers of the rules.
    pub fn explain(&self, rules: &Rules) -> (&'static str, String) {
        self.explain_at(rules, 1)
    }

    /// Same, for a unit with keyword multiplier `m` (2 for a ⭐ unit): the numbers are doubled,
    /// and the keywords whose ⭐ effect isn't a number say what changes.
    pub fn explain_at(&self, rules: &Rules, m: i32) -> (&'static str, String) {
        let (when, mut text) = self.scaled(m).base_explain(rules);
        if m > 1 {
            match *self {
                Keyword::Petrify => {
                    text = format!("Les {m} prochaines attaques du camp adverse sont annulées, quelles que soient les unités qui devaient frapper.")
                }
                Keyword::Devour => text = text.replace("gagne son ATQ, ses PV et sa DÉF", "gagne le double de son ATQ, de ses PV et de sa DÉF"),
                Keyword::Feast => {
                    text = format!("Chaque fois qu'il meurt (même s'il revient ensuite), {m} alliés vivants au hasard qui ne l'ont pas gagnent Renaissance pour ce combat.")
                }
                Keyword::Raise => {
                    text = "3 chances sur 4 de ramener un allié mort dans ce combat, au hasard, avec 1❤. Jamais une unité qui a elle-même Momification.".to_string()
                }
                Keyword::Plunder { .. } => {
                    text = format!(
                        "Chaque jour, s'il est sur le terrain, rapporte +{}🙏 par défaite subie dans la journée.",
                        rules.arena.plunder_per_loss * m
                    )
                }
                Keyword::Hoard { per } => {
                    text = format!(
                        "{}haque revenu rapporte +{m}🙏 pour {per}🙏 gardées : idéal pour épargner.",
                        no_cap_prefix(rules)
                    )
                }
                Keyword::Offering { .. } => text += " Fusionnée, chacune de ses morts compte double.",
                Keyword::Recurrence => {
                    text = format!("Dans chaque combat, les {m} premiers alliés qui meurent définitivement (lui compris) reviennent avec 1❤. S'ajoute à la synergie 💀 Éternel retour.")
                }
                _ => {}
            }
        }
        (when, text)
    }

    fn base_explain(&self, rules: &Rules) -> (&'static str, String) {
        let pl = |n: i32| if n.abs() > 1 { "s" } else { "" };
        match *self {
            Keyword::Grow { atk, hp, def } => (
                "Chaque jour",
                format!("Chaque jour où son joueur a combattu, gagne {} en bonus permanent : il grandit tant qu'il reste sur le terrain. Fusionné, il garde le meilleur bonus de ses exemplaires et continue de gagner {} par jour (pas doublé).", bonus(atk, hp, def), bonus(atk, hp, def)),
            ),
            Keyword::Bless { atk, hp, all: true } => (
                "Chaque jour",
                format!("Chaque jour où son joueur a combattu, tous les alliés du terrain, lui compris, gagnent {} en bonus permanent.", bonus(atk, hp, 0)),
            ),
            Keyword::Bless { atk, hp, all: false } => (
                "Chaque jour",
                format!("Chaque jour où son joueur a combattu, l'allié placé juste à sa gauche gagne {} en bonus permanent : placez à sa gauche l'unité à faire grandir.", bonus(atk, hp, 0)),
            ),
            Keyword::Legacy => (
                "À sa mort",
                "Chaque fois qu'il meurt, même s'il revient ensuite (Renaissance, Éternel retour…), donne son ATQ du moment à l'allié placé juste à sa droite, pour la suite du combat.".to_string(),
            ),
            Keyword::Phalanx { atk, hp } => (
                "Début de combat",
                format!(
                    "Gagne {} pour ce combat par allié qui a la même ATQ que lui, encore {} par allié qui a les mêmes PV, et encore par allié qui a la même DÉF. Recalculé quand un allié meurt ou change.",
                    bonus(atk, hp, 0),
                    bonus(atk, hp, 0)
                ),
            ),
            Keyword::Escort { atk, hp } => (
                "À la vente",
                format!("Quand on la vend, même depuis la réserve, un allié du terrain au hasard gagne {} en bonus permanent.", bonus(atk, hp, 0)),
            ),
            Keyword::Rebirth => (
                "À sa mort",
                "Quand il meurt, il revient avec 1❤ et continue de se battre, mais perd Renaissance pour le reste du combat (un Festin de Sæhrímnir peut la lui rendre). Pas de second retour, même ⭐.".to_string(),
            ),
            Keyword::Resurrect => (
                "À sa mort",
                "La première fois qu'il meurt dans un combat, il revient avec 1❤ et ramène avec lui tous les alliés déjà morts dans ce combat, avec 1❤, à leur place. Une seule fois par combat.".to_string(),
            ),
            Keyword::Salvage { max } => (
                "À la vente",
                format!("Rapporte +1🙏 pour chaque retour à la vie déclenché pendant la partie, jusqu'à {max}🙏."),
            ),
            Keyword::Chaos { dmg } => (
                "Après chaque attaque",
                format!("Inflige {dmg} dégât{} qui ignore{} la DÉF à une unité vivante au hasard, ennemie ou alliée (jamais lui-même).", pl(dmg), if dmg > 1 { "nt" } else { "" }),
            ),
            Keyword::Devour => (
                "Début de combat",
                "Dévore une unité du terrain au hasard, alliée ou ennemie (jamais lui-même), et gagne son ATQ, ses PV et sa DÉF pour ce combat. La proie sort du combat (ce n'est pas une mort) ; elle revient telle qu'elle a été avalée quand il meurt, ou quand toute son équipe est morte.".to_string(),
            ),
            Keyword::Senet { max } => (
                "À chaque attaque",
                format!("Pile ou face. Pile : les dégâts du coup ne blessent pas la cible, ils deviennent des faveurs, reçues aussitôt. Au plus {max}🙏 par jour ; ensuite, elle frappe normalement."),
            ),
            Keyword::Chill { amount } => (
                "Avant chaque attaque",
                format!("Sa cible perd {amount}⚔ pour le reste du combat, avant d'échanger les coups."),
            ),
            Keyword::Petrify => (
                "Début de combat",
                "La prochaine attaque du camp adverse est annulée, quelle que soit l'unité qui devait frapper.".to_string(),
            ),
            Keyword::Steal { amount } => (
                "Après chaque attaque",
                format!("Prend {amount}⚔ à sa cible et les ajoute aux siennes, pour le reste du combat : plus elle frappe, plus l'ennemi faiblit."),
            ),
            Keyword::Grudge { atk, hp, def } => (
                "Séries",
                format!(
                    "Chaque défaite (ou match nul) qui vous rapporte des faveurs de série, dès la {}e d'affilée, lui donne {} pour de bon. Chaque victoire qui vous rapporte un bonus de série (dès la {}e d'affilée) les lui reprend, sans descendre sous ses stats de base.",
                    rules.arena.loss_streak_steps.first().copied().unwrap_or(2),
                    bonus(atk, hp, def),
                    rules.arena.streak_steps.first().copied().unwrap_or(3)
                ),
            ),
            Keyword::Plunder { .. } => (
                "Chaque jour",
                format!(
                    "Chaque jour, s'il est sur le terrain, rapporte +{}🙏 par défaite subie dans la journée.",
                    rules.arena.plunder_per_loss
                ),
            ),
            Keyword::Changeling => (
                "Chaque jour",
                "Chaque jour, pile ou face. Pile : il devient une copie de l'allié placé à sa gauche, si c'est une unité de rang 1 et qu'il en reste un exemplaire dans la réserve commune (la copie peut compléter une fusion). Face : rien.".to_string(),
            ),
            Keyword::Toil { favors } => (
                "Après une défaite",
                format!("Verse +{favors}🙏 dans l'investissement de la boutique."),
            ),
            Keyword::Hoard { per } => (
                "En permanence",
                format!("{}haque revenu rapporte +1🙏 pour {per}🙏 gardées : idéal pour épargner.", no_cap_prefix(rules)),
            ),
            Keyword::Endure { essence, floor } => (
                "Défaite",
                format!("Une défaite coûte {essence}✨ de moins, sans descendre sous {floor}✨."),
            ),
            Keyword::Hubris => (
                "À chaque attaque",
                "Pile ou face. Pile : son ATQ double ; face : elle est divisée par deux (arrondie au-dessus). Dans les deux cas pour le reste du combat, ripostes comprises.".to_string(),
            ),
            Keyword::Taunt => (
                "En combat",
                "Tant qu'il est vivant, les ennemis doivent l'attaquer, lui ou une autre unité avec Provocation : il protège les unités fragiles. Les pouvoirs (Chaos, Gel…) l'ignorent.".to_string(),
            ),
            Keyword::Thorns => (
                "Quand on l'attaque",
                "S'il est encore sur le terrain après le coup (vivant, ou tué mais revenu à la vie), renvoie à l'attaquant tous les dégâts reçus, sans tenir compte de sa DÉF. Pas doublé en ⭐. Les pouvoirs ne déclenchent pas Représailles.".to_string(),
            ),
            Keyword::Lifelink => (
                "Après chaque attaque",
                "Soigne l'allié vivant le plus blessé (elle-même comprise) d'autant de PV que les dégâts qu'elle vient d'infliger, sans dépasser ses PV de départ.".to_string(),
            ),
            Keyword::Sap { heal, atk } => (
                "Synergie",
                if atk > 0 {
                    format!("Après chaque attaque, l'attaquant encore en vie se soigne de {heal}❤ (sans dépasser ses PV de départ) et gagne {atk:+}⚔ pour ce combat.")
                } else {
                    format!("Après chaque attaque, l'attaquant encore en vie se soigne de {heal}❤, sans dépasser ses PV de départ.")
                },
            ),
            Keyword::Luck { pct, retry } => (
                "Synergie",
                format!(
                    "{}'attaquant encore en vie gagne +1 dans une caractéristique au hasard (⚔, ❤ ou 🛡) pour ce combat.{}",
                    if pct >= 100 { "Après chaque attaque, l".to_string() } else { format!("Après chaque attaque, {pct} % de chances que l") },
                    if retry { " Et chaque pile ou face raté est retenté une fois ; un Chaos qui tombe sur un allié est retiré une fois." } else { "" }
                ),
            ),
            Keyword::Rally { atk, hp, def } => (
                "Synergie",
                format!("Au début du combat, chaque allié gagne {} pour ce combat.", bonus(atk, hp, def)),
            ),
            Keyword::Macabre { atk } => (
                "Synergie",
                format!("Chaque fois qu'un allié meurt (même s'il revient ensuite), un allié vivant au hasard gagne {atk:+}⚔ pour ce combat."),
            ),
            Keyword::Recurrence => (
                "En combat",
                "Une fois par combat, le premier allié qui meurt définitivement revient avec 1❤.".to_string(),
            ),
            Keyword::Fortune => (
                "Synergie",
                "Chaque pile ou face raté est retenté une fois ; un Chaos qui tombe sur un allié est retiré une fois.".to_string(),
            ),
            Keyword::Grip { atk } => ("Synergie", format!("Au début du combat, chaque ennemi perd {atk}⚔, sans descendre sous 1⚔ (le Gel, lui, peut aller jusqu'à 0).")),
            Keyword::Offering { deaths, essence } => (
                "Quête",
                format!(
                    "Quand l'unité est morte {deaths} fois au total sur la partie, son joueur récupère {essence}✨, une seule fois (sans dépasser {}✨). Une mort d'unité ⭐ compte double.",
                    rules.starting_essence
                ),
            ),
            Keyword::Raise => (
                "À chaque attaque",
                "1 chance sur 2 (3 sur 4 si ⭐) de ramener un allié mort dans ce combat, au hasard, avec 1❤. Jamais une unité qui a elle-même Momification.".to_string(),
            ),
            Keyword::Annihilate => (
                "Quand il tue",
                "Une unité qu'il tue, en attaquant ou en ripostant, est anéantie : elle ne revient pas dans ce combat (Renaissance, Éternel retour, Momification sans effet) et ses pouvoirs de mort ne se déclenchent pas. Si son propriétaire perd le combat, elle est perdue pour de bon ; s'il gagne ou fait match nul, il la garde.".to_string(),
            ),
            Keyword::Silence => (
                "À chaque attaque",
                "Sa cible perd tous ses pouvoirs pour le reste du combat (Provocation, Représailles, Renaissance…) et garde ses stats. Ses Représailles ne répondent déjà pas à ce coup.".to_string(),
            ),
            Keyword::Dread { atk } => (
                "Quand on l'attaque",
                format!("L'attaquant perd {atk}⚔ pour le reste du combat, après son coup. Les pouvoirs ne déclenchent pas Effroi."),
            ),
            Keyword::Vengeance => (
                "Quand elle tue",
                "Quand elle tue une unité, en attaquant ou en ripostant, elle meurt aussi : sa vengeance est accomplie.".to_string(),
            ),
            Keyword::LuckyStar { atk, hp } => (
                "Début de combat",
                format!("Gagne {} pour ce combat par unité ⭐ sur le terrain de son joueur, lui compris.", bonus(atk, hp, 0)),
            ),
            Keyword::PotOfGold { favors } => (
                "Chaque jour",
                format!(
                    "Chaque jour, rapporte +{favors}🙏 par unité ⭐ sur le terrain de son joueur, avec le revenu{}, s'il a participé au dernier combat de la journée de son joueur.",
                    rules.favor_cap.map(|c| format!(" (plafond de {c}🙏)")).unwrap_or_default()
                ),
            ),
            Keyword::Forge { atk, hp, def } => (
                "Avant chaque attaque",
                format!("Il forge une armure pour l'allié vivant qui a le plus de PV (lui exclu ; le plus à gauche en cas d'égalité) : celui-ci gagne {} pour le reste du combat.", bonus(atk, hp, def)),
            ),
            Keyword::Tough { max } => (
                "Quand on le frappe",
                format!("Chaque coup qu'il reçoit (attaque ou riposte) lui inflige au plus {max} dégât{}, DÉF déjà comptée. Les pouvoirs (Chaos, Représailles…) ne sont pas limités.", pl(max)),
            ),
            Keyword::Vitality { hp, all: true, .. } => (
                "Début de combat",
                format!("Tous les alliés du terrain, lui compris, gagnent {} pour ce combat.", bonus(0, hp, 0)),
            ),
            Keyword::Vitality { hp, all: false, keep } => (
                "Début de combat",
                format!(
                    "L'allié placé juste à sa gauche gagne {} pour ce combat. Si les deux sont encore debout à la fin du combat, l'allié garde {} pour de bon (une fois par jour).",
                    bonus(0, hp, 0),
                    match keep {
                        Some(k) if k != hp => bonus(0, k, 0),
                        _ => "ce bonus".to_string(),
                    }
                ),
            ),
            Keyword::Mend { hp } => (
                "Avant chaque attaque",
                format!("Soigne de {hp}❤ l'allié vivant le plus blessé (lui compris), sans dépasser ses PV de départ."),
            ),
            Keyword::Regrow { atk } => (
                "Quand on le blesse",
                format!("Chaque fois qu'un coup (attaque ou riposte) le blesse sans le tuer, il gagne {} pour ce combat : deux têtes repoussent.", bonus(atk, 0, 0)),
            ),
            Keyword::Feast => (
                "À sa mort",
                "Chaque fois qu'il meurt (même s'il revient ensuite), un allié vivant au hasard qui ne l'a pas gagne Renaissance pour ce combat.".to_string(),
            ),
            Keyword::Warden { hp } => (
                "Mort d'un allié",
                format!("Chaque fois qu'un autre allié meurt (même s'il revient ensuite), gagne {} pour ce combat.", bonus(0, hp, 0)),
            ),
            Keyword::Desecrate { atk, def } => (
                "Mort d'un allié",
                format!("Chaque fois qu'un autre allié meurt (même s'il revient ensuite), gagne {} pour ce combat.", bonus(atk, 0, def)),
            ),
            Keyword::Rush { atk, hp, def, steps: true, .. } => (
                "Début de combat",
                format!(
                    "Gagne {} pour ce combat par palier de la série de victoires de son joueur (🔥) : dès la {}.",
                    bonus(atk, hp, def),
                    rules.arena.streak_steps.iter().map(|s| format!("{s}e")).collect::<Vec<_>>().join(", puis encore dès la ")
                ),
            ),
            Keyword::Rush { atk, hp, def, max, .. } => (
                "Début de combat",
                format!("Gagne {} pour ce combat par victoire d'affilée de son joueur (🔥), au plus {max} fois.", bonus(atk, hp, def)),
            ),
            Keyword::SilverKey { essence } => (
                "Fin du combat",
                format!(
                    "S'il est encore debout à la fin du combat (victoire ou match nul), son joueur récupère {essence}✨, sans dépasser {}✨.",
                    rules.starting_essence
                ),
            ),
            Keyword::Bounty { favors } => (
                "Victoire",
                format!("Chaque victoire de son joueur rapporte +{favors}🙏 de plus, s'il était sur le terrain pendant le combat."),
            ),
            Keyword::StreakChaos { max } => (
                "Après chaque attaque",
                format!("Inflige autant de dégâts que son joueur a de victoires d'affilée (🔥, au plus {max}), qui ignorent la DÉF, à une unité vivante au hasard, ennemie ou alliée (jamais lui-même). Rien sans série de victoires."),
            ),
            Keyword::Spite { atk, hp, def, max } => (
                "Début de combat",
                format!("Gagne {} pour ce combat par défaite d'affilée de son joueur (💔, les nuls comptent), au plus {max} fois.", bonus(atk, hp, def)),
            ),
            Keyword::Persist { atk, hp, def, max } => (
                "Début de combat",
                format!("Gagne {} pour ce combat par combat de la série en cours de son joueur, victoires (🔥) ou défaites (💔), au plus {max} fois.", bonus(atk, hp, def)),
            ),
            Keyword::Fervor { favors } => (
                "Synergie",
                format!(
                    "Chaque combat qui rapporte un bonus de série rapporte +{favors}🙏 de plus : dès la {}e victoire d'affilée, dès la {}e défaite d'affilée.",
                    rules.arena.streak_steps.first().copied().unwrap_or(3),
                    rules.arena.loss_streak_steps.first().copied().unwrap_or(2)
                ),
            ),
            Keyword::Stars { atk, hp } => (
                "Synergie",
                format!("Au début du combat, chaque allié gagne {} pour ce combat.", bonus(atk, hp, 0)),
            ),
            Keyword::Inertia => (
                "Synergie",
                "Une série de 2 combats ou plus ne se brise plus au premier résultat contraire : il en faut deux d'affilée. Le premier laisse la série en l'état (elle ne monte pas, ne retombe pas).".to_string(),
            ),
            Keyword::Ashes { favors } => (
                "À sa mort",
                format!("Chaque fois qu'il meurt (même s'il revient ensuite), son joueur gagne +{favors}🙏, reçues aussitôt."),
            ),
            Keyword::Unleash { atk, hp, max } => (
                "Début de combat",
                format!(
                    "Chaque allié, lui compris, gagne {} pour ce combat par défaite d'affilée de son joueur (💔, les nuls comptent), au plus {max} fois : rien sans série noire, {} à 3 défaites d'affilée. Avec plusieurs Cthulhu, seul le plus fort compte.",
                    bonus(atk, hp, 0),
                    bonus(3 * atk, 3 * hp, 0)
                ),
            ),
        }
    }
}

impl fmt::Display for Keyword {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Keyword::Grow { atk, hp, def } => write!(f, "Vigueur {}", bonus(atk, hp, def)),
            Keyword::Bless { atk, hp, all } => {
                let name = if all { "Vigueur collective" } else { "Bénédiction" };
                write!(f, "{name} {}", bonus(atk, hp, 0))
            }
            Keyword::Legacy => write!(f, "Héritage"),
            Keyword::Phalanx { atk, hp } => write!(f, "Phalange {}/caractéristique commune", bonus(atk, hp, 0)),
            Keyword::Escort { atk, hp } => write!(f, "Escorte {}", bonus(atk, hp, 0)),
            Keyword::Rebirth => write!(f, "Renaissance"),
            Keyword::Resurrect => write!(f, "Résurrection"),
            Keyword::Salvage { max } => write!(f, "Récupération (max {max})"),
            Keyword::Chaos { dmg } => write!(f, "Chaos {dmg} par attaque"),
            Keyword::Devour => write!(f, "Dévoration"),
            Keyword::Senet { max } => write!(f, "Senet ({max}🙏 max par combat)"),
            Keyword::Chill { amount } => write!(f, "Gel {amount} par attaque"),
            Keyword::Petrify => write!(f, "Pétrification"),
            Keyword::Steal { amount } => write!(f, "Fascination {amount}"),
            Keyword::Grudge { atk, hp, def } => write!(f, "Rancune {}", bonus(atk, hp, def)),
            Keyword::Plunder { favors } => write!(f, "Pillage +{favors}🙏"),
            Keyword::Changeling => write!(f, "Changelin"),
            Keyword::Toil { favors } => write!(f, "Labeur +{favors}🙏 investie"),
            Keyword::Hoard { per } => write!(f, "Magot (+1🙏 par {per} gardées)"),
            Keyword::Endure { essence, floor } => write!(f, "Endurance (−{essence}✨ perdue, min {floor})"),
            Keyword::Hubris => write!(f, "Démesure"),
            Keyword::Taunt => write!(f, "Provocation"),
            Keyword::Lifelink => write!(f, "Hydromel"),
            Keyword::Sap { heal, atk } if atk > 0 => write!(f, "Cœur de chêne (soin {heal}❤ et {atk:+}⚔ après chaque attaque survécue)"),
            Keyword::Sap { heal, .. } => write!(f, "Sève (soin {heal}❤ après chaque attaque survécue)"),
            Keyword::Luck { pct, retry: true } if pct >= 100 => write!(f, "Fortune (+1 au hasard à chaque attaque, tirages ratés retentés)"),
            Keyword::Luck { pct, .. } => write!(f, "Coup de chance ({pct} % : +1 au hasard à chaque attaque)"),
            Keyword::Macabre { atk } => write!(f, "Danse macabre ({atk:+}⚔ à un allié à chaque mort alliée)"),
            Keyword::Rally { atk, hp, def } => write!(f, "Ralliement ({} à chaque allié)", bonus(atk, hp, def)),
            Keyword::Recurrence => write!(f, "Éternel retour (le premier allié mort revient avec 1❤)"),
            Keyword::Fortune => write!(f, "Fortune (chaque tirage raté, ou tombé sur un allié, est retenté une fois)"),
            Keyword::Grip { atk } => write!(f, "Emprise (chaque ennemi −{atk}⚔ au début du combat)"),
            Keyword::Thorns => write!(f, "Représailles"),
            Keyword::Offering { deaths, essence } => write!(f, "Offrande ({deaths} morts → +{essence}✨)"),
            Keyword::Raise => write!(f, "Momification"),
            Keyword::Unleash { atk, hp, max } => {
                write!(f, "Déchaînement {} à toute l'armée par 💔 (max {max})", bonus(atk, hp, 0))
            }
            Keyword::Annihilate => write!(f, "Néant"),
            Keyword::Silence => write!(f, "Regard de pierre"),
            Keyword::Dread { atk } => write!(f, "Effroi −{atk}⚔"),
            Keyword::Vengeance => write!(f, "Châtiment"),
            Keyword::LuckyStar { atk, hp } => write!(f, "Bonne étoile {}/⭐", bonus(atk, hp, 0)),
            Keyword::PotOfGold { favors } => write!(f, "Pot d'or +{favors}🙏/⭐"),
            Keyword::Forge { atk, hp, def } => write!(f, "Forge {}", bonus(atk, hp, def)),
            Keyword::Tough { max } => write!(f, "Peau dure {max}"),
            Keyword::Vitality { hp, all: true, .. } => write!(f, "Corps du monde {}", bonus(0, hp, 0)),
            Keyword::Vitality { hp, all: false, keep: Some(k) } if k != hp => {
                write!(f, "Souffle de vie {} (garde {})", bonus(0, hp, 0), bonus(0, k, 0))
            }
            Keyword::Vitality { hp, all: false, .. } => write!(f, "Souffle de vie {}", bonus(0, hp, 0)),
            Keyword::Mend { hp } => write!(f, "Remède {hp}❤"),
            Keyword::Regrow { atk } => write!(f, "Têtes repoussantes {}", bonus(atk, 0, 0)),
            Keyword::Feast => write!(f, "Festin"),
            Keyword::Warden { hp } => write!(f, "Gardien {}", bonus(0, hp, 0)),
            Keyword::Desecrate { atk, def } => write!(f, "Profanation {}", bonus(atk, 0, def)),
            Keyword::Ashes { favors } => write!(f, "Cendres +{favors}🙏"),
            Keyword::Rush { atk, hp, def, steps: true, .. } => write!(f, "Lancée {}/palier de 🔥", bonus(atk, hp, def)),
            Keyword::Rush { atk, hp, def, max, .. } => write!(f, "Lancée {}/🔥 (max {max})", bonus(atk, hp, def)),
            Keyword::Bounty { favors } => write!(f, "Bonne chasse +{favors}🙏/victoire"),
            Keyword::SilverKey { essence } => write!(f, "Clé d'argent +{essence}✨"),
            Keyword::StreakChaos { max } => write!(f, "Chaos solaire (Chaos = 🔥, max {max})"),
            Keyword::Spite { atk, hp, def, max } => write!(f, "Acharnement {}/💔 (max {max})", bonus(atk, hp, def)),
            Keyword::Persist { atk, hp, def, max } => write!(f, "Persévérance {}/combat de série (max {max})", bonus(atk, hp, def)),
            Keyword::Stars { atk, hp } => write!(f, "Les astres sont propices ({} à chaque allié)", bonus(atk, hp, 0)),
            Keyword::Fervor { favors } => write!(f, "Ferveur (+{favors}🙏 par combat de série qui paie)"),
            Keyword::Inertia => write!(f, "Inertie (une série ne se brise qu'au 2e résultat contraire)"),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnitDef {
    pub id: String,
    pub name: String,
    pub emoji: String,
    pub pantheon: Pantheon,
    pub archetype: Archetype,
    /// Second archetype of a dual unit: it counts for both (synergies, bots).
    #[serde(default)]
    pub archetype2: Option<Archetype>,
    /// Small archetype (Protecteur, Guerrier, Soigneur), counted for synergies like the others.
    #[serde(default)]
    pub role: Option<Archetype>,
    pub tier: u8,
    pub atk: i32,
    pub hp: i32,
    pub def: i32,
    #[serde(default)]
    pub keywords: Vec<Keyword>,
}

impl UnitDef {
    /// Belongs to this archetype, as its main or second one.
    pub fn is(&self, a: Archetype) -> bool {
        self.archetype == a
            || self.archetype2 == Some(a)
            || self.role == Some(a)
            || (a == Archetype::Ancient && self.pantheon == Pantheon::Elder)
    }

    /// "🌳 Ténacité", or "🌳 Ténacité / 💀 Zombie" for a dual unit.
    pub fn archetype_label(&self) -> String {
        self.archetypes().map(|a| format!("{} {}", a.emoji(), a)).collect::<Vec<_>>().join(" / ")
    }

    /// Its archetypes: main, second, then its role.
    pub fn archetypes(&self) -> impl Iterator<Item = Archetype> {
        [Some(self.archetype), self.archetype2, self.role].into_iter().flatten()
    }

    pub fn has(&self, pred: impl Fn(&Keyword) -> bool) -> bool {
        self.keywords.iter().any(pred)
    }
}

/// A bonus for fielding enough units of one archetype.
#[derive(Debug, Clone, Deserialize)]
pub struct Synergy {
    pub archetype: Archetype,
    pub count: usize,
    pub keyword: Keyword,
    /// Name shown to players ("Sève"); the keyword's own name when absent.
    #[serde(default)]
    pub name: Option<String>,
    /// Secret: left out of the lists given to players; it only shows when a board meets it.
    #[serde(default)]
    pub secret: bool,
}

impl Synergy {
    /// "Sève", or the keyword's short name.
    pub fn name(&self) -> String {
        if let Some(n) = &self.name {
            return n.clone();
        }
        let full = self.keyword.to_string();
        full.split(" (").next().unwrap_or(&full).to_string()
    }
}

/// Start of the Hoard text: "Plus de plafond de faveurs (10🙏 sinon), et c" with a cap, "C" without.
fn no_cap_prefix(rules: &Rules) -> String {
    match rules.favor_cap {
        Some(c) => format!("Plus de plafond de faveurs ({c}🙏 sinon), et c"),
        None => "C".to_string(),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rules {
    pub players: usize,
    pub rounds: usize,
    pub board_size: usize,
    pub reserve_size: usize,
    pub base_income: i32,
    /// Most favors a player keeps when the income arrives; none (the default): no cap.
    #[serde(default)]
    pub favor_cap: Option<i32>,
    /// Favors a sale gives back, per tier (a ⭐ unit sells like a plain one).
    pub sell_value: Vec<i32>,
    pub reroll_cost: i32,
    pub tier_cost: Vec<i32>,
    pub pool_per_player: Vec<f64>,
    pub merge_copies: usize,
    pub merge_power: Vec<i32>,
    pub merge_reward: bool,
    pub top_merge_wins: bool,
    pub shop_levels: Vec<Vec<u8>>,
    pub upgrade_threshold: Vec<i32>,
    pub starting_essence: i32,
    pub loss_per_tier: i32,
    pub merged_factor: i32,
    pub draw_loss_per_round: i32,
    pub min_damage: i32,
    pub max_fight_steps: usize,
    #[serde(default)]
    pub synergy: Vec<Synergy>,
    /// Arena mode (continuous play, forum shop).
    #[serde(default)]
    pub arena: ArenaRules,
}

/// Arena mode: days instead of rounds, the Bazar (a forum thread whose pages are shops), and
/// fights between two players who both agree.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ArenaRules {
    pub days: usize,
    /// Units in each level's shop on a Bazar page.
    pub bazar_size: usize,
    /// Posts per forum page: a full page draws a new shop.
    pub page_posts: usize,
    /// Favors a Bazar post costs when it buys, sells and invests nothing (`passer`, to hurry the
    /// page); any other post is free, a unit costing its tier price.
    #[serde(alias = "post_cost")]
    pub pass_cost: i32,
    /// Chance (%) of each tier for one slot, per shop level.
    pub bazar_odds: Vec<Vec<u32>>,
    pub max_fights_per_day: u32,
    /// A player with at least this many victory points must accept every challenge (within the
    /// fight limits); below it, fights need both players' agreement.
    pub forced_from_vp: i32,
    /// Favors for the winner of a fight, on top of the victory point.
    pub win_favors: i32,
    /// Favors for a defeat or a draw (a draw counts as a defeat for the streaks).
    pub loss_favors: i32,
    /// Each step reached by a winning streak adds `streak_step_favors` to what the win pays.
    pub streak_steps: Vec<u32>,
    /// The same for a losing streak (defeats and draws in a row).
    pub loss_streak_steps: Vec<u32>,
    pub streak_step_favors: i32,
    /// Essence each player loses on a draw.
    pub draw_loss: i32,
    pub ascension_vp: i32,
    /// Pillage: favors per defeat of the day, paid at the daily tick.
    pub plunder_per_loss: i32,
    /// Victory points lost by a player who didn't fight during a day.
    pub idle_vp_loss: i32,
    /// The challenged player sets its line-up after seeing the challenger's.
    pub counter_pick: bool,
}

impl Default for ArenaRules {
    fn default() -> ArenaRules {
        ArenaRules {
            days: 7,
            bazar_size: 7,
            page_posts: 10,
            pass_cost: 1,
            bazar_odds: vec![vec![80, 20, 0], vec![55, 45, 0], vec![30, 65, 5]],
            max_fights_per_day: 6,
            forced_from_vp: 2,
            win_favors: 1,
            draw_loss: 1,
            loss_favors: 0,
            streak_steps: vec![3, 6],
            loss_streak_steps: vec![2, 4],
            streak_step_favors: 1,
            ascension_vp: 5,
            plunder_per_loss: 1,
            idle_vp_loss: 1,
            counter_pick: true,
        }
    }
}

#[derive(Deserialize)]
struct UnitsFile {
    unit: Vec<UnitDef>,
}

pub struct Data {
    pub units: Vec<UnitDef>,
    pub rules: Rules,
    /// Unit indices for each tier (index 0 = tier 1).
    pub by_tier: Vec<Vec<usize>>,
    /// FNV-1a 64 of both files (line endings normalised): tells which data a fight was run with.
    pub fingerprint: u64,
}

/// FNV-1a 64 of `units\0rules`, with CRLF read as LF and without a leading BOM, so that a
/// checkout with Windows line endings gives the same fingerprint.
pub fn fingerprint(units: &str, rules: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let norm = |s: &str| s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let text = format!("{}\0{}", norm(units), norm(rules));
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

impl Data {
    pub fn load(dir: &Path) -> Result<Data, String> {
        let read = |name: &str| {
            let path = dir.join(name);
            fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        Data::from_strs(&read("units.toml")?, &read("rules.toml")?)
    }

    /// Builds the data from the contents of units.toml and rules.toml.
    pub fn from_strs(units_text: &str, rules_text: &str) -> Result<Data, String> {
        let units: UnitsFile = toml::from_str(units_text).map_err(|e| format!("units.toml: {e}"))?;
        let rules: Rules = toml::from_str(rules_text).map_err(|e| format!("rules.toml: {e}"))?;
        let fingerprint = fingerprint(units_text, rules_text);

        let tiers = rules.tier_cost.len();
        let mut by_tier = vec![Vec::new(); tiers];
        for (i, u) in units.unit.iter().enumerate() {
            if u.tier == 0 || u.tier as usize > tiers {
                return Err(format!("unité {} : le rang {} n'a pas de prix dans les règles", u.id, u.tier));
            }
            if units.unit[..i].iter().any(|o| o.id == u.id) {
                return Err(format!("identifiant d'unité en double : {}", u.id));
            }
            by_tier[u.tier as usize - 1].push(i);
        }
        if rules.sell_value.len() != rules.tier_cost.len() {
            return Err("règles : sell_value doit avoir une entrée par rang, comme tier_cost".into());
        }
        if rules.shop_levels.len() != rules.upgrade_threshold.len() + 1 {
            return Err("règles : upgrade_threshold doit avoir une entrée par niveau de boutique après le premier".into());
        }
        for level in &rules.shop_levels {
            for &t in level {
                if t == 0 || t as usize > tiers || by_tier[t as usize - 1].is_empty() {
                    return Err(format!("règles : aucun emplacement de boutique de rang {t} n'a d'unités"));
                }
            }
        }
        if rules.merge_power.len() != tiers {
            return Err("règles : merge_power doit avoir une entrée par rang".into());
        }
        if rules.pool_per_player.len() != tiers {
            return Err("règles : pool_per_player doit avoir une entrée par rang".into());
        }
        Ok(Data { units: units.unit, rules, by_tier, fingerprint })
    }

    /// The fingerprint as shown to players: 8 hex digits.
    pub fn hash_label(&self) -> String {
        format!("{:08x}", (self.fingerprint ^ (self.fingerprint >> 32)) as u32)
    }

    /// A unit by its id ("boar").
    pub fn unit_index(&self, id: &str) -> Option<usize> {
        self.units.iter().position(|u| u.id == id)
    }

    pub fn cost(&self, id: usize) -> i32 {
        self.rules.tier_cost[self.units[id].tier as usize - 1]
    }

    /// Favors a sale of unit `id` gives back (the same for a ⭐ unit).
    pub fn sell_price(&self, id: usize) -> i32 {
        self.rules.sell_value[self.units[id].tier as usize - 1]
    }

    /// Copies of each unit of `tier` in the shared pool, for the lobby size.
    pub fn pool_copies(&self, tier: u8) -> u32 {
        self.pool_copies_for(tier, self.rules.players as u32)
    }

    /// Copies of each unit of `tier` in the shared pool for `players` registered players
    /// (rounded, never fewer than a merge needs): the reserve grows as players join.
    pub fn pool_copies_for(&self, tier: u8, players: u32) -> u32 {
        let r = &self.rules;
        let copies = (r.pool_per_player[tier as usize - 1] * players as f64).round() as u32;
        copies.max(r.merge_copies as u32)
    }

    /// Essence a defeat costs, given the winner's survivors as (unit id, keyword multiplier).
    pub fn defeat_loss(&self, survivors: &[(usize, i32)]) -> i32 {
        let r = &self.rules;
        survivors
            .iter()
            .map(|&(id, mult)| self.units[id].tier as i32 * r.loss_per_tier * if mult > 1 { r.merged_factor } else { 1 })
            .sum()
    }

    /// Essence a draw costs each player; `round` counts from 0.
    pub fn draw_loss(&self, round: usize) -> i32 {
        self.rules.draw_loss_per_round * (round as i32 + 1)
    }
}

impl ArenaRules {
    /// Extra favors of the `n`th win in a row: one step per threshold reached.
    pub fn streak_bonus(&self, n: i32) -> i32 {
        self.streak_steps.iter().filter(|&&s| n >= s as i32).count() as i32 * self.streak_step_favors
    }

    /// Extra favors of the `n`th defeat (or draw) in a row.
    pub fn loss_streak_bonus(&self, n: i32) -> i32 {
        self.loss_streak_steps.iter().filter(|&&s| n >= s as i32).count() as i32 * self.streak_step_favors
    }
}
