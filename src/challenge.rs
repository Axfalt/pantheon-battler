//! Arena challenges (regles.md §7): the challenger's composition and three dice, the defender's
//! composition and three dice. The six dice seed the fight, so anyone can replay it. This module
//! plays it, settles the result (🏆, ✨, series, Rancune, Offrande…) and writes the forum post.

use crate::compo::{self, Composition, Parsed};
use crate::data::{Data, Keyword};
use crate::fight::{self, FightResult, Outcome};
use crate::forum;
use crate::game;
use crate::state::{self, GameRng, Unit};
use rand::SeedableRng;

/// Dice of a challenge: three from the challenger, then three from the defender.
pub const DICE: usize = 6;

/// The fight seed: Σ (dᵢ − 1) · 100^(5 − i), the challenger's dice first. It stays below 10¹²,
/// so it is exact in a JavaScript number too.
pub fn seed(dice: &[u32]) -> Result<u64, String> {
    if dice.len() != DICE {
        return Err(format!("Il faut {DICE} dés (3 de l'attaquant puis 3 du défenseur), pas {}", dice.len()));
    }
    let mut s: u64 = 0;
    for (k, &d) in dice.iter().enumerate() {
        if !(1..=100).contains(&d) {
            return Err(format!("Dé n°{} : {d} n'est pas entre 1 et 100", k + 1));
        }
        s = s * 100 + (d as u64 - 1);
    }
    Ok(s)
}


/// "2 défaites d'affilée", noting the cap of Déchaînement when the streak is longer.
fn streak_text(streak: i32, max: i32) -> String {
    let s = if streak > 1 { "s" } else { "" };
    if streak > max {
        format!("{streak} défaite{s} d'affilée, comptée{s} {max}")
    } else {
        format!("{streak} défaite{s} d'affilée")
    }
}

/// Rancune after a streak that pays: `sign` 1 gives the stats, -1 takes them back. One line
/// per unit that changed.
fn grudge_lines(data: &Data, board: &mut [Unit], sign: i32, name: &str, lines: &mut Vec<String>) {
    let before = board.to_vec();
    state::apply_grudge(data, board, sign);
    for (old, new) in before.iter().zip(board.iter()) {
        if (old.atk, old.hp, old.def) != (new.atk, new.hp, new.def) {
            let (verb, why) = if sign > 0 { ("gagne", "série de défaites") } else { ("perd", "série de victoires") };
            // "+1⚔ +1❤" when it gains, "1⚔ 1❤" after "perd".
            let delta = crate::data::bonus(new.atk - old.atk, new.hp - old.hp, new.def - old.def);
            let delta = if sign > 0 { delta } else { delta.replace('-', "") };
            lines.push(format!(
                "Rancune ({why}) : {} ({name}) {verb} {delta} pour de bon : {}/{}/{}",
                unit_name(data, new),
                new.atk,
                new.hp,
                new.def
            ));
        }
    }
}

/// A defeat or a draw for side `s`: favors once the losing streak pays, and Rancune with them.
fn loss_streak_pays(data: &Data, s: usize, names: &[String; 2], streak: i32, fervor: i32, board: &mut [Unit], lines: &mut Vec<String>) {
    let a = &data.rules.arena;
    let bonus = a.loss_streak_bonus(streak);
    let fervor = if bonus > 0 { fervor } else { 0 };
    let favors = a.loss_favors + bonus + fervor;
    if favors > 0 {
        let extra = if fervor > 0 { format!(" (dont +{fervor}🙏 de Ferveur)") } else { String::new() };
        lines.push(format!("Série de défaites : {} pour {} : +{favors}🙏{extra}", streak_text(streak, i32::MAX), names[s]));
        grudge_lines(data, board, 1, &names[s], lines);
    }
}

/// " · fin de sa série de 3 victoires d'affilée", or " · série de … protégée (Inertie)" when the
/// opposite counter survived, or nothing.
fn streak_end(before: i32, after: i32, text: fn(i32) -> String) -> String {
    if after > 0 {
        format!(" · série de {} protégée (Inertie)", text(after))
    } else if before > 0 {
        format!(" · fin de sa série de {}", text(before))
    } else {
        String::new()
    }
}

fn losses_text(n: i32) -> String {
    streak_text(n, i32::MAX)
}

fn wins_text(wins: i32) -> String {
    format!("{wins} victoire{} d'affilée", if wins > 1 { "s" } else { "" })
}

/// What a fight changes for both players.
#[derive(Debug, Clone)]
pub struct Settlement {
    /// Side of the winner (0 = challenger), None on a draw.
    pub winner: Option<usize>,
    /// The winner had fewer 🏆 than the loser.
    pub upset: bool,
    /// Bilan lines, for the forum.
    pub lines: Vec<String>,
    /// Both compositions after the fight (bonuses, quests, 🏆, ✨, series).
    pub after: [Composition; 2],
    /// Players who fell to 0✨ and start over.
    pub reset: [bool; 2],
}

/// A played challenge.
pub struct Challenge {
    pub names: [String; 2],
    pub compos: [Composition; 2],
    pub dice: Vec<u32>,
    pub seed: u64,
    /// Déchaînement and synergy lines shown under the line-ups.
    pub prelude: Vec<String>,
    /// The traced fight.
    pub log: Vec<String>,
    pub result: FightResult,
    pub settlement: Settlement,
    /// Warnings from both compositions, with the player's name.
    pub warnings: Vec<String>,
    pub data_hash: String,
}

/// Reads both compositions and plays the challenge. `names` override the names written in the
/// compositions. Errors are in French, prefixed with the side they come from.
pub fn challenge(data: &Data, texts: [&str; 2], names: [Option<&str>; 2], dice: &[u32]) -> Result<Challenge, Vec<String>> {
    let parsed: [Parsed; 2] = texts.map(|t| compo::parse(data, t));
    let roles = ["Attaquant", "Défenseur"];
    let names: [String; 2] = [0, 1].map(|s| {
        let given = names[s].map(str::trim).filter(|n| !n.is_empty());
        let written = Some(parsed[s].compo.name.trim()).filter(|n| !n.is_empty());
        given.or(written).unwrap_or(roles[s]).to_string()
    });
    let who = |s: usize| if names[s] == roles[s] { roles[s].to_string() } else { format!("{} ({})", roles[s], names[s]) };
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for (s, p) in parsed.iter().enumerate() {
        errors.extend(p.errors.iter().map(|e| format!("{} : {e}", who(s))));
        warnings.extend(p.warnings.iter().map(|w| format!("{} : {w}", who(s))));
    }
    let seed = seed(dice).unwrap_or_else(|e| {
        errors.push(e);
        0
    });
    if !errors.is_empty() {
        return Err(errors);
    }
    if names[0] == names[1] {
        warnings.push(format!("Les deux joueurs s'appellent {} : le déroulé sera difficile à lire", names[0]));
    }
    let compos: [Composition; 2] = [0, 1].map(|s| Composition { name: names[s].clone(), ..parsed[s].compo.clone() });
    let mut c = play(data, names, compos, dice.to_vec(), seed);
    c.warnings = warnings;
    Ok(c)
}

