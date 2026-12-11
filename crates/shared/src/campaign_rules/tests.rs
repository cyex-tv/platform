use super::*;

const SEEDED: &str = r#"{
  "version": 1,
  "id": "emote-import",
  "name": "Imported emotes",
  "event": "emotes.imported",
  "when": [{ "field": "imported_total", "op": "gte", "value": 1 }],
  "gives": { "campaigns_with_trigger": "emote_import" },
  "once_per_account": true,
  "starts_at": null,
  "ends_at": null,
  "enabled": true
}"#;

fn paths(text: &str) -> Vec<String> {
    parse(text)
        .unwrap_err()
        .into_iter()
        .map(|p| p.path)
        .collect()
}

fn with(edit: impl FnOnce(&mut Map<String, Json>)) -> String {
    let mut doc: Json = serde_json::from_str(SEEDED).unwrap();
    edit(doc.as_object_mut().unwrap());
    doc.to_string()
}

fn imported(total: i64, provider: &str) -> Payload {
    Payload::new()
        .text("provider", provider)
        .int("imported_total", total)
        .int("imported_this_run", 1)
        .bool("animated", false)
        .int("account_age_days", 3)
}

#[test]
fn the_seeded_rule_reads_and_round_trips() {
    let rule = parse(SEEDED).unwrap();
    assert_eq!(rule.id.as_deref(), Some("emote-import"));
    assert_eq!(rule.event.name, EMOTES_IMPORTED);
    assert_eq!(
        rule.gives,
        Gives::CampaignsWithTrigger(CampaignTrigger::EmoteImport)
    );
    assert!(rule.once_per_account && rule.enabled);
    let again = check(&rule.to_json()).unwrap();
    assert_eq!(again, rule, "the normalised form reads back the same");
    let want: Json = serde_json::from_str(SEEDED).unwrap();
    assert_eq!(rule.to_json(), want);
}

#[test]
fn defaults_fill_in_and_times_normalise() {
    let rule = parse(
        r#"{"version":1,"name":" First upload ","event":"emotes.uploaded",
            "gives":{"campaign":"01jd8xcampaign000000000001"},
            "starts_at":"2027-01-01T01:00:00+01:00"}"#,
    )
    .unwrap();
    assert_eq!(rule.name, "First upload");
    assert!(rule.when.is_empty());
    assert!(rule.once_per_account, "once per account unless said");
    assert!(!rule.enabled, "off unless said");
    assert_eq!(
        rule.gives,
        Gives::Campaign("01JD8XCAMPAIGN000000000001".into())
    );
    assert_eq!(rule.to_json()["starts_at"], json!("2027-01-01T00:00:00Z"));
    assert!(rule.to_json().get("id").is_none(), "no id until saved");
}

#[test]
fn every_template_names_its_placeholder_and_reads_once_filled_in() {
    for e in EVENTS {
        let t = template(e).replace(CAMPAIGN_PLACEHOLDER, "01JD8XCAMPAIGN000000000001");
        let rule = parse(&t).unwrap_or_else(|p| panic!("{}: {p:?}", e.name));
        assert_eq!(rule.event.name, e.name);
        assert!(!rule.enabled);
        assert_eq!(paths(&template(e)), ["gives.campaign"]);
    }
    assert_eq!(catalog().events.len(), EVENTS.len());
}

#[test]
fn bad_documents_are_refused_whole() {
    assert_eq!(paths("{"), [""]);
    assert_eq!(paths("[]"), [""]);
    assert_eq!(paths(&" ".repeat(MAX_BYTES + 1)), [""]);
    let p = parse("{").unwrap_err();
    assert!(p[0].message.starts_with("Not valid JSON"), "{p:?}");
}

