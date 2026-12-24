//! One made-up week in May 2026, Monday the 4th to Sunday the 10th, looked
//! at on the Monday after.

use jiff::civil::{Date, date};
use serde_json::{Value, json};

use super::{Days, review};

use crate::engine::{Author, Change};
use crate::hlc::Hlc;
use crate::testutil::TestApp;

const HOUR: i64 = 3_600_000;

/// `hour` on the clock on that day of May, as Unix ms.
fn at(day: i8, hour: i64) -> i64 {
    let (start, _) = crate::timer::days_ms(date(2026, 5, day), date(2026, 5, day)).unwrap();
    start + (hour - 4) * HOUR
}

/// A slate that kept changes from the start, for writing as him or an agent.
struct Week {
    app: TestApp,
    count: u32,
}

impl Week {
    async fn new() -> Week {
        let app = TestApp::new().await;
        app.engine
            .db
            .call(|c| Ok(c.execute("UPDATE task_activity_since SET at = 0", [])?))
            .await
            .unwrap();
        Week { app, count: 0 }
    }

    async fn write(&mut self, who: &str, ms: i64, entity: &str, id: &str, fields: Value) {
        let mut changes = Vec::new();
        for (field, value) in fields.as_object().unwrap() {
            self.count += 1;
            let hlc = Hlc {
                ms: ms as u64,
                counter: self.count,
                node: "mac".into(),
            };
            changes.push(Change {
                entity: entity.into(),
                id: id.into(),
                field: field.clone(),
                value: value.clone(),
                hlc: hlc.to_string(),
            });
        }
        let mut author = match who {
            "slate" => Author::server(),
            _ => Author::user("Nikhil"),
        };
        author.agent = (!matches!(who, "me" | "slate")).then(|| who.to_owned());
        let out = self.app.engine.push(author, "mac".into(), changes).await;
        for o in out.unwrap() {
            assert_eq!(serde_json::to_value(o).unwrap()["result"], "accepted");
        }
    }

    async fn task(&mut self, id: &str, ms: i64, fields: Value) {
        let mut all = json!({"title": id, "status": "todo"});
        all.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        self.write("me", ms, "task", id, all).await;
    }

    async fn set(&mut self, id: &str, ms: i64, fields: Value) {
        self.write("me", ms, "task", id, fields).await;
    }

    async fn spend(&mut self, task: &str, ms: i64, minutes: i64) {
        let id = format!("e{}", self.count);
        let fields = json!({"ended_at": ms + minutes * 60_000, "started_at": ms, "task_id": task});
        self.write("me", ms + minutes * 60_000, "timeentry", &id, fields)
            .await;
    }

    async fn review(&self, from: Date, to: Date) -> Value {
        self.app
            .engine
            .db
            .call(move |c| {
                let days = Days::new(from, to)?;
                let before = days.before(None)?;
                let today = date(2026, 5, 11);
                Ok(review(c, &days, &before, today)?)
            })
            .await
            .unwrap()
    }

    async fn the_week(&self) -> Value {
        self.review(date(2026, 5, 4), date(2026, 5, 10)).await
    }
}

