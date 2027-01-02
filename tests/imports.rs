//! Importing the same again, which only adds what is new.

mod common;

use common::{Client, server};
use serde_json::{Value, json};

fn task(name: &str, more: Value) -> Value {
    let mut task = json!({ "task": { "content": name }, "comments": [] });
    for (key, value) in more.as_object().into_iter().flatten() {
        task[key] = value.clone();
    }
    task
}

fn project(key: &str, name: &str, tasks: &[Value]) -> Value {
    json!({ "id": uuid::Uuid::new_v4().to_string(), "key": key, "inbox": name == "Inbox", "name": name,
        "color": "teal", "layout": "list", "archived": false, "sections": ["A", "B"], "tasks": tasks })
}

/// Import and return how many were added and completed. A preview has to agree.
async fn import(client: &mut Client<'_>, project: Value) -> (i64, i64) {
    let before = client.state().await;
    let body = json!({ "projects": [project], "preview": true });
    let preview = client.ok("POST", "/import", body.clone()).await;
    assert_eq!(client.state().await["tasks"], before["tasks"]);
    let result = client
        .ok("POST", "/import", json!({ "projects": body["projects"] }))
        .await;
    assert_eq!(result["known"], preview["known"]);
    assert_eq!(result["updated"], 0);
    (
        result["tasks"].as_i64().unwrap(),
        result["completed"].as_i64().unwrap(),
    )
}

/// Names of open tasks in the order of the list, apart from the inbox.
async fn open(client: &mut Client<'_>) -> Vec<String> {
    let state = client.state().await;
    let mut tasks = state["tasks"].as_array().unwrap().clone();
    tasks.retain(|task| task["completed_at"].is_null());
    tasks.sort_by_key(|task| task["position"].as_i64());
    tasks
        .iter()
        .map(|task| task["content"].as_str().unwrap().to_owned())
        .collect()
}

async fn id_of(client: &mut Client<'_>, name: &str) -> String {
    let state = client.state().await;
    let mut tasks = state["tasks"].as_array().unwrap().iter();
    let task = tasks.find(|task| task["content"] == name).unwrap();
    task["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn importing_again_only_adds_what_is_new() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let first = [
        task("Milk", json!({ "section": 0 })),
        task("Milk", json!({ "section": 1 })),
        task("Trip", json!({})),
        task("Pack", json!({ "parent": 2 })),
        task("Bin", json!({})),
        task("Rename me", json!({})),
        task("Later", json!({})),
        task("Again", json!({ "completed_at": 1_767_225_600_000_i64 })),
    ];
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &first)).await,
        (8, 0)
    );
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &first)).await,
        (0, 0)
    );

    // What someone did here stays.
    let bin = id_of(&mut anna, "Bin").await;
    anna.ok("DELETE", &format!("/tasks/{bin}"), Value::Null)
        .await;
    let renamed = id_of(&mut anna, "Rename me").await;
    let body = json!({ "content": "Renamed" });
    anna.ok("PATCH", &format!("/tasks/{renamed}"), body).await;
    let again: Vec<_> = first
        .iter()
        .cloned()
        .chain([
            task("New", json!({ "section": 0 })),
            task("Passport", json!({ "parent": 3 })),
        ])
        .collect();
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &again)).await,
        (2, 0)
    );
    let expected = [
        "Milk", "Milk", "Trip", "Pack", "Renamed", "Later", "New", "Passport",
    ];
    assert_eq!(open(&mut anna).await, expected);
    let state = anna.state().await;
    assert_eq!(state["projects"].as_array().unwrap().len(), 2);
    assert_eq!(state["sections"].as_array().unwrap().len(), 2);
    let pack = id_of(&mut anna, "Pack").await;
    let passport = id_of(&mut anna, "Passport").await;
    assert_eq!(
        anna.find(&passport).await.unwrap()["parent_id"],
        json!(pack)
    );

    // Completed there since, but once.
    let mut done = again.clone();
    done[6]["completed_at"] = json!(1_767_225_600_000_i64);
    let total = anna.ok("GET", "/stats", Value::Null).await["total"]
        .as_i64()
        .unwrap();
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &done)).await,
        (0, 1)
    );
    assert!(!open(&mut anna).await.contains(&"Later".to_owned()));
    assert_eq!(
        anna.ok("GET", "/stats", Value::Null).await["total"],
        total + 1
    );
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &done)).await,
        (0, 0)
    );

    // Another project with the same name, and one that was deleted.
    let other = [task("Something else", json!({}))];
    assert_eq!(
        import(&mut anna, project("csv:2", "Home", &other)).await,
        (1, 0)
    );
    assert_eq!(anna.state().await["projects"].as_array().unwrap().len(), 3);
    let trip = id_of(&mut anna, "Trip").await;
    let trip = anna.find(&trip).await.unwrap();
    let path = format!("/projects/{}", trip["project_id"].as_str().unwrap());
    anna.ok("DELETE", &path, Value::Null).await;
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &first)).await,
        (8, 0)
    );
}

