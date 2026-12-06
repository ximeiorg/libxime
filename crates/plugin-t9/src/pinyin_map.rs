//! 九键数字→拼音映射，对应 `librime-t9/src/t9_pinyin_map.h`。

use crate::buffer::SyllableOption;

const PINYIN_LIST: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "ba", "bai", "ban", "bang", "bao", "bei", "ben", "beng", "bi",
    "bian", "biao", "bie", "bin", "bing", "bo", "bu", "ca", "cai", "can", "cang", "cao", "ce",
    "cen", "ceng", "cha", "chai", "chan", "chang", "chao", "che", "chen", "cheng", "chi", "chong",
    "chou", "chu", "chuai", "chuan", "chuang", "chui", "chun", "chuo", "ci", "cong", "cou", "cu",
    "cuan", "cui", "cun", "cuo", "da", "dai", "dan", "dang", "dao", "de", "dei", "deng", "di",
    "dian", "diao", "die", "ding", "diu", "dong", "dou", "du", "duan", "dui", "dun", "duo", "e",
    "ei", "en", "eng", "er", "fa", "fan", "fang", "fei", "fen", "feng", "fo", "fou", "fu", "ga",
    "gai", "gan", "gang", "gao", "ge", "gei", "gen", "geng", "gong", "gou", "gu", "gua", "guai",
    "guan", "guang", "gui", "gun", "guo", "ha", "hai", "han", "hang", "hao", "he", "hei", "hen",
    "heng", "hong", "hou", "hu", "hua", "huai", "huan", "huang", "hui", "hun", "huo", "ji", "jia",
    "jian", "jiang", "jiao", "jie", "jin", "jing", "jiong", "jiu", "ju", "juan", "jue", "jun",
    "ka", "kai", "kan", "kang", "kao", "ke", "ken", "keng", "kong", "kou", "ku", "kua", "kuai",
    "kuan", "kuang", "kui", "kun", "kuo", "la", "lai", "lan", "lang", "lao", "le", "lei", "leng",
    "li", "lia", "lian", "liang", "liao", "lie", "lin", "ling", "liu", "long", "lou", "lu", "luan",
    "lun", "luo", "lv", "lve", "ma", "mai", "man", "mang", "mao", "me", "mei", "men", "meng", "mi",
    "mian", "miao", "mie", "min", "ming", "miu", "mo", "mou", "mu", "na", "nai", "nan", "nang",
    "nao", "ne", "nei", "nen", "neng", "ni", "nian", "niang", "niao", "nie", "nin", "ning", "niu",
    "nong", "nou", "nu", "nuan", "nuo", "nv", "nve", "o", "ou", "pa", "pai", "pan", "pang", "pao",
    "pei", "pen", "peng", "pi", "pian", "piao", "pie", "pin", "ping", "po", "pou", "pu", "qi",
    "qia", "qian", "qiang", "qiao", "qie", "qin", "qing", "qiong", "qiu", "qu", "quan", "que",
    "qun", "ran", "rang", "rao", "re", "ren", "reng", "ri", "rong", "rou", "ru", "ruan", "rui",
    "run", "ruo", "sa", "sai", "san", "sang", "sao", "se", "sen", "seng", "sha", "shai", "shan",
    "shang", "shao", "she", "shei", "shen", "sheng", "shi", "shou", "shu", "shua", "shuai",
    "shuan", "shuang", "shui", "shun", "shuo", "si", "song", "sou", "su", "suan", "sui", "sun",
    "suo", "ta", "tai", "tan", "tang", "tao", "te", "teng", "ti", "tian", "tiao", "tie", "ting",
    "tong", "tou", "tu", "tuan", "tui", "tun", "tuo", "wa", "wai", "wan", "wang", "wei", "wen",
    "weng", "wo", "wu", "xi", "xia", "xian", "xiang", "xiao", "xie", "xin", "xing", "xiong", "xiu",
    "xu", "xuan", "xue", "xun", "ya", "yan", "yang", "yao", "ye", "yi", "yin", "ying", "yo",
    "yong", "you", "yu", "yuan", "yue", "yun", "za", "zai", "zan", "zang", "zao", "ze", "zei",
    "zen", "zeng", "zha", "zhai", "zhan", "zhang", "zhao", "zhe", "zhei", "zhen", "zheng", "zhi",
    "zhong", "zhou", "zhu", "zhua", "zhuai", "zhuan", "zhuang", "zhui", "zhun", "zhuo", "zi",
    "zong", "zou", "zu", "zuan", "zui", "zun", "zuo",
];

