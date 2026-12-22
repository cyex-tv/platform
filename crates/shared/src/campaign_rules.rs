//! Campaign trigger rules (ADR 0060): JSON documents that say which event, under which
//! conditions, opens which campaign. Pure: the event catalog, checking a rule against it (every
//! problem with its path), the normalised form, and evaluating a rule against an event's payload.
//! Nothing here runs code: a condition is a field, an operator and a value.

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json, json};

use crate::campaigns::CampaignTrigger;

/// The schema version rules are written against.
pub const VERSION: u64 = 1;
/// The longest rule, in bytes of JSON.
pub const MAX_BYTES: usize = 16 * 1024;
/// Conditions in one rule, groups not counted.
pub const MAX_CONDITIONS: usize = 20;
/// How deep `any` and `all` groups nest (the top-level list is level 1).
pub const MAX_DEPTH: usize = 3;
/// Values in an `in` list.
pub const MAX_IN: usize = 50;
pub const NAME_MAX: usize = 80;
pub const ID_MAX: usize = 64;
const TEXT_MAX: usize = 100;
/// What a template puts where a campaign's id goes.
pub const CAMPAIGN_PLACEHOLDER: &str = "PASTE_CAMPAIGN_ID";

const KEYS: [&str; 10] = [
    "version",
    "id",
    "name",
    "event",
    "when",
    "gives",
    "once_per_account",
    "starts_at",
    "ends_at",
    "enabled",
];

// The catalog

/// A payload field's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// A whole number.
    Integer,
    /// True or false.
    Boolean,
    /// Text; some fields take only a fixed set of values.
    Text,
}

impl FieldKind {
    fn word(self) -> &'static str {
        match self {
            Self::Integer => "integer",
            Self::Boolean => "boolean",
            Self::Text => "text",
        }
    }

    /// The operators a field of this type takes.
    pub fn ops(self) -> &'static [Op] {
        match self {
            Self::Integer => &[Op::Eq, Op::Ne, Op::Gt, Op::Gte, Op::Lt, Op::Lte, Op::In],
            Self::Boolean => &[Op::Eq, Op::Ne],
            Self::Text => &[Op::Eq, Op::Ne, Op::In, Op::Contains],
        }
    }
}

/// One payload field of an event.
#[derive(Clone, Copy, Debug)]
pub struct FieldSpec {
    pub name: &'static str,
    pub kind: FieldKind,
    pub description: &'static str,
    /// The only values a text field takes; empty: any.
    pub values: &'static [&'static str],
}

/// An event rules can listen to.
#[derive(Clone, Copy, Debug)]
pub struct EventSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub fields: &'static [FieldSpec],
}

impl EventSpec {
    pub fn field(&self, name: &str) -> Option<&'static FieldSpec> {
        self.fields.iter().find(|f| f.name == name)
    }
}

const fn field(
    name: &'static str,
    kind: FieldKind,
    description: &'static str,
    values: &'static [&'static str],
) -> FieldSpec {
    FieldSpec {
        name,
        kind,
        description,
        values,
    }
}

const AGE: FieldSpec = field(
    "account_age_days",
    FieldKind::Integer,
    "Whole days since the account was made.",
    &[],
);
const PLATFORMS: &[&str] = &["twitch", "kick"];

pub const EMOTES_IMPORTED: &str = "emotes.imported";
pub const EMOTES_UPLOADED: &str = "emotes.uploaded";
pub const ACCOUNT_CREATED: &str = "account.created";
pub const ACCOUNT_LINKED: &str = "account.linked";
pub const DECK_SIGNED_IN: &str = "app.deck_signed_in";

