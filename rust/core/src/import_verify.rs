//! Compare the exported JSON and the Worker response without depending on
//! record order, object key order, or the spelling of exact JS integers.
use serde_json::Value;
use std::collections::BTreeMap;

fn equivalent(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) if x.is_f64() != y.is_f64() => {
            let (integer, float) = if x.is_f64() { (y, x) } else { (x, y) };
            integer.as_i64().is_some_and(|n| {
                n.unsigned_abs() <= 9_007_199_254_740_991 && Some(n as f64) == float.as_f64()
            })
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| equivalent(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, p)| y.get(k).is_some_and(|q| equivalent(p, q)))
        }
        _ => a == b,
    }
}

type Key<'a> = (&'a str, &'a str, &'a str);
fn index(rows: &[Value]) -> Result<BTreeMap<Key<'_>, &Value>, String> {
    let mut result = BTreeMap::new();
    for row in rows {
        let field = |k: &str| {
            row[k]
                .as_str()
                .ok_or_else(|| "Некорректный ключ записи".to_owned())
        };
        let key = (field("kind")?, field("parent")?, field("id")?);
        if key.2.is_empty() || !row["body"].is_object() {
            return Err("Повреждённая запись".into());
        }
        if result.insert(key, row).is_some() {
            return Err("Повторяющийся ключ записи".into());
        }
    }
    Ok(result)
}

pub fn verify(expected: &[Value], actual: &[Value]) -> Result<(), String> {
    let src = index(expected)?;
    let dest = index(actual)?;
    if src.len() != dest.len() {
        return Err(format!(
            "Ожидалось записей — {}, в D1 — {}",
            src.len(),
            dest.len()
        ));
    }
    for (key, row) in src {
        let kind = match key.0 {
            "task" => "задачи",
            "list" => "списки",
            "event" => "события",
            "calendar" => "календари",
            "layer" => "настройки",
            _ => "прочее",
        };
        let other = dest
            .get(&key)
            .ok_or_else(|| format!("Нет записи в D1 · {kind}"))?;
        if !equivalent(row, other) {
            return Err(format!("Содержимое отличается · {kind}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn worker_conversion() {
        let layer = json!({"kind":"layer","parent":"","id":"main","body":{"tasks":{"tmp":{"gone":true,"t":1789000000000.0}}}});
        let returned = json!({"parent":"","id":"main","body":{"tasks":{"tmp":{"t":1789000000000_i64,"gone":true}}},"kind":"layer"});
        assert_ne!(layer, returned);
        let task = json!({"kind":"task","parent":"l","id":"a","body":{"title":"тест"}});
        assert!(verify(&[layer, task.clone()], &[task, returned]).is_ok());
    }
    #[test]
    fn real_changes_rejected() {
        let row = json!({"kind":"event","parent":"c","id":"e","body":{"items":[1,2],"t":1789000000000.0}});
        let src = std::slice::from_ref(&row);
        assert!(verify(src, &[]).is_err());
        assert!(verify(src, &[row.clone(), row.clone()]).is_err());
        for (k, v) in [
            ("items", json!([2, 1])),
            ("t", json!(1789000000001_i64)),
            ("t", json!("1789000000000")),
        ] {
            let mut changed = row.clone();
            changed["body"][k] = v;
            assert!(verify(src, &[changed]).is_err());
        }
        let mut moved = row.clone();
        moved["parent"] = json!("another");
        assert!(verify(src, &[moved]).is_err());
        assert!(!equivalent(
            &json!(9007199254740993_u64),
            &json!(9007199254740992.0)
        ));
    }
}
