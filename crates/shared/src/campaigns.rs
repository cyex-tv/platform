//! Campaigns (ADR 0056, 0081): rewards for accounts that did something. Re-exported from `model`.

use serde::{Deserialize, Serialize};

/// What an account has to have done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum CampaignTrigger {
    /// Imported at least one of its own emotes from 7TV, BTTV or FFZ (the seeded rule
    /// `emote-import`, and any rule giving `campaigns_with_trigger: "emote_import"`; ADR 0060).
    EmoteImport,
    /// Only the trigger rules that name this campaign by id (ADR 0060).
    Rules,
    /// Has subscription time running, has paid or added a card at Polar, and doesn't renew at
    /// Stripe yet (ADR 0106). Always a trial that renews: its days come on top of the time the
    /// account has, and a subscription at Polar moves with it.
    ProviderMove,
}

impl CampaignTrigger {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EmoteImport => "emote_import",
            Self::Rules => "rules",
            Self::ProviderMove => "provider_move",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "emote_import" => Some(Self::EmoteImport),
            "rules" => Some(Self::Rules),
            "provider_move" => Some(Self::ProviderMove),
            _ => None,
        }
    }
}

/// What a campaign gives, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum CampaignReward {
    /// Free subscription days, given at once with no checkout and no card (ADR 0081): as soon as
    /// the campaign opens for the account, or when it claims an offer an earlier import opened.
    /// The days run out; nothing renews.
    SubscriptionDays,
    /// A free trial of the monthly subscription, through the payment provider's checkout (a
    /// card on file, nothing charged during the trial). Renews after it when `auto_renew` is on.
    /// The provider's own trial rules apply.
    SubscriptionTrial,
}

impl CampaignReward {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SubscriptionDays => "subscription_days",
            Self::SubscriptionTrial => "subscription_trial",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "subscription_days" => Some(Self::SubscriptionDays),
            "subscription_trial" => Some(Self::SubscriptionTrial),
            _ => None,
        }
    }
}

/// How often an account can claim a campaign (ADR 0086).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum CampaignRepeat {
    /// Once per account.
    #[default]
    Once,
    /// Once per trigger occurrence a rule fired with: for `account.linked`, once per platform
    /// linked. A rule campaign (`RULES`) only; other triggers claim once.
    PerTrigger,
}

impl CampaignRepeat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::PerTrigger => "per_trigger",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "once" => Some(Self::Once),
            "per_trigger" => Some(Self::PerTrigger),
            _ => None,
        }
    }
}

/// A campaign, as staff see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Campaign {
    pub id: String,
    /// Staff's name for it.
    pub name: String,
    /// The headline eligible people see.
    pub title: String,
    /// The line under it; null: the site's own.
    pub body: Option<String>,
    pub trigger: CampaignTrigger,
    pub reward: CampaignReward,
    /// The days given, or the free trial's length.
    pub trial_days: u32,
    /// A trial with a card (`SUBSCRIPTION_TRIAL`): whether the subscription renews after the trial.
    /// Off: it ends with the trial unless the person turns renewal on. Days never renew.
    pub auto_renew: bool,
    /// How often an account can claim it (ADR 0086).
    pub repeat: CampaignRepeat,
    /// Switched on by staff.
    pub enabled: bool,
    pub starts_at: String,
    /// Null: no end.
    pub ends_at: Option<String>,
    pub note: Option<String>,
    /// On and inside its window now.
    pub active: bool,
    /// Accounts that did the trigger (whether they may claim or not).
    pub triggered: u32,
    /// Claims that started a checkout, or were given its days (one per platform for a campaign
    /// claimed per platform).
    pub started: u32,
    /// Claims given its days, or whose trial started.
    pub claimed: u32,
    pub created_at: String,
    pub updated_at: String,
}

/// A campaign to create or change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct CampaignInput {
    /// 1 to 80 characters.
    pub name: String,
    /// 1 to 80 characters.
    pub title: String,
    /// Up to 300 characters; blank: the site's own line.
    #[serde(default)]
    pub body: Option<String>,
    pub trigger: CampaignTrigger,
    /// Default `SUBSCRIPTION_DAYS`: the days are given at once, with no card.
    #[serde(default)]
    pub reward: Option<CampaignReward>,
    /// 1 to 1000 days; a trial with a card (`SUBSCRIPTION_TRIAL`) takes at most 730.
    pub trial_days: u32,
    /// A trial with a card only; default false: the trial ends without renewing unless the person turns
    /// renewal on.
    #[serde(default)]
    pub auto_renew: Option<bool>,
    /// Default false.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// RFC 3339; left out: now.
    #[serde(default)]
    pub starts_at: Option<String>,
    /// RFC 3339, after the start; left out: no end.
    #[serde(default)]
    pub ends_at: Option<String>,
    /// Up to 200 characters.
    #[serde(default)]
    pub note: Option<String>,
    /// Default `ONCE`. `PER_TRIGGER` takes a `RULES` campaign only (ADR 0086).
    #[serde(default)]
    pub repeat: Option<CampaignRepeat>,
}

/// Where the signed-in account stands with a campaign.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum CampaignOfferState {
    /// May claim it.
    Eligible,
    /// Started a trial's checkout and hasn't finished it: `claimCampaignOffer` resumes or
    /// restarts it.
    Pending,
    /// The days were given, or the trial started.
    Claimed,
    /// Did the trigger but can't claim it (`reason` says why).
    NotEligible,
}

/// What `claimCampaignOffer` did: the offer as it now is, and for a trial with a card the checkout
/// to open (Stripe's as a page; the trial starts when the provider's webhook says so; `offer` reads `PENDING` until then).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CampaignClaim {
    pub offer: CampaignOffer,
    /// Null for days: they were given already (`offer` reads `CLAIMED`).
    pub checkout: Option<crate::model::SubscriptionCheckout>,
}

/// A campaign the signed-in account did the trigger of, while it runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CampaignOffer {
    pub campaign_id: String,
    pub title: String,
    pub body: Option<String>,
    pub trigger: CampaignTrigger,
    pub reward: CampaignReward,
    pub trial_days: u32,
    pub auto_renew: bool,
    /// When the offer ends; null: no end.
    pub ends_at: Option<String>,
    pub state: CampaignOfferState,
    /// The account put the pop-up away; the offer stays on the subscription page.
    pub dismissed: bool,
    /// Why it can't be claimed (`NOT_ELIGIBLE`).
    pub reason: Option<String>,
    /// When it was claimed (`CLAIMED`): the site thanks for days given while it wasn't open, such
    /// as during a sign-in that linked another platform (ADR 0082).
    #[serde(default)]
    pub claimed_at: Option<String>,
    /// A trial still to claim while the account has subscription time running: when the trial
    /// would start, after that time ends (ADR 0085). Null: it starts when claimed.
    #[serde(default)]
    pub trial_starts_at: Option<String>,
    /// Claiming moves the account's subscription to the provider that sells now (ADR 0106),
    /// instead of starting a new one.
    #[serde(default)]
    pub moves: bool,
    /// A trial still to claim: when the first payment would be, if claimed now.
    #[serde(default)]
    pub first_payment_at: Option<String>,
}