#[test]
fn unknown_keys_events_fields_and_ops_are_refused_with_their_path() {
    assert_eq!(
        paths(&with(|d| {
            d.insert("priority".into(), json!(1));
        })),
        ["priority"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("event".into(), json!("emotes.deleted"));
        })),
        ["event"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert(
                "when".into(),
                json!([{ "field": "karma", "op": "gte", "value": 1 }]),
            );
        })),
        ["when[0].field"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert(
                "when".into(),
                json!([{ "field": "imported_total", "op": "between", "value": 1 }]),
            );
        })),
        ["when[0].op"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert(
                "when".into(),
                json!([{ "field": "imported_total", "op": "gte", "value": 1, "note": "x" }]),
            );
        })),
        ["when[0].note"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("gives".into(), json!({ "badge": "x" }));
        })),
        ["gives.badge", "gives"]
    );
}

#[test]
fn type_mismatches_are_refused() {
    let one = |cond: Json| {
        paths(&with(|d| {
            d.insert("when".into(), json!([cond]));
        }))
    };
    assert_eq!(
        one(json!({ "field": "imported_total", "op": "gte", "value": "1" })),
        ["when[0].value"]
    );
    assert_eq!(
        one(json!({ "field": "imported_total", "op": "gte", "value": 1.5 })),
        ["when[0].value"]
    );
    assert_eq!(
        one(json!({ "field": "animated", "op": "gte", "value": true })),
        ["when[0].op"]
    );
    assert_eq!(
        one(json!({ "field": "provider", "op": "eq", "value": "7TV" })),
        ["when[0].value"],
        "fixed values are exact"
    );
    assert_eq!(
        one(json!({ "field": "provider", "op": "in", "value": ["7tv", 2] })),
        ["when[0].value[1]"]
    );
    assert_eq!(
        one(json!({ "field": "provider", "op": "in", "value": [] })),
        ["when[0].value"]
    );
    assert_eq!(
        one(json!({ "field": "provider", "op": "in", "value": "7tv" })),
        ["when[0].value"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("enabled".into(), json!("yes"));
        })),
        ["enabled"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("version".into(), json!(2));
        })),
        ["version"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.remove("version");
        })),
        ["version"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("name".into(), json!(""));
        })),
        ["name"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("id".into(), json!("Has Space"));
        })),
        ["id"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("gives".into(), json!({ "campaign": "nope" }));
        })),
        ["gives.campaign"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("gives".into(), json!({ "campaigns_with_trigger": "rules" }));
        })),
        ["gives.campaigns_with_trigger"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("starts_at".into(), json!("2027-02-01T00:00:00Z"));
            d.insert("ends_at".into(), json!("2027-01-01T00:00:00Z"));
        })),
        ["ends_at"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("ends_at".into(), json!("tomorrow"));
        })),
        ["ends_at"]
    );
}