fn letter_to_digit(ch: char) -> Option<char> {
    match ch.to_ascii_lowercase() {
        'a' | 'b' | 'c' => Some('2'),
        'd' | 'e' | 'f' => Some('3'),
        'g' | 'h' | 'i' => Some('4'),
        'j' | 'k' | 'l' => Some('5'),
        'm' | 'n' | 'o' => Some('6'),
        'p' | 'q' | 'r' | 's' => Some('7'),
        't' | 'u' | 'v' => Some('8'),
        'w' | 'x' | 'y' | 'z' => Some('9'),
        _ => None,
    }
}

pub fn letter_to_digit_public(ch: char) -> char {
    letter_to_digit(ch).unwrap_or('\0')
}

pub fn pinyin_to_digit_code(pinyin: &str) -> Option<String> {
    let mut result = String::new();
    for ch in pinyin.to_lowercase().chars() {
        result.push(letter_to_digit(ch)?);
    }
    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

fn code_for(pinyin: &str) -> Option<String> {
    pinyin_to_digit_code(pinyin)
}

pub fn first_syllable_options(digits: &str, max_results: usize) -> Vec<SyllableOption> {
    if digits.is_empty() {
        return Vec::new();
    }
    let mut result = Vec::new();
    if digits.len() == 1 {
        let letters = match digits.as_bytes()[0] {
            b'2' => "abc",
            b'3' => "def",
            b'4' => "ghi",
            b'5' => "jkl",
            b'6' => "mno",
            b'7' => "pqrs",
            b'8' => "tuv",
            b'9' => "wxyz",
            _ => "",
        };
        for ch in letters.chars() {
            result.push(SyllableOption::new(ch.to_string(), 1));
            if max_results > 0 && result.len() >= max_results {
                return result;
            }
        }
    }
    for pinyin in PINYIN_LIST {
        let Some(code) = code_for(pinyin) else {
            continue;
        };
        if code == digits
            || (digits.len() <= 1 && code.starts_with(digits))
            || code.starts_with(digits)
        {
            result.push(SyllableOption::new(*pinyin, code.len() as i32));
            if max_results > 0 && result.len() >= max_results {
                break;
            }
        }
    }
    if result.is_empty() {
        let letters = match digits.as_bytes()[0] {
            b'2' => "abc",
            b'3' => "def",
            b'4' => "ghi",
            b'5' => "jkl",
            b'6' => "mno",
            b'7' => "pqrs",
            b'8' => "tuv",
            b'9' => "wxyz",
            _ => "",
        };
        for ch in letters.chars() {
            result.push(SyllableOption::new(ch.to_string(), 1));
            if max_results > 0 && result.len() >= max_results {
                break;
            }
        }
    }
    result
}

pub fn greedy_split(digits: &str) -> Vec<SyllableOption> {
    let mut result = Vec::new();
    let mut offset = 0usize;
    while offset < digits.len() {
        let remaining = &digits[offset..];
        let mut best: Option<&str> = None;
        let mut best_code = String::new();
        for pinyin in PINYIN_LIST {
            let Some(code) = code_for(pinyin) else {
                continue;
            };
            if remaining.starts_with(&code) && code.len() > best_code.len() {
                best = Some(pinyin);
                best_code = code;
            }
        }
        let Some(pinyin) = best else {
            break;
        };
        result.push(SyllableOption::new(pinyin, best_code.len() as i32));
        offset += best_code.len();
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
