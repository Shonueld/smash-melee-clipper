//! Clip buttons and combo finding.
//!
//! - `ComboDetector` spots the clip button combo in the replay's inputs.
//! - `punishes_by` finds combos and conversions. Its rules follow slippi-js
//!   (https://github.com/project-slippi/slippi-js, LGPL-3.0-or-later), so the
//!   results match what Slippi's own stats show.
//! - `ComboFilter` mirrors Project Clippi's filters from slp-realtime (MIT).
//!
//! See THIRD-PARTY-NOTICES.md.

use serde::{Deserialize, Serialize};

use crate::slp::{GameStart, SlpReader, FIRST_FRAME};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trigger {
    /// Frame the combo was first pressed (start of the hold).
    pub press_frame: i32,
    /// Frame the hold requirement was met.
    pub fire_frame: i32,
    pub port: u8,
}

/// Tracks a held combo per port across incremental polls.
#[derive(Debug, Clone)]
pub struct ComboDetector {
    pub mask: u16,
    pub hold: u32,
    /// Ports (0-3) to listen to.
    pub ports: [bool; 4],
    next_frame: i32,
    held: [u32; 4],
    armed: [bool; 4],
}

impl ComboDetector {
    pub fn new(mask: u16, hold: u32, ports: [bool; 4]) -> Self {
        Self {
            mask,
            hold: hold.max(1),
            ports,
            next_frame: FIRST_FRAME,
            held: [0; 4],
            armed: [true; 4],
        }
    }

    /// Scans finalized frames that have not been looked at yet.
    pub fn scan(&mut self, r: &SlpReader) -> Vec<Trigger> {
        let mut out = Vec::new();
        if self.mask == 0 {
            return out;
        }
        let upto = r.finalized.min(r.latest);
        while self.next_frame <= upto {
            let f = self.next_frame;
            if let Some(fr) = r.frame(f) {
                for p in 0..4 {
                    if !self.ports[p] || !fr.players[p].present {
                        continue;
                    }
                    let down = fr.players[p].buttons & self.mask == self.mask;
                    if down {
                        self.held[p] += 1;
                        if self.armed[p] && self.held[p] >= self.hold {
                            self.armed[p] = false;
                            out.push(Trigger {
                                press_frame: f + 1 - self.hold as i32,
                                fire_frame: f,
                                port: p as u8,
                            });
                        }
                    } else {
                        self.held[p] = 0;
                        self.armed[p] = true;
                    }
                }
            }
            self.next_frame += 1;
        }
        out
    }
}

