//! 移植自上游 `Spans` 语义的单元测试。

use engine::spans::Spans;

#[test]
fn vertices_are_sorted_and_deduplicated() {
    let mut spans = Spans::new();
    spans.add_vertex(5);
    spans.add_vertex(2);
    spans.add_vertex(5);
    spans.add_vertex(0);
    spans.add_vertex(2);
    assert_eq!(spans.vertices(), &[0, 2, 5]);
    assert_eq!(spans.start(), 0);
    assert_eq!(spans.end(), 5);
    assert_eq!(spans.count(), 2);
}

#[test]
fn add_span_and_add_spans_merge_vertices() {
    let mut spans = Spans::new();
    spans.add_span(0, 2);
    spans.add_span(2, 5);
    assert_eq!(spans.vertices(), &[0, 2, 5]);
    let mut other = Spans::from_vertices(vec![3, 7]);
    spans.add_spans(&other);
    assert_eq!(spans.vertices(), &[0, 2, 3, 5, 7]);
    other.clear();
    assert!(other.is_empty());
    assert_eq!(other.count(), 0);
    assert_eq!(other.start(), 0);
    assert_eq!(other.end(), 0);
}

#[test]
fn stops_move_to_adjacent_vertices() {
    let spans = Spans::from_vertices(vec![0, 2, 5, 8]);
    assert_eq!(spans.previous_stop(8), 5);
    assert_eq!(spans.previous_stop(7), 5);
    assert_eq!(spans.previous_stop(5), 2);
    assert_eq!(spans.previous_stop(0), 0);
    assert_eq!(spans.next_stop(0), 2);
    assert_eq!(spans.next_stop(1), 2);
    assert_eq!(spans.next_stop(5), 8);
    assert_eq!(spans.next_stop(8), 8);
}

#[test]
fn count_uses_half_open_interval() {
    let spans = Spans::from_vertices(vec![0, 2, 5, 8]);
    assert_eq!(spans.count(), 3);
    assert_eq!(spans.count_in(0, 5), 2);
    assert_eq!(spans.count_in(2, 8), 2);
    assert_eq!(spans.count_in(2, 5), 1);
    assert_eq!(spans.count_in(8, 12), 0);
}

#[test]
fn has_vertex_and_as_spans() {
    let spans = Spans::from_spans(&[(0, 2), (2, 5)]);
    assert!(spans.has_vertex(2));
    assert!(!spans.has_vertex(3));
    assert_eq!(spans.as_spans(), vec![(0, 2), (2, 5)]);
    let single = Spans::from_vertices(vec![4]);
    assert_eq!(single.count(), 0);
    assert!(single.as_spans().is_empty());
    assert_eq!(single.start(), 4);
    assert_eq!(single.end(), 4);
}
