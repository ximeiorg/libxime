//! 移植自 `librime/test/component_test.cc`。

use std::sync::Arc;

use engine::component::Component;
use engine::registry::Registry;

trait Greeting {
    fn say(&self) -> String;
}

struct Hello {
    word: String,
    name: String,
}

impl Greeting for Hello {
    fn say(&self) -> String {
        format!("{}, {}!", self.word, self.name)
    }
}

struct HelloComponent {
    word: String,
}

impl HelloComponent {
    fn new(word: &str) -> Self {
        Self {
            word: word.to_string(),
        }
    }
}

impl Component<Hello, &str> for HelloComponent {
    fn create(&self, name: &str) -> Hello {
        Hello {
            word: self.word.clone(),
            name: name.to_string(),
        }
    }
}

#[test]
fn using_component() {
    let registry = Registry::instance();
    registry.register("test_hello", Arc::new(HelloComponent::new("hello")));
    registry.register(
        "test_morning",
        Arc::new(HelloComponent::new("good morning")),
    );

    let hello = registry
        .find::<HelloComponent>("test_hello")
        .expect("hello component");
    let morning = registry
        .find::<HelloComponent>("test_morning")
        .expect("morning component");
    assert_eq!(hello.create("michael").say(), "hello, michael!");
    assert_eq!(morning.create("michael").say(), "good morning, michael!");

    registry.unregister("test_hello");
    registry.unregister("test_morning");
}

#[test]
fn unknown_component() {
    assert!(!Registry::instance().contains("test_unknown"));
    assert!(
        Registry::instance()
            .find::<HelloComponent>("test_unknown")
            .is_none()
    );
}
