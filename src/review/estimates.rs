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
/// time, the two sums, and the tasks furthest off. Null
/// when no task has both. `untimed` counts the finished ones with no time
/// on them.
pub fn estimates(work: &HashMap<String, Work>, days: &Days) -> (Value, usize) {
    let done = work
        .values()
        .filter(|w| w.done_at().is_some_and(|at| days.holds(at)));
    let (mut both, mut untimed) = (Vec::new(), 0);
    for w in done {
        let ms = w.time_ms;
        if ms == 0 {
            untimed += 1;
            continue;
        }
        if let Some(minutes) = w.estimate.filter(|m| *m > 0) {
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
