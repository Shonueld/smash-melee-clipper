//! Minimal streaming reader for Slippi `.slp` replays.
//!
//! Only the events this app needs are decoded: game start (characters, stage,
//! names), pre-frame physical buttons, post-frame percent/stocks, bookends and
//! game end. The reader keeps a byte offset so it can be polled repeatedly while
//! Slippi Dolphin is still writing the file.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Serialize;

/// First frame of every game.
pub const FIRST_FRAME: i32 = -123;
/// Offset of the first byte of the `raw` event stream.
const RAW_START: u64 = 15;

const EV_PAYLOADS: u8 = 0x35;
const EV_GAME_START: u8 = 0x36;
const EV_PRE_FRAME: u8 = 0x37;
const EV_POST_FRAME: u8 = 0x38;
const EV_GAME_END: u8 = 0x39;
const EV_BOOKEND: u8 = 0x3C;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerInfo {
    pub port: u8,
    pub character_id: u8,
    pub costume: u8,
    /// 0 human, 1 cpu
    pub player_type: u8,
    pub start_stocks: u8,
    pub display_name: String,
    pub connect_code: String,
    pub nametag: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameStart {
    pub version: [u8; 4],
    pub stage_id: u16,
    pub players: Vec<PlayerInfo>,
    pub is_online: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerFrame {
    pub buttons: u16,
    pub percent: f32,
    pub stocks: u8,
    /// Post-frame action state id (hitstun, grabbed, dying...), for combo detection.
    pub action: u16,
    /// Move id of the last attack this player landed (post-frame), for combo filters.
    pub last_attack: u8,
    /// Frames since the current action started (post-frame, 0 on old replays).
    pub action_counter: f32,
    pub present: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Frame {
    pub players: [PlayerFrame; 4],
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEnd {
    pub method: u8,
    pub lras_initiator: i8,
}

pub struct SlpReader {
    pub path: PathBuf,
    offset: u64,
    raw_end: Option<u64>,
    sizes: [u16; 256],
    have_sizes: bool,
    pub start: Option<GameStart>,
    /// Indexed by `frame - FIRST_FRAME`.
    pub frames: Vec<Frame>,
    /// Highest frame number that will not be rolled back anymore.
    pub finalized: i32,
    pub latest: i32,
    pub end: Option<GameEnd>,
    pub has_bookends: bool,
}

fn be_u16(b: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([b[o], b[o + 1]])
}
fn be_i32(b: &[u8], o: usize) -> i32 {
    i32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn be_u32(b: &[u8], o: usize) -> u32 {
    be_i32(b, o) as u32
}
fn be_f32(b: &[u8], o: usize) -> f32 {
    f32::from_bits(be_u32(b, o))
}

/// Decodes a null-terminated Shift JIS string and folds full-width ASCII.
fn shift_jis(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
    let (s, _, _) = encoding_rs::SHIFT_JIS.decode(&bytes[..end]);
    s.chars()
        .map(|c| match c as u32 {
            0xFF01..=0xFF5E => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            0x3000 => ' ',
            _ => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

fn nametag(bytes: &[u8]) -> String {
    // char16[8], shift-jis, full width
    let mut out = Vec::new();
    for pair in bytes.chunks(2) {
        if pair.len() < 2 || (pair[0] == 0 && pair[1] == 0) {
            break;
        }
        if pair[0] == 0 {
            out.push(pair[1]);
        } else {
            out.extend_from_slice(pair);
        }
    }
    shift_jis(&out)
}

impl SlpReader {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            offset: RAW_START,
            raw_end: None,
            sizes: [0; 256],
            have_sizes: false,
            start: None,
            frames: Vec::new(),
            finalized: FIRST_FRAME - 1,
            latest: FIRST_FRAME - 1,
            end: None,
            has_bookends: false,
        }
    }

    /// Reads a complete replay in one go.
    pub fn read_all(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let mut r = Self::new(path);
        r.poll()?;
        if r.start.is_none() {
            anyhow::bail!("not a Slippi replay");
        }
        r.finalized = r.latest;
        Ok(r)
    }

    pub fn is_done(&self) -> bool {
        self.end.is_some() || self.raw_end.map_or(false, |e| self.offset >= e)
    }

    pub fn last_frame(&self) -> i32 {
        self.latest
    }

    pub fn frame(&self, f: i32) -> Option<&Frame> {
        let i = f - FIRST_FRAME;
        if i < 0 {
            return None;
        }
        self.frames.get(i as usize)
    }

    /// Reads any bytes appended since the last call. Returns true when new
    /// events were parsed.
    pub fn poll(&mut self) -> anyhow::Result<bool> {
        if self.end.is_some() {
            return Ok(false);
        }
        let mut file = File::open(&self.path)?;
        let len = file.metadata()?.len();
        if self.raw_end.is_none() {
            let mut head = [0u8; 15];
            if len >= 15 {
                file.read_exact(&mut head)?;
                if &head[0..2] != b"{U" || &head[3..6] != b"raw" {
                    anyhow::bail!("not a Slippi replay");
                }
                let raw_len = u32::from_be_bytes([head[11], head[12], head[13], head[14]]) as u64;
                if raw_len > 0 {
                    self.raw_end = Some(RAW_START + raw_len);
                }
            } else {
                return Ok(false);
            }
        }
        let limit = self.raw_end.unwrap_or(len).min(len);
        if limit <= self.offset {
            return Ok(false);
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut buf = vec![0u8; (limit - self.offset) as usize];
        file.read_exact(&mut buf)?;

        let mut pos = 0usize;
        let mut parsed = false;
        while pos < buf.len() {
            let code = buf[pos];
            if !self.have_sizes {
                if code != EV_PAYLOADS || pos + 2 > buf.len() {
                    break;
                }
                let size = buf[pos + 1] as usize; // includes the size byte itself
                if pos + 1 + size > buf.len() {
                    break;
                }
                let mut i = pos + 2;
                while i + 3 <= pos + 1 + size {
                    self.sizes[buf[i] as usize] = be_u16(&buf, i + 1);
                    i += 3;
                }
                self.have_sizes = true;
                pos += 1 + size;
                parsed = true;
                continue;
            }
            let size = self.sizes[code as usize] as usize;
            if size == 0 && code != 0x10 {
                // Unknown event: we cannot continue safely.
                anyhow::bail!("unknown event 0x{code:02x} in {}", self.path.display());
            }
            let size = if code == 0x10 { 516 } else { size };
            if pos + 1 + size > buf.len() {
                break; // partial event, wait for more bytes
            }
            let p = &buf[pos..pos + 1 + size];
            self.handle(code, p);
            pos += 1 + size;
            parsed = true;
            if code == EV_GAME_END {
                // Anything after this is the metadata element, not events.
                self.raw_end = Some(self.offset + pos as u64);
                break;
            }
        }
        self.offset += pos as u64;
        Ok(parsed)
    }

    fn ensure_frame(&mut self, f: i32) -> Option<&mut Frame> {
        let i = f - FIRST_FRAME;
        if i < 0 || i > 60 * 60 * 60 {
            return None;
        }
        let i = i as usize;
        if self.frames.len() <= i {
            self.frames.resize(i + 1, Frame::default());
        }
        Some(&mut self.frames[i])
    }

    fn handle(&mut self, code: u8, p: &[u8]) {
        match code {
            EV_GAME_START => self.start = Some(parse_game_start(p)),
            EV_PRE_FRAME if p.len() > 0x32 => {
                let f = be_i32(p, 1);
                let idx = p[5] as usize;
                let follower = p[6] != 0;
                if idx < 4 && !follower {
                    let buttons = be_u16(p, 0x31);
                    if let Some(fr) = self.ensure_frame(f) {
                        fr.players[idx].buttons = buttons;
                        fr.players[idx].present = true;
                    }
                }
                if f > self.latest {
                    self.latest = f;
                }
                if !self.has_bookends {
                    // Older replays: assume everything before the latest frame is final.
                    self.finalized = self.latest - 1;
                }
            }
            EV_POST_FRAME if p.len() > 0x21 => {
                let f = be_i32(p, 1);
                let idx = p[5] as usize;
                let follower = p[6] != 0;
                if idx < 4 && !follower {
                    let percent = be_f32(p, 0x16);
                    let stocks = p[0x21];
                    let action = be_u16(p, 8);
                    if let Some(fr) = self.ensure_frame(f) {
                        fr.players[idx].percent = percent;
                        fr.players[idx].stocks = stocks;
                        fr.players[idx].action = action;
                        fr.players[idx].last_attack = p[0x1e];
                        if p.len() >= 0x26 {
                            fr.players[idx].action_counter = be_f32(p, 0x22);
                        }
                    }
                }
            }
            EV_BOOKEND if p.len() >= 9 => {
                self.has_bookends = true;
                let latest_final = be_i32(p, 5);
                let f = be_i32(p, 1);
                // Pre-3.7 replays put 0 here; treat as non-rollback.
                self.finalized = if latest_final == 0 && f != 0 { f } else { latest_final.min(f) };
            }
            EV_GAME_END if p.len() >= 2 => {
                self.end = Some(GameEnd {
                    method: p[1],
                    lras_initiator: if p.len() > 2 { p[2] as i8 } else { -1 },
                });
                self.finalized = self.latest;
            }
            _ => {}
        }
    }
}

fn parse_game_start(p: &[u8]) -> GameStart {
    let get = |o: usize| p.get(o).copied().unwrap_or(0);
    let info = 0x5;
    let version = [get(1), get(2), get(3), get(4)];
    let stage_id = if p.len() > info + 0xF { be_u16(p, info + 0xE) } else { 0 };
    let mut players = Vec::new();
    for i in 0..4usize {
        let base = info + 0x60 + 0x24 * i;
        let player_type = get(base + 1);
        if player_type == 3 || p.len() <= base + 3 {
            continue;
        }
        let slice = |o: usize, n: usize| -> &[u8] {
            if p.len() >= o + n {
                &p[o..o + n]
            } else {
                &[]
            }
        };
        players.push(PlayerInfo {
            port: i as u8 + 1,
            character_id: get(base),
            player_type,
            start_stocks: get(base + 2),
            costume: get(base + 3),
            nametag: nametag(slice(0x161 + 0x10 * i, 16)),
            display_name: shift_jis(slice(0x1A5 + 0x1F * i, 0x1F)),
            connect_code: shift_jis(slice(0x221 + 0xA * i, 0xA)),
        });
    }
    let is_online = get(0x1A4) == 0x8;
    GameStart { version, stage_id, players, is_online }
}

pub fn character_name(id: u8) -> &'static str {
    const NAMES: [&str; 26] = [
        "Captain Falcon", "Donkey Kong", "Fox", "Mr. Game & Watch", "Kirby", "Bowser", "Link",
        "Luigi", "Mario", "Marth", "Mewtwo", "Ness", "Peach", "Pikachu", "Ice Climbers",
        "Jigglypuff", "Samus", "Yoshi", "Zelda", "Sheik", "Falco", "Young Link", "Dr. Mario",
        "Roy", "Pichu", "Ganondorf",
    ];
    NAMES.get(id as usize).copied().unwrap_or("Unknown")
}

pub fn stage_name(id: u16) -> &'static str {
    match id {
        2 => "Fountain of Dreams",
        3 => "Pokémon Stadium",
        4 => "Princess Peach's Castle",
        5 => "Kongo Jungle",
        6 => "Brinstar",
        7 => "Corneria",
        8 => "Yoshi's Story",
        9 => "Onett",
        10 => "Mute City",
        11 => "Rainbow Cruise",
        12 => "Jungle Japes",
        13 => "Great Bay",
        14 => "Hyrule Temple",
        15 => "Brinstar Depths",
        16 => "Yoshi's Island",
        17 => "Green Greens",
        18 => "Fourside",
        19 => "Mushroom Kingdom I",
        20 => "Mushroom Kingdom II",
        22 => "Venom",
        23 => "Poké Floats",
        24 => "Big Blue",
        25 => "Icicle Mountain",
        27 => "Flat Zone",
        28 => "Dream Land N64",
        29 => "Yoshi's Island N64",
        30 => "Kongo Jungle N64",
        31 => "Battlefield",
        32 => "Final Destination",
        _ => "Unknown stage",
    }
}

#[cfg(test)]
pub mod tests_support {
    use super::*;

    /// Builds a tiny synthetic replay: payload sizes, game start, N frames of
    /// pre/post updates and bookends, optional game end.
    pub fn synth(frames: i32, buttons_at: impl Fn(i32) -> u16, end: bool) -> Vec<u8> {
        let pre = 0x40u16;
        let post = 0x50u16;
        let gs = 0x2F8u16;
        let mut raw = vec![EV_PAYLOADS, 1 + 3 * 5];
        for (c, s) in [(EV_GAME_START, gs), (EV_PRE_FRAME, pre), (EV_POST_FRAME, post), (EV_GAME_END, 6u16), (EV_BOOKEND, 8u16)] {
            raw.push(c);
            raw.extend_from_slice(&s.to_be_bytes());
        }
        let mut g = vec![0u8; gs as usize + 1];
        g[0] = EV_GAME_START;
        g[1..5].copy_from_slice(&[3, 18, 0, 0]);
        g[5 + 0xE..5 + 0x10].copy_from_slice(&31u16.to_be_bytes());
        for i in 0..4 {
            let base = 5 + 0x60 + 0x24 * i;
            g[base] = if i == 0 { 2 } else { 20 };
            g[base + 1] = if i < 2 { 0 } else { 3 };
            g[base + 2] = 4;
        }
        raw.extend_from_slice(&g);
        for f in FIRST_FRAME..FIRST_FRAME + frames {
            for port in 0..2u8 {
                let mut e = vec![0u8; pre as usize + 1];
                e[0] = EV_PRE_FRAME;
                e[1..5].copy_from_slice(&f.to_be_bytes());
                e[5] = port;
                let b = if port == 0 { buttons_at(f) } else { 0 };
                e[0x31..0x33].copy_from_slice(&b.to_be_bytes());
                raw.extend_from_slice(&e);
                let mut e = vec![0u8; post as usize + 1];
                e[0] = EV_POST_FRAME;
                e[1..5].copy_from_slice(&f.to_be_bytes());
                e[5] = port;
                e[0x16..0x1A].copy_from_slice(&(f.max(0) as f32 / 10.0).to_bits().to_be_bytes());
                e[0x21] = 4;
                raw.extend_from_slice(&e);
            }
            let mut e = vec![0u8; 9];
            e[0] = EV_BOOKEND;
            e[1..5].copy_from_slice(&f.to_be_bytes());
            e[5..9].copy_from_slice(&f.to_be_bytes());
            raw.extend_from_slice(&e);
        }
        if end {
            raw.extend_from_slice(&[EV_GAME_END, 2, 0xFF, 0, 1, 0xFF, 0xFF]);
        }
        let mut out = b"{U\x03raw[$U#l".to_vec();
        out.extend_from_slice(&(if end { raw.len() as u32 } else { 0 }).to_be_bytes());
        out.extend_from_slice(&raw);
        if end {
            out.extend_from_slice(b"U\x08metadata{}}");
        }
        out
    }

    #[test]
    fn parses_complete_file() {
        let dir = std::env::temp_dir().join(format!("slp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("g.slp");
        std::fs::write(&path, synth(300, |_| 0, true)).unwrap();
        let r = SlpReader::read_all(&path).unwrap();
        let s = r.start.as_ref().unwrap();
        assert_eq!(s.stage_id, 31);
        assert_eq!(s.players.len(), 2);
        assert_eq!(character_name(s.players[0].character_id), "Fox");
        assert_eq!(r.last_frame(), FIRST_FRAME + 299);
        assert!(r.end.is_some());
    }

    #[test]
    fn follows_growing_file() {
        let dir = std::env::temp_dir().join(format!("slp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("live.slp");
        let full = synth(200, |_| 0, false);
        std::fs::write(&path, &full[..full.len() / 2 + 7]).unwrap();
        let mut r = SlpReader::new(&path);
        r.poll().unwrap();
        let mid = r.last_frame();
        assert!(mid > FIRST_FRAME && mid < FIRST_FRAME + 199);
        std::fs::write(&path, &full).unwrap();
        r.poll().unwrap();
        assert_eq!(r.last_frame(), FIRST_FRAME + 199);
        assert!(r.end.is_none());
    }
}

/// Parses real replays from a folder given in `SLP_SAMPLES` (skipped otherwise).
#[cfg(test)]
mod real_files {
    use super::*;

    #[test]
    fn parses_sample_replays() {
        let Ok(dir) = std::env::var("SLP_SAMPLES") else { return };
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.extension().map_or(true, |x| x != "slp") {
                continue;
            }
            match SlpReader::read_all(&p) {
                Ok(r) => {
                    let s = r.start.as_ref().unwrap();
                    let names: Vec<_> = s.players.iter().map(|p| format!("{}({}{})", character_name(p.character_id), p.display_name, p.connect_code)).collect();
                    println!("{:40} v{:?} {} {:?} frames={} end={:?}", p.file_name().unwrap().to_string_lossy(), &s.version[..3], stage_name(s.stage_id), names, r.last_frame(), r.end.as_ref().map(|e| e.method));
                    // Simulate a live file growing in chunks: must reach the same result.
                    let bytes = std::fs::read(&p).unwrap();
                    let tmp = std::env::temp_dir().join(format!("grow-{}.slp", uuid::Uuid::new_v4()));
                    let mut live = SlpReader::new(&tmp);
                    let mut cut = 0;
                    while cut < bytes.len() {
                        cut = (cut + 7919).min(bytes.len());
                        std::fs::write(&tmp, &bytes[..cut]).unwrap();
                        live.poll().unwrap();
                    }
                    assert_eq!(live.last_frame(), r.last_frame(), "{}", p.display());
                    n += 1;
                }
                Err(e) => println!("{:40} ERROR {e}", p.file_name().unwrap().to_string_lossy()),
            }
        }
        assert!(n > 0);
    }
}