/// Every event a rule can name, in the order the catalog lists them.
pub const EVENTS: &[EventSpec] = &[
    EventSpec {
        name: EMOTES_IMPORTED,
        description: "One emote of an import of the account's own came in from 7TV, BTTV or FFZ.",
        fields: &[
            field(
                "provider",
                FieldKind::Text,
                "Where it came from.",
                &["7tv", "bttv", "ffz"],
            ),
            field(
                "imported_total",
                FieldKind::Integer,
                "The account's imported emotes so far, this one included (all imports).",
                &[],
            ),
            field(
                "imported_this_run",
                FieldKind::Integer,
                "Emotes this import brought in so far, this one included.",
                &[],
            ),
            field(
                "animated",
                FieldKind::Boolean,
                "The emote is animated.",
                &[],
            ),
            AGE,
        ],
    },
    EventSpec {
        name: EMOTES_UPLOADED,
        description: "An emote was uploaded to the account, by itself or by an editor.",
        fields: &[
            field(
                "uploads_total",
                FieldKind::Integer,
                "Emotes ever uploaded to the account (not imported), deleted ones and this one included.",
                &[],
            ),
            field(
                "animated",
                FieldKind::Boolean,
                "The emote is animated.",
                &[],
            ),
            field(
                "by_editor",
                FieldKind::Boolean,
                "An editor uploaded it for the account.",
                &[],
            ),
            AGE,
        ],
    },
    EventSpec {
        name: ACCOUNT_CREATED,
        description: "A first sign-in made the account.",
        fields: &[field(
            "platform",
            FieldKind::Text,
            "The platform it signed in with.",
            PLATFORMS,
        )],
    },
    EventSpec {
        name: ACCOUNT_LINKED,
        description: "Another platform's identity was linked to the account.",
        fields: &[
            field(
                "platform",
                FieldKind::Text,
                "The platform linked.",
                PLATFORMS,
            ),
            field(
                "identities_total",
                FieldKind::Integer,
                "Identities the account has now, this one included.",
                &[],
            ),
            field(
                "first_link",
                FieldKind::Boolean,
                "This login was never connected to cyex.tv before, on any account (ADR 0082).",
                &[],
            ),
            field(
                "moved_identities",
                FieldKind::Integer,
                "Logins of the account first connected to another account: moved over, or the account was deleted and made again.",
                &[],
            ),
            AGE,
        ],
    },
    EventSpec {
        name: DECK_SIGNED_IN,
        description: "The account signed in from cyex deck for the first time (once per account).",
        fields: &[AGE],
    },
];

pub fn event(name: &str) -> Option<&'static EventSpec> {
    EVENTS.iter().find(|e| e.name == name)
}

/// A starting point for a rule on `event`: one sample condition, giving the campaign
/// [`CAMPAIGN_PLACEHOLDER`] stands for. Off until switched on.
pub fn template(event: &EventSpec) -> String {
    let when: Vec<Json> = event
        .fields
        .first()
        .map(|f| match f.kind {
            FieldKind::Integer => json!({ "field": f.name, "op": "gte", "value": 1 }),
            FieldKind::Boolean => json!({ "field": f.name, "op": "eq", "value": true }),
            FieldKind::Text => json!({
                "field": f.name,
                "op": "eq",
                "value": f.values.first().copied().unwrap_or(""),
            }),
        })
        .into_iter()
        .collect();
    let mut doc = Map::new();
    doc.insert("version".into(), json!(VERSION));
    doc.insert("name".into(), json!("New trigger"));
    doc.insert("event".into(), json!(event.name));
    doc.insert("when".into(), Json::Array(when));
    doc.insert("gives".into(), json!({ "campaign": CAMPAIGN_PLACEHOLDER }));
    doc.insert("once_per_account".into(), json!(true));
    doc.insert("starts_at".into(), Json::Null);
    doc.insert("ends_at".into(), Json::Null);
    doc.insert("enabled".into(), json!(false));
    pretty(&Json::Object(doc))
}

/// Two-space indented JSON.
pub fn pretty(doc: &Json) -> String {
    serde_json::to_string_pretty(doc).unwrap_or_else(|_| doc.to_string())
}

// A rule

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    In,
    Contains,
}