#[tokio::test]
async fn recognizes_what_came_from_elsewhere() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    // From before this was kept, also in the inbox.
    let home = anna.project("Home").await;
    for name in ["Milk", "Bread", "Eggs"] {
        anna.task(json!({ "content": name, "project_id": home }))
            .await;
        anna.task(json!({ "content": name })).await;
    }
    let done = 1_767_225_600_000_i64;
    let tasks = [
        task("Milk", json!({ "source": "1" })),
        task("Bread", json!({ "source": "2", "completed_at": done })),
        task(
            "Tea",
            json!({ "source": "3", "completed_at": done, "done": [] }),
        ),
        // The same as the first, but not the same one.
        task("Milk", json!({ "source": "4" })),
    ];
    for (key, name) in [("csv:a", "home"), ("csv:b", "Inbox")] {
        assert_eq!(
            import(&mut anna, project(key, name, &tasks)).await,
            (2, 1),
            "{name}"
        );
        assert_eq!(
            import(&mut anna, project(key, name, &tasks)).await,
            (0, 0),
            "{name}"
        );
    }
    assert_eq!(anna.state().await["projects"].as_array().unwrap().len(), 2);
    assert_eq!(open(&mut anna).await.len(), 6);

    // Something that is still to do keeps what it is part of open.
    let trip = [
        task("Trip", json!({ "source": "t" })),
        task("Pack", json!({ "source": "p", "parent": 0 })),
    ];
    assert_eq!(
        import(&mut anna, project("csv:t", "Trip", &trip)).await,
        (2, 0)
    );
    let parent = id_of(&mut anna, "Trip").await;
    anna.task(json!({ "content": "Only here", "parent_id": parent }))
        .await;
    let trip = trip.map(|mut task| {
        task["completed_at"] = json!(done);
        task
    });
    assert_eq!(
        import(&mut anna, project("csv:t", "Trip", &trip)).await,
        (0, 1)
    );
    assert!(anna.find(&parent).await.unwrap()["completed_at"].is_null());

    // Our own export has the IDs from here.
    let mine = [
        task("Another name", json!({ "source": parent })),
        task(
            "Missing",
            json!({ "source": uuid::Uuid::new_v4().to_string() }),
        ),
    ];
    let id = anna.find(&parent).await.unwrap()["project_id"].clone();
    let key = format!("wobbo:{}", id.as_str().unwrap());
    assert_eq!(
        import(&mut anna, project(&key, "Trip", &mine)).await,
        (1, 0)
    );
}