/// Plays a challenge between two valid compositions.
pub fn play(data: &Data, names: [String; 2], compos: [Composition; 2], dice: Vec<u32>, seed: u64) -> Challenge {
    let boards: [Vec<Unit>; 2] = [compos[0].board(data), compos[1].board(data)];
    let fighting = boards.clone();
    let mut prelude = Vec::new();
    for s in 0..2 {
        prelude.extend(game::synergy_line(data, &names[s], &boards[s]));
    }
    let perks = [0, 1].map(|s| fight::Perks {
        wins: compos[s].wins.unwrap_or(0).max(0),
        losses: compos[s].streak.unwrap_or(0).max(0),
        ..game::board_perks(data, &boards[s])
    });
    let mut rng = GameRng::seed_from_u64(seed);
    let mut log = Vec::new();
    let result = fight::fight(data, [&names[0], &names[1]], &fighting[0], &fighting[1], perks, &mut rng, Some(&mut log));
    let settlement = settle(data, &names, &compos, &boards, &result);
    Challenge {
        names,
        compos,
        dice,
        seed,
        prelude,
        log,
        result,
        settlement,
        warnings: Vec::new(),
        data_hash: data.hash_label(),
    }
}

/// "🐗 Sanglier", with its ⭐.
fn unit_name(data: &Data, u: &Unit) -> String {
    let d = &data.units[u.id];
    format!("{}{} {}", if u.merged { "⭐" } else { "" }, d.emoji, d.name)
}

