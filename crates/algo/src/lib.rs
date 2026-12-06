//! 拼写代数（spelling algebra），对应 `src/rime/algo/`。
//!
//! - [`spelling`]：`Spelling` / `SpellingProperties`
//! - [`calculus`]：`xlit` / `xform` / `erase` / `derive` / `fuzz` / `abbrev` / `reorder`
//! - [`algebra`]：`Projection` / `Script`

pub mod algebra;
pub mod calculus;
pub mod spelling;

pub use algebra::{Projection, Script};
pub use calculus::{
    Abbreviation, Calculation, Calculus, Correction, Derivation, Erasion, Fuzzing, Reorder,
    Transformation, Transliteration,
};
pub use spelling::{Spelling, SpellingProperties, SpellingType};

pub mod syllabifier;
pub use syllabifier::Syllabifier;

pub mod encoder;
pub use encoder::{CodeCoords, RawCode, TableEncoder, TableEncodingRule};

pub mod corrector;
pub use corrector::NearSearchCorrector;
