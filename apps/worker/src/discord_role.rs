//! The subscriber role in the owner's Discord server (ADR 0099): whoever counts as a subscriber
//! on cyex.tv and has Discord linked holds it, however they got the subscription; nobody else
//! does, nor a blocked account or one waiting to be erased.
//!
//! Every [`TICK`] the worker reads who should hold the role and applies what changed since the
//! last look. At start and every [`FULL_CHECK`] it goes through the server's member list instead,
//! which also catches people who joined later and roles changed by hand.
//!
//! Needs `CYEX_TV_DISCORD_BOT_TOKEN`, `CYEX_TV_DISCORD_GUILD_ID` and
//! `CYEX_TV_DISCORD_SUBSCRIBER_ROLE_ID`; without any of them nothing runs. The bot needs Manage
//! Roles, a role of its own above the subscriber role, and the Server Members intent.

use std::collections::BTreeSet;
use std::time::Duration;

use cyex_tv_db::subscriptions;
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use tokio::sync::watch;
use tokio::time::Instant;

/// How often changes are looked for.
pub const TICK: Duration = Duration::from_secs(60);
/// How often the whole member list is compared.
pub const FULL_CHECK: Duration = Duration::from_secs(3600);
/// Members per page, Discord's most.
const PAGE: usize = 1000;
/// Tries per request, the first included.
const ATTEMPTS: u32 = 4;
/// The longest wait Discord may ask for that is still waited out.
const LONGEST_WAIT: f64 = 60.0;

#[derive(Debug, thiserror::Error)]
pub enum RoleError {
    #[error("{0} is not set, but another CYEX_TV_DISCORD_ setting of the subscriber role is")]
    Missing(&'static str),
    #[error("{0} is not a Discord ID (digits only)")]
    NotAnId(&'static str),
    /// Never holds the token: it only travels in a header.
    #[error("request: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Discord answered {status}: {hint}")]
    Answer {
        status: StatusCode,
        hint: &'static str,
    },
}

#[derive(Clone)]
pub struct DiscordRole {
    http: reqwest::Client,
    /// `https://discord.com/api/v10`, without a trailing slash (tests point it elsewhere).
    api: String,
    token: String,
    guild: String,
    role: String,
}

impl std::fmt::Debug for DiscordRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiscordRole")
            .field("api", &self.api)
            .field("token", &"<redacted>")
            .field("guild", &self.guild)
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Member {
    user: User,
    roles: Vec<String>,
}

#[derive(Deserialize)]
struct User {
    id: String,
    #[serde(default)]
    bot: bool,
}

#[derive(Deserialize)]
struct Wait {
    retry_after: f64,
}

/// What a round did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub given: usize,
    pub taken: usize,
}

impl DiscordRole {
    /// All three settings or none.
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, RoleError> {
        const NAMES: [&str; 3] = [
            "CYEX_TV_DISCORD_BOT_TOKEN",
            "CYEX_TV_DISCORD_GUILD_ID",
            "CYEX_TV_DISCORD_SUBSCRIBER_ROLE_ID",
        ];
        let values = NAMES.map(|name| {
            get(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        });
        if values.iter().all(Option::is_none) {
            return Ok(None);
        }
        for (name, value) in NAMES.iter().zip(&values) {
            if value.is_none() {
                return Err(RoleError::Missing(name));
            }
        }
        let [token, guild, role] = values.map(Option::unwrap_or_default);
        for (name, id) in [(NAMES[1], &guild), (NAMES[2], &role)] {
            if !id.chars().all(|c| c.is_ascii_digit()) {
                return Err(RoleError::NotAnId(name));
            }
        }
        Self::new("https://discord.com/api/v10", &token, &guild, &role).map(Some)
    }

    pub fn new(api: &str, token: &str, guild: &str, role: &str) -> Result<Self, RoleError> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .user_agent("DiscordBot (https://cyex.tv, 1)")
                .build()?,
            api: api.trim_end_matches('/').to_owned(),
            token: token.to_owned(),
            guild: guild.to_owned(),
            role: role.to_owned(),
        })
    }

    /// Compares every member of the server with `wanted` (Discord user IDs).
    pub async fn check_all(&self, wanted: &BTreeSet<String>) -> Result<Changes, RoleError> {
        // The whole list is read before anything changes, so a failed page changes nothing.
        let (mut give, mut take) = (Vec::new(), Vec::new());
        let mut after = "0".to_owned();
        loop {
            let url = format!(
                "{}/guilds/{}/members?limit={PAGE}&after={after}",
                self.api, self.guild
            );
            let members: Vec<Member> = self.send(Method::GET, &url).await?.json().await?;
            let full = members.len() == PAGE;
            if let Some(last) = members.last() {
                after.clone_from(&last.user.id);
            }
            for m in members {
                if m.user.bot {
                    continue;
                }
                match (wanted.contains(&m.user.id), m.roles.contains(&self.role)) {
                    (true, false) => give.push(m.user.id),
                    (false, true) => take.push(m.user.id),
                    _ => {}
                }
            }
            if !full {
                break;
            }
        }
        self.apply(&give, &take).await
    }

    /// Applies what changed between two looks. People who aren't in the server are passed over.
    pub async fn apply_changes(
        &self,
        before: &BTreeSet<String>,
        now: &BTreeSet<String>,
    ) -> Result<Changes, RoleError> {
        let give: Vec<_> = now.difference(before).cloned().collect();
        let take: Vec<_> = before.difference(now).cloned().collect();
        self.apply(&give, &take).await
    }

    async fn apply(&self, give: &[String], take: &[String]) -> Result<Changes, RoleError> {
        let mut done = Changes::default();
        for id in give {
            done.given += usize::from(self.set(Method::PUT, id).await?);
        }
        for id in take {
            done.taken += usize::from(self.set(Method::DELETE, id).await?);
        }
        Ok(done)
    }

    /// Gives or takes the role; false when the person isn't in the server.
    async fn set(&self, method: Method, user: &str) -> Result<bool, RoleError> {
        let url = format!(
            "{}/guilds/{}/members/{user}/roles/{}",
            self.api, self.guild, self.role
        );
        match self.send(method, &url).await {
            Ok(_) => Ok(true),
            Err(RoleError::Answer {
                status: StatusCode::NOT_FOUND,
                ..
            }) => Ok(false),
            Err(err) => Err(err),
        }
    }

    /// Sends one request; waits as Discord asks on 429 and tries again on 5xx.
    async fn send(&self, method: Method, url: &str) -> Result<reqwest::Response, RoleError> {
        let mut attempt = 1;
        loop {
            let res = self
                .http
                .request(method.clone(), url)
                .header("authorization", format!("Bot {}", self.token))
                .send()
                .await?;
            let status = res.status();
            if status.is_success() {
                return Ok(res);
            }
            let wait = match status {
                StatusCode::TOO_MANY_REQUESTS => res
                    .json::<Wait>()
                    .await
                    .map_or(1.0, |w| w.retry_after)
                    .max(0.0),
                s if s.is_server_error() => f64::from(attempt),
                _ => f64::INFINITY,
            };
            if attempt >= ATTEMPTS || wait > LONGEST_WAIT {
                return Err(RoleError::Answer {
                    status,
                    hint: hint(status),
                });
            }
            attempt += 1;
            tokio::time::sleep(Duration::from_secs_f64(wait)).await;
        }
    }
}

