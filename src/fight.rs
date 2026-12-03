//! Fight resolution between two boards. Index 0 of a board is its leftmost unit.
//!
//! Start of fight: Devour, then Bonne étoile, then Souffle de vie / Corps du monde, then the
//! small archetypes, then Phalanx, then Petrify, then Emprise (all simultaneous per phase).
//! Phalanx is recounted whenever the board changes: before each blow and after each attack.
//! Then the sides take turns, the one with more units first (a coin flip on a tie). On its
//! turn, a side's leftmost unit that hasn't attacked yet attacks (looping back once all
//! have): it picks a random enemy (a taunting one if any), then Gel, Forge and Remède, then
//! Démesure, then both strike each other at the same time (Regard de pierre lands with the
//! blow), then Néant and Châtiment for the units killed by the blows, Têtes repoussantes,
//! Représailles and Effroi, then Fascination, Chaos and Hydromel, then the synergies after an
//! attack, then deaths. Petrify skips a side's next attack. Until one side is empty, or a draw
//! after `max_fight_steps` attacks. A devoured unit comes back when its eater dies, or when
//! the eater's enemies are all dead.

use crate::data::{Data, Keyword};
use crate::state::{GameRng, Unit};
use rand::seq::SliceRandom;
use rand::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    WinA,
    WinB,
    Draw,
}

/// What a side's synergies change during a fight.
#[derive(Clone, Copy, Default)]
pub struct Perks {
    /// Failed coin flips are flipped again once.
    pub fortune: bool,
    /// The first ally to die for good comes back with 1 PV, once.
    pub recurrence: bool,
    /// Every enemy loses this much ATK at the start of the fight.
    pub grip: i32,
    /// Sève / Cœur de chêne: after its attack, a surviving attacker heals this much…
    pub sap_heal: i32,
    /// …and gains this much ATK for the fight.
    pub sap_atk: i32,
    /// Coup de chance / Fortune: % chance that a surviving attacker gains +1 in a random stat.
    pub luck: u32,
    /// Danse macabre: each ally death gives a random living ally this much ATK.
    pub macabre: i32,
    /// Rempart, Cri de guerre, Vitalité: (ATK, PV, DEF) every ally gains at the start.
    pub rally: (i32, i32, i32),
    /// The player's wins (🔥) and defeats (💔) in a row, for Lancée, Acharnement, Persévérance.
    pub wins: i32,
    pub losses: i32,
    /// Ferveur: favors added to each fight whose streak pays (after the fight).
    pub fervor: i32,
    /// Inertie: a streak of 2+ needs two opposite results in a row to break (after the fight).
    pub inertia: bool,
    /// Les astres sont propices: (ATK, PV) every ally gains at the start.
    pub stars: (i32, i32),
}

pub struct FightResult {
    pub outcome: Outcome,
    /// Rebirths triggered, indexed by board position at the start of the fight.
    pub rebirths: [Vec<u32>; 2],
    /// Divine essence each side gets back (Offering).
    pub essence: [i32; 2],
    /// Units destroyed for good (Néant), indexed by board position at the start of the fight.
    pub destroyed: [Vec<bool>; 2],
    /// Favors each side earns for the next round (Senet).
    pub favors: [i32; 2],
    /// Favors each side earns from Cendres (no daily cap).
    pub ashes: [i32; 2],
    /// Divine essence each side gets back from Clé d'argent (units still standing).
    pub key: [i32; 2],
    /// Souffle de vie kept for good: (giver slot, receiver slot, PV kept), both still standing.
    pub kept: [Vec<(usize, usize, i32)>; 2],
    /// Quest deaths counted, indexed by board position at the start of the fight.
    pub deaths: [Vec<u32>; 2],
    /// Units still standing at the end, as (unit id, keyword multiplier).
    pub survivors: [Vec<(usize, i32)>; 2],
    /// Line-ups before the fight and after it (survivors), front units facing each other.
    pub start: String,
    pub end: String,
}

/// A unit's state during one fight; `slot` is its board position when the fight began.
#[derive(Clone)]
struct F {
    slot: usize,
    id: usize,
    atk: i32,
    hp: i32,
    def: i32,
    /// Keyword multiplier (2 for a ⭐ unit).
    mult: i32,
    /// Résurrection still available.
    rebirths_left: i32,
    /// Renaissance still available (lost when used, Festin gives it back).
    rebirth: bool,
    /// Unit it devoured: (its side, the unit as it was eaten).
    belly: Option<(usize, Box<F>)>,
    /// Already attacked in the current pass from left to right.
    attacked: bool,
    /// Offering quest progress, carried over from earlier fights.
    deaths: u32,
    quest_done: bool,
    /// PV before damage: the "PV" stat that Phalanx compares.
    max_hp: i32,
    /// Phalanx bonus currently included in `atk`, and in `max_hp` and `hp`.
    ph_atk: i32,
    ph_hp: i32,
    /// All its powers are cancelled (Regard de pierre).
    silenced: bool,
    /// Killed by a Néant unit: gone for good.
    destroyed: bool,
}

impl F {
    /// Stats as Phalanx compares them: without its own Phalanx bonus, PV before damage.
    fn core(&self) -> (i32, i32, i32) {
        (self.atk - self.ph_atk, self.max_hp - self.ph_hp, self.def)
    }
}

struct Fight<'a> {
    data: &'a Data,
    /// Owner of each side, to tell identical units apart in the log.
    names: [&'a str; 2],
    sides: [Vec<F>; 2],
    /// Attacks each side still has to skip (Petrify).
    petrified: [i32; 2],
    rebirths: [Vec<u32>; 2],
    deaths: [Vec<u32>; 2],
    /// Allies dead during this fight, as they were when they fell (for Raise).
    graveyard: [Vec<F>; 2],
    essence: [i32; 2],
    favors: [i32; 2],
    perks: [Perks; 2],
    /// Éternel retour returns already used (synergy and units with the power together).
    recurred: [i32; 2],
    destroyed: [Vec<bool>; 2],
    ashes: [i32; 2],
    /// Souffle de vie given: (giver slot, receiver slot, PV).
    bonds: [Vec<(usize, usize, i32)>; 2],
    log: Option<&'a mut Vec<String>>,
}

