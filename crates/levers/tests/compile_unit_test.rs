//! 移植自 `librime/test/compile_unit_test.cc`。

use std::sync::{Arc, Mutex};

use levers::compile_unit::{CompileGraph, CompileScheduler, CompileUnit};

fn unit(id: &str, run: impl Fn() -> bool + Send + 'static) -> CompileUnit {
    CompileUnit::new(id, run)
}

#[test]
fn empty_graph() {
    let graph = CompileGraph::new();
    let result = CompileScheduler::new().run(&graph).unwrap();
    assert_eq!(result.success, 0);
    assert_eq!(result.failure, 0);
}

#[test]
fn runs_in_dependency_order() {
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut graph = CompileGraph::new();
    for name in ["first", "second", "third"] {
        let order = Arc::clone(&order);
        assert!(graph.add_unit(unit(name, move || {
            order.lock().unwrap().push(name.to_string());
            true
        })));
    }
    assert!(graph.add_dependency("first", "third"));
    let result = CompileScheduler::new().run(&graph).unwrap();
    assert_eq!(result.success, 3);
    assert_eq!(result.failure, 0);
    let order = order.lock().unwrap();
    let pos = |id: &str| order.iter().position(|value| value == id).unwrap();
    assert!(pos("first") < pos("third"));
}

#[test]
fn serializes_units_sharing_an_output() {
    let active = Arc::new(Mutex::new(0usize));
    let overlapped = Arc::new(Mutex::new(false));
    let mut graph = CompileGraph::new();
    for name in ["first", "second"] {
        let active = Arc::clone(&active);
        let overlapped = Arc::clone(&overlapped);
        let mut unit = unit(name, move || {
            {
                let mut guard = active.lock().unwrap();
                if *guard != 0 {
                    *overlapped.lock().unwrap() = true;
                }
                *guard += 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            *active.lock().unwrap() -= 1;
            true
        });
        unit.add_output("shared");
        assert!(graph.add_unit(unit));
    }
    let result = CompileScheduler::new().run(&graph).unwrap();
    assert_eq!(result.success, 2);
    assert!(!*overlapped.lock().unwrap());
}

#[test]
fn duplicate_outputs_on_same_unit_do_not_create_cycle() {
    let mut graph = CompileGraph::new();
    let mut unit = unit("unit", || true);
    unit.add_output("shared");
    unit.add_output("shared");
    assert!(graph.add_unit(unit));
    let result = CompileScheduler::new().run(&graph).unwrap();
    assert_eq!(result.success, 1);
}

#[test]
fn serialized_units_run_on_calling_thread() {
    let caller = std::thread::current().id();
    let on_caller = Arc::new(Mutex::new(0));
    let mut graph = CompileGraph::new();
    for name in ["first", "second"] {
        let on_caller = Arc::clone(&on_caller);
        assert!(graph.add_unit(unit(name, move || {
            if std::thread::current().id() == caller {
                *on_caller.lock().unwrap() += 1;
            }
            true
        })));
    }
    assert!(graph.add_dependency("first", "second"));
    let result = CompileScheduler::new().run(&graph).unwrap();
    assert_eq!(result.success, 2);
    assert_eq!(*on_caller.lock().unwrap(), 2);
}

#[test]
fn failure_does_not_block_successors() {
    let good_runs = Arc::new(Mutex::new(0));
    let mut graph = CompileGraph::new();
    assert!(graph.add_unit(unit("bad", || false)));
    let good = Arc::clone(&good_runs);
    assert!(graph.add_unit(unit("good", move || {
        *good.lock().unwrap() += 1;
        true
    })));
    assert!(graph.add_dependency("bad", "good"));
    let result = CompileScheduler::new().run(&graph).unwrap();
    assert_eq!(result.success, 1);
    assert_eq!(result.failure, 1);
    assert_eq!(*good_runs.lock().unwrap(), 1);
}

#[test]
fn rejects_invalid_units() {
    let mut graph = CompileGraph::new();
    assert!(!graph.add_unit(CompileUnit::default()));
    assert!(graph.add_unit(unit("a", || true)));
    assert!(!graph.add_unit(unit("a", || true)));
    assert!(graph.add_unit(unit("b", || true)));
    assert!(!graph.add_dependency("missing", "a"));
    assert!(!graph.add_dependency("a", "missing"));
    assert!(graph.add_dependency("a", "b"));
    assert!(graph.add_dependency("a", "a"));
}

#[test]
fn declaration_order_wins_over_contradicting_dependency() {
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut graph = CompileGraph::new();
    for name in ["b", "a"] {
        let order = Arc::clone(&order);
        assert!(graph.add_unit(unit(name, move || {
            order.lock().unwrap().push(name.to_string());
            true
        })));
    }
    assert!(graph.add_dependency("a", "b"));
    let result = CompileScheduler::new().run(&graph).unwrap();
    assert_eq!(result.success, 2);
    assert_eq!(
        *order.lock().unwrap(),
        vec!["b".to_string(), "a".to_string()]
    );
}
