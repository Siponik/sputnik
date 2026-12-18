//! Linked views only project source records. Never insert copies into Tasks.
use crate::j::*;
use std::collections::HashSet;

pub fn visible(
    cfg: &Value,
    source: &str,
    target: &str,
    meta: &Value,
    tags: &[String],
    process: &str,
    me: &str,
) -> bool {
    if source == target {
        return true;
    }
    if let Some(pin) = meta["placements"][target]["pin"].as_bool() {
        return pin;
    }
    if cfg["sources"][source] != true {
        return false;
    }
    let who = s(&meta["who"]);
    if cfg["mine"] == true
        && (source.starts_with("sh:") && who.is_empty() || !who.is_empty() && who != me)
    {
        return false;
    }
    let matches = |key: &str, value: &str| {
        let term = s(&cfg[key]).trim().to_lowercase();
        term.is_empty() || value.to_lowercase().contains(&term)
    };
    matches("person", who)
        && matches("process", process)
        && matches(
            "area",
            &format!("{} {}", s(&meta["project"]), tags.join(" ")),
        )
}

pub fn cycle(tasks: &Value, root: &str, child: &str) -> bool {
    let mut stack = vec![child.to_string()];
    let mut visited = HashSet::new();
    while let Some(id) = stack.pop() {
        if id == root {
            return true;
        }
        if visited.insert(id.clone()) {
            for field in ["needs", "group"] {
                stack.extend(a(&tasks[id.as_str()][field]).iter().map(text));
            }
        }
    }
    false
}

pub fn threshold(cfg: &Value, stage: &str) -> i64 {
    cfg["days"][stage]
        .as_i64()
        .or_else(|| cfg["limit"].as_i64())
        .unwrap_or(5)
        .clamp(1, 365)
}

/// Sample only completed intervals. A return to a previous stage starts another interval.
pub fn estimates(logs: &[&Value], stages: &[String]) -> Vec<Option<f64>> {
    stages
        .iter()
        .map(|stage| {
            let mut sample: Vec<_> = logs
                .iter()
                .flat_map(|log| a(log).windows(2))
                .filter(|pair| pair[0]["stage"] == stage.as_str())
                .filter_map(|pair| Some((n(&pair[1]["at"])? - n(&pair[0]["at"])?) / 86400000.))
                .filter(|v| *v > 0. && v.is_finite())
                .collect();
            sample.sort_by(f64::total_cmp);
            if sample.len() < 3 {
                None
            } else {
                Some((sample[(sample.len() - 1) / 2] + sample[sample.len() / 2]) / 2.)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_mode_overrides_and_filters() {
        let cfg = json!({"sources":{"a":true},"area":"арт","process":"3D","person":"art"});
        let show = |m: &Value| visible(&cfg, "a", "b", m, &["Арт".to_string()], "3d-ассеты", "me");
        assert!(show(&json!({"who":"artist"})));
        assert!(!show(&json!({"who":"dev"})));
        assert!(!show(
            &json!({"who":"artist","placements":{"b":{"pin":false}}})
        ));
        assert!(show(&json!({"placements":{"b":{"pin":true}}})));
    }
    #[test]
    fn mixed_cycles() {
        let v = json!({"a":{"group":["b"]},"b":{"needs":["c"]}});
        assert!(cycle(&v, "c", "a"));
        assert!(cycle(&v, "a", "a"));
        assert!(!cycle(&v, "a", "c"));
    }
    #[test]
    fn history_minimum_and_threshold() {
        let log = json!([{"stage":"a","at":0},{"stage":"b","at":86400000}]);
        let stages = vec!["a".into(), "b".into()];
        assert_eq!(estimates(&[&log], &stages), vec![None, None]);
        assert_eq!(
            estimates(&[&log, &log, &log], &stages),
            vec![Some(1.), None]
        );
        assert_eq!(threshold(&json!({"days":{"a":3}}), "a"), 3);
    }
}

/// Only the latest decision for this track and this visit to a stage is active.
pub fn review<'a>(meta: &'a Value, track: &str, stage: &str, log: &Value) -> &'a Value {
    let entered = a(log).last().and_then(|e| n(&e["at"])).unwrap_or_default();
    a(&meta["pipeReviews"]).iter().rev().find(|e| e["track"] == track)
        .filter(|e| e["stage"] == stage && n(&e["at"]).unwrap_or_default() >= entered
            && e["who"] == meta["who"] && e["watcher"] == meta["watcher"])
        .unwrap_or(&NULL)
}

pub fn review_target(meta: &Value, current: &Value, me: &str, action: &str,
                     comment: &str, index: usize, count: usize) -> Option<usize> {
    let who = s(&meta["who"]);
    let watcher = s(&meta["watcher"]);
    if who.is_empty() || watcher.is_empty() || who == watcher || index >= count { return None; }
    let pending = current["action"] == "request";
    match action {
        "request" if me == who && !pending && index + 1 < count => Some(index),
        "accept" if me == watcher && pending && index + 1 < count => Some(index + 1),
        "fix" if me == watcher && pending && !comment.trim().is_empty() => Some(index),
        "back" if me == watcher && !comment.trim().is_empty() => index.checked_sub(1),
        _ => None,
    }
}

#[test]
fn pipeline_review_roles_and_stage_visits() {
    let mut m = json!({"who":"artist","watcher":"lead"});
    let target = |m:&Value, actor, action, msg, i| review_target(m,review(m,"art","uv",&NULL),actor,action,msg,i,3);
    assert_eq!(target(&m,"lead","request","",1),None);
    assert_eq!(target(&m,"artist","request","",1),Some(1));
    assert_eq!(target(&m,"artist","request","",2),None);
    m["pipeReviews"] = json!([{"track":"art","stage":"uv","at":9,"action":"request","who":"artist","watcher":"lead"}]);
    assert_eq!(target(&m,"artist","request","",1),None);
    assert_eq!(target(&m,"artist","accept","",1),None);
    assert_eq!(target(&m,"lead","accept","",1),Some(2));
    assert_eq!(target(&m,"lead","fix","  ",1),None);
    assert_eq!(target(&m,"lead","fix","шов",1),Some(1));
    assert_eq!(target(&m,"lead","back","шов",1),Some(0));
    assert_eq!(target(&m,"lead","back","шов",0),None);
    assert!(review(&m,"other","uv",&NULL).is_null());
    assert!(review(&m,"art","uv",&json!([{"at":10}])).is_null());
    m["watcher"] = json!("other");
    assert!(review(&m,"art","uv",&NULL).is_null());
}

#[test]
fn pipeline_review_survives_shared_sync() {
    use crate::sharedcore as shared;
    let meta = json!({"who":"artist","watcher":"lead","pipeReviews":[{
        "track":"sh:art","stage":"uv","at":20,"who":"artist","watcher":"lead",
        "action":"fix","comment":"Убрать шов"
    }]});
    let rec = shared::edit(&json!({"k":"task1","f":{},"ft":{}}),
        &Value::Object(shared::shared_of(&meta,"task")), Some(21.0));
    let remote = shared::from_event(&shared::to_event(&rec));
    assert_eq!(remote["ft"]["$pipeReviews"].as_f64(), Some(21.0));
    let received = shared::layer_of(&remote);
    let current = review(&received,"sh:art","uv",&NULL);
    assert_eq!(current["comment"],"Убрать шов");
    assert_eq!(review_target(&received,current,"artist","request","",1,3),Some(1));
}
