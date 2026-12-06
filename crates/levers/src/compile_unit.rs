//! 编译单元图与调度器，对应 `src/rime/lever/compile_unit.{h,cc}`。
//!
//! 当前实现顺序调度：依赖、共享输出串行化、声明顺序优先、失败不阻塞后继。

use std::collections::{BTreeMap, VecDeque};

type RunFn = Box<dyn Fn() -> bool + Send>;

#[derive(Default)]
pub struct CompileUnit {
    id: String,
    run: Option<RunFn>,
    prerequisites: Vec<usize>,
    outputs: Vec<String>,
    estimated_memory: u64,
}

impl CompileUnit {
    pub fn new(id: impl Into<String>, run: impl Fn() -> bool + Send + 'static) -> Self {
        Self {
            id: id.into(),
            run: Some(Box::new(run)),
            prerequisites: Vec::new(),
            outputs: Vec::new(),
            estimated_memory: 0,
        }
    }

    pub fn with_estimated_memory(mut self, bytes: u64) -> Self {
        self.estimated_memory = bytes;
        self
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn prerequisites(&self) -> &[usize] {
        &self.prerequisites
    }

    pub fn outputs(&self) -> &[String] {
        &self.outputs
    }

    pub fn estimated_memory(&self) -> u64 {
        self.estimated_memory
    }

    pub fn add_output(&mut self, output: impl Into<String>) {
        self.outputs.push(output.into());
    }
}

#[derive(Default)]
pub struct CompileGraph {
    units: Vec<CompileUnit>,
    unit_index: BTreeMap<String, usize>,
}

impl CompileGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_unit(&mut self, unit: CompileUnit) -> bool {
        if unit.id.is_empty() || unit.run.is_none() {
            return false;
        }
        if self.unit_index.contains_key(&unit.id) {
            return false;
        }
        self.unit_index.insert(unit.id.clone(), self.units.len());
        self.units.push(unit);
        true
    }

    pub fn add_dependency(&mut self, prerequisite: &str, dependent: &str) -> bool {
        let (&prerequisite_index, &dependent_index) = match (
            self.unit_index.get(prerequisite),
            self.unit_index.get(dependent),
        ) {
            (Some(prerequisite_index), Some(dependent_index)) => {
                (prerequisite_index, dependent_index)
            }
            _ => return false,
        };
        // Declaration order wins; ignored requests still succeed.
        if prerequisite_index >= dependent_index {
            return true;
        }
        let prerequisites = &mut self.units[dependent_index].prerequisites;
        if !prerequisites.contains(&prerequisite_index) {
            prerequisites.push(prerequisite_index);
        }
        true
    }

    pub fn size(&self) -> usize {
        self.units.len()
    }

    pub fn unit(&self, index: usize) -> &CompileUnit {
        &self.units[index]
    }
}

#[derive(Default)]
pub struct CompileScheduler;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompileResult {
    pub success: usize,
    pub failure: usize,
}

impl CompileScheduler {
    pub fn new() -> Self {
        Self
    }

    /// 返回 `None` 表示依赖图有环。
    pub fn run(&self, graph: &CompileGraph) -> Option<CompileResult> {
        let count = graph.size();
        if count == 0 {
            return Some(CompileResult::default());
        }

        let mut successors = vec![Vec::new(); count];
        let mut indegree = vec![0usize; count];
        let add_edge = |from: usize,
                        to: usize,
                        successors: &mut Vec<Vec<usize>>,
                        indegree: &mut Vec<usize>| {
            if from == to || successors[from].contains(&to) {
                return;
            }
            successors[from].push(to);
            indegree[to] += 1;
        };
        for (index, unit) in graph.units.iter().enumerate() {
            for &prerequisite in &unit.prerequisites {
                if prerequisite >= count {
                    return None;
                }
                add_edge(prerequisite, index, &mut successors, &mut indegree);
            }
        }
        // Units writing the same output are chained in declaration order.
        let mut last_writer: BTreeMap<&str, usize> = BTreeMap::new();
        for (index, unit) in graph.units.iter().enumerate() {
            for output in &unit.outputs {
                if let Some(&previous) = last_writer.get(output.as_str()) {
                    add_edge(previous, index, &mut successors, &mut indegree);
                }
                last_writer.insert(output.as_str(), index);
            }
        }

        let mut remaining = indegree.clone();
        let mut ready: VecDeque<usize> = (0..count).filter(|&i| remaining[i] == 0).collect();
        let mut visited = 0usize;
        while let Some(index) = ready.pop_front() {
            visited += 1;
            for &successor in &successors[index] {
                remaining[successor] -= 1;
                if remaining[successor] == 0 {
                    ready.push_back(successor);
                }
            }
        }
        if visited != count {
            return None;
        }

        let mut result = CompileResult::default();
        let mut ready: VecDeque<usize> = (0..count).filter(|&i| indegree[i] == 0).collect();
        while let Some(index) = ready.pop_front() {
            let unit = &graph.units[index];
            let ok = unit.run.as_ref().is_some_and(|run| run());
            if ok {
                result.success += 1;
            } else {
                result.failure += 1;
            }
            for &successor in &successors[index] {
                indegree[successor] -= 1;
                if indegree[successor] == 0 {
                    ready.push_back(successor);
                }
            }
        }
        Some(result)
    }
}
