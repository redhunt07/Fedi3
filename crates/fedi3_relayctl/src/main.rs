/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! `relayctl`: manages and debugs a Fedi3 relay from a terminal, through the same
//! administration that the web panel uses.
mod client;
mod output;

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use client::{Client, Saved, Target};
use output::*;
use reqwest::Method;
use serde_json::{json, Value};
use std::{path::PathBuf, process::ExitCode, time::Duration};

#[derive(Parser)]
#[command(
    name = "relayctl",
    version,
    about = "Manage and debug a Fedi3 relay",
    after_help = "\
On the server:  docker compose exec relay relayctl status
From elsewhere: relayctl login home https://relay.example.org
                relayctl status

Start from `relayctl doctor` when something does not work."
)]
struct Cli {
    #[command(flatten)]
    global: Global,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Global {
    /// Saved relay to use, needed when more than one is saved
    #[arg(short, long, global = true, value_name = "NAME")]
    relay: Option<String>,
    /// Address of the relay, instead of a saved one [env: RELAYCTL_URL]
    #[arg(long, global = true, conflicts_with = "relay")]
    url: Option<String>,
    /// File with the admin token [env: RELAYCTL_TOKEN, the token itself]
    #[arg(long, global = true, value_name = "FILE", conflicts_with = "relay")]
    token_file: Option<PathBuf>,
    /// Print the answer of the relay as JSON, for scripts
    #[arg(long, global = true)]
    json: bool,
    /// Do not ask for confirmation
    #[arg(short, long, global = true)]
    yes: bool,
    /// Accept a remote relay without HTTPS
    #[arg(long, global = true)]
    allow_http: bool,
}

#[derive(Subcommand)]
enum Command {
    /// What the relay is doing now
    Status,
    /// Look for problems and say how to fix them
    Doctor,
    /// History of requests, traffic, accounts and queues
    Stats {
        #[arg(short, long, value_enum, default_value = "24h")]
        period: Period,
    },
    /// Recent lines of the relay log
    Logs {
        /// Keep printing new lines
        #[arg(short, long)]
        follow: bool,
        /// Least serious level to show
        #[arg(short, long, value_enum, default_value = "info")]
        level: Level,
        /// Only lines with this text, such as an account
        #[arg(short, long, default_value = "")]
        search: String,
        /// How many lines
        #[arg(short = 'n', long, default_value_t = 100)]
        lines: u32,
    },
    /// Write more detail in the log for some minutes, without a restart
    LogLevel {
        level: Detail,
        #[arg(short, long, default_value_t = 15)]
        minutes: u32,
    },
    /// Accounts of the relay
    #[command(subcommand)]
    Users(Users),
    /// Messages that wait for accounts whose device is offline
    #[command(subcommand)]
    Queues(Queues),
    /// Reports sent by the accounts of the relay
    #[command(subcommand)]
    Reports(Reports),
    /// Servers and accounts that cannot write to this relay
    #[command(subcommand)]
    Blocks(Blocks),
    /// Public posts in the index of the relay
    #[command(subcommand)]
    Posts(Posts),
    /// Files uploaded to the relay
    #[command(subcommand)]
    Media(MediaCommand),
    /// Other relays
    #[command(subcommand)]
    Relays(Relays),
    /// Servers of the fediverse that write most to this relay
    Servers,
    /// What administrators changed, and refused attempts
    Audit {
        #[arg(short = 'n', long, default_value_t = 50)]
        lines: u32,
    },
    /// Settings in use, without the secrets
    Settings,
    /// Let anyone create an account, or only administrators
    Registrations { state: Registrations },
    /// Build the search index again
    Reindex,
    /// Save the address and the token of a relay
    Login { name: String, url: String },
    /// Forget a saved relay
    Logout { name: String },
    /// List the saved relays
    Saved,
}

#[derive(Clone, Copy, ValueEnum)]
enum Period {
    #[value(name = "24h")]
    Day,
    #[value(name = "7d")]
    Week,
    #[value(name = "30d")]
    Month,
    #[value(name = "90d")]
    Quarter,
    #[value(name = "1y")]
    Year,
}

#[derive(Clone, Copy, ValueEnum)]
enum Level {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

#[derive(Clone, Copy, ValueEnum)]
enum Detail {
    /// Back to normal
    Info,
    Debug,
    Trace,
}

#[derive(Clone, Copy, ValueEnum)]
enum Registrations {
    Open,
    Closed,
    /// As written in .env
    Default,
}

#[derive(Clone, Copy, ValueEnum)]
enum UserStatus {
    Online,
    Offline,
    Disabled,
}

#[derive(Clone, Copy, ValueEnum)]
enum UserSort {
    New,
    Name,
    Queue,
    Media,
}

#[derive(Clone, Copy, ValueEnum)]
enum BlockKind {
    /// A server and its subdomains
    Domain,
    /// One account, by its address
    Actor,
}

#[derive(Args)]
struct Page {
    /// How many rows
    #[arg(short = 'n', long, default_value_t = 50, value_parser = clap::value_parser!(u32).range(1..=500))]
    limit: u32,
    /// Rows to skip
    #[arg(long, default_value_t = 0)]
    offset: u32,
}

#[derive(Subcommand)]
enum Users {
    List {
        /// Part of the name
        #[arg(default_value = "")]
        search: String,
        #[arg(long, value_enum)]
        status: Option<UserStatus>,
        #[arg(long, value_enum, default_value = "new")]
        sort: UserSort,
        #[command(flatten)]
        page: Page,
    },
    /// Everything about an account, with the reasons of failed deliveries
    Show {
        user: String,
    },
    /// Create an account and print its token
    Create {
        user: String,
    },
    /// Keep an account out, without deleting anything
    Disable {
        user: String,
    },
    Enable {
        user: String,
    },
    /// Close the connections of an account; its devices connect again
    Disconnect {
        user: String,
    },
    /// Replace the token of an account and print the new one
    NewToken {
        user: String,
    },
    /// Delete an account with its messages, media and posts
    Delete {
        user: String,
    },
}

#[derive(Subcommand)]
enum Queues {
    List,
    /// Deliver again now what failed
    Retry {
        user: String,
    },
}

#[derive(Subcommand)]
enum Reports {
    List {
        /// Those already handled
        #[arg(long)]
        handled: bool,
    },
    /// Mark a report as handled
    Resolve { id: String },
}

#[derive(Subcommand)]
enum Blocks {
    List,
    Add {
        kind: BlockKind,
        value: String,
        #[arg(long)]
        reason: Option<String>,
        /// Ends after so many days
        #[arg(long)]
        days: Option<u32>,
    },
    Remove {
        kind: BlockKind,
        value: String,
    },
}

#[derive(Subcommand)]
enum Posts {
    List {
        /// Text or address
        #[arg(default_value = "")]
        search: String,
        /// Address of the author
        #[arg(long, default_value = "")]
        author: String,
        #[command(flatten)]
        page: Page,
    },
    /// Remove a post from search and timelines, for good
    Remove { id: String },
}

#[derive(Subcommand)]
enum MediaCommand {
    List {
        #[arg(long, default_value = "")]
        user: String,
        /// Largest first
        #[arg(long)]
        largest: bool,
        #[command(flatten)]
        page: Page,
    },
    Delete {
        user: String,
        id: String,
    },
}

#[derive(Subcommand)]
enum Relays {
    List,
    /// Exchange accounts with another relay
    Add {
        url: String,
    },
    Remove {
        url: String,
    },
}

fn name_of(value: impl ValueEnum) -> String {
    value
        .to_possible_value()
        .map(|v| v.get_name().to_string())
        .unwrap_or_default()
}

fn main() -> ExitCode {
    output::read_local_offset();
    let cli = Cli::parse();
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|runtime| runtime.block_on(run(cli)));
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("relayctl: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// A client, with what every command needs.
struct Session {
    client: Client,
    json: bool,
    yes: bool,
}

async fn run(cli: Cli) -> Result<ExitCode> {
    let global = cli.global;
    match &cli.command {
        Command::Login { name, url } => return login(name, url, global.allow_http).await,
        Command::Logout { name } => {
            let mut saved = Saved::load()?;
            saved
                .0
                .remove(name)
                .with_context(|| format!("no relay is saved as {name}"))?;
            saved.store()?;
            print("Forgotten.");
            return Ok(ExitCode::SUCCESS);
        }
        Command::Saved => {
            let rows: Vec<_> = Saved::load()?
                .0
                .into_iter()
                .map(|(name, profile)| vec![name, profile.url])
                .collect();
            print(&table(&["NAME", "ADDRESS"], &rows, "No relay is saved."));
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    let session = Session {
        client: Client::new(&Target {
            relay: global.relay.as_deref(),
            url: global.url.as_deref(),
            token_file: global.token_file.as_deref(),
            allow_http: global.allow_http,
        })?,
        json: global.json,
        yes: global.yes,
    };
    let s = &session;
    match cli.command {
        Command::Status => s.show("overview", &[], status).await?,
        Command::Doctor => return s.doctor().await,
        Command::Stats { period } => {
            let hours = match period {
                Period::Day => 24,
                Period::Week => 168,
                Period::Month => 720,
                Period::Quarter => 2160,
                Period::Year => 8760,
            };
            s.show("analytics", &[("hours", hours.to_string())], stats)
                .await?;
        }
        Command::Logs {
            follow,
            level,
            search,
            lines,
        } => s.logs(follow, name_of(level), search, lines).await?,
        Command::LogLevel { level, minutes } => {
            let level = name_of(level);
            let body = json!({ "level": level, "minutes": minutes });
            s.change(Method::PUT, &["logs", "level"], &[], Some(body), "Done.")
                .await?;
        }
        Command::Users(command) => s.users(command).await?,
        Command::Queues(Queues::List) => s.show("queues", &[], queues).await?,
        Command::Queues(Queues::Retry { user }) => {
            let path = ["users", &user, "queue", "retry"];
            let answer = s.send(Method::POST, &path, &[], None).await?;
            s.print(&answer, |a| {
                format!("{} messages are due now.", number(&a["rearmed"]))
            });
        }
        Command::Reports(Reports::List { handled }) => {
            s.show("reports", &[("resolved", handled.to_string())], reports)
                .await?;
        }
        Command::Reports(Reports::Resolve { id }) => {
            s.change(
                Method::POST,
                &["reports", &id, "resolve"],
                &[],
                None,
                "Handled.",
            )
            .await?;
        }
        Command::Blocks(command) => s.blocks(command).await?,
        Command::Posts(command) => s.posts(command).await?,
        Command::Media(command) => s.media(command).await?,
        Command::Relays(command) => s.relays(command).await?,
        Command::Servers => s.show("federation", &[], servers).await?,
        Command::Audit { lines } => {
            let query = [
                ("changes", "true".to_string()),
                ("limit", lines.to_string()),
            ];
            s.show("audit", &query, audit).await?;
        }
        Command::Settings => s.show("settings", &[], settings).await?,
        Command::Registrations { state } => {
            let value = match state {
                Registrations::Open => Some(true),
                Registrations::Closed => Some(false),
                Registrations::Default => None,
            };
            let body = json!({ "allow_self_register": value });
            s.change(Method::PUT, &["settings"], &[], Some(body), "Done.")
                .await?;
        }
        Command::Reindex => {
            s.change(Method::POST, &["reindex"], &[], None, "Started.")
                .await?;
        }
        Command::Login { .. } | Command::Logout { .. } | Command::Saved => {}
    }
    Ok(ExitCode::SUCCESS)
}

async fn login(name: &str, url: &str, allow_http: bool) -> Result<ExitCode> {
    use std::io::IsTerminal as _;
    let token = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("Admin token (FEDI3_RELAY_ADMIN_TOKEN, hidden): ")?
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line
    };
    let token = token.trim().to_string();
    if token.is_empty() {
        bail!("no token was given");
    }
    let profile = Client::login(url, token, allow_http).await?;
    let mut saved = Saved::load()?;
    saved.0.insert(name.to_string(), profile);
    let path = saved.store()?;
    print(&format!(
        "Saved {name} in {}. The file holds the admin token: keep it private.",
        path.display()
    ));
    Ok(ExitCode::SUCCESS)
}

impl Session {
    async fn send(
        &self,
        method: Method,
        path: &[&str],
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<Value> {
        Ok(self.client.send(method, path, query, body).await?.0)
    }

    fn print(&self, answer: &Value, view: impl Fn(&Value) -> String) {
        if self.json {
            print(&serde_json::to_string_pretty(answer).unwrap_or_default());
        } else {
            print(&view(answer));
        }
    }

    async fn show(
        &self,
        path: &str,
        query: &[(&str, String)],
        view: impl Fn(&Value) -> String,
    ) -> Result<()> {
        let path: Vec<&str> = path.split('/').collect();
        let (answer, total) = self.client.send(Method::GET, &path, query, None).await?;
        self.print(&answer, view);
        let shown = answer.as_array().map_or(0, Vec::len) as u64;
        if let Some(total) = total.filter(|total| *total > shown && !self.json) {
            eprintln!("{shown} of {total}. See more with -n and --offset.");
        }
        Ok(())
    }

    async fn change(
        &self,
        method: Method,
        path: &[&str],
        query: &[(&str, String)],
        body: Option<Value>,
        done: &str,
    ) -> Result<()> {
        let answer = self.send(method, path, query, body).await?;
        self.print(&answer, |_| done.to_string());
        Ok(())
    }

    async fn users(&self, command: Users) -> Result<()> {
        match command {
            Users::List {
                search,
                status,
                sort,
                page,
            } => {
                let query = [
                    ("q", search),
                    ("status", status.map(name_of).unwrap_or_default()),
                    ("sort", name_of(sort)),
                    ("limit", page.limit.to_string()),
                    ("offset", page.offset.to_string()),
                ];
                self.show("users", &query, users).await
            }
            Users::Show { user } => {
                let answer = self.send(Method::GET, &["users", &user], &[], None).await?;
                self.print(&answer, user_details);
                Ok(())
            }
            Users::Create { user } => {
                let body = json!({ "username": user });
                let answer = self.send(Method::POST, &["users"], &[], Some(body)).await?;
                self.print(&answer, new_token);
                Ok(())
            }
            Users::Disable { user } => {
                confirm(&format!("Disable {user} and disconnect it?"), self.yes)?;
                self.user_action(&user, "disable", "Disabled.").await
            }
            Users::Enable { user } => self.user_action(&user, "enable", "Enabled.").await,
            Users::Disconnect { user } => {
                self.user_action(&user, "disconnect", "Disconnected.").await
            }
            Users::NewToken { user } => {
                confirm(
                    &format!("{user} cannot come back until the new token is in the app."),
                    self.yes,
                )?;
                let path = ["users", &user, "rotate_token"];
                let answer = self.send(Method::POST, &path, &[], None).await?;
                self.print(&answer, new_token);
                Ok(())
            }
            Users::Delete { user } => {
                confirm(
                    &format!("Delete {user} with its messages, media and posts, for good?"),
                    self.yes,
                )?;
                self.change(Method::DELETE, &["users", &user], &[], None, "Deleted.")
                    .await
            }
        }
    }

    async fn user_action(&self, user: &str, action: &str, done: &str) -> Result<()> {
        self.change(Method::POST, &["users", user, action], &[], None, done)
            .await
    }

    async fn blocks(&self, command: Blocks) -> Result<()> {
        match command {
            Blocks::List => self.show("blocks", &[], blocks).await,
            Blocks::Add {
                kind,
                value,
                reason,
                days,
            } => {
                let now = output::now_ms();
                let body = json!({
                    "kind": name_of(kind),
                    "value": value,
                    "reason": reason,
                    "expires_at_ms": days.map(|days| now + i64::from(days) * 86_400_000),
                });
                self.change(Method::POST, &["blocks"], &[], Some(body), "Blocked.")
                    .await
            }
            Blocks::Remove { kind, value } => {
                let query = [("kind", name_of(kind)), ("value", value)];
                self.change(Method::DELETE, &["blocks"], &query, None, "Unblocked.")
                    .await
            }
        }
    }

    async fn posts(&self, command: Posts) -> Result<()> {
        match command {
            Posts::List {
                search,
                author,
                page,
            } => {
                let query = [
                    ("q", search),
                    ("actor", author),
                    ("limit", page.limit.to_string()),
                    ("offset", page.offset.to_string()),
                ];
                self.show("notes", &query, posts).await
            }
            Posts::Remove { id } => {
                confirm("Remove this post from the relay, for good?", self.yes)?;
                self.change(Method::DELETE, &["notes"], &[("id", id)], None, "Removed.")
                    .await
            }
        }
    }

    async fn media(&self, command: MediaCommand) -> Result<()> {
        match command {
            MediaCommand::List {
                user,
                largest,
                page,
            } => {
                let sort = if largest { "size" } else { "" };
                let query = [
                    ("user", user),
                    ("sort", sort.to_string()),
                    ("limit", page.limit.to_string()),
                    ("offset", page.offset.to_string()),
                ];
                self.show("media", &query, media).await
            }
            MediaCommand::Delete { user, id } => {
                confirm("Delete this file, for good?", self.yes)?;
                self.change(
                    Method::DELETE,
                    &["media", &user, &id],
                    &[],
                    None,
                    "Deleted.",
                )
                .await
            }
        }
    }

    async fn relays(&self, command: Relays) -> Result<()> {
        match command {
            Relays::List => self.show("federation", &[], relays).await,
            Relays::Add { url } => {
                let body = json!({ "url": client::clean_url(&url)? });
                self.change(Method::POST, &["peers"], &[], Some(body), "Added.")
                    .await
            }
            Relays::Remove { url } => {
                let query = [("url", client::clean_url(&url)?)];
                self.change(Method::DELETE, &["peers"], &query, None, "Removed.")
                    .await
            }
        }
    }

    async fn logs(&self, follow: bool, level: String, search: String, lines: u32) -> Result<()> {
        let mut after = 0i64;
        let mut limit = lines;
        loop {
            let query = [
                ("after", after.to_string()),
                ("level", level.clone()),
                ("q", search.clone()),
                ("limit", limit.to_string()),
            ];
            let answer = match self.client.get("logs", &query).await {
                Ok(answer) => answer,
                // The relay may be starting again: that is when its log matters.
                Err(e) if follow && after > 0 => {
                    eprintln!("relayctl: {e:#}");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                }
                Err(e) => return Err(e),
            };
            let last = number(&answer["last"]);
            if last < after {
                after = 0;
                continue;
            }
            for line in answer["lines"].as_array().into_iter().flatten() {
                print(&if self.json {
                    line.to_string()
                } else {
                    log_line(line)
                });
            }
            if !follow {
                return Ok(());
            }
            after = last;
            limit = 2000;
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }

    /// First what only a client can see, then what the relay says about itself.
    async fn doctor(&self) -> Result<ExitCode> {
        let mut checks = Vec::new();
        let mut add = |status: &str, title: &str, detail: String| {
            checks.push(json!({ "status": status, "title": title, "detail": detail }));
        };
        match self.client.probe("/readyz").await {
            Ok((200, ms, clock)) => {
                add(
                    "ok",
                    "Connection",
                    format!("{} answers in {ms} ms.", self.client.url),
                );
                let now = output::now_ms() / 1000;
                match clock.map(|clock| (clock - now).abs()) {
                    Some(off) if off > 60 => add(
                        "warn",
                        "Clock",
                        format!(
                            "{} apart from this computer. Servers refuse signatures with a \
                             wrong time: check NTP on both.",
                            span(off)
                        ),
                    ),
                    Some(_) => add("ok", "Clock", "Same time as this computer.".into()),
                    None => {}
                }
            }
            Ok((code, ..)) => add(
                "fail",
                "Connection",
                format!("{} answers {code} instead of being ready.", self.client.url),
            ),
            Err(e) => add(
                "fail",
                "Connection",
                format!(
                    "{e:#}. Check that the relay runs (docker compose ps) and its DNS and TLS."
                ),
            ),
        }
        match self.client.get("diagnostics", &[]).await {
            Ok(answer) => checks.extend(answer["checks"].as_array().cloned().unwrap_or_default()),
            Err(e) => checks.push(json!({
                "status": "fail", "title": "Administration", "detail": format!("{e:#}."),
            })),
        }
        let failed = checks.iter().any(|c| c["status"] == "fail");
        self.print(&json!({ "checks": checks }), diagnosis);
        Ok(if failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        })
    }
}

// ---- Views ----

fn rows(list: &Value, row: impl Fn(&Value) -> Vec<String>) -> Vec<Vec<String>> {
    list.as_array().into_iter().flatten().map(row).collect()
}

fn status(o: &Value) -> String {
    let totals = &o["totals"];
    let system = &o["system"];
    let of = |a: &Value, b: &Value| format!("{} of {}", number(a), number(b));
    let reports = number(&o["open_reports"]);
    let disk = match system["disk_total_bytes"].as_i64() {
        Some(total) => format!(
            "{} free of {}",
            bytes(number(&system["disk_free_bytes"])),
            bytes(total)
        ),
        None => "-".into(),
    };
    format!(
        "{}\n{}",
        paint(Tone::Bold, &text(&o["url"])),
        facts(&[
            ("Version", text(&o["version"])),
            ("Running for", span(number(&o["uptime_secs"]))),
            ("Accounts online", of(&o["online_users"], &totals["users"])),
            (
                "Relays online",
                of(&o["relays"]["online"], &o["relays"]["total"])
            ),
            (
                "Registrations",
                if o["registrations_open"] == true {
                    "open"
                } else {
                    "closed"
                }
                .into()
            ),
            (
                "Open reports",
                if reports > 0 {
                    paint(Tone::Warn, &reports.to_string())
                } else {
                    "0".into()
                }
            ),
            ("Messages waiting", text(&totals["queue_pending"])),
            (
                "Media",
                format!(
                    "{} in {} files ({})",
                    bytes(number(&totals["media_bytes"])),
                    number(&totals["media_items"]),
                    text(&o["media_backend"])
                )
            ),
            ("Indexed posts", text(&totals["notes"])),
            (
                "Requests",
                format!(
                    "{} since the start, {} server errors",
                    number(&o["since_start"]["requests"]),
                    number(&o["since_start"]["errors"])
                )
            ),
            ("Memory", bytes(number(&system["memory_bytes"]))),
            (
                "Database",
                format!(
                    "{}, {}",
                    text(&o["db_driver"]),
                    bytes(number(&system["db_bytes"]))
                )
            ),
            ("Disk", disk),
        ])
    )
}

fn diagnosis(answer: &Value) -> String {
    let mut out: Vec<String> = rows(&answer["checks"], |c| {
        let (tone, word) = match c["status"].as_str() {
            Some("ok") => (Tone::Good, "ok  "),
            Some("warn") => (Tone::Warn, "WARN"),
            Some("fail") => (Tone::Bad, "FAIL"),
            _ => (Tone::Dim, "info"),
        };
        vec![format!(
            "{}  {}: {}",
            paint(tone, word),
            text(&c["title"]),
            text(&c["detail"])
        )]
    })
    .concat();
    let bad = |status: &str| {
        answer["checks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["status"] == status)
            .count()
    };
    out.push(match (bad("fail"), bad("warn")) {
        (0, 0) => "\nNo problems found.".into(),
        (fail, warn) => format!("\n{fail} problems, {warn} warnings."),
    });
    out.join("\n")
}

fn stats(answer: &Value) -> String {
    let series = &answer["series"];
    let values = |name: &str| -> Vec<Option<i64>> {
        series[name]
            .as_array()
            .into_iter()
            .flatten()
            .map(Value::as_i64)
            .collect()
    };
    let sum = |name: &str| values(name).into_iter().flatten().sum::<i64>();
    let peak = |name: &str| values(name).into_iter().flatten().max().unwrap_or(0);
    let last = |name: &str| values(name).into_iter().flatten().next_back().unwrap_or(0);
    let latency = sum("latency_ms") / sum("requests").max(1);
    let lines = [
        ("Requests", "requests", sum("requests").to_string()),
        ("Average response", "latency_ms", format!("{latency} ms")),
        ("Server errors", "errors", sum("errors").to_string()),
        ("Over the limit", "limited", sum("limited").to_string()),
        ("Activities received", "inbox", sum("inbox").to_string()),
        (
            "Messages delivered",
            "spool_delivered",
            sum("spool_delivered").to_string(),
        ),
        (
            "Messages queued",
            "spool_queued",
            sum("spool_queued").to_string(),
        ),
        (
            "Queue-full refusals",
            "spool_refused",
            sum("spool_refused").to_string(),
        ),
        (
            "Uploads refused",
            "uploads_refused",
            sum("uploads_refused").to_string(),
        ),
        ("Database busy", "db_busy", sum("db_busy").to_string()),
        (
            "Redis failures",
            "redis_failures",
            sum("redis_failures").to_string(),
        ),
        (
            "Accounts online",
            "online_users",
            format!("{} at most", peak("online_users")),
        ),
        (
            "To the devices",
            "to_devices_bytes",
            bytes(sum("to_devices_bytes")),
        ),
        (
            "From the devices",
            "from_devices_bytes",
            bytes(sum("from_devices_bytes")),
        ),
        (
            "Messages waiting",
            "queue_pending",
            format!("{} at most", peak("queue_pending")),
        ),
        ("Accounts", "users", last("users").to_string()),
        ("Indexed posts", "notes", last("notes").to_string()),
        ("Media", "media_bytes", bytes(last("media_bytes"))),
        (
            "Memory",
            "memory_bytes",
            format!("{} at most", bytes(peak("memory_bytes"))),
        ),
    ];
    let step = if number(&answer["step_ms"]) < 86_400_000 {
        "hour"
    } else {
        "day"
    };
    let rows: Vec<_> = lines
        .into_iter()
        .map(|(title, name, value)| {
            let points = if name == "latency_ms" {
                values(name)
                    .into_iter()
                    .zip(values("requests"))
                    .map(|(ms, requests)| Some(ms? / requests?.max(1)))
                    .collect()
            } else {
                values(name)
            };
            vec![title.to_string(), value, sparkline(&points)]
        })
        .collect();
    let title = format!("ONE MARK PER {}", step.to_uppercase());
    table(&["", ">", &title], &rows, "")
}

fn log_line(line: &Value) -> String {
    let level = text(&line["level"]);
    let tone = match level.as_str() {
        "ERROR" => Tone::Bad,
        "WARN" => Tone::Warn,
        _ => Tone::Dim,
    };
    format!(
        "{} {} {}",
        paint(
            Tone::Dim,
            &local_time(
                number(&line["time_ms"]),
                "[month]-[day] [hour]:[minute]:[second]"
            )
        ),
        paint(tone, &format!("{level:<5}")),
        text(&line["message"])
    )
}

fn state_of(user: &Value) -> String {
    if user["disabled"] == true {
        "disabled"
    } else if user["online"] == true {
        "online"
    } else {
        "offline"
    }
    .into()
}

fn users(list: &Value) -> String {
    let rows = rows(list, |u| {
        vec![
            text(&u["username"]),
            state_of(u),
            text(&u["queue_pending"]),
            bytes(number(&u["media_bytes"])),
            ago(&u["created_at_ms"]),
        ]
    });
    table(
        &["ACCOUNT", "STATUS", ">WAITING", ">MEDIA", "CREATED"],
        &rows,
        "No account found.",
    )
}

fn user_details(u: &Value) -> String {
    let connection = &u["connection"];
    let mut lines = vec![
        ("Address", text(&u["actor_url"])),
        ("Status", state_of(u)),
        (
            "Created",
            local_time(
                number(&u["created_at_ms"]),
                "[year]-[month]-[day] [hour]:[minute]",
            ),
        ),
        ("Connections", text(&connection["connections"])),
        ("Core version", text(&connection["core_version"])),
        ("Peer id", text(&connection["peer_id"])),
        (
            "Waiting",
            format!(
                "{} messages, {}",
                number(&u["spool"]["count"]),
                bytes(number(&u["spool"]["bytes"]))
            ),
        ),
        (
            "Media",
            format!(
                "{} files, {}",
                number(&u["media"]["count"]),
                bytes(number(&u["media"]["bytes"]))
            ),
        ),
    ];
    if !u["moved_to"].is_null() {
        lines.push(("Moved to", text(&u["moved_to"])));
    }
    let mut out = format!(
        "{}\n{}",
        paint(Tone::Bold, &text(&u["username"])),
        facts(&lines)
    );
    if u["spool"]["errors"]
        .as_array()
        .is_some_and(|errors| !errors.is_empty())
    {
        out += &format!("\n\nFailed deliveries\n{}", errors(&u["spool"]["errors"]));
    }
    out
}

fn new_token(answer: &Value) -> String {
    format!(
        "Token: {}\nIt is shown only now. Give it to the owner over a private channel.",
        text(&answer["token"])
    )
}

fn errors(list: &Value) -> String {
    let rows = rows(list, |e| {
        vec![
            text(&e["username"]),
            text(&e["status"]),
            text(&e["count"]),
            text(&e["error"]),
        ]
    });
    table(
        &["ACCOUNT", ">ANSWER", ">MESSAGES", "ERROR"],
        &rows,
        "No failed delivery.",
    )
}

fn queues(answer: &Value) -> String {
    let rows = rows(&answer["queues"], |q| {
        let part = |used: &Value, max: &Value| match number(max) {
            0 => 0,
            max => number(used) * 100 / max,
        };
        let filled =
            part(&q["pending"], &answer["max_rows"]).max(part(&q["bytes"], &answer["max_bytes"]));
        vec![
            text(&q["username"]),
            state_of(q),
            text(&q["pending"]),
            bytes(number(&q["bytes"])),
            format!("{filled}%"),
            ago(&q["oldest_ms"]),
            ago(&q["last_attempt_ms"]),
        ]
    });
    let titles = [
        "ACCOUNT",
        "STATUS",
        ">WAITING",
        ">SIZE",
        ">FILLED",
        "OLDEST",
        "LAST ATTEMPT",
    ];
    let mut out = table(&titles, &rows, "No message is waiting.");
    if answer["errors"].as_array().is_some_and(|e| !e.is_empty()) {
        out += &format!("\n\nWhy deliveries fail\n{}", errors(&answer["errors"]));
    }
    out
}

fn reports(answer: &Value) -> String {
    let list = rows(&answer["reports"], |r| {
        let mut lines = vec![
            ("Id", text(&r["id"])),
            ("By", text(&r["reporter"])),
            ("When", ago(&r["created_at_ms"])),
            ("Comment", text(&r["comment"])),
        ];
        if r["objects"].as_array().is_some_and(|o| !o.is_empty()) {
            lines.push(("Posts", text(&r["objects"])));
        }
        vec![format!(
            "{}\n{}",
            paint(Tone::Bold, &text(&r["target"])),
            facts(&lines)
        )]
    })
    .concat();
    if list.is_empty() {
        "No reports.".into()
    } else {
        list.join("\n\n")
    }
}

fn blocks(answer: &Value) -> String {
    let rows = rows(&answer["blocks"], |b| {
        let ends = if b["expires_at_ms"].is_null() {
            "never".into()
        } else {
            ago(&b["expires_at_ms"])
        };
        vec![
            text(&b["kind"]),
            text(&b["value"]),
            ago(&b["created_at_ms"]),
            ends,
            text(&b["reason"]),
        ]
    });
    table(
        &["KIND", "ADDRESS", "ADDED", "ENDS", "REASON"],
        &rows,
        "No blocks.",
    )
}

fn posts(list: &Value) -> String {
    let rows = rows(list, |n| {
        vec![
            ago(&n["published_ms"]),
            text(&n["id"]),
            shorten(&text(&n["text"]), 80),
        ]
    });
    table(&["PUBLISHED", "ID", "TEXT"], &rows, "No post found.")
}

fn media(list: &Value) -> String {
    let rows = rows(list, |m| {
        vec![
            text(&m["username"]),
            text(&m["id"]),
            text(&m["media_type"]),
            bytes(number(&m["size"])),
            ago(&m["created_at_ms"]),
        ]
    });
    table(
        &["ACCOUNT", "ID", "TYPE", ">SIZE", "UPLOADED"],
        &rows,
        "No files.",
    )
}

fn relays(answer: &Value) -> String {
    let rows = rows(&answer["relays"], |r| {
        let origin = if r["added"] == true {
            "added"
        } else if r["seed"] == true {
            ".env"
        } else {
            "discovered"
        };
        vec![
            text(&r["url"]),
            state_of(r),
            text(&r["online_users"]),
            text(&r["total_users"]),
            origin.into(),
            ago(&r["last_seen_ms"]),
        ]
    });
    let titles = [
        "RELAY",
        "STATUS",
        ">ONLINE",
        ">ACCOUNTS",
        "ORIGIN",
        "LAST SEEN",
    ];
    table(&titles, &rows, "No other relay is known.")
}

fn servers(answer: &Value) -> String {
    let rows = rows(&answer["instances"], |i| {
        vec![
            text(&i["domain"]),
            text(&i["activities"]),
            ago(&i["last_ms"]),
            if i["blocked"] == true { "blocked" } else { "" }.into(),
        ]
    });
    format!(
        "Activities accepted in the last {}\n{}",
        span(number(&answer["window_secs"])),
        table(
            &["SERVER", ">ACTIVITIES", "LAST", ""],
            &rows,
            "No activity received."
        )
    )
}

fn audit(list: &Value) -> String {
    let rows = rows(list, |a| {
        let action = text(&a["action"]);
        vec![
            local_time(
                number(&a["created_at_ms"]),
                "[year]-[month]-[day] [hour]:[minute]",
            ),
            action.trim_start_matches("admin_").replace('_', " "),
            if a["ok"] == true { "done" } else { "refused" }.into(),
            text(&a["username"]),
            text(&a["ip"]),
            text(&a["detail"]),
        ]
    });
    table(
        &["WHEN", "ACTION", "RESULT", "ACCOUNT", "FROM", "DETAIL"],
        &rows,
        "Nothing yet.",
    )
}

fn settings(answer: &Value) -> String {
    let register = &answer["allow_self_register"];
    let word = |value: &Value| if *value == true { "open" } else { "closed" };
    let mut out = vec![format!(
        "Registrations: {} (.env: {})",
        word(&register["value"]),
        word(&register["configured"])
    )];
    for (group, values) in answer["environment"].as_object().into_iter().flatten() {
        let lines: Vec<(&str, String)> = values
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, value)| (name.as_str(), text(value)))
            .collect();
        out.push(format!("\n{}\n{}", paint(Tone::Bold, group), facts(&lines)));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory as _;

    #[test]
    fn the_commands_are_consistent() {
        Cli::command().debug_assert();
        for line in [
            "relayctl status --json",
            "relayctl -r home users list ali --status online --sort queue -n 5",
            "relayctl users new-token alice --yes",
            "relayctl blocks add domain spam.example --reason spam --days 7",
            "relayctl logs -f -l warn -s alice",
            "relayctl registrations closed",
        ] {
            assert!(Cli::try_parse_from(line.split(' ')).is_ok(), "{line}");
        }
    }

    #[test]
    fn doctor_counts_the_problems() {
        let answer = json!({ "checks": [
            { "status": "ok", "title": "Database", "detail": "Fine." },
            { "status": "fail", "title": "Disk", "detail": "Full." },
        ]});
        let text = diagnosis(&answer);
        assert!(text.contains("FAIL  Disk: Full."));
        assert!(text.ends_with("1 problems, 0 warnings."));
    }
}
