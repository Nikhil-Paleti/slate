//! The shared parser cases in fixtures/parsers.json, which the web app's
//! tests run too (web/src/lib/parsers.test.ts). Every case holds here; a
//! case's "web" entry only says where the web app answers otherwise.

use jiff::civil::Date;
use serde_json::Value;
use slate_core::{clock, dates, duration, labels, order, priority, repeat::Rule};

fn cases(group: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(include_str!("../fixtures/parsers.json")).unwrap();
    all[group].as_array().unwrap().clone()
}

fn today() -> Date {
    let all: Value = serde_json::from_str(include_str!("../fixtures/parsers.json")).unwrap();
    all["today"].as_str().unwrap().parse().unwrap()
}

fn text(c: &Value) -> &str {
    c["text"].as_str().unwrap()
}

#[test]
fn durations() {
    for c in cases("durations") {
        let got = match duration::minutes(text(&c), c["day"].as_i64()) {
            Ok(m) => serde_json::json!({ "minutes": m }),
            Err(duration::Error::Unreadable) => serde_json::json!({ "error": "unreadable" }),
            Err(duration::Error::NeedsDay) => serde_json::json!({ "error": "needs_day" }),
            Err(duration::Error::OutOfRange) => serde_json::json!({ "error": "out_of_range" }),
        };
        let key = if c.get("minutes").is_some() {
            "minutes"
        } else {
            "error"
        };
        assert_eq!(got[key], c[key], "{c}");
    }
}

#[test]
fn clocks() {
    for c in cases("clocks") {
        assert_eq!(clock::hhmm(text(&c)).as_deref(), c["time"].as_str(), "{c}");
    }
}

#[test]
fn dates() {
    let today = today();
    for c in cases("dates") {
        let got = dates::whole(text(&c), today).map(|d| d.to_string());
        assert_eq!(got.as_deref(), c["date"].as_str(), "{c}");
    }
}

#[test]
fn spans() {
    let today = today();
    for c in cases("spans") {
        let words: Vec<&str> = text(&c).split_whitespace().collect();
        let got = dates::read_days(&words, today).filter(|(.., take)| *take == words.len());
        let day = |d: Option<Date>| d.map(|d| d.to_string());
        assert_eq!(day(got.map(|g| g.0)).as_deref(), c["from"].as_str(), "{c}");
        assert_eq!(
            day(got.and_then(|g| g.1)).as_deref(),
            c["to"].as_str(),
            "{c}"
        );
    }
}

#[test]
fn priorities() {
    for c in cases("priorities") {
        assert_eq!(priority::parse(text(&c)), c["priority"].as_i64(), "{c}");
    }
}

#[test]
fn order_keys() {
    for c in cases("order") {
        let a = c["a"].as_str().unwrap();
        let got = order::between(a, c["b"].as_str());
        assert_eq!(got.as_deref(), c["key"].as_str(), "{c}");
    }
}

#[test]
fn label_colors() {
    for c in cases("label_colors") {
        assert_eq!(
            labels::color(c["name"].as_str().unwrap()),
            c["color"].as_str().unwrap(),
            "{c}"
        );
    }
}

#[test]
fn repeats() {
    for c in cases("repeats") {
        let rule = Rule::from_json(&c["rule"]).unwrap();
        let day = |key: &str| c[key].as_str().unwrap().parse::<Date>().unwrap();
        assert_eq!(rule.next(day("after")), Some(day("next")), "{c}");
        assert_eq!(rule.from(day("next")), Some(day("next")), "{c}");
        let says = c["says"].as_str().unwrap();
        assert_eq!(rule.to_string(), says.replacen('E', "e", 1), "{c}");
        assert_eq!(rule.to_json(), c["rule"], "{c}");
    }
}

#[test]
fn repeat_words() {
    for c in cases("repeat_words") {
        let words: Vec<&str> = text(&c).split_whitespace().collect();
        let Some((often, take)) = slate_core::repeat::read(&words) else {
            assert!(c["rule"].is_null(), "{c}");
            continue;
        };
        let rule = often.rule(today());
        assert_eq!(rule.to_json(), c["rule"], "{c}");
        let from = rule.from(today()).unwrap().to_string();
        assert_eq!(from, c["from"].as_str().unwrap(), "{c}");
        let left = words[take..].join(" ");
        assert_eq!(left, c["left"].as_str().unwrap_or_default(), "{c}");
    }
}