/// Which ports belong to the user: the one matching `code` if given and
/// present, else every human port.
pub fn listening_ports(r: &SlpReader, code: &str) -> [bool; 4] {
    let mut ports = [false; 4];
    let Some(start) = &r.start else { return ports };
    let codes = crate::settings::codes(code);
    if !codes.is_empty() {
        for p in &start.players {
            if codes.contains(&p.connect_code.to_uppercase()) {
                ports[(p.port - 1) as usize] = true;
            }
        }
        if ports.iter().any(|&x| x) {
            return ports;
        }
    }
    for p in &start.players {
        if p.player_type == 0 {
            ports[(p.port - 1) as usize] = true;
        }
    }
    ports
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::buttons::*;
    use crate::slp::tests_support::synth;

    fn reader(bytes: Vec<u8>) -> SlpReader {
        let dir = std::env::temp_dir().join(format!("combo-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("g.slp");
        std::fs::write(&path, bytes).unwrap();
        SlpReader::read_all(&path).unwrap()
    }

    #[test]
    fn fires_once_per_hold() {
        let mask = DPAD_DOWN | L;
        let r = reader(synth(600, |f| if (100..160).contains(&f) || (300..305).contains(&f) { mask | A } else { 0 }, true));
        let mut d = ComboDetector::new(mask, 20, [true, false, false, false]);
        let t = d.scan(&r);
        assert_eq!(t.len(), 1, "short tap must not fire, long hold fires once");
        assert_eq!(t[0].press_frame, 100);
        assert_eq!(t[0].fire_frame, 119);
    }

    #[test]
    fn ignores_partial_combo_and_other_ports() {
        let r = reader(synth(400, |f| if f > 0 { DPAD_DOWN } else { 0 }, true));
        let mut d = ComboDetector::new(DPAD_DOWN | L, 5, [true, true, false, false]);
        assert!(d.scan(&r).is_empty());
        let mut d = ComboDetector::new(DPAD_DOWN, 5, [false, true, false, false]);
        assert!(d.scan(&r).is_empty());
    }

    #[test]
    fn listens_to_humans_by_default() {
        let r = reader(synth(10, |_| 0, true));
        assert_eq!(listening_ports(&r, ""), [true, true, false, false]);
    }
}

// ---------- "clip my last combo" ----------
//
// Same rules as slippi-js's ComboComputer (used by Project Clippi): a combo
// (or string) starts when the opponent is put in hitstun or grabbed, and
// ends when they lose a stock or have been out of stun/tech/down for 45 frames.

mod state {
    pub fn damaged(a: u16) -> bool {
        (0x4b..=0x5b).contains(&a) || a == 0x26 || a == 0xb9 || a == 0xc1
    }
    pub fn grabbed(a: u16) -> bool {
        (0xdf..=0xe8).contains(&a)
    }
    pub fn command_grabbed(a: u16) -> bool {
        ((0x10a..=0x130).contains(&a) || (0x147..=0x152).contains(&a)) && a != 0x125
    }
    pub fn teching(a: u16) -> bool {
        (0xc7..=0xcc).contains(&a)
    }
    pub fn down(a: u16) -> bool {
        (0xb7..=0xc6).contains(&a)
    }
    pub fn dying(a: u16) -> bool {
        a <= 0x0a
    }
    /// slippi-js isInControl: standing/walking/running, crouching, a ground attack, or grabbing.
    pub fn in_control(a: u16) -> bool {
        (0x0e..=0x18).contains(&a) || (0x27..=0x29).contains(&a) || (a > 0x2c && a <= 0x40) || a == 0xd4
    }
}

/// slippi-js has two ways of grouping hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PunishKind {
    /// Ends 45 frames after the opponent leaves hitstun (and isn't teching or
    /// knocked down). A true combo or tight string.
    Combo,
    /// Ends 45 frames after the opponent is back on the ground in control. Covers
    /// the whole punish: juggles, edgeguards, tech chases.
    Conversion,
}

const COMBO_RESET_FRAMES: i32 = 45;

#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    /// slippi-js move id (lastAttackLanded).
    pub id: u8,
    pub damage: f32,
    /// Frame it first hit.
    pub frame: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Combo {
    /// Port index (0-3) of the player who landed it.
    pub attacker: usize,
    /// Port index (0-3) of the player who was hit.
    pub victim: usize,
    pub start_frame: i32,
    /// Frame the combo ended (stock lost, or the reset timer ran out).
    pub end_frame: i32,
    /// Moves that hit (a multi-hit move like a drill counts once).
    pub moves: Vec<Move>,
    pub start_percent: f32,
    pub end_percent: f32,
    pub did_kill: bool,
}

/// Every combo/string `attacker` (port index) landed on any other player.
#[cfg(test)]
pub fn combos_by(r: &SlpReader, attacker: usize) -> Vec<Combo> {
    punishes_by(r, attacker, PunishKind::Combo)
}

/// Combos or conversions landed by `attacker`, ported from slippi-js's
/// ComboComputer and ConversionComputer.
pub fn punishes_by(r: &SlpReader, attacker: usize, kind: PunishKind) -> Vec<Combo> {
    let mut out = Vec::new();
    let last = r.last_frame();
    for victim in 0..4 {
        if victim == attacker {
            continue;
        }
        let mut cur: Option<Combo> = None;
        let mut reset = 0;
        let mut prev: Option<crate::slp::PlayerFrame> = None;
        let mut prev_att: Option<crate::slp::PlayerFrame> = None;
        // Attacker's action when the last hit landed; cleared once they do something else.
        let mut last_hit_action: Option<u16> = None;
        let mut f = FIRST_FRAME;
        while f <= last {
            let Some(fr) = r.frame(f) else {
                f += 1;
                continue;
            };
            let opp = fr.players[victim];
            if !opp.present || !fr.players[attacker].present {
                f += 1;
                continue;
            }
            let att = fr.players[attacker];
            // slippi-js also clears it when the attacker restarts the same move (e.g. two jabs).
            let restarted = prev_att.is_some_and(|p| att.action_counter < p.action_counter);
            if restarted || last_hit_action.is_some_and(|h| h != att.action) {
                last_hit_action = None;
            }
            let a = opp.action;
            let stunned = state::damaged(a) || state::grabbed(a) || state::command_grabbed(a);
            if stunned {
                let c = cur.get_or_insert_with(|| Combo {
                    attacker,
                    victim,
                    start_frame: f,
                    end_frame: f,
                    moves: Vec::new(),
                    start_percent: prev.map_or(0.0, |p| p.percent),
                    end_percent: 0.0,
                    did_kill: false,
                });
                let dmg = prev.map_or(0.0, |p| opp.percent - p.percent);
                if dmg > 0.0 {
                    if last_hit_action.is_none() || c.moves.is_empty() {
                        c.moves.push(Move { id: att.last_attack, damage: 0.0, frame: f });
                    }
                    if let Some(m) = c.moves.last_mut() {
                        m.damage += dmg;
                    }
                    last_hit_action = prev_att.map(|p| p.action);
                }
            }
            if let Some(c) = cur.as_mut() {
                let lost_stock = prev.is_some_and(|p| opp.stocks < p.stocks);
                match kind {
                    PunishKind::Combo => {
                        if stunned || state::teching(a) || state::down(a) || state::dying(a) {
                            reset = 0;
                        } else {
                            reset += 1;
                        }
                    }
                    PunishKind::Conversion => {
                        if stunned {
                            reset = 0;
                        }
                        if reset > 0 || state::in_control(a) {
                            reset += 1;
                        }
                    }
                }
                if lost_stock || reset > COMBO_RESET_FRAMES {
                    c.end_frame = f;
                    c.did_kill = lost_stock;
                    c.end_percent = prev.map_or(0.0, |p| p.percent);
                    out.push(cur.take().unwrap());
                    reset = 0;
                }
            }
            prev = Some(opp);
            prev_att = Some(att);
            f += 1;
        }
        if let Some(mut c) = cur {
            // Still going when the replay ended (e.g. the game-winning hit).
            c.end_frame = last;
            c.did_kill = true;
            c.end_percent = prev.map_or(0.0, |p| p.percent);
            out.push(c);
        }
    }
    out.sort_by_key(|c| c.start_frame);
    out
}

/// Project Clippi's combo filters (slp-realtime ComboFilter), all of them.
/// Defaults keep every combo slippi-js finds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ComboFilter {
    /// Ports (1-4) whose combos count.
    pub port_filter: Vec<u8>,
    /// Only combos by players with one of these names, tags or connect codes.
    pub name_tags: Vec<String>,
    /// Match names ignoring case and spaces vs underscores.
    pub fuzzy_name_tags: bool,
    /// Only combos by these characters (external ids). Empty = any.
    pub character_filter: Vec<u8>,
    pub min_combo_length: u32,
    pub min_combo_percent: f32,
    /// Minimum percent while playing a given character (the attacker's), overriding the one above.
    pub per_character_min_percent: Vec<CharacterPercent>,
    pub combo_must_kill: bool,
    pub exclude_cpus: bool,
    pub exclude_chain_grabs: bool,
    pub chain_grabbers: Vec<u8>,
    /// Share of up-throws/pummels that makes it a chain grab.
    pub chain_grab_threshold: f32,
    pub exclude_wobbles: bool,
    /// Pummels in a row that make it a wobble.
    pub wobble_threshold: u32,
    pub exclude_large_hits: bool,
    /// Share of the total damage one hit may do.
    pub large_hit_threshold: f32,
    pub one_vs_one_only: bool,
    /// Move ids the combo must contain, as a sequence.
    pub sequence: Vec<u8>,
    /// "include", "start", "end" or "exact".
    pub sequence_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CharacterPercent {
    pub character: u8,
    pub percent: f32,
}

impl Default for ComboFilter {
    fn default() -> Self {
        Self {
            port_filter: vec![1, 2, 3, 4],
            name_tags: Vec::new(),
            fuzzy_name_tags: true,
            character_filter: Vec::new(),
            min_combo_length: 1,
            min_combo_percent: 0.0,
            per_character_min_percent: Vec::new(),
            combo_must_kill: false,
            exclude_cpus: false,
            exclude_chain_grabs: false,
            // Marth, Peach, Pikachu, Dr. Mario.
            chain_grabbers: vec![9, 12, 13, 22],
            chain_grab_threshold: 0.8,
            exclude_wobbles: false,
            wobble_threshold: 8,
            exclude_large_hits: false,
            large_hit_threshold: 0.8,
            one_vs_one_only: false,
            sequence: Vec::new(),
            sequence_mode: "include".into(),
        }
    }
}

const MOVE_PUMMEL: u8 = 52;
const MOVE_UTHROW: u8 = 55;
const ICE_CLIMBERS: u8 = 14;

fn fuzzy(s: &str) -> String {
    s.split(' ').collect::<Vec<_>>().join("_").to_lowercase()
}

impl ComboFilter {
    /// Same criteria, in the same order, as slp-realtime's checkCombo.
    pub fn passes(&self, c: &Combo, start: &GameStart) -> bool {
        let player = |idx: usize| start.players.iter().find(|p| p.port as usize == idx + 1);
        let Some(att) = player(c.attacker) else { return false };
        // Port
        if !self.port_filter.contains(&att.port) {
            return false;
        }
        // Name tags / connect codes
        if !self.name_tags.is_empty() {
            let names: Vec<&str> = [att.display_name.as_str(), att.connect_code.as_str(), att.nametag.as_str()].into_iter().filter(|n| !n.is_empty()).collect();
            let hit = self.name_tags.iter().any(|tag| {
                names.iter().any(|n| if self.fuzzy_name_tags { fuzzy(n) == fuzzy(tag) || n.to_lowercase() == tag.to_lowercase() } else { n == tag })
            });
            if !hit {
                return false;
            }
        }
        // Character
        if !self.character_filter.is_empty() && !self.character_filter.contains(&att.character_id) {
            return false;
        }
        // Chain grabs
        if self.exclude_chain_grabs && self.chain_grabbers.contains(&att.character_id) && !c.moves.is_empty() {
            let grabs = c.moves.iter().filter(|m| m.id == MOVE_UTHROW || m.id == MOVE_PUMMEL).count();
            if grabs as f32 / c.moves.len() as f32 >= self.chain_grab_threshold {
                return false;
            }
        }
        // Wobbles
        if self.exclude_wobbles && att.character_id == ICE_CLIMBERS {
            let (mut run, mut most) = (0u32, 0u32);
            for m in &c.moves {
                if m.id == MOVE_PUMMEL { run += 1 } else { run = 0 }
                most = most.max(run);
            }
            if most > self.wobble_threshold {
                return false;
            }
        }
        // Length
        if (c.moves.len() as u32) < self.min_combo_length {
            return false;
        }
        // Percent (1v1 only)
        if start.players.len() == 2 {
            let min = self.per_character_min_percent.iter().find(|p| p.character == att.character_id).map_or(self.min_combo_percent, |p| p.percent);
            if min > 0.0 && c.end_percent - c.start_percent <= min {
                return false;
            }
        }
        // One big hit
        if self.exclude_large_hits {
            let total: f32 = c.moves.iter().map(|m| m.damage).sum();
            if total > 0.0 && c.moves.iter().any(|m| m.damage / total >= self.large_hit_threshold) {
                return false;
            }
        }
        // CPUs
        if self.exclude_cpus && start.players.iter().any(|p| p.player_type != 0) {
            return false;
        }
        if self.one_vs_one_only && start.players.len() != 2 {
            return false;
        }
        if self.combo_must_kill && !c.did_kill {
            return false;
        }
        // Move sequence
        if !self.sequence.is_empty() {
            let ids: Vec<u8> = c.moves.iter().map(|m| m.id).collect();
            let q = &self.sequence;
            if ids.len() < q.len() {
                return false;
            }
            let ok = match self.sequence_mode.as_str() {
                "start" => ids[..q.len()] == q[..],
                "end" => ids[ids.len() - q.len()..] == q[..],
                "exact" => ids == *q,
                _ => ids.windows(q.len()).any(|w| w == &q[..]),
            };
            if !ok {
                return false;
            }
        }
        true
    }
}

/// The clip range for the combo the player just did: among combos that pass
/// the filters and started before `press_frame`, the latest one of 2+ hits or
/// that took a stock (else the latest of any size), from a second before the
/// first hit until the stock loss (plus a moment for the explosion) or about a
/// second after it ends. None if nothing qualifies in the last `window` frames.
#[cfg(test)]
pub fn last_combo_range(r: &SlpReader, attacker: usize, press_frame: i32, window: i32, filter: &ComboFilter) -> Option<(i32, i32)> {
    last_punish_range(r, attacker, press_frame, window, filter, PunishKind::Combo)
}

/// Like `last_combo_range`, for either kind.
pub fn last_punish_range(r: &SlpReader, attacker: usize, press_frame: i32, window: i32, filter: &ComboFilter, kind: PunishKind) -> Option<(i32, i32)> {
    let start = r.start.as_ref()?;
    let all: Vec<Combo> = punishes_by(r, attacker, kind)
        .into_iter()
        .filter(|c| c.start_frame <= press_frame && !c.moves.is_empty() && filter.passes(c, start))
        .collect();
    let recent = |c: &&Combo| c.end_frame >= press_frame - window;
    let pick = all.iter().rev().filter(recent).find(|c| c.moves.len() >= 2 || c.did_kill).or_else(|| all.iter().rev().find(recent))?;
    let from = (pick.start_frame - 60).max(FIRST_FRAME);
    // The reset timer already adds 45 frames after the last stun; add a bit more.
    let to = if pick.did_kill { pick.end_frame + 45 } else { pick.end_frame + 15 };
    Some((from, to.min(r.last_frame())))
}

/// Auto mode: every combo (or conversion) by `attackers` that passes the
/// filters, as clip ranges.
pub fn auto_ranges(r: &SlpReader, attackers: &[usize], filter: &ComboFilter, kind: PunishKind) -> Vec<(i32, i32)> {
    let Some(start) = r.start.as_ref() else { return Vec::new() };
    let mut out: Vec<(i32, i32)> = attackers
        .iter()
        .flat_map(|&a| punishes_by(r, a, kind))
        .filter(|c| !c.moves.is_empty() && filter.passes(c, start))
        .map(|c| {
            let from = (c.start_frame - 60).max(FIRST_FRAME);
            let to = if c.did_kill { c.end_frame + 45 } else { c.end_frame + 15 };
            (from, to.min(r.last_frame()))
        })
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod combo_tests {
    use super::*;

    /// `SLP_FILE=x.slp cargo test print_auto -- --nocapture` lists what auto mode would clip.
    #[test]
    fn print_auto() {
        let Ok(path) = std::env::var("SLP_FILE") else { return };
        let r = SlpReader::read_all(&path).unwrap();
        let f = ComboFilter { min_combo_length: 3, ..Default::default() };
        for kind in [PunishKind::Combo, PunishKind::Conversion] {
            let ranges = auto_ranges(&r, &[0, 1], &f, kind);
            println!("{kind:?}: {} clips {:?}", ranges.len(), ranges);
        }
    }

    /// `SLP_FILE=x.slp cargo test print_combos -- --nocapture` lists combos, to
    /// compare against slippi-js's getStats().combos.
    #[test]
    fn print_combos() {
        let Ok(path) = std::env::var("SLP_FILE") else { return };
        let r = SlpReader::read_all(&path).unwrap();
        let mut all: Vec<Combo> = (0..4).flat_map(|a| combos_by(&r, a)).collect();
        all.sort_by_key(|c| c.start_frame);
        for c in all {
            println!("victim={} start={} end={} moves={} kill={}", c.victim, c.start_frame, c.end_frame, c.moves.len(), c.did_kill);
        }
        let mut conv: Vec<Combo> = (0..4).flat_map(|a| punishes_by(&r, a, PunishKind::Conversion)).collect();
        conv.sort_by_key(|c| c.start_frame);
        for c in conv {
            println!("conversion victim={} start={} end={} moves={} kill={}", c.victim, c.start_frame, c.end_frame, c.moves.len(), c.did_kill);
        }
        for a in 0..2 {
            for h in suggestions(&r, &[a]) {
                println!("suggest a={a} {} score={:.0} frames {}..{} peak {}", h.describe(), h.score(), h.start_frame, h.end_frame, h.peak_frame);
            }
            println!("best combo a={a} in 0..3000: {:?}", best_in_range(&r, 0, 3000, &[a], PunishKind::Combo).map(|h| h.describe()));
        }
        for a in 0..2 {
            println!("attacker {a}: last combo before end = {:?}", last_combo_range(&r, a, r.last_frame(), 1800, &ComboFilter::default()));
        }
        // Clippi's own defaults, for comparison.
        let clippi = ComboFilter {
            min_combo_percent: 60.0,
            per_character_min_percent: vec![CharacterPercent { character: 15, percent: 85.0 }],
            combo_must_kill: true,
            exclude_cpus: true,
            exclude_chain_grabs: true,
            exclude_wobbles: true,
            exclude_large_hits: true,
            one_vs_one_only: true,
            ..Default::default()
        };
        let start = r.start.as_ref().unwrap();
        let all: Vec<Combo> = (0..4).flat_map(|a| combos_by(&r, a)).collect();
        println!("clippi-default filter keeps {} of {}", all.iter().filter(|c| clippi.passes(c, start)).count(), all.len());
        for c in all.iter().filter(|c| clippi.passes(c, start)) {
            println!("  kept: attacker={} start={} moves={:?}", c.attacker, c.start_frame, c.moves.iter().map(|m| m.id).collect::<Vec<_>>());
        }
    }
}

/// What a clip shows, for its title, tags and thumbnail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Highlight {
    /// "combo" or "conversion".
    pub kind: String,
    /// Port indexes (0-3).
    pub attacker: usize,
    pub victim: usize,
    pub moves: usize,
    pub damage: f32,
    pub did_kill: bool,
    pub start_frame: i32,
    pub end_frame: i32,
    /// The last hit (the kill hit when it took a stock): the best still.
    pub peak_frame: i32,
}

impl Highlight {
    fn from(c: &Combo, kind: PunishKind) -> Self {
        Self {
            kind: match kind {
                PunishKind::Combo => "combo",
                PunishKind::Conversion => "conversion",
            }
            .into(),
            attacker: c.attacker,
            victim: c.victim,
            moves: c.moves.len(),
            damage: (c.end_percent - c.start_percent).max(0.0),
            did_kill: c.did_kill,
            start_frame: c.start_frame,
            end_frame: c.end_frame,
            peak_frame: c.moves.last().map_or(c.end_frame, |m| m.frame),
        }
    }

    /// How impressive it is, for ranking.
    pub fn score(&self) -> f32 {
        self.damage + if self.did_kill { 40.0 } else { 0.0 } + 4.0 * self.moves as f32
    }

    /// e.g. "4-hit combo, 62%, kill".
    pub fn describe(&self) -> String {
        let what = if self.kind == "conversion" { "punish" } else { "combo" };
        let mut s = if self.moves == 1 { format!("1-hit {what}") } else { format!("{}-hit {what}", self.moves) };
        s.push_str(&format!(", {}%", self.damage.round() as i32));
        if self.did_kill {
            s.push_str(", kill");
        }
        s
    }
}

/// The best combo (or conversion) by any of `attackers` that's mostly inside
/// `start`..`end`.
pub fn best_in_range(r: &SlpReader, start: i32, end: i32, attackers: &[usize], kind: PunishKind) -> Option<Highlight> {
    attackers
        .iter()
        .flat_map(|&a| punishes_by(r, a, kind))
        .filter(|c| !c.moves.is_empty())
        .filter(|c| {
            let first = c.moves[0].frame;
            let last = c.moves.last().unwrap().frame;
            first >= start - 30 && last <= end
        })
        .map(|c| Highlight::from(&c, kind))
        .max_by(|a, b| a.score().total_cmp(&b.score()))
}

/// Combos worth saving that nobody clipped: kills with a few hits, or big damage.
pub fn suggestions(r: &SlpReader, attackers: &[usize]) -> Vec<Highlight> {
    let mut out: Vec<Highlight> = attackers
        .iter()
        .flat_map(|&a| punishes_by(r, a, PunishKind::Conversion))
        .map(|c| Highlight::from(&c, PunishKind::Conversion))
        .filter(|h| (h.did_kill && h.moves >= 3) || h.damage >= 60.0 || (h.did_kill && h.damage >= 40.0))
        .collect();
    out.sort_by(|a, b| b.score().total_cmp(&a.score()));
    out.truncate(3);
    out
}