#[tokio::test]
async fn what_was_checked_off_here_stays_that_way() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let daily = json!({ "content": "Water", "due_date": "2027-01-05", "recurrence": "FREQ=DAILY" });
    // With the IDs of an account, and by name as in a backup.
    for (key, ids) in [("csv:a", true), ("csv:b", false)] {
        let mut tasks = vec![task("Milk", json!({})), task("Bread", json!({}))];
        tasks.push(json!({ "task": daily, "comments": [] }));
        if ids {
            for (index, task) in tasks.iter_mut().enumerate() {
                task["source"] = json!(format!("{key}{index}"));
            }
        }
        assert_eq!(import(&mut anna, project(key, key, &tasks)).await, (3, 0));
        let state = anna.state().await;
        let project_id = state["projects"].as_array().unwrap().iter();
        let project_id = project_id.clone().find(|p| p["name"] == key).unwrap()["id"].clone();
        for item in state["tasks"].as_array().unwrap() {
            if item["project_id"] == project_id && item["content"] != "Bread" {
                let path = format!("/tasks/{}/complete", item["id"].as_str().unwrap());
                let done = json!({ "today": "2027-01-05", "due_date": item["due_date"] });
                anna.ok("POST", &path, done).await;
            }
        }
        // They are still open in the other app.
        for _ in 0..2 {
            assert_eq!(import(&mut anna, project(key, key, &tasks)).await, (0, 0));
        }
        let state = anna.state().await;
        let mut open: Vec<_> = state["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["project_id"] == project_id && t["completed_at"].is_null())
            .map(|t| (t["content"].as_str().unwrap(), t["due_date"].as_str()))
            .collect();
        open.sort();
        assert_eq!(open, [("Bread", None), ("Water", Some("2027-01-06"))]);
    }
}

/// Import projects of an account, and return how many were added, completed and updated.
async fn sync(client: &mut Client<'_>, projects: &[Value], update: bool) -> (i64, i64, i64) {
    let new_ids = || -> Vec<Value> {
        let projects = projects.iter().cloned();
        projects
            .map(|mut project| {
                project["id"] = json!(uuid::Uuid::new_v4().to_string());
                project
            })
            .collect()
    };
    let body = json!({ "projects": new_ids(), "preview": true });
    let preview = client.ok("POST", "/import", body).await;
    let body = json!({ "projects": new_ids(), "update": update });
    let result = client.ok("POST", "/import", body).await;
    let sum = |result: &Value, name: &str| -> i64 {
        let known = result["known"].as_array().unwrap().iter();
        known.map(|project| project[name].as_i64().unwrap()).sum()
    };
    for name in ["added", "completed", "updated"] {
        assert_eq!(sum(&preview, name), sum(&result, name), "{name}");
    }
    let count = |name: &str| result[name].as_i64().unwrap();
    (count("tasks"), count("completed"), count("updated"))
}

async fn named(client: &mut Client<'_>, name: &str) -> Value {
    let id = id_of(client, name).await;
    client.find(&id).await.unwrap()
}

/// A task with an ID that is long enough to be the only one.
fn known(id: &str, name: &str, fields: Value, more: Value) -> Value {
    let mut task = task(name, more);
    task["source"] = json!(format!("account-{id}"));
    for (key, value) in fields.as_object().unwrap() {
        task["task"][key] = value.clone();
    }
    task
}

