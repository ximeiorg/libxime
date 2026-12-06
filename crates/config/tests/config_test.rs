//! 移植自 `librime/test/config_test.cc` 的只读部分。

use config::Config;

fn fixture() -> Config {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/config_test.yaml");
    Config::load_from_file(path).expect("fixture should load")
}

#[test]
fn config_is_null() {
    let config = fixture();
    assert!(!config.is_null("terrans/tank"));
    assert!(config.is_null("protoss/tank"));
}

#[test]
fn config_get_bool() {
    let config = fixture();
    assert_eq!(config.get_bool("terrans/tank/seiged"), Some(false));
    assert_eq!(config.get_bool("zerg/lurker/burrowed"), Some(true));
}

#[test]
fn config_get_int() {
    let config = fixture();
    assert_eq!(config.get_int("terrans/supply/produced"), Some(28));
    assert_eq!(config.get_int("zerg/zergling/lost"), Some(1234));
}

#[test]
#[allow(clippy::approx_constant)]
fn config_get_double() {
    let config = fixture();
    assert_eq!(config.get_double("terrans/math/pi"), Some(3.1415926));
    assert_eq!(config.get_double("protoss/battery/energy"), Some(10.111));
}

#[test]
fn config_get_string() {
    let config = fixture();
    assert_eq!(
        config.get_string("protoss/residence").as_deref(),
        Some("Aiur")
    );
    assert_eq!(config.get_string("zerg/queen").as_deref(), Some("Kerrigan"));
}

#[test]
fn config_get_list() {
    let config = fixture();
    let list = config.get_list("protoss/air_force").expect("list exists");
    assert_eq!(list.size(), 4);
    assert_eq!(list.get_value_at(0).and_then(|v| v.as_str()), Some("scout"));
    assert_eq!(
        list.get_value_at(3).and_then(|v| v.as_str()),
        Some("arbiter")
    );
}

#[test]
fn config_get_map() {
    let config = fixture();
    let map = config.get_map("terrans/tank/cost").expect("map exists");
    assert!(!map.has_key("rime"));
    assert!(map.has_key("time"));
    assert_eq!(
        map.get_value("time").and_then(|v| v.as_str()),
        Some("30 seconds")
    );
    assert_eq!(map.get_value("mineral").and_then(|v| v.as_i64()), Some(150));
    assert_eq!(map.get_value("gas").and_then(|v| v.as_i64()), Some(100));
}

use config::{ConfigItem, ConfigMap};

#[test]
fn config_round_trip() {
    let path = std::env::temp_dir().join(format!(
        "xime_config_round_trip_{}.yaml",
        std::process::id()
    ));
    let mut config = Config::new();
    assert!(config.set_string("key", "value"));
    config.save_to_file(&path).unwrap();
    let loaded = Config::load_from_file(&path).unwrap();
    assert_eq!(loaded.get_string("key").as_deref(), Some("value"));
    let _ = std::fs::remove_file(path);
}

#[test]
fn config_writer_greetings() {
    let path =
        std::env::temp_dir().join(format!("xime_config_greetings_{}.yaml", std::process::id()));
    let mut config = Config::new();
    assert!(config.set_item("/", ConfigItem::Map(ConfigMap::new())));
    assert!(config.set_string("greetings", "Greetings, Terrans!"));
    assert!(config.set_string("zergs/overmind/greetings", "Zergsss are coming!"));
    assert!(config.set_bool("zergs/going", true));
    assert!(config.set_int("zergs/statistics/population", 1_000_000));
    assert!(!config.set_string("zergs/going/home", "nope"));
    config.save_to_file(&path).unwrap();

    let mut config2 = Config::load_from_file(&path).unwrap();
    assert_eq!(
        config2.get_string("greetings").as_deref(),
        Some("Greetings, Terrans!")
    );
    assert_eq!(
        config2.get_string("zergs/overmind/greetings").as_deref(),
        Some("Zergsss are coming!")
    );
    assert_eq!(config2.get_bool("zergs/going"), Some(true));
    assert_eq!(
        config2.get_int("zergs/statistics/population"),
        Some(1_000_000)
    );
    assert_eq!(config2.get_string("zergs/going/home"), None);

    let population = config2.get_int("zergs/statistics/population").unwrap();
    assert!(config2.set_int("zergs/statistics/population", population / 2));
    assert!(config2.set_string("protoss/residence", "Aiur"));
    assert!(config2.set_item("zergs/overmind", ConfigItem::Null));
    config2.save_to_file(&path).unwrap();

    let config3 = Config::load_from_file(&path).unwrap();
    assert_eq!(
        config3.get_int("zergs/statistics/population"),
        Some(500_000)
    );
    assert_eq!(
        config3.get_string("protoss/residence").as_deref(),
        Some("Aiur")
    );
    assert_eq!(config3.get_string("zergs/overmind/greetings"), None);
    assert!(config3.get_map("zergs/overmind").is_none());
    let _ = std::fs::remove_file(path);
}

