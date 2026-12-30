//! 九键数字→拼音映射。
//!
//! 行为对齐参考 `T9PinyinMap`：413 个音节表、精确码前缀按长度从长到短、
//! 首键字母回退、声调归一化后的拼音→数字编码与成功结果缓存。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::buffer::SyllableOption;
use crate::preedit::normalize_pinyin_comment;

const PINYIN_LIST: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "ba", "bai", "ban", "bang", "bao", "bei", "ben", "beng", "bi",
    "bian", "biao", "bie", "bin", "bing", "bo", "bu", "ca", "cai", "can", "cang", "cao", "ce",
    "cen", "ceng", "cha", "chai", "chan", "chang", "chao", "che", "chen", "cheng", "chi", "chong",
    "chou", "chu", "chua", "chuai", "chuan", "chuang", "chui", "chun", "chuo", "ci", "cong", "cou",
    "cu", "cuan", "cui", "cun", "cuo", "da", "dai", "dan", "dang", "dao", "de", "dei", "den",
    "deng", "di", "dia", "dian", "diao", "die", "ding", "diu", "dong", "dou", "du", "duan", "dui",
    "dun", "duo", "e", "ei", "en", "eng", "er", "fa", "fan", "fang", "fei", "fen", "feng", "fiao",
    "fo", "fou", "fu", "ga", "gai", "gan", "gang", "gao", "ge", "gei", "gen", "geng", "gong",
    "gou", "gu", "gua", "guai", "guan", "guang", "gui", "gun", "guo", "ha", "hai", "han", "hang",
    "hao", "he", "hei", "hen", "heng", "hong", "hou", "hu", "hua", "huai", "huan", "huang", "hui",
    "hun", "huo", "ji", "jia", "jian", "jiang", "jiao", "jie", "jin", "jing", "jiong", "jiu", "ju",
    "juan", "jue", "jun", "ka", "kai", "kan", "kang", "kao", "ke", "kei", "ken", "keng", "kong",
    "kou", "ku", "kua", "kuai", "kuan", "kuang", "kui", "kun", "kuo", "la", "lai", "lan", "lang",
    "lao", "le", "lei", "leng", "li", "lia", "lian", "liang", "liao", "lie", "lin", "ling", "liu",
    "lo", "long", "lou", "lu", "luan", "lve", "lun", "luo", "lv", "ma", "mai", "man", "mang",
    "mao", "me", "mei", "men", "meng", "mi", "mian", "miao", "mie", "min", "ming", "miu", "mo",
    "mou", "mu", "na", "nai", "nan", "nang", "nao", "ne", "nei", "nen", "neng", "ni", "nian",
    "niang", "niao", "nie", "nin", "ning", "niu", "nong", "nou", "nu", "nuan", "nve", "nun", "nuo",
    "nv", "o", "ou", "pa", "pai", "pan", "pang", "pao", "pei", "pen", "peng", "pi", "pian", "piao",
    "pie", "pin", "ping", "po", "pou", "pu", "qi", "qia", "qian", "qiang", "qiao", "qie", "qin",
    "qing", "qiong", "qiu", "qu", "quan", "que", "qun", "ran", "rang", "rao", "re", "ren", "reng",
    "ri", "rong", "rou", "ru", "rua", "ruan", "rui", "run", "ruo", "sa", "sai", "san", "sang",
    "sao", "se", "sen", "seng", "sha", "shai", "shan", "shang", "shao", "she", "shei", "shen",
    "sheng", "shi", "shou", "shu", "shua", "shuai", "shuan", "shuang", "shui", "shun", "shuo",
    "si", "song", "sou", "su", "suan", "sui", "sun", "suo", "ta", "tai", "tan", "tang", "tao",
    "te", "tei", "teng", "ti", "tian", "tiao", "tie", "ting", "tong", "tou", "tu", "tuan", "tui",
    "tun", "tuo", "wa", "wai", "wan", "wang", "wei", "wen", "weng", "wo", "wu", "xi", "xia",
    "xian", "xiang", "xiao", "xie", "xin", "xing", "xiong", "xiu", "xu", "xuan", "xue", "xun",
    "ya", "yan", "yang", "yao", "ye", "yi", "yin", "ying", "yo", "yong", "you", "yu", "yuan",
    "yue", "yun", "za", "zai", "zan", "zang", "zao", "ze", "zei", "zen", "zeng", "zha", "zhai",
    "zhan", "zhang", "zhao", "zhe", "zhei", "zhen", "zheng", "zhi", "zhong", "zhou", "zhu", "zhua",
    "zhuai", "zhuan", "zhuang", "zhui", "zhun", "zhuo", "zi", "zong", "zou", "zu", "zuan", "zui",
    "zun", "zuo",
];

const MAX_PINYIN_LEN: usize = 6;