#[tokio::test]
async fn takes_over_changes_when_asked() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let first = [
        known(
            "milk",
            "Milk",
            json!({ "due_date": "2027-01-05", "labels": ["shop"] }),
            json!({ "section": 0 }),
        ),
        known("trip", "Trip", json!({}), json!({})),
        known("pack", "Pack", json!({ "priority": 2 }), json!({})),
        known(
            "both",
            "Both",
            json!({ "description": "Old", "labels": [] }),
            json!({}),
        ),
        known(
            "done",
            "Done",
            json!({}),
            json!({ "completed_at": 1_767_225_600_000_i64 }),
        ),
    ];
    let home = |tasks: &[Value]| [project("csv:1", "Home", tasks)];
    assert_eq!(sync(&mut anna, &home(&first), false).await, (5, 0, 0));
    assert_eq!(sync(&mut anna, &home(&first), true).await, (0, 0, 0));

    // What someone changes here stays.
    let both = id_of(&mut anna, "Both").await;
    let path = format!("/tasks/{both}");
    anna.ok(
        "PATCH",
        &path,
        json!({ "priority": 1, "labels": ["mine"], "content": "Mine" }),
    )
    .await;
    assert_eq!(sync(&mut anna, &home(&first), true).await, (0, 0, 0));
    assert_eq!(anna.find(&both).await.unwrap()["priority"], 1);

    let changed = [
        known(
            "milk",
            "Oat milk",
            json!({ "due_date": "2027-01-08", "due_time": "10:00", "recurrence": "FREQ=WEEKLY", "labels": ["shop", "soon"] }),
            json!({ "section": 1 }),
        ),
        known("trip", "Trip", json!({}), json!({})),
        known(
            "pack",
            "Pack",
            json!({ "priority": 2 }),
            json!({ "parent": 1 }),
        ),
        known(
            "both",
            "Both",
            json!({ "description": "New", "labels": ["theirs"] }),
            json!({}),
        ),
        known("done", "Done", json!({}), json!({})),
    ];
    // Only when asked.
    let before = anna.state().await["tasks"].clone();
    for _ in 0..2 {
        assert_eq!(sync(&mut anna, &home(&changed), false).await, (0, 0, 0));
    }
    assert_eq!(anna.state().await["tasks"], before);
    assert_eq!(sync(&mut anna, &home(&changed), true).await, (0, 0, 4));
    let milk = named(&mut anna, "Oat milk").await;
    assert_eq!(
        (
            &milk["due_date"],
            &milk["due_time"],
            &milk["recurrence"],
            &milk["labels"]
        ),
        (
            &json!("2027-01-08"),
            &json!("10:00"),
            &json!("FREQ=WEEKLY"),
            &json!(["shop", "soon"])
        )
    );
    let state = anna.state().await;
    let sections = state["sections"].as_array().unwrap();
    let section = sections.iter().find(|s| s["name"] == "B").unwrap();
    assert_eq!(milk["section_id"], section["id"]);
    assert_eq!(
        named(&mut anna, "Pack").await["parent_id"],
        json!(id_of(&mut anna, "Trip").await)
    );
    let mine = anna.find(&both).await.unwrap();
    assert_eq!(
        (
            &mine["content"],
            &mine["priority"],
            &mine["description"],
            &mine["labels"]
        ),
        (
            &json!("Mine"),
            &json!(1),
            &json!("New"),
            &json!(["mine", "theirs"])
        )
    );
    assert!(named(&mut anna, "Done").await["completed_at"].is_null());
    assert_eq!(anna.ok("GET", "/stats", Value::Null).await["total"], 0);
    assert_eq!(sync(&mut anna, &home(&changed), true).await, (0, 0, 0));
}

