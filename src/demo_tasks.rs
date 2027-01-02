//! What is in a new demo account: a bit of everything, to try out right away. This
//! goes straight into the database in one go, as visitors wait for it. Everything
//! is relative to the day that they come.
//!
//! New features can get a place in here, but it should stay easy to take in: a few
//! tasks for today, and rather replace an example than add one.

use chrono::{DateTime, Days, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde_json::json;

use crate::{
    db::{Conn, DAY_MS, new_id, now},
    error::Result,
    labels, look, projects,
    tasks::{self, Task},
};

/// Days in the past with something completed, for the statistics.
const HISTORY: i64 = 90;

struct Filler<'a> {
    conn: &'a mut Conn,
    user: &'a str,
    /// Who some projects are shared with.
    sam: &'a str,
    alex: &'a str,
    zone: Tz,
    today: NaiveDate,
    /// Where the server is, for links.
    url: &'a str,
}

/// Parts of a task that not all of them have.
#[derive(Default)]
struct Parts<'a> {
    section: Option<&'a str>,
    parent: Option<&'a str>,
    about: &'a str,
    priority: Option<i64>,
    day: Option<i64>,
    time: Option<&'a str>,
    repeats: Option<&'a str>,
    labels: &'a [&'a str],
    /// Who added it, when that is someone else.
    by: Option<&'a str>,
    who: Option<&'a str>,
    turns: bool,
    wait: Option<i64>,
    waits_for: Option<&'a str>,
    /// How many days ago it was completed.
    done: Option<i64>,
}