fn titles(list: &Value) -> Vec<&str> {
    let list = list.as_array().unwrap();
    list.iter().map(|t| t["title"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn says_what_was_done_and_where() {
    let mut w = Week::new().await;
    let long_ago = at(1, 10);
    w.write("me", long_ago, "space", "home", json!({"name": "Home"}))
        .await;
    let shed = json!({"name": "Shed", "space_id": "home"});
    w.write("me", long_ago, "topic", "shed", shed).await;
    w.task("saw", long_ago, json!({"topic_id": "shed"})).await;
    w.task("nail", long_ago, json!({"topic_id": "shed"})).await;
    w.task("tap", long_ago, json!({"space_id": "home"})).await;
    w.task("papers", long_ago, json!({})).await;
    w.task("early", long_ago, json!({})).await;
    w.task("no", long_ago, json!({})).await;
    w.set("early", at(2, 12), json!({"status": "done"})).await;
    w.set("saw", at(5, 20), json!({"status": "done"})).await;
    w.write("Codex", at(6, 20), "task", "tap", json!({"status": "done"}))
        .await;
    w.set("no", at(6, 21), json!({"status": "canceled"})).await;
    w.spend("saw", at(5, 18), 90).await;
    w.spend("nail", at(6, 18), 30).await;
    // Past 4 AM: two hours of this are Thursday's, one is Friday's.
    w.spend("papers", at(7, 26), 180).await;

    let r = w.the_week().await;
    assert_eq!((&r["done"], &r["done_by_agents"]), (&json!(2), &json!(1)));
    assert_eq!((&r["canceled"], &r["done_untimed"]), (&json!(1), &json!(1)));
    assert_eq!(r["time_ms"], 5 * HOUR);
    assert_eq!(r["previous"]["done"], 1, "{}", r["previous"]);
    assert_eq!(r["previous"]["from"], "2026-04-27");

    let home = &r["spaces"][0];
    assert_eq!(home["space"]["name"], "Home");
    assert_eq!(
        (&home["done"], &home["time_ms"]),
        (&json!(2), &json!(2 * HOUR))
    );
    let shed = &home["topics"][0];
    assert_eq!(shed["topic"]["name"], "Shed");
    assert_eq!(titles(&shed["done"]), ["saw"]);
    assert_eq!(shed["done"][0]["time_ms"], 90 * 60_000);
    assert_eq!(
        titles(&shed["worked_on"]),
        ["nail"],
        "open, with time on it"
    );
    assert_eq!(home["topics"][1]["topic"], Value::Null);
    assert_eq!(home["topics"][1]["done"][0]["agent"], "Codex");
    assert_eq!(
        r["spaces"][1]["space"],
        Value::Null,
        "in no space comes last"
    );

    let day = |n: usize| r["hours"]["rows"][n]["time_ms"].as_i64().unwrap() / HOUR;
    assert_eq!((day(3), day(4)), (2, 1), "a day ends at 4 AM");
}

#[tokio::test]
async fn says_when_he_works_apart_from_his_agents() {
    let mut w = Week::new().await;
    for (n, day) in [4, 5, 6, 7, 7].into_iter().enumerate() {
        w.task(&format!("t{n}"), at(day, 21), json!({})).await;
    }
    w.set("t0", at(7, 22), json!({"priority": 1})).await;
    w.set("t0", at(7, 23), json!({"status": "done"})).await;
    w.set("t1", at(7, 9), json!({"description": "x"})).await;
    // After midnight still belongs to the evening before.
    w.set("t2", at(7, 25), json!({"priority": 2})).await;
    for n in 0..3 {
        let id = format!("c{n}");
        w.write(
            "Codex",
            at(8, 12),
            "task",
            &id,
            json!({"title": "x", "status": "todo"}),
        )
        .await;
    }

    let r = w.the_week().await;
    let hours = &r["hours"];
    assert_eq!(
        (&hours["by"], &hours["first_hour"]),
        (&json!("day"), &json!(4))
    );
    let thursday = &hours["rows"][3];
    assert_eq!(thursday["day"], "2026-05-07");
    let hour = |who: &str, kind: &str, h: usize| thursday[who][kind][h - 4].as_i64().unwrap();
    assert_eq!(hour("you", "created", 21), 2);
    assert_eq!(hour("you", "updated", 22), 1);
    assert_eq!(
        (hour("you", "finished", 23), hour("you", "updated", 23)),
        (1, 0)
    );
    assert_eq!(
        (hour("you", "updated", 9), hour("you", "updated", 25)),
        (1, 1)
    );
    assert_eq!(hours["rows"][4]["agents"]["created"][8], 3);
    assert_eq!(hours["rows"][4]["you"]["created"][8], 0);

    let busy = &hours["busiest"]["you"]["all"];
    assert_eq!(busy["row"], 3, "Thursday: {busy}");
    assert_eq!((&busy["from"], &busy["to"]), (&json!(21), &json!(0)));
    assert_eq!((&busy["changes"], &busy["share"]), (&json!(9), &json!(78)));
    assert_eq!(
        hours["busiest"]["agents"]["all"],
        Value::Null,
        "too few to say"
    );
    // Both together count the agents' three changes too.
    assert_eq!(hours["busiest"]["both"]["all"]["changes"], 12);
    assert_eq!(
        r["agents"],
        json!([{"name": "Codex", "created": 3, "updated": 0, "finished": 0}])
    );

    // A longer period goes by the day of the week, Monday first.
    let r = w.review(date(2026, 4, 20), date(2026, 5, 10)).await;
    let rows = r["hours"]["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &r["hours"]["by"]), (7, &json!("weekday")));
    assert_eq!(
        (&rows[3]["weekday"], &rows[3]["days"]),
        (&json!(4), &json!(3))
    );
    assert_eq!(rows[3]["you"]["created"][17], 2);
}

#[tokio::test]
async fn a_task_of_several_days_is_late_only_after_the_last() {
    let mut w = Week::new().await;
    let sunday = at(3, 12);
    let days = json!({"do_on": "2026-05-04", "do_until": "2026-05-06"});
    for id in ["kept", "early", "late", "longer", "moved"] {
        w.task(id, sunday, days.clone()).await;
    }
    w.set("kept", at(6, 20), json!({"status": "done"})).await;
    w.set("early", at(4, 20), json!({"status": "done"})).await;
    w.set("late", at(8, 20), json!({"status": "done"})).await;
    // Given more days before the last one came, and done on the new last.
    w.set("longer", at(5, 20), json!({"do_until": "2026-05-08"}))
        .await;
    w.set("longer", at(8, 20), json!({"status": "done"})).await;
    // Moved whole, after Wednesday was missed, and done on the first day.
    w.set(
        "moved",
        at(7, 12),
        json!({"do_on": "2026-05-08", "do_until": "2026-05-09"}),
    )
    .await;
    w.set("moved", at(8, 20), json!({"status": "done"})).await;

    let r = w.the_week().await;
    // Missed: late's Wednesday and moved's.
    assert_eq!(
        r["plans"],
        json!({"from": "2026-05-04", "planned": 6, "kept": 4})
    );
    let said: Vec<_> = r["slipped"].as_array().unwrap().iter().collect();
    let said: Vec<_> = said
        .iter()
        .map(|s| (s["title"].as_str().unwrap(), s["days_late"].clone()))
        .collect();
    assert_eq!(
        said,
        [
            ("late", json!(2)),
            ("longer", json!(2)),
            ("moved", json!(2))
        ]
    );
}

#[tokio::test]
async fn each_turn_of_a_repeating_task_is_a_plan_of_its_own() {
    let mut w = Week::new().await;
    let turn = |day: &str| json!({"do_on": day, "repeat_day": day});
    for id in ["missed", "skipped", "done"] {
        w.task(id, at(1, 12), turn("2026-05-04")).await;
        w.set(
            id,
            at(1, 12),
            json!({"repeats": {"every": "week", "days": [1, 5]}}),
        )
        .await;
    }
    // slate moved this one from Monday to Friday, and it was done then.
    w.write("slate", at(8, 4), "task", "missed", turn("2026-05-08"))
        .await;
    w.set("missed", at(8, 20), json!({"status": "done"})).await;
    // He left Monday's out, before it came.
    w.set("skipped", at(3, 12), turn("2026-05-08")).await;
    w.set("done", at(4, 20), json!({"status": "done"})).await;

    let r = w.the_week().await;
    // Missed: missed's Monday and skipped's Friday. done's next turn is
    // Friday's too, and still open.
    assert_eq!(
        r["plans"],
        json!({"from": "2026-05-04", "planned": 5, "kept": 2})
    );
    let mut slipped = titles(&r["slipped"]);
    slipped.sort();
    assert_eq!(slipped, ["done", "skipped"]);
    // Neither the move nor the turn slate made is his doing.
    let sum = |kind: &str| -> i64 {
        let rows = r["hours"]["rows"].as_array().unwrap().iter();
        rows.flat_map(|row| row["you"][kind].as_array().unwrap())
            .filter_map(Value::as_i64)
            .sum()
    };
    assert_eq!((sum("created"), sum("updated"), sum("finished")), (0, 0, 2));
}

#[tokio::test]
async fn a_plan_is_kept_when_its_day_ends_with_the_task_done() {
    let mut w = Week::new().await;
    let sunday = at(3, 12);
    for id in [
        "kept",
        "moved",
        "ahead",
        "late",
        "dropped",
        "waiting",
        "undecided",
    ] {
        w.task(id, sunday, json!({"do_on": "2026-05-04"})).await;
    }
    w.set("kept", at(4, 20), json!({"status": "done"})).await;
    // Moved on the day itself, twice, then done on time.
    w.set("moved", at(4, 20), json!({"do_on": "2026-05-05"}))
        .await;
    w.set("moved", at(5, 20), json!({"do_on": "2026-05-08"}))
        .await;
    w.set("moved", at(8, 20), json!({"status": "done"})).await;
    // Moved before the day came, so Monday was never missed.
    w.set("ahead", at(3, 20), json!({"do_on": "2026-05-06"}))
        .await;
    w.set("ahead", at(5, 20), json!({"status": "done"})).await;
    w.set("late", at(7, 20), json!({"status": "done"})).await;
    w.set("dropped", at(6, 20), json!({"status": "canceled"}))
        .await;
    // A slip of the finger isn't a plan.
    let two = at(4, 12) + 60_000;
    w.set("undecided", at(4, 12), json!({"do_on": "2026-05-05"}))
        .await;
    w.set("undecided", two, json!({"do_on": "2026-05-04"}))
        .await;
    w.set("undecided", at(4, 13), json!({"status": "done"}))
        .await;

    let r = w.the_week().await;
    // Kept: kept, ahead, undecided and moved's Friday. Missed: moved's
    // Monday and Tuesday, late, waiting.
    assert_eq!(
        r["plans"],
        json!({"from": "2026-05-04", "planned": 8, "kept": 4})
    );
    let slipped = r["slipped"].as_array().unwrap();
    let said: Vec<_> = slipped
        .iter()
        .map(|s| {
            format!(
                "{} {} {}",
                s["title"].as_str().unwrap(),
                s["days_late"],
                s["moves"]
            )
        })
        .collect();
    assert_eq!(said, ["waiting 6 0", "moved 4 2", "late 3 0"]);
    assert_eq!(slipped[1]["first_planned"], "2026-05-04");
    assert_eq!(slipped[1]["planned"], "2026-05-08");
    assert_eq!(slipped[0]["closed_at"], Value::Null);

    // Nothing is known of plans from before changes were kept.
    let since = at(6, 12);
    w.app
        .engine
        .db
        .call(move |c| Ok(c.execute("UPDATE task_activity_since SET at = ?1", [since])?))
        .await
        .unwrap();
    let r = w.the_week().await;
    assert_eq!(r["plans"]["from"], "2026-05-07");
    let r = w.review(date(2026, 5, 4), date(2026, 5, 5)).await;
    assert_eq!(r["plans"], Value::Null);
}

#[tokio::test]
async fn sets_time_beside_estimates() {
    let mut w = Week::new().await;
    let sunday = at(3, 12);
    w.task("roof", sunday, json!({"estimate": 60})).await;
    w.task("spot-on", sunday, json!({"estimate": 30})).await;
    w.task("guessless", sunday, json!({})).await;
    w.task("untimed", sunday, json!({"estimate": 30})).await;
    w.spend("roof", at(4, 10), 100).await;
    w.spend("spot-on", at(4, 14), 30).await;
    w.spend("guessless", at(4, 16), 30).await;
    for id in ["roof", "spot-on", "guessless", "untimed"] {
        w.set(id, at(5, 20), json!({"status": "done"})).await;
    }
    let r = w.the_week().await;
    let e = &r["estimates"];
    assert_eq!((&e["tasks"], &e["estimate"]), (&json!(2), &json!(90)));
    assert_eq!(e["time_ms"], 130 * 60_000);
    assert_eq!(titles(&e["furthest_off"]), ["roof"]);
    assert_eq!(e["furthest_off"][0]["time_ms"], 100 * 60_000);
    assert_eq!(r["done_untimed"], 1);
}

#[tokio::test]
async fn an_empty_slate_has_nothing_to_say() {
    let w = Week::new().await;
    let r = w.the_week().await;
    assert_eq!((&r["done"], &r["time_ms"]), (&json!(0), &json!(0)));
    assert_eq!(r["previous"], Value::Null, "nothing to compare with");
    assert_eq!(r["estimates"], Value::Null);
    assert_eq!(
        r["plans"],
        json!({"from": "2026-05-04", "planned": 0, "kept": 0})
    );
    assert_eq!((&r["spaces"], &r["slipped"]), (&json!([]), &json!([])));
}

#[test]
fn compares_with_as_many_days() {
    let days = Days::new(date(2026, 3, 1), date(2026, 3, 31)).unwrap();
    let before = days.before(None).unwrap();
    assert_eq!(
        (before.from, before.to),
        (date(2026, 1, 29), date(2026, 2, 28))
    );
    // February is shorter, and stops where March begins.
    let before = days.before(Some(date(2026, 2, 1))).unwrap();
    assert_eq!(
        (before.from, before.to),
        (date(2026, 2, 1), date(2026, 2, 28))
    );
}