#[tokio::test]
async fn follows_tasks_to_another_project() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let trip = known("trip", "Trip", json!({}), json!({}));
    let pack = known("pack", "Pack", json!({}), json!({ "parent": 0 }));
    let mine = known("mine", "Mine", json!({}), json!({}));
    let gone = known("gone", "Gone", json!({}), json!({}));
    let first = [
        project(
            "csv:a",
            "Home",
            &[trip.clone(), pack.clone(), mine.clone(), gone.clone()],
        ),
        project(
            "csv:b",
            "Work",
            &[known("work", "Report", json!({}), json!({}))],
        ),
    ];
    assert_eq!(sync(&mut anna, &first, false).await, (5, 0, 0));
    let id = id_of(&mut anna, "Trip").await;
    anna.task(json!({ "content": "Only here", "parent_id": id }))
        .await;
    let other = anna.project("Other").await;
    let own = id_of(&mut anna, "Mine").await;
    anna.ok(
        "PATCH",
        &format!("/tasks/{own}"),
        json!({ "project_id": other }),
    )
    .await;
    let deleted = id_of(&mut anna, "Gone").await;
    anna.ok("DELETE", &format!("/tasks/{deleted}"), Value::Null)
        .await;

    // To a project that is here, and all of it is there now.
    let renamed = known("trip", "Long trip", json!({}), json!({ "section": 1 }));
    let new = known("new", "Tickets", json!({}), json!({ "parent": 0 }));
    let moved = [project(
        "csv:b",
        "Work",
        &[renamed, pack.clone(), mine, gone, new],
    )];
    let there = named(&mut anna, "Report").await["project_id"].clone();
    // Not twice when that isn't asked for.
    assert_eq!(sync(&mut anna, &moved, false).await, (1, 0, 0));
    assert_ne!(anna.find(&id).await.unwrap()["project_id"], there);
    assert_eq!(sync(&mut anna, &moved, true).await, (0, 0, 3));
    let state = anna.state().await;
    let tasks = state["tasks"].as_array().unwrap();
    let of = |project: &Value| -> Vec<&str> {
        let tasks = tasks.iter().filter(|task| task["project_id"] == *project);
        let mut names: Vec<_> = tasks.map(|t| t["content"].as_str().unwrap()).collect();
        names.sort();
        names
    };
    assert_eq!(
        of(&there),
        ["Long trip", "Only here", "Pack", "Report", "Tickets"]
    );
    assert_eq!(of(&json!(other)), ["Mine"]);
    let trip = anna.find(&id).await.unwrap();
    assert!(!trip["section_id"].is_null());
    assert_eq!(named(&mut anna, "Pack").await["parent_id"], json!(id));
    assert_eq!(named(&mut anna, "Tickets").await["parent_id"], json!(id));
    assert_eq!(sync(&mut anna, &moved, true).await, (0, 0, 0));

    // To a new project.
    let new = [project(
        "csv:c",
        "Travel",
        &[known("trip", "Long trip", json!({}), json!({})), pack],
    )];
    assert_eq!(sync(&mut anna, &new, true).await, (0, 0, 2));
    let state = anna.state().await;
    let projects = state["projects"].as_array().unwrap();
    let travel = projects.iter().find(|p| p["name"] == "Travel").unwrap()["id"].clone();
    assert_eq!(anna.find(&id).await.unwrap()["project_id"], travel);
    assert_eq!(anna.state().await["tasks"].as_array().unwrap().len(), 6);
}

/// The project is shared here, and both import it from where it's shared too.
#[tokio::test]
async fn others_in_a_project_import_the_same() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let known = |name: &str, id: &str| task(name, json!({ "source": id }));
    let first = [known("Rake", "1")];
    assert_eq!(
        import(&mut anna, project("csv:g", "Garden", &first)).await,
        (1, 0)
    );
    let garden = named(&mut anna, "Rake").await["project_id"].clone();
    let path = format!("/projects/{}", garden.as_str().unwrap());
    anna.ok("PATCH", &path, json!({ "name": "Our garden" }))
        .await;
    let invite = anna.ok("POST", &format!("{path}/invites"), json!({})).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let mut cleo = {
        let invite = anna.ok("POST", "/invites", json!({})).await;
        server.register("cleo", invite["token"].as_str()).await
    };
    let both = [known("Rake", "1"), known("Mow", "2")];
    assert_eq!(
        import(&mut ben, project("csv:g", "Garden", &both)).await,
        (1, 0)
    );
    assert_eq!(named(&mut anna, "Mow").await["project_id"], garden);
    // Who isn't in it gets their own.
    assert_eq!(
        import(&mut cleo, project("csv:g", "Garden", &both)).await,
        (2, 0)
    );
    assert_ne!(named(&mut cleo, "Mow").await["project_id"], garden);
}