fn hint(status: StatusCode) -> &'static str {
    match status {
        StatusCode::UNAUTHORIZED => "the bot token is wrong or was reset",
        StatusCode::FORBIDDEN => {
            "the bot needs Manage Roles, the Server Members intent and a role above the subscriber role"
        }
        StatusCode::NOT_FOUND => "the bot isn't in that server, or an ID is wrong",
        _ => "tried again later",
    }
}

/// Keeps the role right until `stop`. A failed round is logged and followed by a full check.
pub async fn run(role: DiscordRole, db: sqlx::PgPool, mut stop: watch::Receiver<bool>) {
    let mut last: Option<(BTreeSet<String>, Instant)> = None;
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // After a failure, the next full check waits longer each time, up to an hour.
    let mut pause = TICK;
    let mut not_before = Instant::now();
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            _ = tick.tick() => {}
        }
        if Instant::now() < not_before {
            continue;
        }
        let round = async {
            let mut conn = db.acquire().await.map_err(|e| e.to_string())?;
            let wanted = subscriptions::discord_subscribers(&mut conn)
                .await
                .map_err(|e| e.to_string())?;
            drop(conn);
            let wanted: BTreeSet<String> = wanted.into_iter().collect();
            let (changes, checked) = match &last {
                Some((before, at)) if at.elapsed() < FULL_CHECK => {
                    (role.apply_changes(before, &wanted).await, *at)
                }
                _ => (role.check_all(&wanted).await, Instant::now()),
            };
            let changes = changes.map_err(|e| e.to_string())?;
            Ok::<_, String>((wanted, checked, changes))
        };
        let result = tokio::select! {
            _ = stop.changed() => return,
            r = round => r,
        };
        match result {
            Ok((wanted, checked, changes)) => {
                if changes != Changes::default() {
                    tracing::info!(
                        given = changes.given,
                        taken = changes.taken,
                        "Discord subscriber role updated"
                    );
                }
                last = Some((wanted, checked));
                pause = TICK;
            }
            Err(error) => {
                tracing::warn!(%error, "the Discord subscriber role couldn't be updated");
                last = None;
                not_before = Instant::now() + pause;
                pause = (pause * 2).min(FULL_CHECK);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(set: &[(&str, &str)]) -> Result<Option<DiscordRole>, RoleError> {
        DiscordRole::from_env(|name| {
            set.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn the_settings_come_all_together_or_not_at_all() {
        assert!(load(&[]).unwrap().is_none());
        assert!(
            load(&[("CYEX_TV_DISCORD_BOT_TOKEN", " ")])
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            load(&[("CYEX_TV_DISCORD_BOT_TOKEN", "x")]),
            Err(RoleError::Missing("CYEX_TV_DISCORD_GUILD_ID"))
        ));
        let all = |guild| {
            load(&[
                ("CYEX_TV_DISCORD_BOT_TOKEN", "hidden-value"),
                ("CYEX_TV_DISCORD_GUILD_ID", guild),
                ("CYEX_TV_DISCORD_SUBSCRIBER_ROLE_ID", "2"),
            ])
        };
        assert!(matches!(
            all("my server"),
            Err(RoleError::NotAnId("CYEX_TV_DISCORD_GUILD_ID"))
        ));
        let shown = format!("{:?}", all("1").unwrap().unwrap());
        assert!(!shown.contains("hidden-value"), "{shown}");
    }
}
