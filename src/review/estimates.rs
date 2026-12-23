//! How long finished work took beside its estimates, and which finished
//! work has no time to go by.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::Days;
use super::work::Work;

/// The most that are listed as furthest off.
const LISTED: usize = 5;

const MINUTE: i64 = 60_000;

/// `estimates`: over the finished tasks that have both an estimate and
/// time, the two sums, and the tasks furthest off. A task's time takes in
/// its subtasks', so a subtask of an estimated task isn't counted again.
/// Null when no task has both. `untimed` counts the finished ones with no
/// time on them, their subtasks or their parent.
pub fn estimates(work: &HashMap<String, Work>, days: &Days) -> (Value, usize) {
    let mut below: HashMap<&str, i64> = HashMap::new();
    for w in work.values() {
        if let Some(parent) = &w.parent {
            *below.entry(parent).or_default() += w.time_ms;
        }
    }
    let spent = |w: &Work| w.time_ms + below.get(w.id.as_str()).copied().unwrap_or(0);
    let parent = |w: &Work| w.parent.as_ref().and_then(|p| work.get(p));

    let done = work
        .values()
        .filter(|w| w.done_at().is_some_and(|at| days.holds(at)));
    let (mut both, mut untimed) = (Vec::new(), 0);
    for w in done {
        let ms = spent(w);
        if ms == 0 {
            untimed += usize::from(parent(w).is_none_or(|p| spent(p) == 0));
            continue;
        }
        let in_parents = parent(w).is_some_and(|p| p.estimate.is_some());
        if let Some(minutes) = w.estimate.filter(|m| *m > 0 && !in_parents) {
            both.push((w, minutes, ms));
        }
    }
    if both.is_empty() {
        return (Value::Null, untimed);
    }
    let off = |(_, minutes, ms): &(&Work, i64, i64)| (ms - minutes * MINUTE).abs();
    let sums = both
        .iter()
        .fold((0, 0), |(m, t), (_, minutes, ms)| (m + minutes, t + ms));
    both.sort_by(|a, b| off(b).cmp(&off(a)).then_with(|| a.0.id.cmp(&b.0.id)));
    let list: Vec<Value> = both
        .iter()
        .filter(|b| off(b) >= MINUTE)
        .take(LISTED)
        .map(|(w, minutes, ms)| {
            let mut item = w.named();
            item["estimate"] = json!(minutes);
            item["time_ms"] = json!(ms);
            item
        })
        .collect();
    let out = json!({
        "tasks": both.len(), "estimate": sums.0, "time_ms": sums.1, "furthest_off": list,
    });
    (out, untimed)
}