#[test]
fn every_problem_is_listed_not_only_the_first() {
    let p = paths(r#"{"version":1,"event":"nope","gives":{},"extra":true}"#);
    assert_eq!(p, ["extra", "name", "event", "gives"]);
}

#[test]
fn groups_nest_a_little_and_count_their_conditions() {
    let deep = json!([{ "any": [{ "all": [{ "any": [
        { "field": "animated", "op": "eq", "value": true }
    ] }] }] }]);
    assert_eq!(
        paths(&with(|d| {
            d.insert("when".into(), deep);
        })),
        ["when[0].any[0].all[0]"]
    );
    let many: Vec<Json> = (0..=MAX_CONDITIONS)
        .map(|i| json!({ "field": "imported_total", "op": "gte", "value": i }))
        .collect();
    assert_eq!(
        paths(&with(|d| {
            d.insert("when".into(), Json::Array(many));
        })),
        ["when"]
    );
    assert_eq!(
        paths(&with(|d| {
            d.insert("when".into(), json!([{ "any": [] }]));
        })),
        ["when[0].any"]
    );
}

#[test]
fn conditions_are_evaluated() {
    let rule = |when: Json| {
        check(
            &serde_json::from_str::<Json>(&with(|d| {
                d.insert("when".into(), when);
            }))
            .unwrap(),
        )
        .unwrap()
    };
    let seeded = parse(SEEDED).unwrap();
    assert!(seeded.matches(&imported(1, "7tv")));
    assert!(!seeded.matches(&imported(0, "7tv")));

    let r = rule(json!([
        { "field": "provider", "op": "in", "value": ["bttv", "ffz"] },
        { "any": [
            { "field": "imported_total", "op": "gt", "value": 9 },
            { "field": "account_age_days", "op": "lte", "value": 3 }
        ] }
    ]));
    assert!(r.matches(&imported(1, "ffz")), "young account");
    assert!(!r.matches(&imported(50, "7tv")), "wrong provider");
    let older = Payload::new()
        .text("provider", "bttv")
        .int("imported_total", 5)
        .int("account_age_days", 4);
    assert!(!r.matches(&older), "neither branch of any holds");
    let ne = rule(json!([{ "field": "provider", "op": "ne", "value": "7tv" }]));
    assert!(ne.matches(&imported(1, "bttv")));
    assert!(!ne.matches(&imported(1, "7tv")));
    let contains = rule(json!([{ "field": "provider", "op": "contains", "value": "tv" }]));
    assert!(contains.matches(&imported(1, "7tv")));
    assert!(!contains.matches(&imported(1, "ffz")));
    assert!(
        !seeded.matches(&Payload::new()),
        "a missing field never holds"
    );
}

#[test]
fn a_rule_takes_events_only_while_on_and_inside_its_window() {
    let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
    let mut rule = parse(SEEDED).unwrap();
    assert!(rule.live_at(at("2030-01-01T00:00:00Z")));
    rule.starts_at = Some(at("2027-01-01T00:00:00Z"));
    rule.ends_at = Some(at("2027-02-01T00:00:00Z"));
    assert!(rule.live_at(at("2027-01-15T00:00:00Z")));
    assert!(!rule.live_at(at("2026-12-31T23:59:59Z")));
    assert!(!rule.live_at(at("2027-02-01T00:00:00Z")));
    rule.enabled = false;
    assert!(!rule.live_at(at("2027-01-15T00:00:00Z")));
}

#[test]
fn problems_read_as_one_message() {
    let p = parse(r#"{"version":1}"#).unwrap_err();
    let s = summary(&p);
    assert!(s.starts_with("name: Missing."), "{s}");
    assert_eq!(s.lines().count(), p.len());
}

#[test]
fn the_documented_template_and_examples_are_valid_rules() {
    let docs = [
        (
            "template.json",
            include_str!("../../../../docs/campaign-rules/template.json"),
        ),
        (
            "emotes-imported.json",
            include_str!("../../../../docs/campaign-rules/examples/emotes-imported.json"),
        ),
        (
            "emotes-uploaded.json",
            include_str!("../../../../docs/campaign-rules/examples/emotes-uploaded.json"),
        ),
        (
            "account-created.json",
            include_str!("../../../../docs/campaign-rules/examples/account-created.json"),
        ),
        (
            "account-linked.json",
            include_str!("../../../../docs/campaign-rules/examples/account-linked.json"),
        ),
        (
            "app-deck-signed-in.json",
            include_str!("../../../../docs/campaign-rules/examples/app-deck-signed-in.json"),
        ),
    ];
    let mut events = Vec::new();
    for (name, text) in docs {
        let rule = parse(text).unwrap_or_else(|p| panic!("{name}: {}", summary(&p)));
        events.push(rule.event.name);
    }
    // The template is the seeded rule, and every event in the catalog has an example.
    assert_eq!(
        parse(docs[0].1).unwrap().to_json(),
        parse(SEEDED).unwrap().to_json()
    );
    for e in EVENTS {
        assert!(events.contains(&e.name), "no example for {}", e.name);
    }
}