impl Op {
    pub const ALL: [Op; 8] = [
        Op::Eq,
        Op::Ne,
        Op::Gt,
        Op::Gte,
        Op::Lt,
        Op::Lte,
        Op::In,
        Op::Contains,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Ne => "ne",
            Self::Gt => "gt",
            Self::Gte => "gte",
            Self::Lt => "lt",
            Self::Lte => "lte",
            Self::In => "in",
            Self::Contains => "contains",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.as_str() == raw)
    }
}

/// A value of a payload field, or of a condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Bool(bool),
    Text(String),
}

impl Value {
    fn json(&self) -> Json {
        match self {
            Self::Int(n) => json!(n),
            Self::Bool(b) => json!(b),
            Self::Text(t) => json!(t),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    Test {
        field: String,
        op: Op,
        /// One value; a list for `in`.
        values: Vec<Value>,
    },
    All(Vec<Condition>),
    Any(Vec<Condition>),
}

/// What a rule opens when it fires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gives {
    /// That campaign's offer (its id).
    Campaign(String),
    /// Every campaign with this trigger.
    CampaignsWithTrigger(CampaignTrigger),
}

/// A checked rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub id: Option<String>,
    pub name: String,
    pub event: &'static EventSpec,
    pub when: Vec<Condition>,
    pub gives: Gives,
    pub once_per_account: bool,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub enabled: bool,
}

impl PartialEq for EventSpec {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}
impl Eq for EventSpec {}

/// One problem with a rule: where (`when[0].op`; empty for the whole document) and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct RuleProblem {
    pub path: String,
    pub message: String,
}

