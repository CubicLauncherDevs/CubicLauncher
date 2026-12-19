pub type Rgba = [u8; 4];

struct EyeCell {
    rows: &'static [usize],
    u: usize,
    v: usize,
}

const EYE_CELLS: [EyeCell; 8] = [
    EyeCell {
        rows: &[6],
        u: 4,
        v: 7,
    },
    EyeCell {
        rows: &[5],
        u: 4,
        v: 5,
    },
    EyeCell {
        rows: &[4],
        u: 4,
        v: 3,
    },
    EyeCell {
        rows: &[3],
        u: 4,
        v: 1,
    },
    EyeCell {
        rows: &[5, 6],
        u: 24,
        v: 6,
    },
    EyeCell {
        rows: &[4, 5],
        u: 24,
        v: 3,
    },
    EyeCell {
        rows: &[3, 4],
        u: 28,
        v: 6,
    },
    EyeCell {
        rows: &[2, 3],
        u: 28,
        v: 3,
    },
];

const COLUMNS: [usize; 4] = [1, 2, 5, 6];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveEyes {
    pub rows: Vec<usize>,
    pub drawn: Vec<Vec<Rgba>>,
    pub lids: Vec<Rgba>,
}

pub fn read_eye_copy(rgba: &[u8], width: u32, height: u32) -> Option<LiveEyes> {
    if width != 64 || (height != 64 && height != 32) {
        return None;
    }
    let at = |u: usize, v: usize| -> Rgba {
        let i = (v * width as usize + u) * 4;
        [
            rgba.get(i).copied().unwrap_or(0),
            rgba.get(i + 1).copied().unwrap_or(0),
            rgba.get(i + 2).copied().unwrap_or(0),
            rgba.get(i + 3).copied().unwrap_or(0),
        ]
    };
    let same = |a: Rgba, b: Rgba| a[0] == b[0] && a[1] == b[1] && a[2] == b[2];
    for cell in &EYE_CELLS {
        let lids: Vec<Rgba> = (0..COLUMNS.len())
            .map(|i| at(cell.u + i, cell.v - 1))
            .collect();
        let mut drawn = Vec::with_capacity(cell.rows.len());
        let mut whole = lids.iter().all(|lid| lid[3] >= 128);
        for (j, row) in cell.rows.iter().enumerate() {
            let mut drawn_row = Vec::with_capacity(COLUMNS.len());
            for (i, column) in COLUMNS.iter().enumerate() {
                let copy = at(cell.u + i, cell.v + j);
                let face = at(8 + *column, 8 + *row);
                if copy[3] < 128 || !same(copy, face) {
                    whole = false;
                }
                drawn_row.push(copy);
            }
            drawn.push(drawn_row);
        }
        if whole {
            return Some(LiveEyes {
                rows: cell.rows.to_vec(),
                drawn,
                lids,
            });
        }
    }
    None
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EyesPose {
    pub look: f32,
    pub lid: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyePatch {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub colour: Rgba,
}

pub fn eye_patches_of(eyes: &LiveEyes, pose: EyesPose) -> Vec<EyePatch> {
    let aside = pose.look.clamp(-1.0, 1.0);
    let mut patches = Vec::with_capacity(eyes.rows.len() * 4 + COLUMNS.len());
    for (j, row) in eyes.rows.iter().enumerate() {
        let drawn = &eyes.drawn[j];
        let white1 = drawn[0];
        let iris2 = drawn[1];
        let iris5 = drawn[2];
        let white6 = drawn[3];
        let y = *row as f32;
        patches.push(EyePatch {
            x: 1.0,
            y,
            w: 2.0,
            h: 1.0,
            colour: white1,
        });
        patches.push(EyePatch {
            x: 2.0 + aside.min(0.0),
            y,
            w: 1.0,
            h: 1.0,
            colour: iris2,
        });
        patches.push(EyePatch {
            x: 5.0,
            y,
            w: 2.0,
            h: 1.0,
            colour: white6,
        });
        patches.push(EyePatch {
            x: 5.0 + aside.max(0.0),
            y,
            w: 1.0,
            h: 1.0,
            colour: iris5,
        });
    }
    let shut = pose.lid.clamp(0.0, 1.0) * eyes.rows.len() as f32;
    if shut > 0.0 {
        for (i, column) in COLUMNS.iter().enumerate() {
            patches.push(EyePatch {
                x: *column as f32,
                y: eyes.rows[0] as f32,
                w: 1.0,
                h: shut,
                colour: eyes.lids[i],
            });
        }
    }
    patches
}

pub const EYE_STEPS: u32 = 8;
pub const EYES_AT_REST: EyesPose = EyesPose {
    look: 0.0,
    lid: 0.0,
};

const BLINK_GO: f32 = 100.0;
const BLINK_STAY: f32 = 60.0;
const BLINK_BACK: f32 = 150.0;
const BLINK_AGAIN: f32 = 130.0;
const GLANCE_GO: f32 = 220.0;
const GLANCE_STAY: f32 = 1100.0;
const GLANCE_ACROSS: f32 = 320.0;
const GLANCE_BACK: f32 = 260.0;
const GLANCE_LID: f32 = 0.3;
pub const EYE_GAP_LEAST: f32 = 2200.0;
pub const EYE_GAP_MORE: f32 = 3600.0;

fn eased(k: f32) -> f32 {
    if k < 0.5 {
        2.0 * k * k
    } else {
        let t = -2.0 * k + 2.0;
        1.0 - t * t / 2.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeKey {
    pub at: f32,
    pub look: f32,
    pub lid: f32,
}

pub struct EyesRng {
    state: u64,
}

impl EyesRng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    pub fn next_f32(&mut self) -> f32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        ((x >> 11) as f64 / (1u64 << 53) as f64) as f32
    }
}

fn push_key(keys: &mut Vec<EyeKey>, after: f32, look: f32, lid: f32) {
    let at = keys.last().map(|key| key.at).unwrap_or(0.0) + after;
    keys.push(EyeKey { at, look, lid });
}

fn push_blink(keys: &mut Vec<EyeKey>) {
    push_key(keys, BLINK_GO, 0.0, 1.0);
    push_key(keys, BLINK_STAY, 0.0, 1.0);
    push_key(keys, BLINK_BACK, 0.0, 0.0);
}

pub fn move_of(rows: usize, mut random: impl FnMut() -> f32) -> Vec<EyeKey> {
    let mut keys = vec![EyeKey {
        at: 0.0,
        look: EYES_AT_REST.look,
        lid: EYES_AT_REST.lid,
    }];
    let roll = random();
    if roll < 0.5 {
        push_blink(&mut keys);
    } else if roll < 0.62 {
        push_blink(&mut keys);
        push_key(&mut keys, BLINK_AGAIN, 0.0, 0.0);
        push_blink(&mut keys);
    } else {
        let side = if random() < 0.5 { -1.0 } else { 1.0 };
        let lid = GLANCE_LID / rows.max(1) as f32;
        push_key(&mut keys, GLANCE_GO, side, lid);
        push_key(&mut keys, GLANCE_STAY * (0.8 + random() * 0.5), side, lid);
        if random() < 0.4 {
            push_key(&mut keys, GLANCE_ACROSS, -side, lid);
            push_key(&mut keys, GLANCE_STAY * (0.6 + random() * 0.4), -side, lid);
        }
        push_key(&mut keys, GLANCE_BACK, 0.0, 0.0);
    }
    keys
}

pub fn pose_at(keys: &[EyeKey], time: f32) -> EyesPose {
    for pair in keys.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if time >= b.at {
            continue;
        }
        let span = b.at - a.at;
        let k = if span > 0.0 {
            eased((time - a.at) / span)
        } else {
            1.0
        };
        return EyesPose {
            look: a.look + (b.look - a.look) * k,
            lid: a.lid + (b.lid - a.lid) * k,
        };
    }
    let last = keys.last().copied().unwrap_or(EyeKey {
        at: 0.0,
        look: 0.0,
        lid: 0.0,
    });
    EyesPose {
        look: last.look,
        lid: last.lid,
    }
}

fn js_round(value: f32) -> i32 {
    (value + 0.5).floor() as i32
}

pub fn pose_key_of(pose: EyesPose, rows: usize) -> String {
    format!(
        "{} {}",
        js_round(pose.look * EYE_STEPS as f32),
        js_round(pose.lid * rows as f32 * EYE_STEPS as f32)
    )
}