#[tokio::test]
async fn labels_all_that_is_new() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let tasks = [task("Milk", json!({}))];
    let body = json!({ "projects": [project("csv:1", "Home", &tasks)],
        "labels": ["@new here", "shop", "shop"] });
    anna.ok("POST", "/import", body).await;
    let state = anna.state().await;
    assert_eq!(state["tasks"][0]["labels"], json!(["new-here", "shop"]));
    let many: Vec<_> = (0..21).map(|i| format!("l{i}")).collect();
    let body = json!({ "projects": [project("csv:2", "Work", &tasks)], "labels": many });
    anna.err("POST", "/import", body, 400).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn keeps_what_goes_to_other_tasks() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let link = "[Buy flour](https://old.example/today?task=old-flour)";
    let elsewhere = "[This](https://old.example/today?task=not-here)";
    let ice = json!({ "source": "old-ice", "waits_outside": "old-flour", "comments": [{ "content": format!("See {link}") }] });
    let mut ice = task("Ice the cake", ice);
    ice["task"]["content"] = json!(format!("Ice {link}"));
    ice["task"]["description"] = json!(format!("{link}, {elsewhere} and /today?task=old-flour"));
    let lost = json!({ "source": "old-lost", "waits_outside": "not-here" });
    let tasks = [ice, task("Lost", lost)];
    let party = project("wobbo:a", "Party", &tasks);
    let flour = task("Buy flour", json!({ "source": "old-flour" }));
    let shop = project("wobbo:b", "Shop", &[flour]);
    let file = json!({ "projects": [party, shop] });
    anna.ok("POST", "/import", file.clone()).await;
    let flour = id_of(&mut anna, "Buy flour").await;
    let state = anna.state().await;
    let mut all = state["tasks"].as_array().unwrap().iter();
    let ice = all.find(|task| task["waits_for"] == json!(flour)).unwrap();
    let content = ice["content"].as_str().unwrap();
    assert!(content.ends_with(&format!("/today?task={flour})")) && !content.contains("old."));
    let description = ice["description"].as_str().unwrap();
    assert!(description.contains(elsewhere) && description.ends_with("/today?task=old-flour"));
    assert!(description.contains(&format!("/today?task={flour}),")));
    let path = format!("/tasks/{}/comments", ice["id"].as_str().unwrap());
    let comments = anna.ok("GET", &path, Value::Null).await;
    let comment = comments[0]["content"].as_str().unwrap();
    assert!(comment.contains(&flour), "{comment}");
    let lost = id_of(&mut anna, "Lost").await;
    assert!(anna.find(&lost).await.unwrap()["waits_for"].is_null());
    // It doesn't wait again after someone stopped that.
    let path = format!("/tasks/{}", ice["id"].as_str().unwrap());
    anna.ok("PATCH", &path, json!({ "waits_for": null })).await;
    anna.ok("POST", "/import", file).await;
    let ice = anna.find(ice["id"].as_str().unwrap()).await.unwrap();
    assert!(ice["waits_for"].is_null());
}

/// The tasks in a file say themselves what their links were.
#[tokio::test]
async fn leaves_links_of_others_alone() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let old = "See https://old.example/today?task=old";
    let plan = task(
        "Plan",
        json!({ "source": "plan", "comments": [{ "content": old }] }),
    );
    let file = json!({ "projects": [project("wobbo:a", "Party", std::slice::from_ref(&plan))] });
    anna.ok("POST", "/import", file).await;
    let plan_id = id_of(&mut anna, "Plan").await;
    let id = anna.find(&plan_id).await.unwrap()["project_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let invite = anna
        .ok("POST", &format!("/projects/{id}/invites"), Value::Null)
        .await;
    let invite = invite["token"].as_str().unwrap();
    let mut bob = server.register("bob", Some(invite)).await;
    let accept = format!("/invites/{invite}/accept");
    bob.call("POST", &accept, Value::Null).await;
    let other = task("Other", json!({ "source": "old" }));
    let file = json!({ "projects": [project("wobbo:a", "Party", &[plan]), project("wobbo:b", "Shop", &[other])] });
    bob.ok("POST", "/import", file).await;
    let comments = anna
        .ok("GET", &format!("/tasks/{plan_id}/comments"), Value::Null)
        .await;
    assert_eq!(comments[0]["content"], old);
}