#[test]
fn config_list_key_path() {
    let mut config = Config::new();
    assert!(config.set_int("list/@next/id", 1));
    assert!(config.set_int("list/@last/value", 100));
    assert!(config.set_int("list/@next/id", 2));
    assert!(config.set_int("list/@last/value", 200));
    assert_eq!(config.get_list("list").map(|l| l.size()), Some(2));
    assert_eq!(config.get_int("list/@0/value"), Some(100));
    assert_eq!(config.get_int("list/@1/value"), Some(200));

    assert!(config.set_int("list/@before 0/id", 3));
    assert!(config.set_int("list/@0/value", 50));
    assert!(config.set_int("list/@after last/id", 4));
    assert!(config.set_int("list/@last/value", 400));
    assert_eq!(config.get_list("list").map(|l| l.size()), Some(4));
    assert_eq!(config.get_int("list/@0/value"), Some(50));
    assert_eq!(config.get_int("list/@1/value"), Some(100));
    assert_eq!(config.get_int("list/@2/value"), Some(200));
    assert_eq!(config.get_int("list/@3/value"), Some(400));

    config.get_list_mut("list").unwrap().clear();
    assert_eq!(config.get_list("list").map(|l| l.size()), Some(0));
    assert!(config.set_int("list/@after last/id", 5));
    assert_eq!(config.get_list("list").map(|l| l.size()), Some(1));
    assert_eq!(config.get_int("list/@last/id"), Some(5));

    config.get_list_mut("list").unwrap().clear();
    assert_eq!(config.get_list("list").map(|l| l.size()), Some(0));
    assert!(config.set_int("list/@before last/id", 6));
    assert_eq!(config.get_list("list").map(|l| l.size()), Some(1));
    assert_eq!(config.get_int("list/@last/id"), Some(6));
}

#[test]
fn operations() {
    use config::{ConfigItem, ConfigList, ConfigMap};

    let mut config = Config::new();
    assert!(config.set_string("str", "STR"));
    assert!(config.set_bool("nested/bool", true));
    assert!(config.set_int("nested/int", 1_000_000));
    assert!(config.set_string("nested/greetings", "Hello!"));

    let mut first = ConfigMap::new();
    first.insert("abc", "ABC");
    let mut second = ConfigMap::new();
    second.insert("abc", "ZYX");
    let mut fourth = ConfigMap::new();
    fourth.insert("abc", "123");
    let mut list = ConfigList::new();
    assert!(list.append(ConfigItem::Map(first)));
    assert!(list.append(ConfigItem::Map(second)));
    assert!(list.append(ConfigItem::Value("Hello!".into())));
    assert!(list.append(ConfigItem::Map(fourth)));
    assert!(config.set_item("list", ConfigItem::List(list)));

    assert!(config.clear_item("str"));
    assert!(config.is_null("str"));
    assert_eq!(config.get_bool("nested/bool"), Some(true));
    assert_eq!(config.get_int("nested/int"), Some(1_000_000));
    assert_eq!(
        config.get_string("nested/greetings").as_deref(),
        Some("Hello!")
    );
    assert!(config.is_list("list"));
    assert_eq!(config.get_list_size("list"), 4);
    assert_eq!(config.get_string("list/3/abc").as_deref(), Some("123"));
    assert_eq!(config.get_string("list/2").as_deref(), Some("Hello!"));
    assert!(config.modified());

    let path = std::env::temp_dir().join(format!("xime_configxx_test_{}.yaml", std::process::id()));
    assert!(config.save_to_file(&path).is_ok());
    let mut loaded = Config::load_from_file(&path).unwrap();
    assert!(loaded.is_null("str"));
    assert!(!loaded.modified());
    assert_eq!(
        loaded.get_string("nested/greetings").as_deref(),
        Some("Hello!")
    );
    loaded
        .get_list_mut("list")
        .unwrap()
        .append(ConfigItem::Value("orz".into()));
    assert!(loaded.modified());
    let _ = std::fs::remove_file(path);
}
