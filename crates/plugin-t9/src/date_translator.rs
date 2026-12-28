//! `t9_date_translator`：日期/时间/星期/时间戳快捷码。
//!
//!
//! 农历（`nl`）尚未移植。

use chrono::{DateTime, Datelike, Local};
use config::Config;

/// 日期触发词自己的数字码：跳过空格/分隔符，其余字符按字母映射（非字母原样保留）。
fn pinyin_to_digit_code(pinyin: &str) -> String {
    let mut code = String::with_capacity(pinyin.len());
    for ch in pinyin.chars() {
        if ch == ' ' || ch == '\'' {
            continue;
        }
        let digit = match ch.to_ascii_lowercase() {
            'a'..='c' => '2',
            'd'..='f' => '3',
            'g'..='i' => '4',
            'j'..='l' => '5',
            'm'..='o' => '6',
            'p'..='s' => '7',
            't'..='v' => '8',
            'w'..='z' => '9',
            _ => ch,
        };
        code.push(digit);
    }
    code
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DateKind {
    Date,
    Time,
    Week,
    DateTime,
    Timestamp,
    Lunar,
}

#[derive(Clone, Debug)]
pub struct Trigger {
    pub kind: DateKind,
    pub keyword: String,
    pub digit_code: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DateTranslatorConfig {
    pub enabled: bool,
    /// 候选插入位置（1 表示最前）。
    pub idx: usize,
    pub triggers: Vec<Trigger>,
}

impl Default for DateTranslatorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            idx: 2,
            triggers: Vec::new(),
        }
    }
}

impl DateTranslatorConfig {
    /// 与 `T9DateTranslator::InitTriggers` 相同的键与默认值。
    pub fn from_config(config: &Config) -> Self {
        let mut result = Self {
            enabled: config.get_bool("t9/enable_date_translator").unwrap_or(true),
            idx: config
                .get_int("t9/date_translator/idx")
                .filter(|value| *value > 0)
                .unwrap_or(2) as usize,
            triggers: Vec::new(),
        };
        if !result.enabled {
            return result;
        }
        for (kind, default, path) in [
            (DateKind::Date, "rq", "t9/date_translator/date"),
            (DateKind::Time, "sj", "t9/date_translator/time"),
            (DateKind::Week, "xq", "t9/date_translator/week"),
            (DateKind::DateTime, "dt", "t9/date_translator/datetime"),
            (DateKind::Timestamp, "ts", "t9/date_translator/timestamp"),
            (DateKind::Lunar, "nl", "t9/date_translator/lunar"),
        ] {
            let keyword = config
                .get_string(path)
                .unwrap_or_else(|| default.to_string());
            if keyword.is_empty() {
                continue;
            }
            result.triggers.push(Trigger {
                kind,
                digit_code: Some(pinyin_to_digit_code(&keyword)),
                keyword,
            });
        }
        result
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateCandidate {
    pub text: String,
    pub kind: &'static str,
    pub preedit: String,
}

#[derive(Clone, Debug)]
struct ChineseTrigger {
    text: &'static str,
    preedit: &'static str,
    digit_code: &'static str,
    short_code: &'static str,
    short_code_delim: &'static str,
    offset_days: i64,
}

const CHINESE_TRIGGERS: [ChineseTrigger; 6] = [
    ChineseTrigger {
        text: "今天",
        preedit: "j t",
        digit_code: "5468426",
        short_code: "518",
        short_code_delim: "5'8",
        offset_days: 0,
    },
    ChineseTrigger {
        text: "今日",
        preedit: "j r",
        digit_code: "54674",
        short_code: "517",
        short_code_delim: "5'7",
        offset_days: 0,
    },
    ChineseTrigger {
        text: "昨天",
        preedit: "z t",
        digit_code: "9868426",
        short_code: "918",
        short_code_delim: "9'8",
        offset_days: -1,
    },
    ChineseTrigger {
        text: "昨日",
        preedit: "z r",
        digit_code: "98674",
        short_code: "917",
        short_code_delim: "9'7",
        offset_days: -1,
    },
    ChineseTrigger {
        text: "明天",
        preedit: "m t",
        digit_code: "64648426",
        short_code: "618",
        short_code_delim: "6'8",
        offset_days: 1,
    },
    ChineseTrigger {
        text: "明日",
        preedit: "m r",
        digit_code: "646474",
        short_code: "617",
        short_code_delim: "6'7",
        offset_days: 1,
    },
];

fn chinese_digits(value: i32) -> String {
    const DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    value
        .to_string()
        .chars()
        .filter_map(|ch| ch.to_digit(10).map(|digit| DIGITS[digit as usize]))
        .collect()
}

fn format_chinese_date(now: DateTime<Local>) -> String {
    let year = now.year();
    let month = now.month();
    let day = now.day();
    let mut result = chinese_digits(year);
    result.push('年');
    match month {
        10 => result.push('十'),
        11 => result.push_str("十一"),
        12 => result.push_str("十二"),
        _ => result.push_str(&chinese_digits(month as i32)),
    }
    result.push('月');
    if day >= 20 {
        result.push_str(&chinese_digits((day / 10) as i32));
        result.push('十');
    } else if day >= 10 {
        result.push('十');
    }
    if !day.is_multiple_of(10) {
        result.push_str(&chinese_digits((day % 10) as i32));
    }
    result.push('日');
    result
}

fn format_english_date(now: DateTime<Local>) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    format!(
        "{} {}, {}",
        MONTHS[(now.month() - 1) as usize],
        now.day(),
        now.year()
    )
}

fn format_compact_date(now: DateTime<Local>) -> String {
    format!("{}月{}日", now.month(), now.day())
}

fn format_week(now: DateTime<Local>) -> String {
    const WEEKDAYS: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
    format!(
        "星期{}",
        WEEKDAYS[now.weekday().num_days_from_monday() as usize]
    )
}

fn generate(kind: DateKind, preedit: &str, now: DateTime<Local>) -> Vec<DateCandidate> {
    let mut result = Vec::new();
    let mut push = |text: String, kind: &'static str| {
        result.push(DateCandidate {
            text,
            kind,
            preedit: preedit.to_string(),
        });
    };
    match kind {
        DateKind::Date => {
            push(now.format("%Y-%m-%d").to_string(), "date");
            push(format_chinese_date(now), "date");
            push(format_english_date(now), "date");
        }
        DateKind::Time => push(now.format("%H:%M").to_string(), "time"),
        DateKind::Week => push(format_week(now), "week"),
        DateKind::DateTime => push(now.format("%Y-%m-%dT%H:%M:%S%z").to_string(), "datetime"),
        DateKind::Timestamp => push(now.timestamp().to_string(), "timestamp"),
        DateKind::Lunar => {
            if let Some(lunar) =
                gregorian_to_lunar(now.year(), now.month() as i32, now.day() as i32)
            {
                push(format_lunar_short(lunar), "lunar");
                push(format_lunar_long(lunar), "lunar");
            }
        }
    }
    result
}