pub fn fight<'a>(
    data: &'a Data,
    names: [&'a str; 2],
    a: &[Unit],
    b: &[Unit],
    perks: [Perks; 2],
    rng: &mut GameRng,
    log: Option<&'a mut Vec<String>>,
) -> FightResult {
    let to_f = |board: &[Unit]| -> Vec<F> {
        board
            .iter()
            .enumerate()
            .map(|(slot, u)| F {
                slot,
                id: u.id,
                atk: u.atk,
                hp: u.hp,
                def: u.def,
                mult: u.mult(),
                rebirths_left: 1,
                rebirth: data.units[u.id].has(|k| *k == Keyword::Rebirth),
                belly: None,
                attacked: false,
                deaths: u.deaths,
                quest_done: u.quest_done,
                max_hp: u.hp,
                ph_atk: 0,
                ph_hp: 0,
                silenced: false,
                destroyed: false,
            })
            .collect()
    };
    let mut f = Fight {
        data,
        names,
        sides: [to_f(a), to_f(b)],
        petrified: [0, 0],
        rebirths: [vec![0; a.len()], vec![0; b.len()]],
        deaths: [vec![0; a.len()], vec![0; b.len()]],
        graveyard: [Vec::new(), Vec::new()],
        essence: [0, 0],
        favors: [0, 0],
        perks,
        recurred: [0, 0],
        destroyed: [vec![false; a.len()], vec![false; b.len()]],
        ashes: [0, 0],
        bonds: [Vec::new(), Vec::new()],
        log,
    };
    let start = f.render();
    for line in start.lines() {
        say!(f.log, "    {line}");
    }
    f.devour(rng);
    f.release_check();
    f.lucky_star();
    f.streak_powers();
    f.fortify();
    f.rally();
    f.phalanx();
    f.petrify();
    f.grip();
    f.phalanx_start();
    let outcome = f.combat(rng);
    let end = f.render();
    let survivors = [0, 1].map(|s| f.sides[s].iter().map(|u| (u.id, u.mult)).collect());
    // Clé d'argent: essence for each one still standing.
    let key = [0, 1].map(|s| {
        f.sides[s]
            .iter()
            .flat_map(|u| {
                f.kws(u).iter().filter_map(move |k| match k.scaled(u.mult) {
                    Keyword::SilverKey { essence } => Some(essence),
                    _ => None,
                })
            })
            .sum()
    });
    // Souffle de vie: kept for good when the giver and the receiver both stand at the end.
    let kept = [0, 1].map(|s| {
        let standing = |slot: usize| f.sides[s].iter().any(|u| u.slot == slot);
        f.bonds[s].iter().copied().filter(|&(g, r, _)| standing(g) && standing(r)).collect()
    });
    FightResult {
        outcome,
        rebirths: f.rebirths,
        essence: f.essence,
        destroyed: f.destroyed,
        favors: f.favors,
        ashes: f.ashes,
        key,
        kept,
        deaths: f.deaths,
        survivors,
        start,
        end,
    }
}

