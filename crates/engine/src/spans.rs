//! 音节切分点集合，同 C++ `Spans`（`rime/gear/translator_commons.h`）。
//!
//! 用一组递增去重的顶点表示音节边界；与 C++ 一样，`count()` 返回顶点数减一
//! （空时为 0），`previous_stop` / `next_stop` 找不到时返回传入位置本身。

use std::ops::RangeInclusive;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spans {
    vertices: Vec<usize>,
}

impl Spans {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vertices(vertices: Vec<usize>) -> Self {
        let mut spans = Self::default();
        spans.set_vertices(vertices);
        spans
    }

    /// 由 `(start, end)` 区间列表构造，等价于逐个 `add_span`。
    pub fn from_spans(spans: &[(usize, usize)]) -> Self {
        let mut result = Self::default();
        for &(start, end) in spans {
            result.add_span(start, end);
        }
        result
    }

    pub fn add_vertex(&mut self, vertex: usize) {
        if self.vertices.is_empty() || self.vertices.last().is_some_and(|last| *last < vertex) {
            self.vertices.push(vertex);
            return;
        }
        let position = self.vertices.partition_point(|value| *value < vertex);
        if self.vertices.get(position) != Some(&vertex) {
            self.vertices.insert(position, vertex);
        }
    }

    pub fn add_span(&mut self, start: usize, end: usize) {
        self.add_vertex(start);
        self.add_vertex(end);
    }

    pub fn add_spans(&mut self, spans: &Spans) {
        for &vertex in &spans.vertices {
            self.add_vertex(vertex);
        }
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    pub fn vertices(&self) -> &[usize] {
        &self.vertices
    }

    /// 同 C++ `Spans::set_vertices`：直接替换顶点表。
    pub fn set_vertices(&mut self, vertices: Vec<usize>) {
        self.vertices = vertices;
    }

    /// 按 `(start, end)` 窗口列出所有相邻顶点对；只有 0/1 个顶点时为空。
    pub fn as_spans(&self) -> Vec<(usize, usize)> {
        self.vertices
            .windows(2)
            .filter_map(|pair| match pair {
                [start, end] => Some((*start, *end)),
                _ => None,
            })
            .collect()
    }

    pub fn previous_stop(&self, caret_pos: usize) -> usize {
        for &vertex in self.vertices.iter().rev() {
            if vertex < caret_pos {
                return vertex;
            }
        }
        caret_pos
    }

    pub fn next_stop(&self, caret_pos: usize) -> usize {
        for &vertex in &self.vertices {
            if vertex > caret_pos {
                return vertex;
            }
        }
        caret_pos
    }

    /// 同 C++ `Spans::Count()`：顶点数减一。
    pub fn count(&self) -> usize {
        if self.vertices.is_empty() {
            0
        } else {
            self.vertices.len() - 1
        }
    }

    /// 同 C++ `Spans::Count(start_pos, end_pos)`：统计开区间 `(start, end]` 内的顶点数。
    pub fn count_in(&self, start_pos: usize, end_pos: usize) -> usize {
        self.vertices
            .iter()
            .filter(|vertex| **vertex > start_pos && **vertex <= end_pos)
            .count()
    }

    pub fn count_in_range(&self, range: RangeInclusive<usize>) -> usize {
        self.count_in(*range.start(), *range.end())
    }

    pub fn start(&self) -> usize {
        self.vertices.first().copied().unwrap_or(0)
    }

    pub fn end(&self) -> usize {
        self.vertices.last().copied().unwrap_or(0)
    }

    pub fn has_vertex(&self, vertex: usize) -> bool {
        self.vertices.binary_search(&vertex).is_ok()
    }
}