///；`now` 显式传入以便测试。
pub fn query(
    config: &DateTranslatorConfig,
    input: &str,
    now: DateTime<Local>,
) -> Option<Vec<DateCandidate>> {
    if !config.enabled || input.is_empty() {
        return None;
    }
    for trigger in &config.triggers {
        if input == trigger.keyword {
            return Some(generate(trigger.kind, &trigger.keyword, now));
        }
    }
    for trigger in &config.triggers {
        if trigger.kind == DateKind::Lunar {
            continue;
        }
        if trigger.digit_code.as_deref() == Some(input) {
            return Some(generate(trigger.kind, &trigger.keyword, now));
        }
    }
    if matches!(input, "n l" | "6'5" | "nongli" | "666454") {
        return Some(generate(DateKind::Lunar, "nl", now));
    }
    for trigger in &CHINESE_TRIGGERS {
        if input == trigger.digit_code
            || input == trigger.short_code
            || input == trigger.short_code_delim
        {
            let target = now + chrono::Duration::days(trigger.offset_days);
            let text = format!("{}({})", trigger.text, format_compact_date(target));
            return Some(vec![DateCandidate {
                text,
                kind: "date_hint",
                preedit: trigger.preedit.to_string(),
            }]);
        }
    }
    None
}

/// 供 API 层使用：以当前本地时间查询。
pub fn query_now(config: &DateTranslatorConfig, input: &str) -> Option<Vec<DateCandidate>> {
    query(config, input, Local::now())
}

/// 供 API 层判断是否需要在候选流里插入日期候选。
pub fn is_trigger_code(config: &DateTranslatorConfig, input: &str) -> bool {
    query_now(config, input).is_some()
}

// ── 农历 ──