fn stamp(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

impl Rule {
    /// Whether the rule takes events at `now`: on, and inside its window.
    pub fn live_at(&self, now: DateTime<Utc>) -> bool {
        self.enabled
            && self.starts_at.is_none_or(|s| s <= now)
            && self.ends_at.is_none_or(|e| e > now)
    }

    /// Whether every condition holds for `payload`.
    pub fn matches(&self, payload: &Payload) -> bool {
        self.when.iter().all(|c| c.holds(payload))
    }

    /// The normalised document: every key, in the schema's order.
    pub fn to_json(&self) -> Json {
        let mut doc = Map::new();
        doc.insert("version".into(), json!(VERSION));
        if let Some(id) = &self.id {
            doc.insert("id".into(), json!(id));
        }
        doc.insert("name".into(), json!(self.name));
        doc.insert("event".into(), json!(self.event.name));
        doc.insert(
            "when".into(),
            Json::Array(self.when.iter().map(Condition::to_json).collect()),
        );
        doc.insert(
            "gives".into(),
            match &self.gives {
                Gives::Campaign(id) => json!({ "campaign": id }),
                Gives::CampaignsWithTrigger(t) => json!({ "campaigns_with_trigger": t.as_str() }),
            },
        );
        doc.insert("once_per_account".into(), json!(self.once_per_account));
        doc.insert(
            "starts_at".into(),
            self.starts_at.map_or(Json::Null, |t| json!(stamp(t))),
        );
        doc.insert(
            "ends_at".into(),
            self.ends_at.map_or(Json::Null, |t| json!(stamp(t))),
        );
        doc.insert("enabled".into(), json!(self.enabled));
        Json::Object(doc)
    }
}

impl Condition {
    fn holds(&self, payload: &Payload) -> bool {
        match self {
            Self::All(list) => list.iter().all(|c| c.holds(payload)),
            Self::Any(list) => list.iter().any(|c| c.holds(payload)),
            Self::Test { field, op, values } => {
                let Some(have) = payload.get(field) else {
                    return false;
                };
                let want = values.first();
                match (op, have, want) {
                    (Op::In, _, _) => values.contains(have),
                    (Op::Eq, h, Some(w)) => h == w,
                    (Op::Ne, h, Some(w)) => h != w,
                    (Op::Gt, Value::Int(h), Some(Value::Int(w))) => h > w,
                    (Op::Gte, Value::Int(h), Some(Value::Int(w))) => h >= w,
                    (Op::Lt, Value::Int(h), Some(Value::Int(w))) => h < w,
                    (Op::Lte, Value::Int(h), Some(Value::Int(w))) => h <= w,
                    (Op::Contains, Value::Text(h), Some(Value::Text(w))) => h.contains(w.as_str()),
                    _ => false,
                }
            }
        }
    }

    fn to_json(&self) -> Json {
        match self {
            Self::All(list) => json!({ "all": list.iter().map(Self::to_json).collect::<Vec<_>>() }),
            Self::Any(list) => json!({ "any": list.iter().map(Self::to_json).collect::<Vec<_>>() }),
            Self::Test { field, op, values } => {
                let value = if *op == Op::In {
                    Json::Array(values.iter().map(Value::json).collect())
                } else {
                    values.first().map_or(Json::Null, Value::json)
                };
                json!({ "field": field, "op": op.as_str(), "value": value })
            }
        }
    }
}

/// An event's payload: its fields by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Payload(Vec<(&'static str, Value)>);

impl Payload {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn int(mut self, name: &'static str, n: i64) -> Self {
        self.0.push((name, Value::Int(n)));
        self
    }

    pub fn bool(mut self, name: &'static str, b: bool) -> Self {
        self.0.push((name, Value::Bool(b)));
        self
    }

    pub fn text(mut self, name: &'static str, t: &str) -> Self {
        self.0.push((name, Value::Text(t.to_owned())));
        self
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    /// As JSON, for the fire's record.
    pub fn to_json(&self) -> Json {
        Json::Object(
            self.0
                .iter()
                .map(|(n, v)| ((*n).to_owned(), v.json()))
                .collect(),
        )
    }
}

// Checking

struct Check {
    problems: Vec<RuleProblem>,
    conditions: usize,
}

impl Check {
    fn problem(&mut self, path: &str, message: impl Into<String>) {
        self.problems.push(RuleProblem {
            path: path.to_owned(),
            message: message.into(),
        });
    }
}

fn kind_of(v: &Json) -> &'static str {
    match v {
        Json::Null => "null",
        Json::Bool(_) => "true or false",
        Json::Number(n) if n.is_i64() || n.is_u64() => "a whole number",
        Json::Number(_) => "a number with a fraction",
        Json::String(_) => "text",
        Json::Array(_) => "a list",
        Json::Object(_) => "an object",
    }
}

fn join(base: &str, key: &str) -> String {
    if base.is_empty() {
        key.to_owned()
    } else {
        format!("{base}.{key}")
    }
}

/// Whether `id` is a rule id: 1 to 64 of `a-z`, `0-9` and `-`, starting with a letter or digit.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ID_MAX
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

/// Whether `id` reads as a campaign id (26 letters and digits, as a ULID is; whether it names a
/// campaign is the API's to say).
fn ulid_like(id: &str) -> bool {
    id.len() == 26 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn time(c: &mut Check, path: &str, v: Option<&Json>) -> Option<DateTime<Utc>> {
    match v {
        None | Some(Json::Null) => None,
        Some(Json::String(s)) => match DateTime::parse_from_rfc3339(s.trim()) {
            Ok(t) => Some(t.with_timezone(&Utc)),
            Err(_) => {
                c.problem(path, "Times are RFC 3339, like \"2027-02-01T00:00:00Z\".");
                None
            }
        },
        Some(other) => {
            c.problem(
                path,
                format!("Expected an RFC 3339 time or null, got {}.", kind_of(other)),
            );
            None
        }
    }
}

fn flag(c: &mut Check, path: &str, v: Option<&Json>, default: bool) -> bool {
    match v {
        None => default,
        Some(Json::Bool(b)) => *b,
        Some(other) => {
            c.problem(
                path,
                format!("Expected true or false, got {}.", kind_of(other)),
            );
            default
        }
    }
}

fn value_of(c: &mut Check, path: &str, spec: &FieldSpec, v: &Json) -> Option<Value> {
    let got = match (spec.kind, v) {
        (FieldKind::Integer, Json::Number(n)) if n.as_i64().is_some() => n.as_i64().map(Value::Int),
        (FieldKind::Boolean, Json::Bool(b)) => Some(Value::Bool(*b)),
        (FieldKind::Text, Json::String(s)) => {
            if s.chars().count() > TEXT_MAX || crate::text::has_unsafe(s, false) {
                c.problem(
                    path,
                    format!("Text values take up to {TEXT_MAX} characters, without hidden ones."),
                );
                return None;
            }
            Some(Value::Text(s.clone()))
        }
        _ => None,
    };
    if got.is_none() {
        let want = match spec.kind {
            FieldKind::Integer => "a whole number",
            FieldKind::Boolean => "true or false",
            FieldKind::Text => "text",
        };
        c.problem(
            path,
            format!(
                "\"{}\" is {}: expected {want}, got {}.",
                spec.name,
                spec.kind.word(),
                kind_of(v)
            ),
        );
    }
    got
}

fn condition(
    c: &mut Check,
    path: &str,
    v: &Json,
    event: Option<&EventSpec>,
    depth: usize,
) -> Option<Condition> {
    let Json::Object(obj) = v else {
        c.problem(
            path,
            format!(
                "A condition is an object with field, op and value (or a group with any or all), got {}.",
                kind_of(v)
            ),
        );
        return None;
    };
    for group in ["any", "all"] {
        if let Some(inner) = obj.get(group) {
            if obj.len() != 1 {
                c.problem(path, format!("A group has only the key \"{group}\"."));
                return None;
            }
            if depth >= MAX_DEPTH {
                c.problem(
                    path,
                    format!("Groups nest at most {MAX_DEPTH} levels deep."),
                );
                return None;
            }
            let inner_path = join(path, group);
            let list = conditions(c, &inner_path, inner, event, depth + 1)?;
            if list.is_empty() {
                c.problem(&inner_path, "A group needs at least one condition.");
                return None;
            }
            return Some(if group == "any" {
                Condition::Any(list)
            } else {
                Condition::All(list)
            });
        }
    }
    let mut ok = true;
    for key in obj.keys() {
        if !["field", "op", "value"].contains(&key.as_str()) {
            c.problem(
                &join(path, key),
                "Unknown key: a condition has field, op and value.",
            );
            ok = false;
        }
    }
    c.conditions += 1;
    let field_path = join(path, "field");
    let spec = match obj.get("field") {
        Some(Json::String(name)) => match event {
            Some(e) => match e.field(name) {
                Some(f) => Some(f),
                None => {
                    let names: Vec<&str> = e.fields.iter().map(|f| f.name).collect();
                    c.problem(
                        &field_path,
                        format!(
                            "\"{name}\" isn't a field of {}; it has {}.",
                            e.name,
                            names.join(", ")
                        ),
                    );
                    None
                }
            },
            // The event is wrong already; its fields can't be checked.
            None => None,
        },
        Some(other) => {
            c.problem(
                &field_path,
                format!("Expected a field name, got {}.", kind_of(other)),
            );
            None
        }
        None => {
            c.problem(&field_path, "Missing.");
            None
        }
    };
    let op_path = join(path, "op");
    let op = match obj.get("op") {
        Some(Json::String(raw)) => match Op::parse(raw) {
            Some(op) => Some(op),
            None => {
                c.problem(
                    &op_path,
                    format!(
                        "Unknown operator \"{raw}\"; use one of {}.",
                        Op::ALL.map(Op::as_str).join(", ")
                    ),
                );
                None
            }
        },
        Some(other) => {
            c.problem(
                &op_path,
                format!("Expected an operator, got {}.", kind_of(other)),
            );
            None
        }
        None => {
            c.problem(&op_path, "Missing.");
            None
        }
    };
    if let (Some(spec), Some(op)) = (spec, op)
        && !spec.kind.ops().contains(&op)
    {
        c.problem(
            &op_path,
            format!(
                "\"{}\" doesn't apply to {} field \"{}\"; use {}.",
                op.as_str(),
                spec.kind.word(),
                spec.name,
                spec.kind
                    .ops()
                    .iter()
                    .map(|o| o.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
        ok = false;
    }
    let value_path = join(path, "value");
    let Some(raw) = obj.get("value") else {
        c.problem(&value_path, "Missing.");
        return None;
    };
    let (Some(spec), Some(op)) = (spec, op) else {
        return None;
    };
    let mut values = Vec::new();
    if op == Op::In {
        match raw {
            Json::Array(list) if !list.is_empty() && list.len() <= MAX_IN => {
                for (i, item) in list.iter().enumerate() {
                    values.extend(value_of(c, &format!("{value_path}[{i}]"), spec, item));
                }
                if values.len() != list.len() {
                    return None;
                }
            }
            Json::Array(_) => {
                c.problem(
                    &value_path,
                    format!("\"in\" takes a list of 1 to {MAX_IN} values."),
                );
                return None;
            }
            other => {
                c.problem(
                    &value_path,
                    format!("\"in\" takes a list, got {}.", kind_of(other)),
                );
                return None;
            }
        }
    } else {
        values.push(value_of(c, &value_path, spec, raw)?);
    }
    if !spec.values.is_empty() && op != Op::Contains {
        for (i, v) in values.iter().enumerate() {
            if let Value::Text(t) = v
                && !spec.values.contains(&t.as_str())
            {
                let at = if op == Op::In {
                    format!("{value_path}[{i}]")
                } else {
                    value_path.clone()
                };
                c.problem(
                    &at,
                    format!(
                        "\"{}\" takes {}; got \"{t}\".",
                        spec.name,
                        spec.values.join(", ")
                    ),
                );
                ok = false;
            }
        }
    }
    ok.then(|| Condition::Test {
        field: spec.name.to_owned(),
        op,
        values,
    })
}

fn conditions(
    c: &mut Check,
    path: &str,
    v: &Json,
    event: Option<&EventSpec>,
    depth: usize,
) -> Option<Vec<Condition>> {
    let Json::Array(list) = v else {
        c.problem(
            path,
            format!("Expected a list of conditions, got {}.", kind_of(v)),
        );
        return None;
    };
    let mut out = Vec::new();
    let mut ok = true;
    for (i, item) in list.iter().enumerate() {
        match condition(c, &format!("{path}[{i}]"), item, event, depth) {
            Some(cond) => out.push(cond),
            None => ok = false,
        }
    }
    ok.then_some(out)
}

fn gives(c: &mut Check, v: Option<&Json>) -> Option<Gives> {
    let Some(v) = v else {
        c.problem("gives", "Missing: say what the rule opens.");
        return None;
    };
    let Json::Object(obj) = v else {
        c.problem(
            "gives",
            format!(
                "Expected an object with campaign or campaigns_with_trigger, got {}.",
                kind_of(v)
            ),
        );
        return None;
    };
    for key in obj.keys() {
        if key != "campaign" && key != "campaigns_with_trigger" {
            c.problem(
                &join("gives", key),
                "Unknown key: gives has campaign or campaigns_with_trigger.",
            );
        }
    }
    match (obj.get("campaign"), obj.get("campaigns_with_trigger")) {
        (Some(_), Some(_)) | (None, None) => {
            c.problem(
                "gives",
                "Give exactly one of campaign (a campaign's id) or campaigns_with_trigger.",
            );
            None
        }
        (Some(Json::String(id)), None) => {
            let id = id.trim().to_ascii_uppercase();
            if ulid_like(&id) {
                Some(Gives::Campaign(id))
            } else {
                c.problem(
                    "gives.campaign",
                    "Put a campaign's id here (26 characters; Copy ID on the campaign).",
                );
                None
            }
        }
        (None, Some(Json::String(t))) => match CampaignTrigger::parse(t) {
            Some(CampaignTrigger::EmoteImport) => {
                Some(Gives::CampaignsWithTrigger(CampaignTrigger::EmoteImport))
            }
            _ => {
                c.problem(
                    "gives.campaigns_with_trigger",
                    format!("Unknown campaign trigger \"{t}\"; use emote_import."),
                );
                None
            }
        },
        (Some(other), None) => {
            c.problem(
                "gives.campaign",
                format!("Expected a campaign's id, got {}.", kind_of(other)),
            );
            None
        }
        (None, Some(other)) => {
            c.problem(
                "gives.campaigns_with_trigger",
                format!("Expected a trigger name, got {}.", kind_of(other)),
            );
            None
        }
    }
}

/// Reads and checks a rule from its JSON text. Every problem found is returned, each with its
/// path.
pub fn parse(text: &str) -> Result<Rule, Vec<RuleProblem>> {
    if text.len() > MAX_BYTES {
        return Err(vec![RuleProblem {
            path: String::new(),
            message: format!("A rule is at most {} KB of JSON.", MAX_BYTES / 1024),
        }]);
    }
    let doc: Json = serde_json::from_str(text).map_err(|e| {
        vec![RuleProblem {
            path: String::new(),
            message: format!(
                "Not valid JSON: {} (line {}, column {}).",
                e.to_string()
                    .split(" at line")
                    .next()
                    .unwrap_or("unreadable"),
                e.line(),
                e.column()
            ),
        }]
    })?;
    check(&doc)
}

/// Checks a rule document. Every problem found is returned, each with its path.
pub fn check(doc: &Json) -> Result<Rule, Vec<RuleProblem>> {
    let mut c = Check {
        problems: Vec::new(),
        conditions: 0,
    };
    let Json::Object(obj) = doc else {
        return Err(vec![RuleProblem {
            path: String::new(),
            message: format!("A rule is a JSON object, got {}.", kind_of(doc)),
        }]);
    };
    for key in obj.keys() {
        if !KEYS.contains(&key.as_str()) {
            c.problem(key, format!("Unknown key; a rule has {}.", KEYS.join(", ")));
        }
    }
    match obj.get("version") {
        Some(Json::Number(n)) if n.as_u64() == Some(VERSION) => {}
        Some(other) => c.problem(
            "version",
            format!("Only version {VERSION} exists; got {other}."),
        ),
        None => c.problem("version", format!("Missing: write \"version\": {VERSION}.")),
    }
    let id = match obj.get("id") {
        None | Some(Json::Null) => None,
        Some(Json::String(s)) if valid_id(s) => Some(s.clone()),
        Some(Json::String(_)) => {
            c.problem(
                "id",
                format!("1 to {ID_MAX} of a-z, 0-9 and -, starting with a letter or digit."),
            );
            None
        }
        Some(other) => {
            c.problem("id", format!("Expected text, got {}.", kind_of(other)));
            None
        }
    };
    let name = match obj.get("name") {
        Some(Json::String(s))
            if !s.trim().is_empty()
                && s.trim().chars().count() <= NAME_MAX
                && !crate::text::has_unsafe(s.trim(), false) =>
        {
            Some(s.trim().to_owned())
        }
        Some(Json::String(_)) => {
            c.problem(
                "name",
                format!("1 to {NAME_MAX} characters, without hidden ones."),
            );
            None
        }
        Some(other) => {
            c.problem("name", format!("Expected text, got {}.", kind_of(other)));
            None
        }
        None => {
            c.problem("name", "Missing.");
            None
        }
    };
    let event = match obj.get("event") {
        Some(Json::String(s)) => match event(s) {
            Some(e) => Some(e),
            None => {
                c.problem(
                    "event",
                    format!(
                        "Unknown event \"{s}\"; use one of {}.",
                        EVENTS.iter().map(|e| e.name).collect::<Vec<_>>().join(", ")
                    ),
                );
                None
            }
        },
        Some(other) => {
            c.problem(
                "event",
                format!("Expected an event name, got {}.", kind_of(other)),
            );
            None
        }
        None => {
            c.problem("event", "Missing.");
            None
        }
    };
    let when = match obj.get("when") {
        None | Some(Json::Null) => Some(Vec::new()),
        Some(v) => conditions(&mut c, "when", v, event, 1),
    };
    if c.conditions > MAX_CONDITIONS {
        c.problem(
            "when",
            format!("At most {MAX_CONDITIONS} conditions in one rule."),
        );
    }
    let gives = gives(&mut c, obj.get("gives"));
    let once_per_account = flag(
        &mut c,
        "once_per_account",
        obj.get("once_per_account"),
        true,
    );
    let enabled = flag(&mut c, "enabled", obj.get("enabled"), false);
    let starts_at = time(&mut c, "starts_at", obj.get("starts_at"));
    let ends_at = time(&mut c, "ends_at", obj.get("ends_at"));
    if let (Some(s), Some(e)) = (starts_at, ends_at)
        && e <= s
    {
        c.problem("ends_at", "Pick an end after the start.");
    }
    match (name, event, when, gives) {
        (Some(name), Some(event), Some(when), Some(gives)) if c.problems.is_empty() => Ok(Rule {
            id,
            name,
            event,
            when,
            gives,
            once_per_account,
            starts_at,
            ends_at,
            enabled,
        }),
        _ => Err(c.problems),
    }
}

/// The problems as one message: `path: reason`, one per line.
pub fn summary(problems: &[RuleProblem]) -> String {
    problems
        .iter()
        .map(|p| {
            if p.path.is_empty() {
                p.message.clone()
            } else {
                format!("{}: {}", p.path, p.message)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// What the API shows

/// A trigger rule, as staff see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CampaignRule {
    pub id: String,
    pub name: String,
    pub event: String,
    pub enabled: bool,
    pub once_per_account: bool,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    /// The campaign it opens (`gives.campaign`).
    pub gives_campaign_id: Option<String>,
    /// The campaigns it opens by their trigger (`gives.campaigns_with_trigger`).
    pub gives_trigger: Option<CampaignTrigger>,
    /// The rule, normalised, as pretty JSON: what Edit and Copy JSON start from.
    pub json: String,
    /// Accounts it fired for.
    pub fired: u32,
    pub last_fired_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// A payload field in the catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CampaignRuleField {
    pub name: String,
    pub kind: FieldKind,
    pub description: String,
    /// The operators it takes.
    pub ops: Vec<String>,
    /// The only values it takes (text); empty: any.
    pub values: Vec<String>,
}

/// An event in the catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CampaignRuleEvent {
    pub name: String,
    pub description: String,
    pub fields: Vec<CampaignRuleField>,
    /// A rule to start from, as JSON; its campaign id is `PASTE_CAMPAIGN_ID`.
    pub template: String,
}

/// What rules can be written against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CampaignRuleCatalog {
    pub version: u32,
    pub events: Vec<CampaignRuleEvent>,
}

/// The catalog the API serves.
pub fn catalog() -> CampaignRuleCatalog {
    CampaignRuleCatalog {
        version: u32::try_from(VERSION).unwrap_or(1),
        events: EVENTS
            .iter()
            .map(|e| CampaignRuleEvent {
                name: e.name.to_owned(),
                description: e.description.to_owned(),
                fields: e
                    .fields
                    .iter()
                    .map(|f| CampaignRuleField {
                        name: f.name.to_owned(),
                        kind: f.kind,
                        description: f.description.to_owned(),
                        ops: f.kind.ops().iter().map(|o| o.as_str().to_owned()).collect(),
                        values: f.values.iter().map(|v| (*v).to_owned()).collect(),
                    })
                    .collect(),
                template: template(e),
            })
            .collect(),
    }
}

/// A dry run of a rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CampaignRuleCheck {
    /// No problems: it can be imported.
    pub ok: bool,
    pub problems: Vec<RuleProblem>,
    /// The rule normalised, when it reads.
    pub json: Option<String>,
    /// Things that don't stop the import (a campaign that doesn't exist yet, an id that
    /// replaces a rule).
    pub notes: Vec<String>,
}

#[cfg(test)]
mod tests;