pub(crate) fn letter_to_digit(ch: char) -> Option<char> {
    match ch.to_ascii_lowercase() {
        'a'..='c' => Some('2'),
        'd'..='f' => Some('3'),
        'g'..='i' => Some('4'),
        'j'..='l' => Some('5'),
        'm'..='o' => Some('6'),
        'p'..='s' => Some('7'),
        't'..='v' => Some('8'),
        'w'..='z' => Some('9'),
        _ => None,
    }
}

pub fn letter_to_digit_public(ch: char) -> char {
    letter_to_digit(ch).unwrap_or('\0')
}

fn letters_for_digit(digit: u8) -> &'static str {
    match digit {
        b'2' => "abc",
        b'3' => "def",
        b'4' => "ghi",
        b'5' => "jkl",
        b'6' => "mno",
        b'7' => "pqrs",
        b'8' => "tuv",
        b'9' => "wxyz",
        _ => "",
    }
}

fn code_to_pinyins() -> &'static HashMap<String, Vec<&'static str>> {
    static MAP: OnceLock<HashMap<String, Vec<&'static str>>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map: HashMap<String, Vec<&'static str>> = HashMap::new();
        for &pinyin in PINYIN_LIST {
            let code: String = pinyin
                .chars()
                .map(|ch| letter_to_digit(ch).unwrap_or(ch))
                .collect();
            map.entry(code).or_default().push(pinyin);
        }
        map
    })
}

fn pinyin_code_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 拼音码缓存上限：正常只有有限音节，超限时整体清空以防异常输入
/// 让进程级缓存无限增长。
const PINYIN_CODE_CACHE_LIMIT: usize = 4096;

pub fn pinyin_to_digit_code(pinyin: &str) -> Option<String> {
    let key = normalize_pinyin_comment(pinyin);
    if key.is_empty() {
        return None;
    }
    let cache = pinyin_code_cache();
    if let Ok(map) = cache.lock()
        && let Some(code) = map.get(&key)
    {
        return Some(code.clone());
    }
    let mut code = String::with_capacity(key.len());
    for ch in key.chars() {
        code.push(letter_to_digit(ch)?);
    }
    if let Ok(mut map) = cache.lock() {
        if map.len() >= PINYIN_CODE_CACHE_LIMIT {
            map.clear();
        }
        map.insert(key, code.clone());
    }
    Some(code)
}

pub fn first_syllable_options(digits: &str, max_results: usize) -> Vec<SyllableOption> {
    let mut result = Vec::new();
    if digits.is_empty() {
        return result;
    }
    let bytes = digits.as_bytes();
    let max_len = MAX_PINYIN_LEN.min(bytes.len());
    let code_map = code_to_pinyins();
    for len in (1..=max_len).rev() {
        let Some(code) = digits.get(..len) else {
            continue;
        };
        let Some(pinyins) = code_map.get(code) else {
            continue;
        };
        for &pinyin in pinyins {
            if result.iter().any(|option| option.pinyin == pinyin) {
                continue;
            }
            result.push(SyllableOption::new(pinyin, len as i32));
            if result.len() >= max_results {
                return result;
            }
        }
    }
    if result.len() < max_results {
        for letter in letters_for_digit(bytes[0]).chars() {
            let pinyin = letter.to_string();
            if result.iter().any(|option| option.pinyin == pinyin) {
                continue;
            }
            result.push(SyllableOption::new(pinyin, 1));
            if result.len() >= max_results {
                return result;
            }
        }
    }
    result
}

pub fn greedy_split(digits: &str) -> Vec<SyllableOption> {
    let mut result = Vec::new();
    let mut offset = 0usize;
    while offset < digits.len() {
        let Some(remaining) = digits.get(offset..) else {
            break;
        };
        let Some(option) = first_syllable_options(remaining, 1).into_iter().next() else {
            break;
        };
        let step = option.digit_length.max(0) as usize;
        if step == 0 {
            break;
        }
        offset += step;
        result.push(option);
    }
    result
}

pub fn candidates(digits: &str, max_results: usize) -> Vec<String> {
    first_syllable_options(digits, max_results)
        .into_iter()
        .map(|option| option.pinyin)
        .collect()
}

pub fn are_digit_codes_matching(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (pinyin_to_digit_code(a), pinyin_to_digit_code(b)) else {
        return false;
    };
    a == b || a.starts_with(&b) || b.starts_with(&a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinyin_code_cache_is_bounded() {
        let mut generated = Vec::new();
        for index in 0..(PINYIN_CODE_CACHE_LIMIT + 64) {
            let mut value = index;
            let mut key = String::new();
            for _ in 0..4 {
                key.push((b'a' + (value % 26) as u8) as char);
                value /= 26;
            }
            generated.push(key);
        }
        for key in &generated {
            assert!(pinyin_to_digit_code(key).is_some(), "{key}");
        }
        let len = pinyin_code_cache().lock().map(|map| map.len()).unwrap_or(0);
        assert!(len <= PINYIN_CODE_CACHE_LIMIT, "cache len {len}");
        assert!(len > 0);
    }
}