impl<'a> Fight<'a> {
    /// The unit's powers: none once Regard de pierre has cancelled them.
    fn kws(&self, f: &F) -> &'a [Keyword] {
        let data: &'a Data = self.data;
        if f.silenced { &[] } else { &data.units[f.id].keywords }
    }

    /// ATQ − DÉF, at least `min_damage`; a unit with 0 ATQ (or less) deals nothing.
    fn damage(&self, raw: i32, def: i32) -> i32 {
        if raw <= 0 {
            0
        } else {
            (raw - def).max(self.data.rules.min_damage)
        }
    }

    /// "🗿 Ouchebti (J3)": emoji, name and owner.
    fn label(&self, s: usize, f: &F) -> String {
        let d = &self.data.units[f.id];
        let star = if f.mult > 1 { "⭐" } else { "" };
        format!("{star}{} {} ({})", d.emoji, d.name, self.names[s])
    }

    /// "reste 3❤", or "mort" (in bold: the log is Twino).
    fn after(hp: i32) -> String {
        if hp > 0 { format!("reste {hp}❤") } else { "[b]mort[/b]".to_string() }
    }

    /// Damage of a blow (attack or riposte) of `raw` ATK on `victim`: ATQ − DÉF, capped by
    /// Peau dure.
    fn blow(&self, raw: i32, victim: &F) -> i32 {
        let dmg = self.damage(raw, victim.def);
        match self.tough(victim) {
            Some(max) => dmg.min(max),
            None => dmg,
        }
    }

    /// Peau dure of a unit: the most damage one blow deals it.
    fn tough(&self, f: &F) -> Option<i32> {
        self.kws(f).iter().find_map(|k| match k.scaled(f.mult) {
            Keyword::Tough { max } => Some(max),
            _ => None,
        })
    }

    /// " (Peau dure)" when the cap reduced the blow.
    fn tough_note(&self, raw: i32, victim: &F) -> &'static str {
        if self.blow(raw, victim) < self.damage(raw, victim.def) { " (Peau dure)" } else { "" }
    }

    /// "2⚔ − 1🛡 → 1 dégât, reste 3❤", or "… mort" when the target falls.
    fn hit_text(&self, raw: i32, victim: &F, hp_after: i32) -> String {
        let def = victim.def;
        let dmg = self.blow(raw, victim);
        let calc = if def > 0 { format!("{raw}⚔ − {def}🛡") } else { format!("{raw}⚔") };
        let floor = if dmg > 0 && raw - def < dmg { " (minimum)" } else { self.tough_note(raw, victim) };
        let plural = if dmg > 1 { "s" } else { "" };
        format!("{calc} → [b]{dmg} dégât{plural}[/b]{floor}, {}", Self::after(hp_after))
    }

    /// Like `hit_text`, when Senet turned `gain` of the damage into favors.
    fn senet_text(&self, raw: i32, victim: &F, hp_after: i32, gain: i32) -> String {
        let def = victim.def;
        let dmg = self.blow(raw, victim);
        let calc = if def > 0 { format!("{raw}⚔ − {def}🛡") } else { format!("{raw}⚔") };
        let plural = if dmg > 1 { "s" } else { "" };
        let part = if gain < dmg { format!("dont {gain} changé{} ", if gain > 1 { "s" } else { "" }) } else { format!("changé{plural} ") };
        let floor = if dmg > 0 && raw - def < dmg { " (minimum)" } else { self.tough_note(raw, victim) };
        format!("{calc} → [b]{dmg} dégât{plural}[/b]{floor}, {part}en {gain}🙏 (Senet), {}", Self::after(hp_after))
    }

    fn render(&self) -> String {
        let tok = |f: &F| {
            let d = &self.data.units[f.id];
            let star = if f.mult > 1 { "⭐" } else { "" };
            let mut s = format!("{star}{}{}/{}", d.emoji, f.atk, f.hp);
            if f.def > 0 {
                s += &format!("🛡{}", f.def);
            }
            s
        };
        let line = |s: usize| {
            let v: Vec<String> = self.sides[s].iter().map(tok).collect();
            format!("{} : {}", self.names[s], if v.is_empty() { "—".to_string() } else { v.join(" ") })
        };
        format!("{}\n{}", line(0), line(1))
    }

    /// Phalange at the start of the fight (after Emprise): one line per unit with a bonus.
    /// Later changes stay silent, the attack lines show each unit's current stats.
    fn phalanx_start(&mut self) {
        if self.log.is_none() {
            return;
        }
        for s in 0..2 {
            for i in 0..self.sides[s].len() {
                let f = &self.sides[s][i];
                if (f.ph_atk, f.ph_hp) == (0, 0) {
                    continue;
                }
                let me = f.core();
                let mut same = [0, 0, 0];
                for (_, o) in self.sides[s].iter().enumerate().filter(|&(j, _)| j != i) {
                    let o = o.core();
                    same[0] += (o.0 == me.0) as i32;
                    same[1] += (o.1 == me.1) as i32;
                    same[2] += (o.2 == me.2) as i32;
                }
                let why: Vec<String> = ["⚔", "❤", "🛡"]
                    .iter()
                    .zip(same)
                    .filter(|&(_, k)| k > 0)
                    .map(|(icon, k)| format!("{k}× même {icon}"))
                    .collect();
                let gains = crate::data::bonus(f.ph_atk, f.ph_hp, 0);
                let n = self.label(s, f);
                say!(self.log, "    [b]Phalange[/b] : {n} gagne {gains} ({})", why.join(", "));
            }
        }
    }

    /// Recounts every Phalanx bonus: once per ally sharing its ATK, once per ally sharing its
    /// PV, once per ally sharing its DEF (an ally matching two stats counts twice). Silent:
    /// the attack lines show each unit's current stats.
    fn phalanx(&mut self) {
        for s in 0..2 {
            let mut updates = Vec::new();
            for (i, f) in self.sides[s].iter().enumerate() {
                if f.silenced && (f.ph_atk, f.ph_hp) != (0, 0) {
                    updates.push((i, 0, 0));
                }
                for k in self.kws(f) {
                    if let Keyword::Phalanx { atk, hp } = *k {
                        let me = f.core();
                        let mut same = [0, 0, 0];
                        for (_, o) in self.sides[s].iter().enumerate().filter(|&(j, _)| j != i) {
                            let o = o.core();
                            same[0] += (o.0 == me.0) as i32;
                            same[1] += (o.1 == me.1) as i32;
                            same[2] += (o.2 == me.2) as i32;
                        }
                        let times: i32 = same.iter().sum();
                        let (a, h) = (atk * f.mult * times, hp * f.mult * times);
                        if (a, h) != (f.ph_atk, f.ph_hp) {
                            updates.push((i, a, h));
                        }
                    }
                }
            }
            for (i, a, h) in updates {
                let f = &mut self.sides[s][i];
                f.atk = (f.atk - f.ph_atk + a).max(0);
                // Like a lost aura: max PV drops, current PV only down to the new max.
                let gain = h - f.ph_hp;
                f.max_hp += gain;
                f.hp = if gain > 0 { f.hp + gain } else { f.hp.min(f.max_hp) };
                (f.ph_atk, f.ph_hp) = (a, h);
            }
        }
    }

    /// Dévoration: every Devour unit present at the start acts once, left to right, side A
    /// first; one eaten before its turn doesn't act. It eats a random unit of the field (not
    /// itself; with Fortune, an ally drawn is drawn again once) and keeps it in its belly.
    fn devour(&mut self, rng: &mut GameRng) {
        let eaters: Vec<(usize, usize)> = (0..2)
            .flat_map(|s| self.sides[s].iter().map(move |f| (s, f.slot)).collect::<Vec<_>>())
            .filter(|&(s, slot)| {
                let f = self.sides[s].iter().find(|f| f.slot == slot).unwrap();
                self.kws(f).contains(&Keyword::Devour)
            })
            .collect();
        for (s, slot) in eaters {
            let Some(i) = self.sides[s].iter().position(|f| f.slot == slot) else { continue };
            let targets: Vec<(usize, usize)> = (0..2)
                .flat_map(|ts| (0..self.sides[ts].len()).map(move |ti| (ts, ti)))
                .filter(|&(ts, ti)| !(ts == s && ti == i))
                .collect();
            let Some(&first) = targets.choose(rng) else {
                let n = self.label(s, &self.sides[s][i]);
                say!(self.log, "    [b]Dévoration[/b] : {n} n'a rien à dévorer");
                continue;
            };
            let retry = first.0 == s && self.perks[s].fortune;
            let (ts, ti) = if retry { *targets.choose(rng).unwrap() } else { first };
            let note = if retry && self.log.is_some() {
                format!("tombe sur {}, retente (Fortune) → ", self.label(first.0, &self.sides[first.0][first.1]))
            } else {
                String::new()
            };
            let prey = self.sides[ts].remove(ti);
            let i = if ts == s && ti < i { i - 1 } else { i };
            let f = &mut self.sides[s][i];
            let m = f.mult;
            f.atk += prey.atk * m;
            f.hp += prey.hp * m;
            f.max_hp += prey.hp * m;
            f.def += prey.def * m;
            if self.log.is_some() {
                let (n, pn) = (self.label(s, &self.sides[s][i]), self.label(ts, &prey));
                let gain = crate::data::bonus(prey.atk * m, prey.hp * m, prey.def * m);
                say!(self.log, "    [b]Dévoration[/b] : {n} → {note}dévore {pn} : {gain}");
            }
            self.sides[s][i].belly = Some((ts, Box::new(prey)));
        }
    }

    /// Puts a devoured unit back in its line, at its original place, waiting for the next pass.
    /// Returns its index.
    fn free(&mut self, eater: String, ts: usize, mut prey: F) -> usize {
        prey.attacked = true;
        let at = self.sides[ts].iter().position(|g| g.slot > prey.slot).unwrap_or(self.sides[ts].len());
        let pn = self.label(ts, &prey);
        self.sides[ts].insert(at, prey);
        say!(self.log, "    [b]Dévoration[/b] : {pn} sort du ventre de {eater}");
        at
    }

    /// A devoured unit comes back once all the eater's enemies are dead.
    fn release_check(&mut self) {
        loop {
            let found = (0..2).find_map(|s| {
                if !self.sides[1 - s].is_empty() {
                    return None;
                }
                self.sides[s].iter().position(|f| f.belly.is_some()).map(|i| (s, i))
            });
            let Some((s, i)) = found else { return };
            let (ts, prey) = self.sides[s][i].belly.take().unwrap();
            let n = self.label(s, &self.sides[s][i]);
            self.free(n, ts, *prey);
        }
    }

    /// Bonne étoile: it gains the stats once per ⭐ ally on its board (itself included), for
    /// this fight.
    fn lucky_star(&mut self) {
        for s in 0..2 {
            let stars = self.sides[s].iter().filter(|f| f.mult > 1).count() as i32;
            let mut gifts = Vec::new();
            for (i, f) in self.sides[s].iter().enumerate() {
                for k in self.kws(f) {
                    if let Keyword::LuckyStar { atk, hp } = *k {
                        gifts.push((i, atk * f.mult * stars, hp * f.mult * stars));
                    }
                }
            }
            for (i, a, h) in gifts {
                if stars == 0 {
                    let n = self.label(s, &self.sides[s][i]);
                    say!(self.log, "    [b]Bonne étoile[/b] : {n} : aucune unité ⭐ sur le terrain");
                    continue;
                }
                let g = &mut self.sides[s][i];
                g.atk += a;
                g.hp += h;
                g.max_hp += h;
                if self.log.is_some() {
                    let n = self.label(s, &self.sides[s][i]);
                    let plural = if stars > 1 { "s" } else { "" };
                    say!(self.log, "    [b]Bonne étoile[/b] : {n} : {} ({stars} unité{plural} ⭐ sur le terrain)", crate::data::bonus(a, h, 0));
                }
            }
        }
    }

    /// Lancée, Acharnement, Persévérance and Déchaînement: stats for this fight, per fight of
    /// the player's streak.
    fn streak_powers(&mut self) {
        for s in 0..2 {
            let Perks { wins, losses, .. } = self.perks[s];
            // Streak steps reached by the wins (3rd, 6th…), for Lancée by steps.
            let steps = self.data.rules.arena.streak_steps.iter().filter(|&&t| wins >= t as i32).count() as i32;
            let mut gains = Vec::new();
            for (i, f) in self.sides[s].iter().enumerate() {
                for k in self.kws(f) {
                    // (name, stats, max, times counted, streak length shown, kind of streak)
                    let (name, atk, hp, def, max, times, n, what) = match k.scaled(f.mult) {
                        Keyword::Rush { atk, hp, def, max, steps: false } => ("Lancée", atk, hp, def, max, wins, wins, "victoire"),
                        Keyword::Rush { atk, hp, def, max, steps: true } => ("Lancée", atk, hp, def, max, steps, wins, "victoire"),
                        Keyword::Spite { atk, hp, def, max } => ("Acharnement", atk, hp, def, max, losses, losses, "défaite"),
                        Keyword::Persist { atk, hp, def, max } => {
                            let what = if wins >= losses { "victoire" } else { "défaite" };
                            let n = wins.max(losses);
                            ("Persévérance", atk, hp, def, max, n, n, what)
                        }
                        _ => continue,
                    };
                    let times = times.clamp(0, max);
                    gains.push((i, name, atk * times, hp * times, def * times, n, what));
                }
            }
            // Déchaînement: the best one on the board, to every ally.
            let unleash = self.sides[s]
                .iter()
                .enumerate()
                .flat_map(|(i, f)| {
                    self.kws(f).iter().filter_map(move |k| match k.scaled(f.mult) {
                        Keyword::Unleash { atk, hp, max } => Some((i, atk, hp, max)),
                        _ => None,
                    })
                })
                .max_by_key(|&(_, atk, hp, _)| atk + hp);
            if let Some((i, atk, hp, max)) = unleash {
                let times = losses.clamp(0, max);
                if times > 0 {
                    let (a, h) = (atk * times, hp * times);
                    for g in self.sides[s].iter_mut() {
                        g.atk += a;
                        g.hp += h;
                        g.max_hp += h;
                    }
                    let who = self.label(s, &self.sides[s][i]);
                    let plural = if losses > 1 { "s" } else { "" };
                    say!(self.log, "    [b]Déchaînement[/b] : {who} : toute l'armée gagne {} pour ce combat ({losses} défaite{plural} d'affilée)", crate::data::bonus(a, h, 0));
                }
            }
            for (i, name, a, h, d, n, what) in gains {
                if (a, h, d) == (0, 0, 0) {
                    continue;
                }
                let g = &mut self.sides[s][i];
                g.atk += a;
                g.hp += h;
                g.max_hp += h;
                g.def += d;
                let who = self.label(s, &self.sides[s][i]);
                let plural = if n > 1 { "s" } else { "" };
                say!(self.log, "    [b]{name}[/b] : {who} gagne {} pour ce combat ({n} {what}{plural} d'affilée)", crate::data::bonus(a, h, d));
            }
        }
    }

    /// Souffle de vie and Corps du monde: stats for this fight, all computed from the line-up as
    /// it stands, then applied at once. Souffle de vie is remembered (kept if both survive).
    fn fortify(&mut self) {
        for s in 0..2 {
            let n = self.sides[s].len();
            let mut gifts: Vec<(usize, &'static str, usize, i32, i32, i32, i32)> = Vec::new();
            for i in 0..n {
                let f = &self.sides[s][i];
                for k in self.kws(f) {
                    match k.scaled(f.mult) {
                        Keyword::Vitality { hp, all: true, .. } => {
                            gifts.extend((0..n).map(|j| (i, "Corps du monde", j, 0, hp, 0, 0)));
                        }
                        Keyword::Vitality { hp, all: false, keep } if i > 0 => {
                            gifts.push((i, "Souffle de vie", i - 1, 0, hp, 0, keep.unwrap_or(hp)))
                        }
                        _ => {}
                    }
                }
            }
            let mut lines: Vec<(usize, &'static str, Vec<usize>, (i32, i32, i32))> = Vec::new();
            for (from, power, to, a, h, d, keep) in gifts {
                if power == "Souffle de vie" {
                    let bond = (self.sides[s][from].slot, self.sides[s][to].slot, keep);
                    self.bonds[s].push(bond);
                }
                let g = &mut self.sides[s][to];
                g.atk += a;
                g.hp += h;
                g.max_hp += h;
                g.def += d;
                match lines.iter_mut().find(|l| l.0 == from && l.1 == power) {
                    Some(l) => l.2.push(to),
                    None => lines.push((from, power, vec![to], (a, h, d))),
                }
            }
            if self.log.is_some() {
                for (from, power, to, (a, h, d)) in lines {
                    let n = self.label(s, &self.sides[s][from]);
                    let who: Vec<String> = to.iter().map(|&j| self.label(s, &self.sides[s][j])).collect();
                    let who = if power == "Corps du monde" { "toute l'armée".to_string() } else { who.join(" et ") };
                    say!(self.log, "    [b]{power}[/b] : {n} → {who} : {} pour ce combat", crate::data::bonus(a, h, d));
                }
            }
        }
    }

    /// Small archetype synergies: every ally gains the stats for this fight.
    fn rally(&mut self) {
        for s in 0..2 {
            let (a, h, d) = self.perks[s].rally;
            if (a, h, d) == (0, 0, 0) || self.sides[s].is_empty() {
                continue;
            }
            for f in &mut self.sides[s] {
                f.atk += a;
                f.hp += h;
                f.max_hp += h;
                f.def += d;
            }
            let mut names = Vec::new();
            if d != 0 {
                names.push("Rempart");
            }
            if a != 0 {
                names.push("Cri de guerre");
            }
            if h != 0 {
                names.push("Vitalité");
            }
            say!(self.log, "    [b]{}[/b] : toute l'armée de {} gagne {} pour ce combat", names.join(", "), self.names[s], crate::data::bonus(a, h, d));
        }
        // The secret one, on its own line.
        for s in 0..2 {
            let (a, h) = self.perks[s].stars;
            if (a, h) == (0, 0) || self.sides[s].is_empty() {
                continue;
            }
            for f in &mut self.sides[s] {
                f.atk += a;
                f.hp += h;
                f.max_hp += h;
            }
            say!(self.log, "    [b]Les astres sont propices[/b] : toute l'armée de {} gagne {} pour ce combat", self.names[s], crate::data::bonus(a, h, 0));
        }
    }

    /// Each Petrify unit cancels the enemy's next attack (two for a ⭐ unit).
    fn petrify(&mut self) {
        for s in 0..2 {
            for i in 0..self.sides[s].len() {
                let f = &self.sides[s][i];
                if self.kws(f).contains(&Keyword::Petrify) {
                    let n = f.mult;
                    self.petrified[1 - s] += n;
                    if self.log.is_some() {
                        let what = if n > 1 { format!("ses {n} prochaines attaques") } else { "sa prochaine attaque".to_string() };
                        let caster = self.label(s, f);
                        say!(self.log, "    [b]Pétrification[/b] : {caster} → {} : {what} annulée{}", self.names[1 - s], if n > 1 { "s" } else { "" });
                    }
                }
            }
        }
    }

    /// Emprise: every enemy loses ATK at the start of the fight, never below 1.
    fn grip(&mut self) {
        let mut changed = false;
        for s in 0..2 {
            let amount = self.perks[s].grip;
            if amount <= 0 || self.sides[1 - s].is_empty() {
                continue;
            }
            // Never below 1⚔: Emprise weakens, it doesn't disarm (Gel still can).
            for e in &mut self.sides[1 - s] {
                e.atk -= amount.min((e.atk - 1).max(0));
            }
            changed = true;
            say!(self.log, "    [b]Emprise[/b] : chaque unité de {} perd {amount}⚔ (sans descendre sous 1⚔)", self.names[1 - s]);
        }
        if changed {
            self.phalanx();
        }
    }

    /// Coin flip with chance `p` for side `s`; with Fortune, a failure is flipped again once.
    /// Returns the outcome and whether Fortune was used.
    fn flip(&self, s: usize, p: f64, rng: &mut GameRng) -> (bool, bool) {
        if rng.gen_bool(p) {
            (true, false)
        } else if self.perks[s].fortune {
            (rng.gen_bool(p), true)
        } else {
            (false, false)
        }
    }

    /// Gel before an attack: the target `ti` loses `amount` ATK for the fight.
    fn chill(&mut self, s: usize, i: usize, ti: usize, amount: i32) {
        let ts = 1 - s;
        let lost = amount.min(self.sides[ts][ti].atk.max(0));
        if lost > 0 {
            self.sides[ts][ti].atk -= lost;
            if self.log.is_some() {
                let (n, tn) = (self.label(s, &self.sides[s][i]), self.label(ts, &self.sides[ts][ti]));
                say!(self.log, "    [b]Gel[/b] : {n} → {tn} perd {lost}⚔");
            }
        }
    }

    /// Forge before an attack: the living ally with the most PV (not the attacker; the leftmost
    /// on a tie) gains the stats for the fight.
    fn forge(&mut self, s: usize, i: usize, atk: i32, hp: i32, def: i32) {
        let mut best: Option<usize> = None;
        for j in (0..self.sides[s].len()).filter(|&j| j != i && self.sides[s][j].hp > 0) {
            if best.map_or(true, |b| self.sides[s][j].hp > self.sides[s][b].hp) {
                best = Some(j);
            }
        }
        let Some(j) = best else { return };
        let g = &mut self.sides[s][j];
        g.atk += atk;
        g.hp += hp;
        g.max_hp += hp;
        g.def += def;
        if self.log.is_some() {
            let n = self.label(s, &self.sides[s][i]);
            let t = self.label(s, &self.sides[s][j]);
            say!(self.log, "    [b]Forge[/b] : {n} → {t} : {}", crate::data::bonus(atk, hp, def));
        }
    }

    /// Hydromel: heals the living ally with the lowest PV among the wounded ones (the attacker
    /// included) by the damage dealt, up to its max PV.
    fn lifelink(&mut self, s: usize, attacker: &F, dealt: i32, power: &str, rng: &mut GameRng) {
        let wounded: Vec<usize> = (0..self.sides[s].len())
            .filter(|&j| {
                let f = &self.sides[s][j];
                f.hp > 0 && f.hp < f.max_hp
            })
            .collect();
        let Some(low) = wounded.iter().map(|&j| self.sides[s][j].hp).min() else { return };
        let lowest: Vec<usize> = wounded.into_iter().filter(|&j| self.sides[s][j].hp == low).collect();
        let j = *lowest.choose(rng).unwrap();
        let f = &mut self.sides[s][j];
        let healed = dealt.min(f.max_hp - f.hp);
        f.hp += healed;
        if self.log.is_some() {
            let (an, tn) = (self.label(s, attacker), self.label(s, &self.sides[s][j]));
            let hp = self.sides[s][j].hp;
            say!(self.log, "    [b]{power}[/b] : {an} soigne {tn} de {healed}❤, reste {hp}❤");
        }
    }

    /// Chaos on attack: `dmg` to a random living unit of either side (not itself), ignoring DEF.
    fn chaos(&mut self, s: usize, attacker: &F, dmg: i32, rng: &mut GameRng) {
        let mut targets = Vec::new();
        for ts in 0..2 {
            for (ti, f) in self.sides[ts].iter().enumerate() {
                if f.hp > 0 && !(ts == s && f.slot == attacker.slot) {
                    targets.push((ts, ti));
                }
            }
        }
        let Some(&first) = targets.choose(rng) else { return };
        let retry = first.0 == s && self.perks[s].fortune;
        let (ts, ti) = if retry { *targets.choose(rng).unwrap() } else { first };
        let note = if retry && self.log.is_some() {
            format!("tombe sur {}, retente (Fortune) → ", self.label(first.0, &self.sides[first.0][first.1]))
        } else {
            String::new()
        };
        self.sides[ts][ti].hp -= dmg;
        if self.log.is_some() {
            let (an, tn) = (self.label(s, attacker), self.label(ts, &self.sides[ts][ti]));
            let plural = if dmg > 1 { "s" } else { "" };
            let after = Self::after(self.sides[ts][ti].hp);
            say!(self.log, "    [b]Chaos[/b] : {an} → {note}{tn} : [b]{dmg} dégât{plural}[/b] (ignore la DÉF), {after}");
        }
    }

    /// Raise on attack: 50 % chance (75 % for a ⭐ unit) to bring back a random dead ally with
    /// 1 PV, at its original place in the line.
    /// Momification never brings back another Embaumeur (or any Raise unit), so two of them
    /// can't keep reviving each other.
    fn raise(&mut self, s: usize, caster: &F, rng: &mut GameRng) {
        let eligible: Vec<usize> = (0..self.graveyard[s].len())
            .filter(|&k| !self.kws(&self.graveyard[s][k]).contains(&Keyword::Raise))
            .collect();
        if eligible.is_empty() {
            return;
        }
        let chance = if caster.mult > 1 { 0.75 } else { 0.5 };
        let cn = self.label(s, caster);
        let (ok, retried) = self.flip(s, chance, rng);
        let fortune = if retried { " (Fortune : retenté)" } else { "" };
        if !ok {
            say!(self.log, "    [b]Momification[/b] : {cn} échoue{fortune}");
            return;
        }
        let k = *eligible.choose(rng).unwrap();
        let mut back = self.graveyard[s].remove(k);
        back.hp = 1;
        back.attacked = true;
        let at = self.sides[s].iter().position(|f| f.slot > back.slot).unwrap_or(self.sides[s].len());
        let n = self.label(s, &back);
        self.sides[s].insert(at, back);
        say!(self.log, "    [b]Momification[/b] : {cn} ramène {n} avec 1❤{fortune}");
    }

    /// Résurrection: the unit at `i` comes back with 1 PV, with every ally already dead in this
    /// fight (at its original place, waiting for the next pass to attack) and every ally falling
    /// at the same time.
    fn resurrect(&mut self, s: usize, i: usize) {
        let caster = &mut self.sides[s][i];
        caster.hp = 1;
        caster.rebirths_left -= 1;
        let slot = caster.slot;
        self.rebirths[s][slot] += 1;
        let mut back = Vec::new();
        for j in 0..self.sides[s].len() {
            if j != i && self.sides[s][j].hp <= 0 && !self.sides[s][j].destroyed {
                self.sides[s][j].hp = 1;
                back.push(self.label(s, &self.sides[s][j]));
            }
        }
        for mut f in std::mem::take(&mut self.graveyard[s]) {
            f.hp = 1;
            f.attacked = true;
            back.push(self.label(s, &f));
            let at = self.sides[s].iter().position(|g| g.slot > f.slot).unwrap_or(self.sides[s].len());
            self.sides[s].insert(at, f);
        }
        if self.log.is_some() {
            let n = self.label(s, self.sides[s].iter().find(|f| f.slot == slot).unwrap());
            let others = if back.is_empty() { String::new() } else { format!(" et ramène {}", back.join(", ")) };
            say!(self.log, "    [b]Résurrection[/b] : {n} renaît{others} avec 1❤");
        }
    }

    /// Héritage, on each death: the ally standing at `next` (right of the dead unit) gets its
    /// current ATK (already doubled on a ⭐ unit).
    fn legacy(&mut self, s: usize, dead: &F, next: usize) {
        if !self.kws(dead).contains(&Keyword::Legacy) {
            return;
        }
        if let Some(n) = self.sides[s].get(next) {
            let next_name = self.label(s, n);
            let gift = dead.atk.max(0);
            if gift == 0 {
                return;
            }
            self.sides[s][next].atk += gift;
            say!(self.log, "    [b]Héritage[/b] : {next_name} reçoit +{gift}⚔");
        }
    }

    /// Éternel retour returns the side still has: the synergy's one, plus those of its units
    /// with the power (on the field or dead in this fight; ⭐ ones count double).
    fn returns_left(&self, s: usize) -> i32 {
        let units: i32 = self.sides[s]
            .iter()
            .chain(&self.graveyard[s])
            .filter(|f| self.kws(f).contains(&Keyword::Recurrence))
            .map(|f| f.mult)
            .sum();
        self.perks[s].recurrence as i32 + units - self.recurred[s]
    }

    /// Can the unit at `i` come back if it falls now (Renaissance, Résurrection, Éternel retour)?
    fn comes_back(&self, s: usize, i: usize) -> bool {
        let f = &self.sides[s][i];
        !f.destroyed
            && ((f.rebirth && !f.silenced)
                || (f.rebirths_left > 0 && self.kws(f).contains(&Keyword::Resurrect))
                || self.returns_left(s) > 0)
    }

    fn resolve_deaths(&mut self, s: usize, rng: &mut GameRng) {
        let mut i = 0;
        while i < self.sides[s].len() {
            if self.sides[s][i].hp > 0 {
                i += 1;
                continue;
            }
            // Dévoration: the prey comes out of a falling eater first.
            if let Some((ts, prey)) = self.sides[s][i].belly.take() {
                let n = self.label(s, &self.sides[s][i]);
                let at = self.free(n, ts, *prey);
                if ts == s && at <= i {
                    i += 1;
                }
            }
            let mut dead = self.sides[s][i].clone();
            let n = self.label(s, &dead);
            let slot = dead.slot;
            // Néant: gone for this fight, none of its powers triggers.
            if dead.destroyed {
                self.sides[s].remove(i);
                self.destroyed[s][slot] = true;
                self.ally_died(s, Some(slot), rng);
                continue;
            }
            let kws = self.kws(&dead);
            // Powers of each death, even one it comes back from.
            for k in kws {
                match k.scaled(dead.mult) {
                    Keyword::Ashes { favors } => {
                        self.ashes[s] += favors;
                        say!(self.log, "    [b]Cendres[/b] : {n} rapporte +{favors}🙏 à {}", self.names[s]);
                    }
                    Keyword::Feast => self.feast(s, &dead, rng),
                    _ => {}
                }
            }
            if dead.rebirths_left > 0 && kws.contains(&Keyword::Resurrect) {
                // It and the allies falling at the same time are back: each fall counts as an
                // ally death (allies dead earlier already counted when they fell).
                let fallen = self.sides[s].iter().filter(|f| f.hp <= 0 && !f.destroyed).count();
                self.resurrect(s, i);
                for _ in 0..fallen {
                    self.ally_died(s, None, rng);
                }
                // Units came back on both sides of i: check the whole line again.
                i = 0;
                continue;
            }
            if dead.rebirth && !dead.silenced {
                let f = &mut self.sides[s][i];
                f.hp = 1;
                f.rebirth = false;
                self.rebirths[s][slot] += 1;
                say!(self.log, "    [b]Renaissance[/b] : {n} renaît");
                self.legacy(s, &dead, i + 1);
                self.ally_died(s, Some(slot), rng);
                i += 1;
                continue;
            }
            if self.returns_left(s) > 0 {
                self.recurred[s] += 1;
                self.sides[s][i].hp = 1;
                say!(self.log, "    [b]Éternel retour[/b] : {n} revient avec 1❤");
                self.legacy(s, &dead, i + 1);
                self.ally_died(s, Some(slot), rng);
                i += 1;
                continue;
            }
            self.sides[s].remove(i);
            for k in kws {
                if let Keyword::Offering { deaths, essence } = *k {
                    if dead.quest_done {
                        continue;
                    }
                    let step = dead.mult as u32;
                    dead.deaths += step;
                    self.deaths[s][slot] += step;
                    let done = dead.deaths.min(deaths);
                    if dead.deaths >= deaths {
                        dead.quest_done = true;
                        self.essence[s] += essence;
                        say!(self.log, "    [b]Offrande[/b] : {n} accomplit sa quête ({done}/{deaths} morts) et soigne {essence}✨ à {}", self.names[s]);
                    } else {
                        say!(self.log, "    [b]Offrande[/b] : {n} : {done}/{deaths} morts");
                    }
                }
            }
            self.graveyard[s].push(dead.clone());
            // The unit that was behind the dead one now stands at index i.
            self.legacy(s, &dead, i);
            self.ally_died(s, Some(slot), rng);
        }
    }

    /// Festin: Renaissance to random living allies that haven't got it (two for a ⭐ unit).
    fn feast(&mut self, s: usize, dead: &F, rng: &mut GameRng) {
        let n = self.label(s, dead);
        for k in 0..dead.mult {
            let open: Vec<usize> = (0..self.sides[s].len())
                .filter(|&j| {
                    let f = &self.sides[s][j];
                    f.hp > 0 && f.slot != dead.slot && !f.rebirth && !f.silenced && !f.destroyed
                })
                .collect();
            let Some(&j) = open.choose(rng) else {
                if k == 0 {
                    say!(self.log, "    [b]Festin[/b] : {n} : aucun allié à qui offrir Renaissance");
                }
                return;
            };
            self.sides[s][j].rebirth = true;
            let tn = self.label(s, &self.sides[s][j]);
            say!(self.log, "    [b]Festin[/b] : {n} offre Renaissance à {tn}");
        }
    }

    /// An ally of side `s` just died (`except` is its slot): Danse macabre, Gardien, Profanation.
    fn ally_died(&mut self, s: usize, except: Option<usize>, rng: &mut GameRng) {
        self.macabre(s, except, rng);
        let mut gains = Vec::new();
        for (j, f) in self.sides[s].iter().enumerate() {
            if f.hp <= 0 || Some(f.slot) == except {
                continue;
            }
            for k in self.kws(f) {
                match k.scaled(f.mult) {
                    Keyword::Warden { hp } => gains.push((j, "Gardien", 0, 0, hp)),
                    Keyword::Desecrate { atk, def } => gains.push((j, "Profanation", atk, def, 0)),
                    _ => {}
                }
            }
        }
        for (j, name, a, d, h) in gains {
            let g = &mut self.sides[s][j];
            g.atk += a;
            g.def += d;
            g.hp += h;
            g.max_hp += h;
            let n = self.label(s, &self.sides[s][j]);
            say!(self.log, "    [b]{name}[/b] : {n} gagne {}", crate::data::bonus(a, h, d));
        }
    }

    /// Danse macabre: an ally just died, a random other living ally gains ATK for the fight.
    fn macabre(&mut self, s: usize, except: Option<usize>, rng: &mut GameRng) {
        let atk = self.perks[s].macabre;
        if atk <= 0 {
            return;
        }
        let alive: Vec<usize> = (0..self.sides[s].len())
            .filter(|&j| self.sides[s][j].hp > 0 && Some(self.sides[s][j].slot) != except)
            .collect();
        let Some(&j) = alive.choose(rng) else { return };
        self.sides[s][j].atk += atk;
        let n = self.label(s, &self.sides[s][j]);
        say!(self.log, "    [b]Danse macabre[/b] : {n} gagne {atk:+}⚔");
    }

    /// Sève / Cœur de chêne and Coup de chance / Fortune, after an attack: the attacker at `i`, if
    /// still alive, heals and grows for the fight.
    fn after_attack(&mut self, s: usize, i: usize, rng: &mut GameRng) {
        if self.sides[s][i].hp <= 0 {
            return;
        }
        let Perks { sap_heal, sap_atk, luck, .. } = self.perks[s];
        if sap_heal > 0 || sap_atk > 0 {
            let f = &mut self.sides[s][i];
            let healed = sap_heal.min(f.max_hp - f.hp).max(0);
            f.hp += healed;
            f.atk += sap_atk;
            if self.log.is_some() && (healed > 0 || sap_atk > 0) {
                let n = self.label(s, &self.sides[s][i]);
                let name = if sap_atk > 0 { "Cœur de chêne" } else { "Sève" };
                let mut what = Vec::new();
                if healed > 0 {
                    what.push(format!("se soigne de {healed}❤ (reste {}❤)", self.sides[s][i].hp));
                }
                if sap_atk > 0 {
                    what.push(format!("gagne {sap_atk:+}⚔"));
                }
                say!(self.log, "    [b]{name}[/b] : {n} {}", what.join(" et "));
            }
        }
        if luck > 0 && (luck >= 100 || rng.gen_bool(luck as f64 / 100.0)) {
            let name = if luck >= 100 { "Fortune" } else { "Coup de chance" };
            let f = &mut self.sides[s][i];
            let stat = match rng.gen_range(0..3u64) {
                0 => {
                    f.atk += 1;
                    "+1⚔"
                }
                1 => {
                    f.hp += 1;
                    f.max_hp += 1;
                    "+1❤"
                }
                _ => {
                    f.def += 1;
                    "+1🛡"
                }
            };
            let n = self.label(s, &self.sides[s][i]);
            say!(self.log, "    [b]{name}[/b] : {n} gagne {stat}");
        }
    }

    fn combat(&mut self, rng: &mut GameRng) -> Outcome {
        let (na, nb) = (self.sides[0].len(), self.sides[1].len());
        let mut turn = if na != nb { (nb > na) as usize } else { rng.gen_bool(0.5) as usize };
        if self.log.is_some() && na > 0 && nb > 0 {
            let why = if na != nb { "plus d'unités" } else { "tirage au sort" };
            say!(self.log, "    [b]{}[/b] attaque en premier ({why})", self.names[turn]);
        }
        for _ in 0..self.data.rules.max_fight_steps {
            if self.sides[0].is_empty() || self.sides[1].is_empty() {
                break;
            }
            // An empty line opens each turn (a {hr} in the forum post, a blank line elsewhere).
            say!(self.log, "");
            let s = turn;
            turn = 1 - s;
            // The leftmost unit that hasn't attacked yet; once all have, start again.
            let i = match self.sides[s].iter().position(|f| !f.attacked) {
                Some(i) => i,
                None => {
                    self.sides[s].iter_mut().for_each(|f| f.attacked = false);
                    0
                }
            };
            self.sides[s][i].attacked = true;
            if self.petrified[s] > 0 {
                self.petrified[s] -= 1;
                let n = self.label(s, &self.sides[s][i]);
                say!(self.log, "    [b]Pétrification[/b] : {n} est pétrifié, attaque annulée");
                continue;
            }
            let kws = self.kws(&self.sides[s][i]);
            // The attacker and its random target strike each other at the same time.
            // Provocation: the target must be one of the taunting enemies, if any.
            let taunters: Vec<usize> = (0..self.sides[1 - s].len())
                .filter(|&j| self.kws(&self.sides[1 - s][j]).contains(&Keyword::Taunt))
                .collect();
            let t = match taunters.choose(rng) {
                Some(&j) => j,
                // A u64 range draws the same numbers on 32-bit targets (WebAssembly), where a
                // usize range would consume a u32 instead.
                None => rng.gen_range(0..self.sides[1 - s].len() as u64) as usize,
            };
            let taunted = if taunters.is_empty() { "" } else { " (provocation)" };
            // Powers before the blow: Gel on the target, Forge, Remède.
            let m = self.sides[s][i].mult;
            for k in kws {
                match k.scaled(m) {
                    Keyword::Chill { amount } => self.chill(s, i, t, amount),
                    Keyword::Forge { atk, hp, def } => self.forge(s, i, atk, hp, def),
                    Keyword::Mend { hp } => {
                        let me = self.sides[s][i].clone();
                        self.lifelink(s, &me, hp, "Remède", rng);
                    }
                    _ => {}
                }
            }
            // Démesure: the ATK doubles or halves for the rest of the fight.
            if kws.contains(&Keyword::Hubris) {
                let (heads, retried) = self.flip(s, 0.5, rng);
                let old = self.sides[s][i].atk;
                let new = if heads { old * 2 } else { (old + 1).div_euclid(2) };
                self.sides[s][i].atk = new;
                if self.log.is_some() {
                    let an = self.label(s, &self.sides[s][i]);
                    let flip = match (heads, retried) {
                        (true, false) => "pile",
                        (true, true) => "face, retenté (Fortune) : pile",
                        (false, true) => "face, retenté (Fortune) : face",
                        (false, false) => "face",
                    };
                    let what = if heads { "doublée" } else { "divisée par deux" };
                    say!(self.log, "    [b]Démesure[/b] : {an} : {flip}, ATQ {what} ({old} → {new}⚔)");
                }
            }
            self.phalanx();
            let (att, mut tgt) = (self.sides[s][i].clone(), self.sides[1 - s][t].clone());
            let power = att.atk;
            let mut dealt = self.blow(power, &tgt);
            // Senet: heads, the damage becomes favors, as long as the fight's cap isn't reached.
            let mut gain = 0;
            let senet = kws.iter().find_map(|k| match *k {
                Keyword::Senet { max } => Some(max * att.mult),
                _ => None,
            });
            if let Some(cap) = senet.filter(|&cap| self.favors[s] < cap) {
                let (heads, retried) = self.flip(s, 0.5, rng);
                if heads {
                    gain = dealt.min(cap - self.favors[s]);
                    self.favors[s] += gain;
                    dealt -= gain;
                }
                if self.log.is_some() {
                    let an = self.label(s, &att);
                    let what = match (heads, retried) {
                        (true, false) => "pile",
                        (true, true) => "face, retenté (Fortune) : pile",
                        (false, true) => "face, retenté (Fortune) : face",
                        (false, false) => "face",
                    };
                    say!(self.log, "    [b]Senet[/b] : {an} : {what}");
                }
            }
            self.sides[1 - s][t].hp -= dealt;
            let taken = self.blow(tgt.atk, &att);
            self.sides[s][i].hp -= taken;
            if self.log.is_some() {
                let (an, tn) = (self.label(s, &att), self.label(1 - s, &tgt));
                let hp = self.sides[1 - s][t].hp;
                let hit = if gain > 0 { self.senet_text(power, &tgt, hp, gain) } else { self.hit_text(power, &tgt, hp) };
                let back = self.hit_text(tgt.atk, &att, self.sides[s][i].hp);
                let stats = |f: &F| format!("{}/{}/{}", f.atk, f.hp, f.def);
                say!(self.log, "    [b]{an} {}[/b] attaque [i]{tn} {}[/i]{taunted} : {hit}", stats(&att), stats(&tgt));
                say!(self.log, "    [i]{tn}[/i] riposte : {back}");
            }
            // Regard de pierre lands with the blow: the target's powers are gone, Représailles,
            // Néant and Châtiment included.
            if kws.contains(&Keyword::Silence) && !tgt.silenced && !self.data.units[tgt.id].keywords.is_empty() {
                self.sides[1 - s][t].silenced = true;
                tgt.silenced = true;
                let (an, tn) = (self.label(s, &att), self.label(1 - s, &tgt));
                say!(self.log, "    [b]Regard de pierre[/b] : {an} → {tn} perd tous ses pouvoirs");
            }
            // Units killed by the blows: Néant destroys them, Châtiment kills their killer.
            let tgt_fell = self.sides[1 - s][t].hp <= 0 && tgt.hp > 0;
            let att_fell = self.sides[s][i].hp <= 0 && att.hp > 0;
            for (ks, ki, killer, vs, vi, fell) in [(s, i, &att, 1 - s, t, tgt_fell), (1 - s, t, &tgt, s, i, att_fell)] {
                if !fell {
                    continue;
                }
                let kk = self.kws(killer);
                if kk.contains(&Keyword::Annihilate) && !self.sides[vs][vi].destroyed {
                    self.sides[vs][vi].destroyed = true;
                    let (kn, vn) = (self.label(ks, killer), self.label(vs, &self.sides[vs][vi]));
                    say!(self.log, "    [b]Néant[/b] : {kn} anéantit {vn}");
                }
                if kk.contains(&Keyword::Vengeance) && self.sides[ks][ki].hp > 0 {
                    self.sides[ks][ki].hp = 0;
                    let kn = self.label(ks, killer);
                    say!(self.log, "    [b]Châtiment[/b] : {kn} a tué, sa vengeance est accomplie : [b]mort[/b]");
                }
            }
            // Têtes repoussantes: a unit wounded by a blow and still standing grows.
            for (rs, ri, who, hurt) in [(1 - s, t, &tgt, dealt), (s, i, &att, taken)] {
                if hurt <= 0 || self.sides[rs][ri].hp <= 0 {
                    continue;
                }
                for k in self.kws(who) {
                    if let Keyword::Regrow { atk } = *k {
                        let gain = atk * who.mult;
                        self.sides[rs][ri].atk += gain;
                        let n = self.label(rs, who);
                        say!(self.log, "    [b]Têtes repoussantes[/b] : {n} gagne {gain:+}⚔");
                    }
                }
            }
            // Représailles: a target still on the field (alive, or about to come back) sends
            // the damage it took back to the attacker, ignoring DEF.
            for k in self.kws(&tgt) {
                if *k == Keyword::Thorns && dealt > 0 && (self.sides[1 - s][t].hp > 0 || self.comes_back(1 - s, t)) {
                    let dmg = dealt;
                    self.sides[s][i].hp -= dmg;
                    if self.log.is_some() {
                        let (an, tn) = (self.label(s, &att), self.label(1 - s, &tgt));
                        let plural = if dmg > 1 { "s" } else { "" };
                        let left = Self::after(self.sides[s][i].hp);
                        say!(self.log, "    [b]Représailles[/b] : {tn} → {an} : [b]{dmg} dégât{plural}[/b] (ignore la DÉF), {left}");
                    }
                }
                // Effroi: the attacker loses ATK for the rest of the fight.
                if let Keyword::Dread { atk } = *k {
                    let lost = (atk * tgt.mult).min(self.sides[s][i].atk.max(0));
                    if lost > 0 {
                        self.sides[s][i].atk -= lost;
                        let (an, tn) = (self.label(s, &att), self.label(1 - s, &tgt));
                        say!(self.log, "    [b]Effroi[/b] : {tn} → {an} perd {lost}⚔");
                    }
                }
            }
            // On-attack effects.
            for k in kws {
                match *k {
                    Keyword::Steal { amount } => {
                        let taken = (amount * att.mult).min(self.sides[1 - s][t].atk.max(0));
                        if taken > 0 {
                            self.sides[1 - s][t].atk -= taken;
                            self.sides[s][i].atk += taken;
                            let (an, tn) = (self.label(s, &att), self.label(1 - s, &tgt));
                            say!(self.log, "    [b]Fascination[/b] : {an} prend {taken}⚔ à {tn}");
                        }
                    }
                    Keyword::Chaos { dmg } => self.chaos(s, &att, dmg * att.mult, rng),
                    Keyword::StreakChaos { max } => {
                        let dmg = self.perks[s].wins.clamp(0, max) * att.mult;
                        if dmg > 0 {
                            self.chaos(s, &att, dmg, rng);
                        }
                    }
                    Keyword::Lifelink => self.lifelink(s, &att, dealt, "Hydromel", rng),
                    _ => {}
                }
            }
            self.after_attack(s, i, rng);
            // Last, as it can shift positions on the attacker's side.
            if kws.contains(&Keyword::Raise) {
                self.raise(s, &att, rng);
            }
            self.resolve_deaths(0, rng);
            self.resolve_deaths(1, rng);
            self.release_check();
            self.phalanx();
        }
        match (self.sides[0].is_empty(), self.sides[1].is_empty()) {
            (false, true) => Outcome::WinA,
            (true, false) => Outcome::WinB,
            _ => Outcome::Draw,
        }
    }
}
