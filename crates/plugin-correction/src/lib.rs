//! Corner correction plugin.
//!
//! The dependency-free geometry/frequency layer and the core candidate
//! scoring live here; the MNN channel and dictionary adapter build on top.

pub mod channel;
pub mod scoring;
pub mod translator;

pub mod geometry {
    use std::collections::HashMap;
    use std::sync::OnceLock;

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct KeyGeom {
        pub x: f32,
        pub y: f32,
    }

    pub const KEY_W: f32 = 0.0881;
    pub const KEY_H: f32 = 0.2195;
    pub const NEIGHBOR_RADIUS: f32 = 1.35;
    pub const ROW_PITCH: f32 = 0.2604;

    /// Measured key centers (a..z).
    pub const KEY_CENTERS: [KeyGeom; 26] = [
        KeyGeom {
            x: 0.1038,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.5991,
            y: 0.6299,
        },
        KeyGeom {
            x: 0.3994,
            y: 0.6299,
        },
        KeyGeom {
            x: 0.3007,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.2563,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.3998,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.4988,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.5979,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.7449,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.6969,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.7960,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.8950,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.7987,
            y: 0.6299,
        },
        KeyGeom {
            x: 0.6989,
            y: 0.6299,
        },
        KeyGeom {
            x: 0.8424,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.9399,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.0597,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.3546,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.2020,
            y: 0.3701,
        },
        KeyGeom {
            x: 0.4524,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.6474,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.4992,
            y: 0.6299,
        },
        KeyGeom {
            x: 0.1580,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.2995,
            y: 0.6299,
        },
        KeyGeom {
            x: 0.5499,
            y: 0.1098,
        },
        KeyGeom {
            x: 0.1997,
            y: 0.6299,
        },
    ];

    pub fn same_row(a: usize, b: usize) -> bool {
        (KEY_CENTERS[a].y - KEY_CENTERS[b].y).abs() < 0.5 * ROW_PITCH
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct KeyDelta {
        pub dx: f32,
        pub dy: f32,
    }

    pub fn delta_of(from: usize, to: usize) -> KeyDelta {
        KeyDelta {
            dx: (KEY_CENTERS[to].x - KEY_CENTERS[from].x) / KEY_W,
            dy: (KEY_CENTERS[to].y - KEY_CENTERS[from].y) / KEY_H,
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum TapDir {
        Same = 0,
        Horiz = 1,
        Vert = 2,
        Diag = 3,
    }

    pub fn dir_of(pressed: usize, intended: usize) -> TapDir {
        let delta = delta_of(pressed, intended);
        if delta.dy.abs() * KEY_H < 0.5 * ROW_PITCH {
            TapDir::Horiz
        } else if delta.dx.abs() < 0.35 {
            TapDir::Vert
        } else {
            TapDir::Diag
        }
    }

    pub struct NeighborTable {
        neighbors: [Vec<usize>; 26],
    }

    impl NeighborTable {
        pub fn instance() -> &'static Self {
            static TABLE: OnceLock<NeighborTable> = OnceLock::new();
            TABLE.get_or_init(NeighborTable::new)
        }

        fn new() -> Self {
            let mut neighbors: [Vec<usize>; 26] = std::array::from_fn(|_| Vec::new());
            for (i, row) in neighbors.iter_mut().enumerate() {
                for j in 0..26 {
                    if i != j && Self::distance(i, j) <= NEIGHBOR_RADIUS {
                        row.push(j);
                    }
                }
            }
            Self { neighbors }
        }

        pub fn neighbors(&self, letter: usize) -> &[usize] {
            &self.neighbors[letter]
        }

        pub fn distance(a: usize, b: usize) -> f32 {
            let dx = (KEY_CENTERS[a].x - KEY_CENTERS[b].x) / KEY_W;
            let dy = (KEY_CENTERS[a].y - KEY_CENTERS[b].y) / KEY_H;
            (dx * dx + dy * dy).sqrt()
        }
    }

    #[derive(Default)]
    pub struct FreqTable {
        freq: HashMap<String, f32>,
        mass: HashMap<String, f32>,
        name: String,
        loaded: bool,
        tried: bool,
    }

    impl FreqTable {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn load(&mut self, path: impl AsRef<std::path::Path>) -> bool {
            if self.loaded || self.tried {
                return self.loaded;
            }
            self.tried = true;
            let Ok(bytes) = std::fs::read(path) else {
                return false;
            };
            self.parse(&bytes);
            self.loaded = !self.freq.is_empty();
            self.loaded
        }

        pub fn parse(&mut self, bytes: &[u8]) -> bool {
            if bytes.len() < 5 {
                return false;
            }
            let has_mass = match &bytes[..4] {
                b"WFQ3" => true,
                b"WFQ2" => false,
                _ => return false,
            };
            let mut pos = 4;
            let name_len = bytes[pos] as usize;
            pos += 1;
            let Some(name) = bytes.get(pos..pos + name_len) else {
                return false;
            };
            self.name = String::from_utf8_lossy(name).to_string();
            pos += name_len;
            let Some(n_bytes) = bytes.get(pos..pos + 4).and_then(|raw| raw.try_into().ok()) else {
                return false;
            };
            let n = u32::from_le_bytes(n_bytes) as usize;
            pos += 4;
            if !Self::read_block(bytes, &mut pos, n, &mut self.freq) {
                return false;
            }
            if has_mass {
                let Some(nm_bytes) = bytes.get(pos..pos + 4).and_then(|raw| raw.try_into().ok())
                else {
                    return false;
                };
                let nm = u32::from_le_bytes(nm_bytes) as usize;
                pos += 4;
                if !Self::read_block(bytes, &mut pos, nm, &mut self.mass) {
                    return false;
                }
            }
            true
        }

        fn read_block(
            bytes: &[u8],
            pos: &mut usize,
            count: usize,
            dst: &mut HashMap<String, f32>,
        ) -> bool {
            for _ in 0..count {
                let Some(&len) = bytes.get(*pos) else {
                    return false;
                };
                *pos += 1;
                let len = len as usize;
                let Some(code) = bytes.get(*pos..*pos + len) else {
                    return false;
                };
                *pos += len;
                let Some(value) = bytes
                    .get(*pos..*pos + 4)
                    .and_then(|raw| raw.try_into().ok())
                else {
                    return false;
                };
                *pos += 4;
                let value = f32::from_le_bytes(value);
                dst.insert(String::from_utf8_lossy(code).to_string(), value);
            }
            true
        }

        pub fn loaded(&self) -> bool {
            self.loaded
        }

        pub fn name(&self) -> &str {
            &self.name
        }

        pub fn freq(&self, code: &str) -> f32 {
            self.freq.get(code).copied().unwrap_or(0.0)
        }

        pub fn mass(&self, code: &str) -> f32 {
            self.mass.get(code).copied().unwrap_or(0.0)
        }

        pub fn lang_score(&self, code: &str) -> f32 {
            self.freq
                .get(code)
                .copied()
                .unwrap_or_else(|| self.mass(code))
        }
    }
}