/// Applies a fight result as `arena::fight` does. `boards` are the boards as written (before
/// Déchaînement).
pub fn settle(data: &Data, names: &[String; 2], compos: &[Composition; 2], boards: &[Vec<Unit>; 2], res: &FightResult) -> Settlement {
    let r = &data.rules;
    let a = &r.arena;
    let max_essence = r.starting_essence;
    let mut lines = Vec::new();
    let mut after_boards = boards.clone();
    let mut vp = [0, 1].map(|s| compos[s].vp.unwrap_or(0));
    let mut essence = [0, 1].map(|s| compos[s].essence);
    let mut streak = [0, 1].map(|s| compos[s].streak.unwrap_or(0).max(0));
    let mut wins = [0, 1].map(|s| compos[s].wins.unwrap_or(0).max(0));
    let mut reset = [false, false];

    // Both sides: Offering progress and heal, Senet.
    for s in 0..2 {
        state::record_deaths(data, &mut after_boards[s], &res.deaths[s]);
        for (k, u) in after_boards[s].iter().enumerate() {
            if res.deaths[s].get(k).copied().unwrap_or(0) == 0 {
                continue;
            }
            if let Some(n) = compo::offering_needed(data, u.id) {
                let done = if u.deaths >= n { " : quête accomplie" } else { "" };
                lines.push(format!("Offrande : {} ({}) en est à {}/{n} morts{done}", unit_name(data, u), names[s], u.deaths.min(n)));
            }
        }
        // Clé d'argent: still standing at the end.
        if res.key[s] > 0 {
            let healed = res.key[s];
            match essence[s] {
                Some(e) => {
                    let now = (e + healed).min(max_essence.max(e));
                    let capped = if now < e + healed { format!(", plafonné à {max_essence}✨") } else { String::new() };
                    lines.push(format!("Clé d'argent : {} récupère {healed}✨{capped} : {now}✨", names[s]));
                    essence[s] = Some(now);
                }
                None => lines.push(format!("Clé d'argent : {} récupère {healed}✨ ({max_essence}✨ au plus)", names[s])),
            }
        }
        let healed = res.essence[s];
        if healed > 0 {
            match essence[s] {
                Some(e) => {
                    let now = (e + healed).min(max_essence.max(e));
                    let capped = if now < e + healed { format!(", plafonné à {max_essence}✨") } else { String::new() };
                    lines.push(format!("{} récupère {healed}✨ grâce à l'Offrande{capped} : {now}✨", names[s]));
                    essence[s] = Some(now);
                }
                None => lines.push(format!("{} récupère {healed}✨ grâce à l'Offrande ({max_essence}✨ au plus)", names[s])),
            }
        }
        if res.favors[s] > 0 {
            let cap = boards[s]
                .iter()
                .filter_map(|u| data.units[u.id].keywords.iter().find_map(|k| match *k {
                    Keyword::Senet { max } => Some(max * u.mult()),
                    _ => None,
                }))
                .max()
                .unwrap_or(0);
            lines.push(format!(
                "Senet : {} gagne {}🙏, dans la limite de {cap}🙏 de Senet par jour",
                names[s], res.favors[s]
            ));
        }
        if res.ashes[s] > 0 {
            lines.push(format!("Cendres : {} gagne {}🙏", names[s], res.ashes[s]));
        }
        // Souffle de vie: the ally keeps its PV when both stand at the end.
        for &(g, r, hp) in &res.kept[s] {
            if g >= after_boards[s].len() || r >= after_boards[s].len() {
                continue;
            }
            after_boards[s][r].hp += hp;
            let (giver, u) = (&after_boards[s][g], &after_boards[s][r]);
            lines.push(format!(
                "Souffle de vie : {} et {} ({}) ont tenu jusqu'au bout : {} garde {} en bonus permanent : {}/{}/{} (une fois par jour : à ignorer si ce Ka l'a déjà donné aujourd'hui)",
                unit_name(data, giver),
                unit_name(data, u),
                names[s],
                unit_name(data, u),
                crate::data::bonus(0, hp, 0),
                u.atk,
                u.hp,
                u.def
            ));
        }
    }

    let winner = match res.outcome {
        Outcome::WinA => Some(0),
        Outcome::WinB => Some(1),
        Outcome::Draw => None,
    };
    let mut upset = false;
    // Élan synergies of the boards that fought: Ferveur and Inertie.
    let sp = [0, 1].map(|s| game::board_perks(data, &boards[s]));
    match winner {
        Some(w) => {
            let l = 1 - w;
            upset = vp[w] < vp[l];
            let gain = 1 + upset as i32;
            if upset {
                lines.push(format!(
                    "Comeback : {} avait moins de 🏆 que {} ({} contre {}) : +2🏆",
                    names[w], names[l], vp[w], vp[l]
                ));
            }
            let (nl, nw) = state::next_streaks(streak[w], wins[w], true, sp[w].inertia);
            // Streak bonus: from the 3rd win in a row, then from the 6th, each win pays more.
            let bonus = a.streak_bonus(nw);
            let fervor = if bonus > 0 { sp[w].fervor } else { 0 };
            let mut parts = Vec::new();
            if bonus > 0 {
                parts.push(format!("+{bonus}🙏 de bonus de série"));
            }
            if fervor > 0 {
                parts.push(format!("+{fervor}🙏 de Ferveur"));
            }
            let bounty = state::bounty(data, &boards[w]);
            if bounty > 0 {
                parts.push(format!("+{bounty}🙏 de Bonne chasse"));
            }
            let bonus_text = if parts.is_empty() { String::new() } else { format!(" (dont {})", parts.join(", ")) };
            let reset_streak = if nl > 0 {
                streak_end(streak[w], nl, losses_text)
            } else if streak[w] > 0 {
                " · défaites d'affilée remises à 0".to_string()
            } else {
                String::new()
            };
            lines.push(format!(
                "{} : +{gain}🏆 ({} → {}🏆) · +{}🙏{bonus_text} · 🔥 {}{reset_streak}",
                names[w],
                vp[w],
                vp[w] + gain,
                a.win_favors + bonus + fervor + bounty,
                wins_text(nw)
            ));
            vp[w] += gain;
            (streak[w], wins[w]) = (nl, nw);
            // A winning streak that pays takes Rancune's stats back.
            if bonus > 0 {
                grudge_lines(data, &mut after_boards[w], -1, &names[w], &mut lines);
            }

            // The loser: essence lost for every unit of the winner still standing.
            let standing: Vec<String> = res.survivors[w]
                .iter()
                .map(|&(id, mult)| {
                    let d = &data.units[id];
                    let star = if mult > 1 { "⭐" } else { "" };
                    let cost = d.tier as i32 * r.loss_per_tier * if mult > 1 { r.merged_factor } else { 1 };
                    format!("{star}{} {cost}", d.emoji)
                })
                .collect();
            let base = data.defeat_loss(&res.survivors[w]);
            lines.push(format!("Survivants {} : {} = {base}✨", forum::de(&names[w]), standing.join(" + ")));
            let raw = base;
            let endure = state::best_endure(data, &boards[l]);
            let lost = state::endured(endure, raw);
            let mut how = String::new();
            if lost != raw {
                how += &format!(" − {} Endurance", raw - lost);
            }
            let how = if how.is_empty() { how } else { format!(" ({base}{how})") };
            let (nl, nw) = state::next_streaks(streak[l], wins[l], false, sp[l].inertia);
            let broken = streak_end(wins[l], nw, wins_text);
            (streak[l], wins[l]) = (nl, nw);
            let left = match essence[l] {
                Some(e) => {
                    essence[l] = Some(e - lost);
                    format!(" · reste {}✨", (e - lost).max(0))
                }
                None => String::new(),
            };
            lines.push(format!("{} perd {lost}✨{how}{left} · 💔 {}{broken}", names[l], streak_text(streak[l], i32::MAX)));

            // A loser who falls to 0✨ loses its units: nothing more to apply.
            if !essence[l].is_some_and(|e| e <= 0) {
                // Losing streak: favors, and Rancune with them.
                loss_streak_pays(data, l, names, streak[l], sp[l].fervor, &mut after_boards[l], &mut lines);
                // Pillage: paid at the next daily tick, per defeat of the day.
                let plunder = boards[l]
                    .iter()
                    .filter(|u| data.units[u.id].has(|k| matches!(k, Keyword::Plunder { .. })))
                    .max_by_key(|u| u.mult());
                if let Some(u) = plunder {
                    lines.push(format!(
                        "Pillage : {} ({}) rapportera +{}🙏 pour cette défaite (versé chaque jour)",
                        unit_name(data, u),
                        names[l],
                        a.plunder_per_loss * u.mult()
                    ));
                }
                // Néant: the loser's annihilated units are gone for good.
                for k in (0..after_boards[l].len()).rev() {
                    if res.destroyed[l].get(k) == Some(&true) {
                        let u = after_boards[l].remove(k);
                        lines.push(format!(
                            "Néant : {} ({}) est anéanti pour de bon : retiré de la composition, ses exemplaires retournent à la réserve commune",
                            unit_name(data, &u),
                            names[l]
                        ));
                    }
                }
            }
        }
        None => {
            // A draw counts as a defeat for the streaks.
            for s in 0..2 {
                let left = match essence[s] {
                    Some(e) => {
                        essence[s] = Some(e - a.draw_loss);
                        format!(" · reste {}✨", (e - a.draw_loss).max(0))
                    }
                    None => String::new(),
                };
                let (nl, nw) = state::next_streaks(streak[s], wins[s], false, sp[s].inertia);
                let broken = streak_end(wins[s], nw, wins_text);
                (streak[s], wins[s]) = (nl, nw);
                lines.push(format!(
                    "Match nul : {} perd {}✨{left} · 💔 {} (un nul compte comme une défaite){broken}",
                    names[s],
                    a.draw_loss,
                    streak_text(streak[s], i32::MAX)
                ));
                if !essence[s].is_some_and(|e| e <= 0) {
                    loss_streak_pays(data, s, names, streak[s], sp[s].fervor, &mut after_boards[s], &mut lines);
                }
            }
        }
    }

    // At 0✨ a player starts over: everything is lost, 🏆 included.
    for s in 0..2 {
        if essence[s].is_some_and(|e| e <= 0) {
            reset[s] = true;
            lines.push(format!(
                "💀 {} tombe à 0✨ : terrain, réserve, faveurs, quêtes et {}🏆 perdus ; il repart de zéro avec {max_essence}✨",
                names[s], vp[s]
            ));
        }
    }

    let after = [0, 1].map(|s| {
        if reset[s] {
            Composition { name: names[s].clone(), vp: Some(0), essence: Some(max_essence), streak: Some(0), wins: Some(0), units: Vec::new() }
        } else {
            Composition {
                name: names[s].clone(),
                vp: Some(vp[s]),
                essence: essence[s],
                streak: Some(streak[s]),
                wins: Some(wins[s]),
                units: Composition::entries(data, &after_boards[s]),
            }
        }
    });
    Settlement { winner, upset, lines, after, reset }
}

impl Challenge {
    /// "Victoire de Alice (comeback)", "Match nul".
    pub fn verdict(&self) -> String {
        match self.settlement.winner {
            Some(w) => format!("Victoire {}{}", forum::de(&self.names[w]), if self.settlement.upset { " (comeback)" } else { "" }),
            None => "Match nul".to_string(),
        }
    }

    /// "Seed 110276440899 · dés 12 3 77 / 45 9 100 · moteur 0.1.1"
    pub fn footer(&self) -> String {
        let dice = |r: &[u32]| r.iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
        format!(
            "Seed {} · dés {} / {} · moteur {}",
            self.seed,
            dice(&self.dice[..3]),
            dice(&self.dice[3..]),
            crate::ENGINE_VERSION
        )
    }