const LUNAR_DATA: [&str; 202] = [
    "AB500D2", "4BD0883", "4AE00DB", "A5700D0", "54D0581", "D2600D8", "D9500CC", "655147D",
    "56A00D5", "9AD00CA", "55D027A", "4AE00D2", "A5B0682", "A4D00DA", "D2500CE", "D25157E",
    "B5500D6", "56A00CC", "ADA027B", "95B00D3", "49717C9", "49B00DC", "A4B00D0", "B4B0580",
    "6A500D8", "6D400CD", "AB5147C", "2B600D5", "95700CA", "52F027B", "49700D2", "6560682",
    "D4A00D9", "EA500CE", "6A9157E", "5AD00D6", "2B600CC", "86E137C", "92E00D3", "C8D1783",
    "C9500DB", "D4A00D0", "D8A167F", "B5500D7", "56A00CD", "A5B147D", "25D00D5", "92D00CA",
    "D2B027A", "A9500D2", "B550781", "6CA00D9", "B5500CE", "535157F", "4DA00D6", "A5B00CB",
    "457037C", "52B00D4", "A9A0883", "E9500DA", "6AA00D0", "AEA0680", "AB500D7", "4B600CD",
    "AAE047D", "A5700D5", "52600CA", "F260379", "D9500D1", "5B50782", "56A00D9", "96D00CE",
    "4DD057F", "4AD00D7", "A4D00CB", "D4D047B", "D2500D3", "D550883", "B5400DA", "B6A00CF",
    "95A1680", "95B00D8", "49B00CD", "A97047D", "A4B00D5", "B270ACA", "6A500DC", "6D400D1",
    "AF40681", "AB600D9", "93700CE", "4AF057F", "49700D7", "64B00CC", "74A037B", "EA500D2",
    "6B50883", "5AC00DB", "AB600CF", "96D0580", "92E00D8", "C9600CD", "D95047C", "D4A00D4",
    "DA500C9", "755027A", "56A00D1", "ABB0781", "25D00DA", "92D00CF", "CAB057E", "A9500D6",
    "B4A00CB", "BAA047B", "AD500D2", "55D0983", "4BA00DB", "A5B00D0", "5171680", "52B00D8",
    "A9300CD", "795047D", "6AA00D4", "AD500C9", "5B5027A", "4B600D2", "96E0681", "A4E00D9",
    "D2600CE", "EA6057E", "D5300D5", "5AA00CB", "76A037B", "96D00D3", "4AB0B83", "4AD00DB",
    "A4D00D0", "D0B1680", "D2500D7", "D5200CC", "DD4057C", "B5A00D4", "56D00C9", "55B027A",
    "49B00D2", "A570782", "A4B00D9", "AA500CE", "B25157E", "6D200D6", "ADA00CA", "4B6137B",
    "93700D3", "49F08C9", "49700DB", "64B00D0", "68A1680", "EA500D7", "6AA00CC", "A6C147C",
    "AAE00D4", "92E00CA", "D2E0379", "C9600D1", "D550781", "D4A00D9", "DA400CD", "5D5057E",
    "56A00D6", "A6C00CB", "55D047B", "52D00D3", "A9B0883", "A9500DB", "B4A00CF", "B6A067F",
    "AD500D7", "55A00CD", "ABA047C", "A5A00D4", "52B00CA", "B27037A", "69300D1", "7330781",
    "6AA00D9", "AD500CE", "4B5157E", "4B600D6", "A5700CB", "54E047C", "D1600D2", "E960882",
    "D5200DA", "DAA00CF", "6AA167F", "56D00D7", "4AE00CD", "A9D047D", "A2D00D4", "D1500C9",
    "F250279", "D5200D1",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LunarDate {
    year: i32,
    month: i32,
    day: i32,
    is_leap: bool,
    gan: usize,
    zhi: usize,
    animal: usize,
}

fn hex_to_bin(hex: &str, bits: u32) -> String {
    let value = u32::from_str_radix(hex, 16).unwrap_or(0);
    let mut bin = String::new();
    for bit in (0..bits).rev() {
        bin.push(if value & (1 << bit) != 0 { '1' } else { '0' });
    }
    let trimmed = bin.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn hex_to_dec(hex: &str) -> i32 {
    i32::from_str_radix(hex, 16).unwrap_or(0)
}

/// 返回 `(月大小, 闰月信息, 闰月大小, 新年月日)`。
fn analyze_lunar_data(data: &str) -> Option<(String, String, i32, String)> {
    if data.len() < 7 {
        return None;
    }
    let month_info = hex_to_bin(&data[0..3], 12);
    let leap_info = data[3..4].to_string();
    let leap = hex_to_dec(&data[4..5]);
    let mut newyear = hex_to_dec(&data[5..7]).to_string();
    if newyear.len() == 3 {
        newyear = format!("0{newyear}");
    }
    Some((month_info, leap_info, leap, newyear))
}

fn is_leap_year(year: i32) -> i32 {
    if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
        366
    } else {
        365
    }
}

fn leave_date(yyyymmdd: &str) -> i32 {
    let year = yyyymmdd
        .get(0..4)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    let month = yyyymmdd
        .get(4..6)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(1);
    let day = yyyymmdd
        .get(6..8)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(1);
    let mut days_in_month = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if is_leap_year(year) == 366 {
        days_in_month[1] = 29;
    }
    let total: i32 = days_in_month.iter().take((month - 1).max(0) as usize).sum();
    total + day
}

/// 计算 `date2 - date1`，参数格式 YYYYMMDD。
fn diff_date(date1: i32, date2: i32) -> i32 {
    if date2 < date1 {
        return -1;
    }
    if date2 == date1 {
        return 0;
    }
    let s1 = date1.to_string();
    let s2 = date2.to_string();
    let y1 = s1
        .get(0..4)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    let y2 = s2
        .get(0..4)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    let n = y2 - y1;
    if n > 1 {
        let mut total = 0;
        for i in 1..n {
            total += is_leap_year(y1 + i);
        }
        total += is_leap_year(y1) - leave_date(&s1) + leave_date(&s2);
        total
    } else if n == 1 {
        is_leap_year(y1) - leave_date(&s1) + leave_date(&s2)
    } else {
        leave_date(&s2) - leave_date(&s1)
    }
}

/// 公历转农历，支持 1899–2100。
fn gregorian_to_lunar(year: i32, month: i32, day: i32) -> Option<LunarDate> {
    if !(1899..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let gregorian = format!("{year:04}{month:02}{day:02}");
    let pos = year - 1900 + 2;
    let idx1 = pos - 1;
    let idx0 = idx1 - 1;
    if idx1 < 0 || idx1 as usize >= LUNAR_DATA.len() {
        return None;
    }
    let mut data = LUNAR_DATA[idx1 as usize];
    let mut parts = analyze_lunar_data(data)?;
    let mut lunar_year = year;
    let mut date1 = format!("{year}{}", parts.3);
    let date2 = gregorian;
    let mut date3 = diff_date(date1.parse().ok()?, date2.parse().ok()?);
    if date3 < 0 {
        if idx0 < 0 {
            return None;
        }
        data = LUNAR_DATA[idx0 as usize];
        parts = analyze_lunar_data(data)?;
        lunar_year = year - 1;
        date1 = format!("{lunar_year}{}", parts.3);
        date3 = diff_date(date1.parse().ok()?, date2.parse().ok()?);
    }
    date3 += 1;

    let month_info = parts.0;
    let leap_info = parts.1;
    let leap = parts.2;
    let this_month_info = if leap > 0 {
        let chars: Vec<char> = month_info.chars().collect();
        let split = (leap as usize).min(chars.len());
        let mut result: String = chars[..split].iter().collect();
        result.push_str(&leap_info);
        result.extend(chars[split..].iter());
        result
    } else {
        month_info
    };

    let mut lmonth = 0;
    let mut lday = 0;
    let mut isleap = false;
    for (i, ch) in this_month_info.chars().take(13).enumerate() {
        let this_month = ch.to_digit(10).unwrap_or(0) as i32;
        let this_days = 29 + this_month;
        if date3 > this_days {
            date3 -= this_days;
        } else {
            if leap > 0 {
                if leap > i as i32 {
                    lmonth = i as i32 + 1;
                    isleap = false;
                } else {
                    lmonth = i as i32;
                    isleap = i as i32 - leap == 0;
                }
            } else {
                lmonth = i as i32 + 1;
                isleap = false;
            }
            lday = date3;
            break;
        }
    }

    Some(LunarDate {
        year: lunar_year,
        month: lmonth,
        day: lday,
        is_leap: isleap,
        gan: ((lunar_year - 4) % 10) as usize,
        zhi: ((lunar_year - 4) % 12) as usize,
        animal: ((lunar_year - 4) % 12) as usize,
    })
}

fn format_lunar_short(date: LunarDate) -> String {
    const MONTHS: [&str; 12] = [
        "正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月",
        "腊月",
    ];
    const DAYS: [&str; 30] = [
        "初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十", "十一",
        "十二", "十三", "十四", "十五", "十六", "十七", "十八", "十九", "二十", "廿一", "廿二",
        "廿三", "廿四", "廿五", "廿六", "廿七", "廿八", "廿九", "三十",
    ];
    let mut month = String::new();
    if date.is_leap {
        month.push('闰');
    }
    if (1..=12).contains(&date.month) {
        month.push_str(MONTHS[(date.month - 1) as usize]);
    }
    let day = if (1..=30).contains(&date.day) {
        DAYS[(date.day - 1) as usize]
    } else {
        ""
    };
    format!("{}年{month}{day}", chinese_digits(date.year))
}

fn format_lunar_long(date: LunarDate) -> String {
    const GAN: [&str; 10] = ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"];
    const ZHI: [&str; 12] = [
        "子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥",
    ];
    const ANIMALS: [&str; 12] = [
        "鼠", "牛", "虎", "兔", "龙", "蛇", "马", "羊", "猴", "鸡", "狗", "猪",
    ];
    let short = format_lunar_short(date);
    let Some((_, rest)) = short.split_once('年') else {
        return short;
    };
    format!(
        "{}{}年（{}）{rest}",
        GAN[date.gan.min(9)],
        ZHI[date.zhi.min(11)],
        ANIMALS[date.animal.min(11)]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use config::Config;

    fn fixed_time() -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, 6, 13, 45, 0)
            .single()
            .expect("local time")
    }

    fn config_with(pairs: &[(&str, &str)]) -> Config {
        let mut config = Config::default();
        for (key, value) in pairs {
            config.set_string(key, value);
        }
        config
    }

    #[test]
    fn date_triggers_produce_three_formats() {
        let config = DateTranslatorConfig::from_config(&Config::default());
        let candidates = query(&config, "rq", fixed_time()).expect("date");
        assert_eq!(candidates.len(), 3);
        assert_eq!(candidates[0].text, "2026-12-06");
        assert_eq!(candidates[1].text, "二〇二六年十二月六日");
        assert_eq!(candidates[2].text, "December 6, 2026");
    }

    #[test]
    fn time_week_and_timestamp_triggers() {
        let config = DateTranslatorConfig::from_config(&Config::default());
        let time = query(&config, "sj", fixed_time()).expect("time");
        assert_eq!(time[0].text, "13:45");
        let week = query(&config, "xq", fixed_time()).expect("week");
        assert_eq!(week[0].text, "星期日");
        let stamp = query(&config, "ts", fixed_time()).expect("timestamp");
        assert_eq!(stamp[0].text, fixed_time().timestamp().to_string());
    }

    #[test]
    fn custom_trigger_keyword_and_digit_code() {
        let config =
            DateTranslatorConfig::from_config(&config_with(&[("t9/date_translator/date", "riqi")]));
        assert!(query(&config, "riqi", fixed_time()).is_some());
        assert!(query(&config, "7474", fixed_time()).is_some());
        assert!(query(&config, "rq", fixed_time()).is_none());
    }

    #[test]
    fn chinese_date_trigger_uses_offset_day() {
        let config = DateTranslatorConfig::from_config(&Config::default());
        let today = query(&config, "518", fixed_time()).expect("today");
        assert_eq!(today[0].text, "今天(12月6日)");
        let tomorrow = query(&config, "618", fixed_time()).expect("tomorrow");
        assert_eq!(tomorrow[0].text, "明天(12月7日)");
        let yesterday = query(&config, "918", fixed_time()).expect("yesterday");
        assert_eq!(yesterday[0].text, "昨天(12月5日)");
    }

    #[test]
    fn lunar_new_year_is_first_day() {
        let config = DateTranslatorConfig::from_config(&Config::default());
        let now = Local
            .with_ymd_and_hms(2026, 2, 17, 12, 0, 0)
            .single()
            .expect("local time");
        let candidates = query(&config, "nl", now).expect("lunar");
        assert_eq!(candidates[0].text, "二〇二六年正月初一");
        assert_eq!(candidates[1].text, "丙午年（马）正月初一");
    }

    #[test]
    fn lunar_day_before_new_year_uses_previous_year() {
        let config = DateTranslatorConfig::from_config(&Config::default());
        let now = Local
            .with_ymd_and_hms(2026, 2, 16, 12, 0, 0)
            .single()
            .expect("local time");
        let candidates = query(&config, "nl", now).expect("lunar");
        assert!(candidates[0].text.starts_with("二〇二五年"));
        assert!(candidates[0].text.contains("腊月"));
    }

    #[test]
    fn disabled_translator_returns_none() {
        let config = DateTranslatorConfig::from_config(&config_with(&[(
            "t9/enable_date_translator",
            "false",
        )]));
        assert!(!config.enabled);
        assert!(query(&config, "rq", fixed_time()).is_none());
    }
}