impl Filler<'_> {
    fn day(&self, days: i64) -> String {
        let by = Days::new(days.unsigned_abs());
        let day = match days < 0 {
            true => self.today - by,
            false => self.today + by,
        };
        day.format("%Y-%m-%d").to_string()
    }

    /// Some days ago at this hour. Never in the future.
    fn ago(&self, days: i64, hour: u32) -> i64 {
        let day = self.today - Days::new(days.unsigned_abs());
        let at = day.and_hms_opt(hour, 12, 0).expect("is a time");
        let at: Option<DateTime<Tz>> = self.zone.from_local_datetime(&at).earliest();
        // Clocks can skip an hour.
        at.map_or(now() - days * DAY_MS, |at| at.timestamp_millis())
            .min(now())
    }

    /// Returns its ID, and those of its sections.
    async fn project(
        &mut self,
        name: &str,
        (color, header, emoji): (&str, &str, &str),
        layout: &str,
        people: &[&str],
        sections: &[&str],
    ) -> Result<(String, Vec<String>)> {
        let id = new_id();
        projects::insert(self.conn, id.clone(), self.user, name, color, layout, false).await?;
        let look = json!({ "tint": color, "header": header, "emoji": emoji });
        look::copy(self.conn, &id, serde_json::from_value(look)?).await?;
        for person in people {
            projects::add_member(self.conn, &id, person).await?;
        }
        let mut ids = vec![];
        for section in sections {
            ids.push(projects::insert_section(self.conn, new_id(), &id, section).await?);
        }
        Ok((id, ids))
    }

    async fn task(&mut self, project: &str, name: &str, parts: Parts<'_>) -> Result<String> {
        let by = parts.by.unwrap_or(self.user);
        let mut task = Task::new(new_id(), project.to_owned(), by);
        task.content = name.into();
        task.description = parts.about.into();
        task.section_id = parts.section.map(Into::into);
        task.parent_id = parts.parent.map(Into::into);
        task.priority = parts.priority.unwrap_or(4);
        task.due_date = parts.day.map(|day| self.day(day));
        task.due_time = parts.time.map(Into::into);
        task.recurrence = parts.repeats.map(Into::into);
        task.assignee_id = parts.who.map(Into::into);
        task.labels = parts.labels.iter().map(|&label| label.into()).collect();
        task.wait_until = parts.wait.map(|day| self.day(day));
        task.waits_for = parts.waits_for.map(Into::into);
        if parts.turns {
            task.turns = Some(json!([self.user, self.sam]).to_string()).into();
        }
        let done = parts.done.map(|days| self.ago(days, 17));
        task.completed_at = done;
        task.created_at = self.ago(parts.done.unwrap_or(0) + 3, 9);
        tasks::append(self.conn, &mut task).await?;
        if let Some(at) = done {
            // Adding it makes it an open one.
            sqlx::query("UPDATE tasks SET completed_at = $1 WHERE id = $2")
                .bind(at)
                .bind(&task.id)
                .execute(&mut *self.conn)
                .await?;
            tasks::insert_completion(self.conn, by, &task, at).await?;
        }
        Ok(task.id)
    }

    async fn comment(&mut self, task: &str, by: &str, text: &str, days: i64) -> Result<()> {
        let sql = "INSERT INTO comments (id, task_id, user_id, content, created_at)
             VALUES ($1, $2, $3, $4, $5)";
        sqlx::query(sql)
            .bind(new_id())
            .bind(task)
            .bind(by)
            .bind(text)
            .bind(self.ago(days, 18))
            .execute(&mut *self.conn)
            .await?;
        Ok(())
    }

    async fn inbox(&mut self) -> Result<()> {
        let inbox = projects::inbox_id(self.conn, self.user).await?;
        let welcome = self
            .task(
                &inbox,
                "Have a look around 👋",
                Parts {
                    day: Some(0),
                    priority: Some(1),
                    about: "Everything here is an example, so **change whatever you like**. \
                            Nobody else sees it, and it's deleted after a while.",
                    ..Default::default()
                },
            )
            .await?;
        let plan = format!("[Plan your day]({}/plan), one task at a time", self.url);
        let sharing = "Open *Share* in a project. With a guest link, others can see or change \
                       the list without an account. For a screen in the kitchen, make a wall \
                       display under *Settings, Your data*.";
        for (name, about, done) in [
            ("Open this task", "", true),
            ("Check something off", "", false),
            (
                "Add a task, such as “water the plants every friday”",
                "",
                false,
            ),
            ("Drag a card on the board of *Trip to Norway*", "", false),
            (&plan, "", false),
            (
                "Share *Groceries* with a link, or put it on the wall",
                sharing,
                false,
            ),
        ] {
            let parts = Parts {
                parent: Some(&welcome),
                about,
                done: done.then_some(0),
                ..Default::default()
            };
            self.task(&inbox, name, parts).await?;
        }
        let parts = Parts {
            day: Some(1),
            priority: Some(2),
            labels: &["phone", "quick"],
            ..Default::default()
        };
        self.task(&inbox, "Call the dentist", parts).await?;
        let parts = Parts {
            day: Some(9),
            labels: &["errand"],
            ..Default::default()
        };
        self.task(&inbox, "Birthday present for Alex", parts)
            .await?;
        let name = "Look up that song from the café";
        self.task(&inbox, name, Parts::default()).await?;
        for (name, done) in [("Buy stamps", 1), ("Back up the photos", 2)] {
            let parts = Parts {
                done: Some(done),
                ..Default::default()
            };
            self.task(&inbox, name, parts).await?;
        }
        Ok(())
    }

    /// Chores, with taking turns and flexible repeats.
    async fn home(&mut self) -> Result<String> {
        let (user, sam) = (self.user, self.sam);
        let look = ("green", "garden", "🏡");
        let sections = &["Kitchen", "Garden", "Paperwork"];
        let (home, sections) = self.project("Home", look, "list", &[sam], sections).await?;
        let [kitchen, garden, papers] = &sections[..] else {
            unreachable!()
        };
        let parts = Parts {
            day: Some(0),
            time: Some("19:30"),
            repeats: Some("FREQ=WEEKLY"),
            turns: true,
            who: Some(user),
            labels: &["quick"],
            ..Default::default()
        };
        self.task(&home, "Take out the bins", parts).await?;
        let parts = Parts {
            day: Some(1),
            repeats: Some("FREQ=WEEKLY"),
            turns: true,
            who: Some(sam),
            ..Default::default()
        };
        self.task(&home, "Vacuum the living room", parts).await?;
        let parts = Parts {
            section: Some(kitchen),
            day: Some(3),
            repeats: Some("FREQ=MONTHLY;FLEX=1"),
            ..Default::default()
        };
        self.task(&home, "Descale the coffee machine", parts)
            .await?;
        let parts = Parts {
            section: Some(kitchen),
            day: Some(-2),
            priority: Some(3),
            labels: &["errand"],
            who: Some(user),
            ..Default::default()
        };
        self.task(&home, "Replace the light above the stove", parts)
            .await?;
        let parts = Parts {
            section: Some(garden),
            day: Some(0),
            repeats: Some("FREQ=DAILY;INTERVAL=3"),
            who: Some(sam),
            ..Default::default()
        };
        let plants = self.task(&home, "Water the plants", parts).await?;
        let text = "The fern likes a bit less than the others.";
        self.comment(&plants, user, text, 3).await?;
        let text = "Noted! It looks happier already.";
        self.comment(&plants, sam, text, 2).await?;
        let parts = Parts {
            section: Some(garden),
            by: Some(sam),
            waits_for: Some(&plants),
            ..Default::default()
        };
        self.task(&home, "Feed the plants", parts).await?;
        let parts = Parts {
            section: Some(garden),
            day: Some(24),
            wait: Some(17),
            ..Default::default()
        };
        self.task(&home, "Prune the roses", parts).await?;
        let parts = Parts {
            section: Some(papers),
            day: Some(3),
            repeats: Some("FREQ=MONTHLY"),
            priority: Some(1),
            ..Default::default()
        };
        self.task(&home, "Pay the rent", parts).await?;
        let parts = Parts {
            section: Some(papers),
            day: Some(6),
            priority: Some(2),
            labels: &["computer"],
            about: "The current one ends next month.",
            ..Default::default()
        };
        let insurance = self.task(&home, "Compare home insurance", parts).await?;
        for (name, done) in [
            ("Find the current policy", Some(1)),
            ("Ask for three offers", None),
            ("Cancel the old one", None),
        ] {
            let parts = Parts {
                parent: Some(&insurance),
                section: Some(papers),
                done,
                ..Default::default()
            };
            self.task(&home, name, parts).await?;
        }
        Ok(home)
    }

    async fn groceries(&mut self) -> Result<()> {
        let sam = self.sam;
        let look = ("orange", "kitchen", "🛒");
        let sections = &["Vegetables", "Fridge"];
        let (groceries, sections) = self
            .project("Groceries", look, "list", &[sam], sections)
            .await?;
        sqlx::query(
            "UPDATE project_members SET favorite = 1 WHERE project_id = $1 AND user_id = $2",
        )
        .bind(&groceries)
        .bind(self.user)
        .execute(&mut *self.conn)
        .await?;
        for (section, name, done) in [
            (None, "Bread", None),
            (None, "Coffee beans", None),
            (Some(0), "Tomatoes", None),
            (Some(0), "Spinach", None),
            (Some(0), "Lemons", Some(1)),
            (Some(1), "Oat milk", None),
            (Some(1), "Feta", None),
        ] {
            let parts = Parts {
                section: section.map(|at: usize| &*sections[at]),
                by: Some(sam),
                done,
                ..Default::default()
            };
            self.task(&groceries, name, parts).await?;
        }
        Ok(())
    }

    /// A board for three, with tasks that wait for each other.
    async fn trip(&mut self) -> Result<()> {
        let (user, sam, alex) = (self.user, self.sam, self.alex);
        let look = ("blue", "mountains", "🏔️");
        let sections = &["Ideas", "To arrange", "Booked"];
        let (trip, sections) = self
            .project("Trip to Norway", look, "board", &[sam, alex], sections)
            .await?;
        let [ideas, arrange, booked] = &sections[..] else {
            unreachable!()
        };
        let parts = Parts {
            section: Some(ideas),
            about: "About 5 hours, there and back",
            ..Default::default()
        };
        self.task(&trip, "Hike to the glacier", parts).await?;
        for (name, by) in [
            ("Kayaking in the fjord", sam),
            ("See the northern lights", alex),
        ] {
            let parts = Parts {
                section: Some(ideas),
                by: Some(by),
                ..Default::default()
            };
            self.task(&trip, name, parts).await?;
        }
        let parts = Parts {
            section: Some(arrange),
            day: Some(2),
            priority: Some(1),
            who: Some(user),
            ..Default::default()
        };
        let dates = self.task(&trip, "Agree on the dates", parts).await?;
        let text = "The second week of the month works for me";
        self.comment(&dates, sam, text, 2).await?;
        let text = "For me too! But I have to be back by Sunday.";
        self.comment(&dates, alex, text, 1).await?;
        let parts = Parts {
            section: Some(arrange),
            priority: Some(2),
            waits_for: Some(&dates),
            ..Default::default()
        };
        self.task(&trip, "Book the cabin", parts).await?;
        let parts = Parts {
            section: Some(arrange),
            day: Some(8),
            who: Some(alex),
            by: Some(alex),
            ..Default::default()
        };
        self.task(&trip, "Rent a car", parts).await?;
        let parts = Parts {
            section: Some(arrange),
            day: Some(12),
            who: Some(sam),
            ..Default::default()
        };
        let packing = self.task(&trip, "Make a packing list", parts).await?;
        for name in ["Wool socks", "Rain jacket", "Camera and chargers"] {
            let parts = Parts {
                section: Some(arrange),
                parent: Some(&packing),
                by: Some(sam),
                ..Default::default()
            };
            self.task(&trip, name, parts).await?;
        }
        let parts = Parts {
            section: Some(arrange),
            day: Some(5),
            time: Some("10:15"),
            priority: Some(2),
            labels: &["errand"],
            who: Some(user),
            ..Default::default()
        };
        self.task(&trip, "Renew passport", parts).await?;
        for (name, day, time) in [
            ("Ferry to the islands", 38, "08:40"),
            ("Guided tour of the old town", 40, "14:00"),
        ] {
            let parts = Parts {
                section: Some(booked),
                day: Some(day),
                time: Some(time),
                ..Default::default()
            };
            self.task(&trip, name, parts).await?;
        }
        Ok(())
    }

    /// What text can do, a link to another task, and a section that is put away.
    async fn party(&mut self) -> Result<()> {
        let look = ("pink", "party", "🎉");
        let sections = &["The day itself", "Food and drinks", "Invitations"];
        let (party, sections) = self
            .project("Birthday party", look, "list", &[], sections)
            .await?;
        let [day, food, invites] = &sections[..] else {
            unreachable!()
        };
        let parts = Parts {
            section: Some(day),
            day: Some(10),
            time: Some("15:00"),
            priority: Some(1),
            about: "# The plan\n\
                    Alex thinks we’re going **for a walk**. Everyone is there at *half past two*.\n\n\
                    - [x] Pick a date\n\
                    - [x] Warn the neighbors\n\
                    - [ ] Make a playlist\n\
                    - [ ] Find a place to hide\n\n\
                    Ideas: [party games](https://en.wikipedia.org/wiki/Party_game)",
            ..Default::default()
        };
        self.task(&party, "Surprise Alex", parts).await?;
        for (name, days) in [("Blow up the balloons", 10), ("Find the garlands", 8)] {
            let parts = Parts {
                section: Some(day),
                day: Some(days),
                ..Default::default()
            };
            self.task(&party, name, parts).await?;
        }
        let parts = Parts {
            section: Some(food),
            day: Some(3),
            priority: Some(2),
            ..Default::default()
        };
        let count = self.task(&party, "Count the guests", parts).await?;
        let cake = format!(
            "Order the cake after [Count the guests]({}/today?task={count})",
            self.url
        );
        for (name, days, labels) in [
            (&*cake, 5, &["phone"][..]),
            ("Get drinks and snacks", 9, &["errand"]),
        ] {
            let parts = Parts {
                section: Some(food),
                day: Some(days),
                labels,
                ..Default::default()
            };
            self.task(&party, name, parts).await?;
        }
        for (name, days) in [("Make a guest list", 6), ("Send the invitations", 4)] {
            let parts = Parts {
                section: Some(invites),
                done: Some(days),
                ..Default::default()
            };
            self.task(&party, name, parts).await?;
        }
        sqlx::query("UPDATE sections SET archived = 1 WHERE id = $1")
            .bind(invites)
            .execute(&mut *self.conn)
            .await?;
        Ok(())
    }

    async fn templates(&mut self) -> Result<()> {
        let weekend = json!({
            "version": 1, "kind": "project", "color": "teal", "layout": "list",
            "look": { "emoji": "🧳" },
            "sections": ["Before", "Packing"],
            "tasks": [
                { "content": "Book a place to stay", "day": -14, "priority": 2, "section": 0 },
                { "content": "Ask someone to water the plants", "day": -7, "section": 0 },
                { "content": "Check the weather", "day": -2, "section": 0 },
                { "content": "Toiletries", "day": -1, "section": 1 },
                { "content": "Chargers", "day": -1, "section": 1 },
            ],
        });
        let dinner = json!({
            "version": 1, "kind": "task", "color": "orange", "layout": "list", "sections": [],
            "tasks": [
                { "content": "Dinner with friends", "day": 0 },
                { "content": "Ask what everyone eats", "day": -5, "parent": 0 },
                { "content": "Choose a recipe", "day": -3, "parent": 0 },
                { "content": "Get the groceries", "day": -1, "labels": ["errand"], "parent": 0 },
                { "content": "Set the table", "day": 0, "parent": 0 },
            ],
        });
        for (name, data) in [("Weekend away", weekend), ("Dinner with friends", dinner)] {
            let sql = "INSERT INTO templates (id, user_id, name, data, updated_at)
                 VALUES ($1, $2, $3, $4, $5)";
            sqlx::query(sql)
                .bind(new_id())
                .bind(self.user)
                .bind(name)
                .bind(data.to_string())
                .bind(now())
                .execute(&mut *self.conn)
                .await?;
        }
        Ok(())
    }

    /// What was completed before, without the tasks themselves.
    async fn history(&mut self, project: &str) -> Result<()> {
        let mut times = vec![];
        for days in 1..=HISTORY {
            // Differs from day to day, but is always the same.
            let count = [2, 4, 1, 3, 5, 0, 3, 2, 6, 1, 4][days as usize % 11];
            times.extend((0..count).map(|i| self.ago(days, 9 + 2 * i)));
        }
        for times in times.chunks(50) {
            let rows: Vec<_> = (0..times.len())
                .map(|i| format!("(${}, $1, $2, ${})", i * 2 + 3, i * 2 + 4))
                .collect();
            let sql = format!(
                "INSERT INTO completions (id, user_id, project_id, completed_at) VALUES {}",
                rows.join(", ")
            );
            let mut query = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(self.user)
                .bind(project);
            for at in times {
                query = query.bind(new_id()).bind(*at);
            }
            query.execute(&mut *self.conn).await?;
        }
        Ok(())
    }
}

pub async fn fill(
    conn: &mut Conn,
    user: &str,
    people: [&str; 2],
    zone: Tz,
    url: &str,
) -> Result<()> {
    let [sam, alex] = people;
    let today = Utc::now().with_timezone(&zone).date_naive();
    for (name, color, favorite) in [
        ("errand", "orange", true),
        ("phone", "blue", false),
        ("computer", "purple", false),
        ("quick", "green", true),
    ] {
        labels::insert(conn, user, name, color, favorite).await?;
    }
    let mut filler = Filler {
        conn,
        user,
        sam,
        alex,
        zone,
        today,
        url,
    };
    filler.inbox().await?;
    let home = filler.home().await?;
    filler.groceries().await?;
    filler.trip().await?;
    filler.party().await?;
    filler.templates().await?;
    filler.history(&home).await
}