    /// The post for the forum (Twino).
    pub fn forum_text(&self) -> String {
        let title = format!("⚔ Défi : {} contre {}", self.names[0], self.names[1]);
        let r = &self.result;
        let mut lines = forum::fight_post(&title, &r.start, &self.prelude, &self.log, &self.verdict(), &r.end);
        let hr = lines.pop();
        lines.push(String::new());
        lines.extend(forum::collapse("Bilan", &self.settlement.lines));
        lines.extend(hr);
        lines.push(format!("[i]{}[/i]", self.footer()));
        lines.join("\n")
    }

    /// The same post without markup.
    pub fn plain_text(&self) -> String {
        forum::plain(&self.forum_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compo::Entry;

    fn data() -> Data {
        Data::from_strs(include_str!("../data/units.toml"), include_str!("../data/rules.toml")).unwrap()
    }

    #[test]
    fn seeds() {
        assert_eq!(seed(&[12, 3, 77, 45, 9, 100]), Ok(110_276_440_899));
        assert_eq!(seed(&[1; 6]), Ok(0));
        assert_eq!(seed(&[100; 6]), Ok(999_999_999_999));
        assert!(seed(&[0, 1, 1, 1, 1, 1]).is_err());
        assert!(seed(&[1, 1, 1, 1, 1, 101]).is_err());
        assert!(seed(&[1, 1, 1]).is_err());
    }

    fn compo(data: &Data, units: &[(&str, bool, i32, i32, i32, u32)], vp: i32, essence: i32, streak: i32) -> Composition {
        let units = units
            .iter()
            .map(|&(id, star, atk, hp, def, deaths)| {
                assert!(data.unit_index(id).is_some(), "{id}");
                Entry { id: id.to_string(), star, atk, hp, def, deaths }
            })
            .collect();
        Composition { name: String::new(), vp: Some(vp), essence: Some(essence), streak: Some(streak), wins: Some(0), units }
    }

    fn result(outcome: Outcome, survivors: [Vec<(usize, i32)>; 2], sizes: [usize; 2]) -> FightResult {
        FightResult {
            outcome,
            rebirths: sizes.map(|n| vec![0; n]),
            essence: [0, 0],
            destroyed: sizes.map(|n| vec![false; n]),
            favors: [0, 0],
            ashes: [0, 0],
            key: [0, 0],
            kept: [Vec::new(), Vec::new()],
            deaths: sizes.map(|n| vec![0; n]),
            survivors,
            start: String::new(),
            end: String::new(),
        }
    }

    fn names() -> [String; 2] {
        ["Alice".to_string(), "Bob".to_string()]
    }

    #[test]
    fn upset_with_endurance() {
        let data = data();
        let ymir = data.unit_index("ymir").unwrap();
        // Bob: three Revanche units (Endurance, 2 units: −1✨), Alice has fewer 🏆.
        let a = compo(&data, &[("ymir", false, 7, 11, 1, 0)], 1, 20, 2);
        let b = compo(
            &data,
            &[("sisyphus", false, 0, 3, 0, 0), ("hydra", false, 2, 3, 0, 0), ("tomb_robber", false, 3, 3, 0, 0)],
            4,
            10,
            2,
        );
        let compos = [a, b];
        let boards = [compos[0].board(&data), compos[1].board(&data)];
        // Ymir (rank 3) survives: 3✨ (a comeback no longer doubles it), −1 Endurance = 2.
        let res = result(Outcome::WinA, [vec![(ymir, 1)], vec![]], [1, 3]);
        let s = settle(&data, &names(), &compos, &boards, &res);
        assert_eq!(s.winner, Some(0));
        assert!(s.upset);
        assert_eq!(s.after[0].vp, Some(3));
        assert_eq!(s.after[0].streak, Some(0));
        assert_eq!(s.after[1].essence, Some(8));
        assert_eq!(s.after[1].streak, Some(3));
        assert_eq!(s.after[1].vp, Some(4));
        // 3rd defeat in a row: +1🙏, and Rancune: Sisyphe keeps +1⚔ +1❤, the Hydra +1❤.
        assert_eq!((s.after[1].units[0].atk, s.after[1].units[0].hp), (1, 4));
        assert_eq!((s.after[1].units[1].atk, s.after[1].units[1].hp), (2, 4));
        assert!(s.lines.iter().any(|l| l.contains("Pillage")));
    }

    #[test]
    fn streaks_pay_and_move_rancune() {
        let data = data();
        assert_eq!([1, 2, 3, 5, 6, 9].map(|n| data.rules.arena.streak_bonus(n)), [0, 0, 1, 1, 2, 2]);
        assert_eq!([1, 2, 3, 4, 7].map(|n| data.rules.arena.loss_streak_bonus(n)), [0, 1, 1, 2, 2]);
        let ymir = data.unit_index("ymir").unwrap();
        // Alice wins her 6th in a row (+3🙏): her Sisyphe gives back a Rancune, never below 0/3/0.
        let mut a = compo(&data, &[("ymir", false, 7, 11, 1, 0), ("sisyphus", false, 2, 5, 0, 0), ("berserker", false, 3, 2, 0, 0)], 4, 20, 0);
        a.wins = Some(5);
        // Bob loses his 3rd in a row (+1🙏): Rancune grows.
        let mut b = compo(&data, &[("sisyphus", false, 0, 3, 0, 0)], 1, 20, 2);
        b.wins = Some(1);
        let compos = [a, b];
        let boards = [compos[0].board(&data), compos[1].board(&data)];
        let res = result(Outcome::WinA, [vec![(ymir, 1)], vec![]], [3, 1]);
        let s = settle(&data, &names(), &compos, &boards, &res);
        assert_eq!((s.after[0].wins, s.after[0].streak), (Some(6), Some(0)));
        assert_eq!((s.after[1].wins, s.after[1].streak), (Some(0), Some(3)));
        assert!(s.lines.iter().any(|l| l.contains("+3🙏 (dont +2🙏 de bonus de série)")), "{:#?}", s.lines);
        assert_eq!((s.after[0].units[1].atk, s.after[0].units[1].hp), (1, 4));
        assert_eq!(s.after[0].units[2].atk, 3, "Berserker at its base: nothing to take back");
        assert!(s.lines.iter().any(|l| l.starts_with("Série de défaites : 3 défaites d'affilée pour Bob : +1🙏")), "{:#?}", s.lines);
        assert_eq!((s.after[1].units[0].atk, s.after[1].units[0].hp), (1, 4));
        assert!(s.lines.iter().any(|l| l.contains("fin de sa série de 1 victoire d'affilée")), "{:#?}", s.lines);
        // A 1st defeat pays nothing and Rancune doesn't move.
        let mut b = compos[1].clone();
        b.streak = Some(0);
        let c = [compos[0].clone(), b];
        let s = settle(&data, &names(), &c, &boards, &res);
        assert_eq!(s.after[1].units[0].atk, 0);
        assert!(!s.lines.iter().any(|l| l.starts_with("Série de défaites")), "{:#?}", s.lines);
    }

    #[test]
    fn streak_archetype() {
        let data = data();
        // Inertie: a streak of 2+ survives one opposite result, breaks at the second.
        use crate::state::next_streaks;
        assert_eq!(next_streaks(4, 0, true, true), (4, 1));
        assert_eq!(next_streaks(4, 1, true, true), (0, 2));
        assert_eq!(next_streaks(4, 1, false, true), (5, 0));
        assert_eq!(next_streaks(1, 0, true, true), (0, 1));
        assert_eq!(next_streaks(4, 0, true, false), (0, 1));
        assert_eq!(next_streaks(0, 5, false, true), (1, 5));
        // Lancée and Acharnement read the composition's streaks.
        let mut a = compo(&data, &[("myrmidon", false, 1, 3, 1, 0), ("ratatoskr", false, 1, 3, 0, 0), ("scarab", false, 1, 3, 0, 0)], 0, 25, 0);
        a.wins = Some(5);
        let mut b = compo(&data, &[("ratatoskr", false, 1, 3, 0, 0), ("cheval_mallet", false, 3, 3, 0, 0), ("scarab", false, 1, 3, 0, 0)], 0, 25, 3);
        b.wins = Some(0);
        let c = play(&data, names(), [a.clone(), b], vec![1; 6], 1);
        let l = log(&c);
        // Myrmidon: one step at 5 wins (from the 3rd).
        assert!(l.contains("Lancée : 🐜 Myrmidon (Alice) gagne +1⚔ +1🛡 pour ce combat (5 victoires d'affilée)"), "{l}");
        assert!(l.contains("Persévérance : 🐿️ Ratatoskr (Alice) gagne +2⚔ +2❤ pour ce combat (5 victoires d'affilée)"), "{l}");
        assert!(l.contains("Persévérance : 🐿️ Ratatoskr (Bob) gagne +2⚔ +2❤ pour ce combat (3 défaites d'affilée)"), "{l}");
        assert!(l.contains("Acharnement : 🪲 Scarabée doré (Bob) gagne +3❤ pour ce combat (3 défaites d'affilée)"), "{l}");
        assert!(!l.contains("Acharnement : 🪲 Scarabée doré (Alice)"), "{l}");
        // Chaos solaire: 2 damage with 5 wins in a row, nothing without.
        assert!(l.contains("Chaos : 🪲 Scarabée doré (Alice)") || !l.contains("🪲 Scarabée doré (Alice) attaque"), "{l}");
        assert!(!l.contains("Chaos : 🪲 Scarabée doré (Bob)"), "{l}");
        // Four Élan units: Ferveur on the 6th win (+1🙏), and Inertie keeps a losing streak alive.
        let four = [("white_stag", false, 2, 2, 0, 0), ("ratatoskr", false, 1, 3, 0, 0), ("scarab", false, 1, 3, 0, 0), ("myrmidon", false, 1, 3, 1, 0)];
        // (The Cerf blanc adds its Bonne chasse to the winner's favors.)
        let ymir = data.unit_index("ymir").unwrap();
        let mut a = compo(&data, &four, 0, 25, 0);
        a.wins = Some(5);
        let mut b = compo(&data, &four, 0, 25, 0);
        b.wins = Some(3);
        let compos = [a, b];
        let boards = [compos[0].board(&data), compos[1].board(&data)];
        let res = result(Outcome::WinA, [vec![(ymir, 1)], vec![]], [4, 4]);
        let s = settle(&data, &names(), &compos, &boards, &res);
        assert!(s.lines.iter().any(|l| l.contains("+5🙏 (dont +2🙏 de bonus de série, +1🙏 de Ferveur, +1🙏 de Bonne chasse)")), "{:#?}", s.lines);
        assert_eq!((s.after[1].streak, s.after[1].wins), (Some(1), Some(3)));
        assert!(s.lines.iter().any(|l| l.contains("série de 3 victoires d'affilée protégée (Inertie)")), "{:#?}", s.lines);
    }

    #[test]
    fn draw_and_reset() {
        let data = data();
        let a = compo(&data, &[("ushabti", false, 2, 2, 1, 0)], 3, 1, 0);
        let b = compo(&data, &[("sisyphus", false, 0, 3, 0, 0)], 2, 9, 0);
        let compos = [a, b];
        let boards = [compos[0].board(&data), compos[1].board(&data)];
        let res = result(Outcome::Draw, [vec![], vec![]], [1, 1]);
        let s = settle(&data, &names(), &compos, &boards, &res);
        assert_eq!(s.winner, None);
        assert_eq!(s.reset, [true, false]);
        assert_eq!(s.after[0].vp, Some(0));
        assert_eq!(s.after[0].essence, Some(25));
        assert!(s.after[0].units.is_empty());
        assert_eq!(s.after[1].essence, Some(8));
        assert_eq!(s.after[1].vp, Some(2));
    }

    #[test]
    fn quest_heal() {
        let data = data();
        let ankou = data.unit_index("ankou").unwrap();
        let a = compo(&data, &[("ankou", false, 1, 3, 0, 4), ("boar", false, 1, 4, 0, 0)], 0, 20, 0);
        let b = compo(&data, &[("boar", false, 1, 4, 0, 0)], 0, 25, 0);
        let compos = [a, b];
        let boards = [compos[0].board(&data), compos[1].board(&data)];
        let mut res = result(Outcome::WinA, [vec![(data.unit_index("boar").unwrap(), 1)], vec![]], [2, 1]);
        res.deaths[0][0] = 1;
        res.essence[0] = 8;
        let s = settle(&data, &names(), &compos, &boards, &res);
        // 20 + 8 capped at 25.
        assert_eq!(s.after[0].essence, Some(25));
        assert_eq!(s.after[0].units[0].deaths, 5);
        assert_eq!(s.after[0].units[0].id, data.units[ankou].id);
        assert_eq!(s.after[1].essence, Some(24));
    }

    #[test]
    fn replay_is_stable() {
        let data = data();
        let a = "1. 🐗 Sanglier · 1/4/0\n2. 🪖 Hoplite · 1/2/2\n🏆 0 · ✨ 25 · série de 0 défaite";
        let b = "1. 👁️ Cyclope · 3/2/0\n2. 🍄 Korrigan · 2/3/0\n🏆 0 · ✨ 25 · série de 0 défaite";
        let x = challenge(&data, [a, b], [Some("Alice"), Some("Bob")], &[12, 3, 77, 45, 9, 100]).unwrap();
        let y = challenge(&data, [a, b], [Some("Alice"), Some("Bob")], &[12, 3, 77, 45, 9, 100]).unwrap();
        assert_eq!(x.seed, 110_276_440_899);
        assert_eq!(x.forum_text(), y.forum_text());
        assert!(x.forum_text().contains("Seed 110276440899"));
        let err = challenge(&data, [a, "rien"], [None, None], &[1, 2, 3]).err().unwrap();
        assert!(err.iter().any(|e| e.starts_with("Défenseur")));
        assert!(err.iter().any(|e| e.contains("6 dés")));
    }

    /// A fight between two hand-made line-ups, with seed `seed`.
    fn duel(data: &Data, a: &[(&str, bool, i32, i32, i32, u32)], b: &[(&str, bool, i32, i32, i32, u32)], seed: u64) -> Challenge {
        play(data, names(), [compo(data, a, 0, 25, 0), compo(data, b, 0, 25, 0)], vec![1; 6], seed)
    }
    /// The fight log without its Twino markup.
    fn log(c: &Challenge) -> String {
        forum::plain(&c.log.join("\n"))
    }

    #[test]
    fn annihilate_destroys_when_the_owner_loses() {
        let data = data();
        for seed in 0..10 {
            let c = duel(&data, &[("nyarlathotep", false, 6, 7, 1, 0)], &[("draugr", false, 0, 3, 0, 0)], seed);
            let l = log(&c);
            assert!(l.contains("anéantit"), "{l}");
            assert!(!l.contains("renaît") && !l.contains("Représailles"), "power after Néant: {l}");
            // Its owner lost: gone for good.
            assert!(c.settlement.after[1].units.is_empty());
            assert!(c.settlement.lines.iter().any(|l| l.contains("anéanti pour de bon")));
            assert_eq!(c.settlement.after[0].units.len(), 1);
        }
        // Its owner won: kept.
        let c = duel(&data, &[("nyarlathotep", false, 6, 7, 1, 0)], &[("draugr", false, 0, 3, 0, 0), ("ymir", false, 7, 11, 1, 0)], 1);
        assert!(log(&c).contains("anéantit"), "{}", log(&c));
        assert_eq!(c.settlement.winner, Some(1));
        assert_eq!(c.settlement.after[1].units.len(), 2);
    }

    #[test]
    fn vengeance_dies_with_its_kill() {
        let data = data();
        for seed in 0..10 {
            let c = duel(&data, &[("erinys", false, 3, 3, 1, 0)], &[("leprechaun", false, 2, 2, 0, 0)], seed);
            assert!(log(&c).contains("Châtiment"), "{}", log(&c));
            assert_eq!(c.result.outcome, Outcome::Draw);
        }
    }

    #[test]
    fn stone_gaze_cancels_every_power() {
        let data = data();
        for seed in 0..10 {
            let c = duel(&data, &[("medusa", false, 2, 4, 0, 0)], &[("draugr", false, 0, 3, 0, 0)], seed);
            let l = log(&c);
            assert!(l.contains("Regard de pierre"), "{l}");
            assert!(!l.contains("Représailles"), "{l}");
            assert!(!l.contains("renaît"), "{l}");
            assert_eq!(c.result.outcome, Outcome::WinA);
        }
    }

    #[test]
    fn draugr_returns_and_dread_weakens() {
        let data = data();
        let c = duel(&data, &[("draugr", false, 0, 3, 0, 0)], &[("ymir", false, 7, 11, 1, 0)], 1);
        assert!(log(&c).contains("🧟 Draugr (Alice) renaît"), "{}", log(&c));
        assert!(!log(&c).contains("Éternel retour"), "{}", log(&c));
        let c = duel(&data, &[("bugul_noz", false, 1, 4, 0, 0)], &[("cyclops", false, 3, 2, 0, 0)], 1);
        assert!(log(&c).contains("Effroi : 🌲 Bugul-noz (Alice) → 👁️ Cyclope (Bob) perd 1⚔"), "{}", log(&c));
    }

    #[test]
    fn lucky_star_counts_merged_allies() {
        let data = data();
        let c = duel(
            &data,
            &[("boar", true, 2, 8, 0, 0), ("wedjat", false, 2, 3, 0, 0), ("korrigan", true, 4, 6, 0, 0)],
            &[("boar", false, 1, 4, 0, 0)],
            1,
        );
        assert!(log(&c).contains("+2⚔ +2❤ (2 unités ⭐ sur le terrain)"), "{}", log(&c));
    }

    #[test]
    fn legacy_on_every_death() {
        let data = data();
        // Two Zombies: Éternel retour brings the Ouchebti back, and it gives its ATK both times.
        let c = duel(&data, &[("ushabti", false, 2, 2, 1, 0), ("boar", false, 1, 30, 0, 0), ("ankou", false, 1, 3, 0, 0)], &[("ymir", false, 7, 11, 1, 0)], 1);
        let l = log(&c);
        assert!(l.contains("Éternel retour : 🗿 Ouchebti"), "{l}");
        assert_eq!(l.matches("Héritage : 🐗 Sanglier (Alice) reçoit +2⚔").count(), 2, "{l}");
        // A ⭐ unit passes its current ATK, not twice it.
        let c = duel(&data, &[("ushabti", true, 4, 1, 2, 0), ("boar", false, 1, 4, 0, 0)], &[("ymir", false, 7, 11, 1, 0)], 1);
        let l = log(&c);
        assert!(!l.contains("+8⚔"), "{l}");
    }

    #[test]
    fn synergy_tiers() {
        let data = data();
        let board = |ids: &[&str]| -> Vec<Unit> { ids.iter().map(|id| Unit::new(&data, data.unit_index(id).unwrap())).collect() };
        // Contrôle ×2: Emprise; ×4: Emprise totale replaces it.
        let two = game::board_perks(&data, &board(&["hoplite", "frost_giant", "boar"]));
        assert_eq!(two.grip, 1);
        let four = board(&["hoplite", "frost_giant", "bugul_noz", "medusa"]);
        assert_eq!(game::board_perks(&data, &four).grip, 3);
        assert_eq!(game::synergy_names(&data, &four), ["🔒 Emprise totale"]);
        // Zombie ×4: Danse macabre on top of Éternel retour.
        let z = board(&["draugr", "ushabti", "saehrimnir", "ankou"]);
        let p = game::board_perks(&data, &z);
        assert!(p.recurrence && p.macabre == 1);
        // Ankou is Zombie and Revanche: with Sisyphe, Endurance too.
        let names = game::synergy_names(&data, &board(&["ankou", "sisyphus", "draugr"]));
        assert_eq!(names, ["💀 Éternel retour", "🐺 Endurance"]);
        assert_eq!(state::best_endure(&data, &board(&["ankou", "sisyphus", "erinys", "hydra"])), Some((3, 1)));
        // Chance ×4: every attack, and Fortune retries.
        let p = game::board_perks(&data, &board(&["cyclops", "korrigan", "leprechaun", "wedjat"]));
        assert!(p.luck == 100 && p.fortune);
        let p = game::board_perks(&data, &board(&["cyclops", "korrigan"]));
        assert!(p.luck == 50 && !p.fortune);
        // Ténacité ×2 heals the surviving attacker.
        let c = duel(&data, &[("boar", false, 1, 4, 0, 0), ("ka", false, 1, 2, 0, 0)], &[("ymir", false, 1, 30, 0, 0)], 1);
        assert!(log(&c).contains("Sève : "), "{}", log(&c));
    }

    #[test]
    fn small_archetypes_add_up() {
        let data = data();
        let board = |ids: &[&str]| -> Vec<Unit> { ids.iter().map(|id| Unit::new(&data, data.unit_index(id).unwrap())).collect() };
        // Two Protecteurs and two Guerriers: +1🛡 and +1⚔ to everyone.
        let b = board(&["sphinx", "hoplite", "berserker", "cyclops"]);
        assert_eq!(game::board_perks(&data, &b).rally, (1, 0, 1));
        let names = game::synergy_names(&data, &b);
        assert!(names.contains(&"🏰 Rempart".to_string()) && names.contains(&"🗡️ Cri de guerre".to_string()), "{names:?}");
        let c = duel(&data, &[("ka", false, 1, 3, 0, 0), ("ibis", false, 1, 3, 0, 0)], &[("boar", false, 1, 5, 0, 0)], 1);
        assert!(log(&c).contains("Vitalité : toute l'armée de Alice gagne +1❤ pour ce combat"), "{}", log(&c));
    }

    #[test]
    fn merged_vigour_is_not_doubled() {
        let data = data();
        let mut p = crate::state::Player::new("A".into(), 0, 25);
        let mut u = Unit::new(&data, data.unit_index("einherjar").unwrap());
        u.merged = true;
        u.power = 2;
        u.atk = 4;
        p.board = vec![u];
        let mut pool = crate::state::Pool::new(&data);
        let mut rng = GameRng::seed_from_u64(1);
        crate::shop::end_of_shop(&data, &mut p, &mut pool, &mut rng, true, None);
        assert_eq!(p.board[0].atk, 5);
    }

    #[test]
    fn grip_stops_at_one_attack() {
        let data = data();
        // Two Contrôle units: Emprise −1⚔, but the Sanglier keeps 1⚔ and still hurts.
        let c = duel(&data, &[("hoplite", false, 1, 2, 2, 0), ("bugul_noz", false, 1, 4, 1, 0)], &[("boar", false, 1, 5, 0, 0)], 1);
        let l = log(&c);
        assert!(l.contains("Emprise : chaque unité de Bob perd 1⚔ (sans descendre sous 1⚔)"), "{l}");
        assert!(l.contains("🐗 Sanglier (Bob) riposte : 1⚔ − 2🛡 → 1 dégât (minimum)"), "{l}");
        // Effroi (like Gel) can still take it down to 0⚔.
        assert!(l.contains("🐗 Sanglier (Bob) riposte : 0⚔"), "{l}");
    }

    #[test]
    fn zero_attack_deals_nothing() {
        let data = data();
        let c = duel(&data, &[("sisyphus", false, 0, 3, 0, 0)], &[("ka", false, 1, 2, 0, 0)], 1);
        let l = log(&c);
        assert!(l.contains("0⚔ → 0 dégât"), "{l}");
        assert!(!l.contains("(minimum)"), "{l}");
    }

    #[test]
    fn devour_keeps_its_prey_until_it_dies() {
        let data = data();
        // The only enemy is eaten: its team is empty, so it comes straight back.
        let c = duel(&data, &[("minotaur", false, 0, 1, 0, 0)], &[("boar", false, 1, 5, 0, 0)], 1);
        let l = log(&c);
        assert!(l.contains("Dévoration : 🐂 Minotaure (Alice) → dévore 🐗 Sanglier (Bob) : +1⚔ +5❤"), "{l}");
        assert!(l.contains("Dévoration : 🐗 Sanglier (Bob) sort du ventre de 🐂 Minotaure (Alice)"), "{l}");
        // Whatever it eats comes back before the end, unless the fight is a draw.
        for seed in 0..40 {
            let c = duel(&data, &[("minotaur", false, 0, 1, 0, 0), ("druid", false, 2, 5, 0, 0)], &[("boar", false, 1, 5, 0, 0), ("ymir", false, 7, 11, 1, 0)], seed);
            let l = log(&c);
            assert!(l.contains("dévore"), "{l}");
            if c.settlement.winner.is_some() {
                assert!(l.contains("sort du ventre"), "{l}");
            }
        }
    }

    #[test]
    fn season1_powers() {
        let data = data();
        // Représailles: the Draugr sends back the damage it took, even when it dies and comes back.
        let c = duel(&data, &[("draugr", false, 0, 3, 0, 0)], &[("ymir", false, 7, 11, 1, 0)], 1);
        let l = log(&c);
        assert!(l.contains("Représailles : 🧟 Draugr (Alice) → 🏔️ Ymir (Bob) : 7 dégâts"), "{l}");
        // Festin: the Sæhrímnir gives Renaissance as it dies; Cendres: the Bénou pays a favor.
        let c = duel(&data, &[("saehrimnir", false, 2, 1, 0, 0), ("bennu", false, 6, 6, 0, 0)], &[("ymir", false, 7, 11, 1, 0)], 1);
        let l = log(&c);
        assert!(l.contains("Festin : 🐖 Sæhrímnir (Alice) offre Renaissance à 🔥 Bénou (Alice)"), "{l}");
        assert!(l.contains("Renaissance : 🔥 Bénou (Alice) renaît"), "{l}");
        assert_eq!(l.matches("Cendres : 🔥 Bénou (Alice) rapporte +1🙏").count(), 2, "{l}");
        assert_eq!(c.result.ashes[0], 2);
        // Gardien and Profanation grow when another ally dies.
        let c = duel(&data, &[("ushabti", false, 2, 2, 1, 0), ("tomb_robber", false, 0, 5, 0, 0), ("sphinx", false, 1, 20, 1, 0)], &[("ymir", false, 7, 11, 1, 0)], 2);
        let l = log(&c);
        assert!(l.contains("Profanation : ⚱️ Pilleur de tombes (Alice) gagne +1⚔ +1🛡"), "{l}");
        assert!(l.contains("Gardien : 🦁 Sphinx (Alice) gagne +1❤"), "{l}");
        // Démesure: the ATK doubles or halves for the rest of the fight.
        let c = duel(&data, &[("cyclops", false, 2, 3, 0, 0)], &[("boar", false, 1, 20, 0, 0)], 1);
        let l = log(&c);
        assert!(l.contains("ATQ doublée (2 → 4⚔)") || l.contains("ATQ divisée par deux (2 → 1⚔)"), "{l}");
        // Souffle de vie kept for good when the Ka and its ally both stand at the end.
        let c = duel(&data, &[("boar", false, 1, 5, 0, 0), ("ka", false, 1, 3, 0, 0)], &[("sisyphus", false, 0, 3, 0, 0)], 1);
        assert_eq!(c.result.kept[0], vec![(1, 0, 1)]);
        assert_eq!(c.settlement.after[0].units[0].hp, 6, "{:?}", c.settlement.lines);
    }

    #[test]
    fn unleash_per_losing_streak() {
        let data = data();
        // 3 defeats in a row: the whole army +3⚔ +3❤ for this fight, nothing kept.
        let a = compo(&data, &[("cthulhu", false, 5, 8, 1, 0), ("boar", false, 1, 4, 0, 0)], 0, 20, 3);
        let b = compo(&data, &[("boar", false, 1, 4, 0, 0)], 0, 20, 0);
        let c = play(&data, names(), [a.clone(), b.clone()], vec![1; 6], 1);
        let l = log(&c);
        assert!(l.contains("Déchaînement : 🦑 Cthulhu (Alice) : toute l'armée gagne +3⚔ +3❤ pour ce combat (3 défaites d'affilée)"), "{l}");
        assert!(c.settlement.after[0].units.iter().all(|u| u.atk <= 5), "{:?}", c.settlement.after[0].units);
        // Capped at 5; nothing without a losing streak.
        let mut a7 = a.clone();
        a7.streak = Some(7);
        assert!(log(&play(&data, names(), [a7, b.clone()], vec![1; 6], 1)).contains("+5⚔ +5❤ pour ce combat (7 défaites"));
        let mut a0 = a;
        a0.streak = Some(0);
        assert!(!log(&play(&data, names(), [a0, b], vec![1; 6], 1)).contains("Déchaînement"));
    }

    #[test]
    fn secret_old_ones() {
        let data = data();
        let board = |ids: &[&str]| -> Vec<Unit> { ids.iter().map(|id| Unit::new(&data, data.unit_index(id).unwrap())).collect() };
        // Two Great Old Ones: nothing; three: +3⚔ +3❤ to every ally.
        assert_eq!(game::board_perks(&data, &board(&["cthulhu", "nyarlathotep", "boar"])).stars, (0, 0));
        let three = board(&["cthulhu", "nyarlathotep", "yog_sothoth", "boar"]);
        assert_eq!(game::board_perks(&data, &three).stars, (3, 3));
        assert!(game::synergy_names(&data, &three).contains(&"🌌 Les astres sont propices".to_string()));
        let c = duel(&data, &[("cthulhu", false, 5, 8, 1, 0), ("nyarlathotep", false, 6, 7, 1, 0), ("yog_sothoth", false, 3, 7, 0, 0)], &[("boar", false, 1, 4, 0, 0)], 1);
        assert!(log(&c).contains("Les astres sont propices : toute l'armée de Alice gagne +3⚔ +3❤ pour ce combat"), "{}", log(&c));
        // Never listed for players, and in no unit's archetypes.
        let info: serde_json::Value = serde_json::from_str(&crate::api::handle(&data, r#"{"op":"info"}"#)).unwrap();
        let text = info.to_string();
        assert!(!text.contains("astres") && !text.contains("🌌"), "secret leaked");
    }

    #[test]
    fn silver_key_heals_when_standing() {
        let data = data();
        let a = compo(&data, &[("yog_sothoth", false, 3, 7, 0, 0)], 0, 20, 0);
        let b = compo(&data, &[("sisyphus", false, 0, 3, 0, 0)], 0, 20, 0);
        let c = play(&data, names(), [a, b], vec![1; 6], 1);
        assert_eq!(c.result.key, [1, 0]);
        assert!(c.settlement.lines.iter().any(|l| l == "Clé d'argent : Alice récupère 1✨ : 21✨"), "{:#?}", c.settlement.lines);
        assert_eq!(c.settlement.after[0].essence, Some(21));
        // Never above 25✨.
        let a = compo(&data, &[("yog_sothoth", false, 3, 7, 0, 0)], 0, 25, 0);
        let b = compo(&data, &[("sisyphus", false, 0, 3, 0, 0)], 0, 20, 0);
        assert_eq!(play(&data, names(), [a, b], vec![1; 6], 1).settlement.after[0].essence, Some(25));
    }

    #[test]
    fn pot_of_gold_pays_per_merged_unit() {
        let data = data();
        let mut p = crate::state::Player::new("A".into(), 0, 25);
        let star = |id: &str| {
            let mut u = Unit::new(&data, data.unit_index(id).unwrap());
            u.merged = true;
            u.power = 2;
            u
        };
        p.board = vec![star("boar"), star("korrigan"), Unit::new(&data, data.unit_index("leprechaun").unwrap())];
        // Not in the day's last fight: nothing.
        crate::shop::income(&data, &mut p);
        assert_eq!(p.favors, data.rules.base_income);
        p.board[2].fought = true;
        crate::shop::income(&data, &mut p);
        assert_eq!(p.favors, 2 * data.rules.base_income + 2);
    }

    #[test]
    fn tenacity_powers() {
        let data = data();
        // Forge: before each of its attacks, the living ally with the most PV (not the Cabire) gets +1🛡.
        let c = duel(&data, &[("cyclops", false, 3, 2, 0, 0), ("kabeiros", false, 1, 4, 1, 0), ("boar", false, 1, 5, 0, 0)], &[("ymir", false, 7, 11, 1, 0)], 1);
        let l = log(&c);
        assert!(l.contains("Forge : 🔨 Cabire (Alice) → 🐗 Sanglier (Alice) : +1🛡"), "{l}");
        // Peau dure: Ymir's 7⚔ deal at most 3 to the Sanglier.
        assert!(l.contains("(Peau dure)"), "{l}");
        assert!(!l.contains("7⚔ → [b]7 dégâts[/b], reste") || !l.contains("Sanglier (Alice) : 7⚔"), "{l}");
        // Souffle de vie: the ally on the Ka's left; Corps du monde: everyone.
        let c = duel(&data, &[("boar", false, 1, 5, 0, 0), ("ka", false, 1, 3, 0, 0)], &[("ymir", false, 7, 11, 1, 0), ("boar", false, 1, 5, 0, 0)], 1);
        let l = log(&c);
        assert!(l.contains("Souffle de vie : 🙌 Ka (Alice) → 🐗 Sanglier (Alice) : +2❤ pour ce combat"), "{l}");
        assert!(l.contains("Corps du monde : 🏔️ Ymir (Bob) → toute l'armée : +2❤ pour ce combat"), "{l}");
        // Remède and Têtes repoussantes.
        let c = duel(&data, &[("druid", false, 2, 5, 0, 0), ("hydra", false, 2, 4, 0, 0)], &[("boar", false, 1, 5, 0, 0), ("bugul_noz", false, 1, 4, 0, 0)], 3);
        let l = log(&c);
        assert!(l.contains("Têtes repoussantes : 🐲 Hydre de Lerne (Alice) gagne +1⚔"), "{l}");
        assert!(l.contains("Remède : 🌿 Druide (Alice) soigne"), "{l}");
    }
}
