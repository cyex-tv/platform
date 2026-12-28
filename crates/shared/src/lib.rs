//! What every cyex.tv service shares: config, errors, logging, shutdown, permission names and the
//! public API types.

pub mod avatars;
pub mod bug_reports;
pub mod campaign_rules;
pub mod campaigns;
pub mod config;
pub mod cosmetics;
pub mod deck_badges;
pub mod developers;
pub mod emote_slots;
pub mod error;
pub mod error_codes;
pub mod events;
pub mod limit_errors;
pub mod logging;
pub mod metrics;
pub mod model;
pub mod modifiers;
pub mod name_rules;
pub mod offline_screens;
pub mod permissions;
pub mod public_limits;
pub mod ratelimit;
pub mod review_hints;
pub mod seasonal;
pub mod shop;
pub mod shutdown;
pub mod site;
#[cfg(feature = "sqlx")]
mod sql;
pub mod standing;
pub mod stats;
pub mod text;
pub mod upload;
pub mod webhooks;
